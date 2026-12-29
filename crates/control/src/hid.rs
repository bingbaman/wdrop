// SPDX-License-Identifier: GPL-3.0-only
//! HID over GATT report protocol. The Report Reference descriptor identifies each
//! input report, so the ATT notification itself must not include the report ID.
use std::collections::VecDeque;

pub const KEY_ID: u8 = 1;
pub const MOUSE_ID: u8 = 2;
// Use a separate ID so a cached relative report cannot interpret screen positions as deltas.
pub const ABS_MOUSE_ID: u8 = 7;
pub const MAP: &[u8] = &report_map(false);
pub const ABS_MAP: &[u8] = &report_map(true);

#[rustfmt::skip]
const fn report_map(absolute: bool) -> [u8; 107] {
    let (id, buttons, min, flags) = if absolute {
        (ABS_MOUSE_ID, 5, [0, 0], 2) // Data, Variable, Absolute
    } else {
        (MOUSE_ID, 3, [1, 0x80], 6) // Data, Variable, Relative
    };
    [
        // Keyboard. Eight modifiers, reserved byte, six simultaneous key usages.
        0x05, 1, 0x09, 6, 0xa1, 1, 0x85, KEY_ID, 0x05, 7, 0x15, 0, 0x25, 1, 0x19, 0xe0, 0x29, 0xe7,
        0x75, 1, 0x95, 8, 0x81, 2, 0x95, 1, 0x75, 8, 0x81, 1, 0x19, 0, 0x29, 0x65, 0x25, 0x65, 0x95, 6,
        0x81, 0, 0xc0,
        // Mouse. First byte holds button bits and padding.
        0x05, 1, 0x09, 2, 0xa1, 1, 0x85, id, 0x09, 1, 0xa1, 0, 0x05, 9, 0x19, 1, 0x29, buttons,
        0x15, 0, 0x25, 1, 0x75, 1, 0x95, buttons, 0x81, 2, 0x75, 8 - buttons, 0x95, 1, 0x81, 1,
        // 16-bit X/Y, then one signed relative wheel byte in both modes.
        0x05, 1, 0x09, 0x30, 0x09, 0x31, 0x16, min[0], min[1], 0x26, 0xff, 0x7f,
        0x75, 16, 0x95, 2, 0x81, flags, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7f,
        0x75, 8, 0x95, 1, 0x81, 6, 0xc0, 0xc0,
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Key([u8; 8]),
    Pointer([u8; 6]),
}

impl Report {
    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Key(b) => b,
            Self::Pointer(b) => b,
        }
    }

    pub fn hover((x, y): (i32, i32)) -> Self {
        Self::mouse(0, x, y, 0)
    }
    fn mouse(buttons: u8, x: i32, y: i32, wheel: i32) -> Self {
        let axis = |n: i32| (n.clamp(-32767, 32767) as i16).to_le_bytes();
        let [x0, x1] = axis(x);
        let [y0, y1] = axis(y);
        Self::Pointer([buttons, x0, x1, y0, y1, wheel.clamp(-127, 127) as u8])
    }
}

// A zero pointer is neutral only for relative motion. For absolute input it is the origin.
pub const NEUTRAL: [Report; 2] = [Report::Key([0; 8]), Report::Pointer([0; 6])];

// Map physical keyboard positions (Windows Set 1 scan codes) instead of text.
// IME state and any text in the clipboard stay outside this component.
fn usage(scan: u8, extended: bool) -> Option<u8> {
    if extended {
        return Some(match scan {
            0x1c => 0x58,
            0x1d => 0xe4,
            0x35 => 0x54,
            0x38 => 0xe6,
            0x47 => 0x4a,
            0x48 => 0x52,
            0x49 => 0x4b,
            0x4b => 0x50,
            0x4d => 0x4f,
            0x4f => 0x4d,
            0x50 => 0x51,
            0x51 => 0x4e,
            0x52 => 0x49,
            0x53 => 0x4c,
            _ => return None,
        });
    }
    Some(match scan {
        1 => 0x29,
        2..=11 => scan + 28,
        12..=13 => scan + 33,
        14 => 0x2a,
        15 => 0x2b,
        16..=25 => b"QWERTYUIOP"[(scan - 16) as usize] - b'A' + 4,
        26 => 0x2f,
        27 => 0x30,
        28 => 0x28,
        29 => 0xe0,
        30..=38 => b"ASDFGHJKL"[(scan - 30) as usize] - b'A' + 4,
        39..=41 => scan + 12,
        42 => 0xe1,
        43 => 0x31,
        44..=50 => b"ZXCVBNM"[(scan - 44) as usize] - b'A' + 4,
        51..=53 => scan + 3,
        54 => 0xe5,
        55 => 0x55,
        56 => 0xe2,
        57 => 0x2c,
        58 => 0x39,
        59..=66 | 68 => scan - 1, // F9 reserved locally
        69 => 0x53,
        70 => 0x47,
        71..=83 => [
            0x5f, 0x60, 0x61, 0x56, 0x5c, 0x5d, 0x5e, 0x57, 0x59, 0x5a, 0x5b, 0x62, 0x63,
        ][(scan - 71) as usize],
        87 => 0x44,
        88 => 0x45,
        _ => return None,
    })
}

#[derive(Default)]
pub struct Input {
    absolute: bool,
    force_release: bool,
    last_is_motion: bool,
    keys: [u8; 8],
    buttons: u8,
    position: Option<(i32, i32)>,
    wheel: i32,
    todo: VecDeque<Report>,
}

impl Input {
    pub fn new(absolute: bool) -> Self {
        Self {
            absolute,
            ..Self::default()
        }
    }

    pub fn absolute(&self) -> bool {
        self.absolute
    }

    pub fn pressed(&self) -> u8 {
        self.buttons
    }

    pub fn clear(&mut self) {
        *self = Self::new(self.absolute);
        if self.absolute {
            // The last queued position may never have reached the phone. Let the
            // sender release both lanes at its last submitted position.
            self.force_release = true;
        } else {
            self.todo.extend(NEUTRAL);
        }
    }

    pub fn take_release(&mut self) -> bool {
        std::mem::take(&mut self.force_release)
    }

    pub fn pop(&mut self) -> Option<Report> {
        let next = self.todo.pop_front();
        if self.todo.is_empty() {
            self.last_is_motion = false;
        }
        next
    }

    fn push(&mut self, report: Report) {
        // Backpressure must not trap a held button on a slow connection.
        if self.todo.len() >= 48 {
            self.clear();
        } else {
            self.last_is_motion = false;
            self.todo.push_back(report);
        }
    }

    pub fn key(&mut self, scan: u8, extended: bool, down: bool) {
        let Some(code) = usage(scan, extended) else {
            return;
        };
        let previous = self.keys;
        if code >= 0xe0 {
            let bit = 1 << (code - 0xe0);
            if down {
                self.keys[0] |= bit;
            } else {
                self.keys[0] &= !bit;
            }
        } else if down {
            if self.keys[2..].contains(&code) {
                return;
            }
            if let Some(slot) = self.keys[2..].iter_mut().find(|k| **k == 0) {
                *slot = code;
            }
        } else {
            for slot in &mut self.keys[2..] {
                if *slot == code {
                    *slot = 0;
                }
            }
        }
        if previous != self.keys {
            self.push(Report::Key(self.keys));
        }
    }

    pub fn button(&mut self, bit: u8, down: bool) {
        let Some((x, y)) = self.stationary() else {
            return;
        };
        let bit = bit & if self.absolute { 0x1f } else { 7 };
        let old = self.buttons;
        if down {
            self.buttons |= bit
        } else {
            self.buttons &= !bit
        }
        if old != self.buttons {
            self.push(Report::mouse(self.buttons, x, y, 0));
        }
    }

    fn stationary(&self) -> Option<(i32, i32)> {
        if self.absolute {
            self.position
        } else {
            Some((0, 0))
        }
    }

    pub fn reset_position(&mut self) {
        if self.absolute {
            self.button(0x1f, false);
            self.wheel = 0;
            self.last_is_motion = false;
        }
        self.position = None;
    }

    pub fn motion(&mut self, p: (i32, i32)) {
        if self.absolute {
            let p = (p.0.clamp(0, 32767), p.1.clamp(0, 32767));
            if self.position.replace(p) == Some(p) {
                return;
            }
            // Down/up and scroll reports also carry coordinates. Never merge
            // movement across those boundaries or infer motion from nonzero X/Y.
            if self.last_is_motion {
                self.todo.pop_back();
            }
            self.push(Report::mouse(self.buttons, p.0, p.1, 0));
            self.last_is_motion = !self.todo.is_empty();
            return;
        }
        let Some((x, y)) = self.position.replace(p) else {
            return;
        };
        let (dx, dy) = (p.0 - x, p.1 - y);
        if (dx, dy) == (0, 0) {
            return;
        }
        // Merge adjacent motion only. A press/release must stay at the original position.
        if let Some(Report::Pointer([b, x0, x1, y0, y1, 0])) = self.todo.back().copied()
            && b == self.buttons
            && [x0, x1, y0, y1] != [0; 4]
        {
            let _ = self.todo.pop_back();
            self.push(Report::mouse(
                b,
                dx + i16::from_le_bytes([x0, x1]) as i32,
                dy + i16::from_le_bytes([y0, y1]) as i32,
                0,
            ));
        } else {
            self.push(Report::mouse(self.buttons, dx, dy, 0));
        }
    }

    pub fn wheel(&mut self, delta: i16) {
        let Some((x, y)) = self.stationary() else {
            return;
        };
        // Windows can deliver fractions of one WHEEL_DELTA.
        self.wheel += i32::from(delta);
        let steps = self.wheel / 120;
        self.wheel %= 120;
        if steps != 0 {
            self.push(Report::mouse(self.buttons, x, y, steps));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_axes_and_relative_wheel_have_distinct_flags() {
        let fields = [
            0x09, 0x30, 0x09, 0x31, 0x16, 0, 0, 0x26, 0xff, 0x7f, 0x75, 16, 0x95, 2, 0x81, 2, 0x09,
            0x38, 0x15, 0x81, 0x25, 0x7f, 0x75, 8, 0x95, 1, 0x81, 6,
        ];
        assert_ne!(MOUSE_ID, ABS_MOUSE_ID);
        assert!(ABS_MAP.windows(2).any(|w| w == [0x85, 7]));
        assert!(ABS_MAP.windows(fields.len()).any(|w| w == fields));
        assert!(!MAP.windows(fields.len()).any(|w| w == fields));
    }

    #[test]
    fn first_position_including_origin_is_valid_and_coordinates_are_bounded() {
        let mut i = Input::new(true);
        i.button(1, true);
        i.wheel(120);
        assert_eq!(i.pop(), None);
        i.motion((0, 0));
        i.motion((0, 0));
        assert_eq!(i.pop(), Some(Report::Pointer([0; 6])));
        assert_eq!(i.pop(), None);
        assert!(!i.take_release());
        i.motion((i32::MIN, i32::MAX));
        assert_eq!(i.pop(), Some(Report::Pointer([0, 0, 0, 255, 127, 0])));
        i.motion((32767, -1));
        assert_eq!(i.pop(), Some(Report::Pointer([0, 255, 127, 0, 0, 0])));
    }

    #[test]
    fn coalescing_preserves_press_drag_scroll_and_release_positions() {
        let mut i = Input::new(true);
        i.motion((1, 2));
        i.motion((0x1203, 0x3405));
        i.button(1, true);
        i.motion((0, 0));
        i.motion((6, 7));
        i.wheel(-80);
        i.wheel(-40);
        i.motion((8, 9));
        i.button(1, false);
        i.motion((0, 0));
        for payload in [
            [0, 3, 0x12, 5, 0x34, 0],
            [1, 3, 0x12, 5, 0x34, 0],
            [1, 6, 0, 7, 0, 0],
            [1, 6, 0, 7, 0, 255],
            [1, 8, 0, 9, 0, 0],
            [0, 8, 0, 9, 0, 0],
            [0; 6],
        ] {
            assert_eq!(i.pop(), Some(Report::Pointer(payload)));
        }
        assert_eq!(i.pop(), None);
    }

    #[test]
    fn leaving_content_releases_in_place_and_forgets_partial_scroll() {
        let mut i = Input::new(true);
        i.motion((7, 8));
        i.button(2, true);
        i.wheel(60);
        i.reset_position();
        i.button(2, false);
        i.wheel(120);
        i.motion((9, 10));
        i.wheel(60);
        for payload in [
            [0, 7, 0, 8, 0, 0],
            [2, 7, 0, 8, 0, 0],
            [0, 7, 0, 8, 0, 0],
            [0, 9, 0, 10, 0, 0],
        ] {
            assert_eq!(i.pop(), Some(Report::Pointer(payload)));
        }
        assert_eq!(i.pop(), None);
    }

    #[test]
    fn focus_loss_and_backpressure_use_a_separate_release_request() {
        let mut i = Input::new(true);
        i.motion((20, 30));
        i.key(30, false, true);
        i.button(1, true);
        i.clear();
        assert!(i.take_release());
        assert!(!i.take_release());
        assert!(i.absolute());
        assert_eq!(i.pop(), None);
        i.motion((10, 20));
        for n in 0..48 {
            i.button(1, n % 2 == 0);
        }
        assert!(i.absolute());
        assert_eq!(i.pop(), None);
        i.motion((23, 42));
        assert!(i.take_release());
        assert!(!i.take_release());
        assert_eq!(i.pop(), Some(Report::Pointer([0, 23, 0, 42, 0, 0])));
    }

    #[test]
    fn relative_mode_retains_baseline_deltas_and_neutral_release() {
        let mut i = Input::new(false);
        i.motion((10, 20));
        assert_eq!(i.pop(), None);
        i.motion((9, 23));
        assert_eq!(i.pop(), Some(Report::Pointer([0, 255, 255, 3, 0, 0])));
        i.clear();
        assert!(!i.take_release());
        assert_eq!(i.pop(), Some(NEUTRAL[0]));
        assert_eq!(i.pop(), Some(NEUTRAL[1]));
    }
}
