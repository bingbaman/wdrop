// SPDX-License-Identifier: GPL-3.0-only
//! One-shot placement of the child d3d11videosink's native window. No screen
//! capture, global hooks, title queries or edits to the sink's window styles.
use std::{
    mem::{size_of, size_of_val},
    os::windows::io::AsRawHandle,
    process::Child,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HWND, RECT, WAIT_TIMEOUT},
        Graphics::{
            Dwm::{
                DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
                DwmGetWindowAttribute, DwmSetWindowAttribute,
            },
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
        },
        System::Threading::WaitForSingleObject,
        UI::{
            HiDpi::{
                AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
                SetThreadDpiAwarenessContext,
            },
            WindowsAndMessaging::{
                FindWindowExW, GA_ROOT, GUI_INMOVESIZE, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE,
                GWL_STYLE, GetAncestor, GetClassNameW, GetClientRect, GetGUIThreadInfo, GetWindow,
                GetWindowLongW, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId,
                IsHungAppWindow, IsIconic, IsWindowVisible, IsZoomed, SW_SHOWNOACTIVATE,
                SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
                SetWindowPlacement, SetWindowPos, WINDOW_EX_STYLE, WINDOW_STYLE, WINDOWPLACEMENT,
                WPF_ASYNCWINDOWPLACEMENT, WS_CAPTION, WS_CHILD, WS_EX_TOOLWINDOW, WS_MAXIMIZE,
                WS_MINIMIZE, WS_THICKFRAME,
            },
        },
    },
    core::{PCWSTR, w},
};

type Size = (i32, i32);

fn dimensions(r: RECT) -> Size {
    (r.right - r.left, r.bottom - r.top)
}

fn source_size(line: &str) -> Option<Size> {
    let (w, h) = line.strip_prefix("HUA_SIZE ")?.split_once(' ')?;
    let (w, h) = (w.parse::<i32>().ok()?, h.parse::<i32>().ok()?);
    ((64..=16384).contains(&w) && (64..=16384).contains(&h) && w <= h * 8 && h <= w * 8)
        .then_some((w, h))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    window: usize,
    work: RECT,   // physical screen coordinates, including negative origins
    normal: RECT, // restored outer rect in physical screen coordinates
    frame: Size,  // combined left/right, top/bottom non-client margins
    zoomed: bool,
    moving: bool,
}
impl Layout {
    fn oversized(&self) -> bool {
        let (w, h) = dimensions(self.normal);
        let (aw, ah) = dimensions(self.work);
        w > aw || h > ah
    }

    fn natural(&self) -> Option<Size> {
        let (w, h) = dimensions(self.normal);
        let (w, h) = (w - self.frame.0, h - self.frame.1);
        // A zero-sized or placeholder surface may precede the first real caps.
        (w >= 64 && h >= 64 && w <= 131072 && h <= 131072 && w <= 8 * h && h <= 8 * w)
            .then_some((w, h))
    }

    fn fit(&self, video: Size, rotation: bool) -> Option<RECT> {
        let (aw, ah) = dimensions(self.work);
        let (fw, fh) = self.frame;
        if aw <= 0 || ah <= 0 || fw < 0 || fh < 0 {
            return None;
        }
        // Limit the entire window, but preserve the aspect ratio of the client.
        let (cw, ch) = (aw * 65 / 100 - fw, ah * 75 / 100 - fh);
        if cw < 64 || ch < 64 {
            return None;
        }
        let scale = (cw as f64 / video.0 as f64).min(ch as f64 / video.1 as f64);
        let w = ((video.0 as f64 * scale).round() as i32).min(cw) + fw;
        let h = ((video.1 as f64 * scale).round() as i32).min(ch) + fh;
        // On rotation, honor the user's placement as long as the old window
        // is still on screen. The initial oversized renderer has no such anchor.
        let anchor = if rotation && !self.oversized() {
            self.normal
        } else {
            self.work
        };
        let left = (anchor.left + (dimensions(anchor).0 - w) / 2)
            .clamp(self.work.left, self.work.right - w);
        let top = (anchor.top + (dimensions(anchor).1 - h) / 2)
            .clamp(self.work.top, self.work.bottom - h);
        Some(RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        })
    }
}

#[derive(Default)]
struct Sizing {
    applied: Option<(usize, Size)>,
    pending: Option<(Layout, Size, Instant)>,
}
#[derive(Debug, PartialEq)]
enum Decision {
    Keep,
    Settle,
    Place(RECT),
}

impl Sizing {
    fn decide(&mut self, layout: Layout, reported: Option<Size>, now: Instant) -> Decision {
        let Some(video) = reported.or_else(|| layout.natural()) else {
            return Decision::Settle;
        };
        let previous = self.applied.filter(|(id, _)| *id == layout.window);
        if let Some((_, old)) = previous {
            let turned = (video.0 < video.1) != (old.0 < old.1);
            // A user may resize from tall to wide. Without explicit video size,
            // only a replacement of the natural, oversized swapped dimensions
            // is evidence for rotation on a retained HWND.
            let transpose =
                (video.0 as f64 * old.0 as f64 / (video.1 as f64 * old.1 as f64) - 1.).abs() < 0.04;
            if !turned || (reported.is_none() && !(layout.oversized() && transpose)) {
                self.pending = None;
                return Decision::Keep;
            }
        }
        // The sink starts maximized when its natural size exceeds rcWork.
        // Never restore a deliberate maximize after initial placement.
        if layout.moving || layout.zoomed && (previous.is_some() || !layout.oversized()) {
            self.applied = Some((layout.window, video));
            self.pending = None;
            return Decision::Keep;
        }
        match self.pending {
            Some((prior, source, at)) if prior == layout && source == video => {
                if now.saturating_duration_since(at) < Duration::from_millis(100) {
                    return Decision::Settle;
                }
            }
            _ => {
                self.pending = Some((layout, video, now));
                return Decision::Settle;
            }
        }
        self.pending = None;
        self.applied = Some((layout.window, video));
        layout
            .fit(video, previous.is_some())
            .map_or(Decision::Keep, Decision::Place)
    }
}

// The target may itself be DPI unaware (GetDpiForWindow returns 96 even on
// a 200% display). Keep every GET/SET in one physical per-monitor context.
struct DpiGuard(DPI_AWARENESS_CONTEXT);
impl DpiGuard {
    fn enter() -> Option<Self> {
        let old =
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // -1 is a valid previous context (DPI_AWARENESS_CONTEXT_UNAWARE).
        (!old.0.is_null()).then(|| Self(old))
    }
}
impl Drop for DpiGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = SetThreadDpiAwarenessContext(self.0);
        }
    }
}

fn shift(r: RECT, x: i32, y: i32) -> RECT {
    RECT {
        left: r.left + x,
        top: r.top + y,
        right: r.right + x,
        bottom: r.bottom + y,
    }
}

fn moving(hwnd: HWND) -> bool {
    unsafe {
        let tid = GetWindowThreadProcessId(hwnd, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        tid == 0
            || (GetGUIThreadInfo(tid, &mut info).is_ok() && info.flags.contains(GUI_INMOVESIZE))
    }
}

struct Geometry {
    layout: Layout,
    placement: WINDOWPLACEMENT,
    offset: Size,
}
impl Geometry {
    fn measure(hwnd: HWND) -> Option<Self> {
        unsafe {
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return None;
            }
            let work = info.rcWork;
            let offset = (
                work.left - info.rcMonitor.left,
                work.top - info.rcMonitor.top,
            );
            let mut placement = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            };
            GetWindowPlacement(hwnd, &mut placement).ok()?;
            let zoomed = IsZoomed(hwnd).as_bool();
            let (normal, frame) = if zoomed {
                // A maximized client's shape is the desktop's shape. Recover
                // the natural video dimensions from the normal placement instead.
                let normal = shift(placement.rcNormalPosition, offset.0, offset.1);
                let (mut dpi, mut y) = (0, 0);
                GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y).ok()?;
                let style =
                    GetWindowLongW(hwnd, GWL_STYLE) as u32 & !(WS_MAXIMIZE.0 | WS_MINIMIZE.0);
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                let mut border = RECT::default();
                AdjustWindowRectExForDpi(
                    &mut border,
                    WINDOW_STYLE(style),
                    false,
                    WINDOW_EX_STYLE(ex),
                    dpi,
                )
                .ok()?;
                (normal, dimensions(border))
            } else {
                let (mut rect, mut client) = (RECT::default(), RECT::default());
                GetWindowRect(hwnd, &mut rect).ok()?;
                GetClientRect(hwnd, &mut client).ok()?;
                let (w, h) = dimensions(rect);
                let (cw, ch) = dimensions(client);
                (rect, (w - cw, h - ch))
            };
            Some(Self {
                layout: Layout {
                    window: hwnd.0 as usize,
                    work,
                    normal,
                    frame,
                    zoomed,
                    moving: moving(hwnd),
                },
                placement,
                offset,
            })
        }
    }

    fn apply(&self, child: &Child, hwnd: HWND, rect: RECT) {
        unsafe {
            if !owned_window(child, hwnd)
                || moving(hwnd)
                || IsHungAppWindow(hwnd).as_bool()
                || IsZoomed(hwnd).as_bool() != self.layout.zoomed
            {
                return;
            }
            if self.layout.zoomed {
                // Normal position uses workspace coordinates for non-tool
                // top-level windows. SetWindowPos below uses screen coordinates.
                let placement = WINDOWPLACEMENT {
                    showCmd: SW_SHOWNOACTIVATE.0 as u32,
                    flags: WPF_ASYNCWINDOWPLACEMENT,
                    rcNormalPosition: shift(rect, -self.offset.0, -self.offset.1),
                    ..self.placement
                };
                if SetWindowPlacement(hwnd, &placement).is_err() || !owned_window(child, hwnd) {
                    return;
                }
            }
            let (w, h) = dimensions(rect);
            let _ = SetWindowPos(
                hwnd,
                None,
                rect.left,
                rect.top,
                w,
                h,
                SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }
}

fn renderer(expected: u32, actual: u32, class: &[u16], style: u32, ex: u32) -> bool {
    let frame = WS_CAPTION.0 | WS_THICKFRAME.0;
    expected != 0
        && expected == actual
        && class.iter().copied().eq("GSTD3D11".encode_utf16())
        && style & frame == frame
        && style & WS_CHILD.0 == 0
        && ex & WS_EX_TOOLWINDOW.0 == 0
}

fn owned_window(child: &Child, hwnd: HWND) -> bool {
    // The receiver host owns this exact child for the lifetime of this call.
    // Recheck its process handle and owner before any DWM write.
    unsafe {
        let mut pid = 0;
        if GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
            || pid != child.id()
            || WaitForSingleObject(HANDLE(child.as_raw_handle()), 0) != WAIT_TIMEOUT
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || GetAncestor(hwnd, GA_ROOT) != hwnd
            || GetWindow(hwnd, GW_OWNER).is_ok()
        {
            return false;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(hwnd, &mut class);
        n > 0
            && renderer(
                child.id(),
                pid,
                &class[..n as usize],
                GetWindowLongW(hwnd, GWL_STYLE) as u32,
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            )
    }
}

fn prefer_round_corners(child: &Child, hwnd: HWND) {
    let mut current = DWM_WINDOW_CORNER_PREFERENCE::default();
    let bytes = size_of_val(&current) as u32;
    unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&mut current as *mut DWM_WINDOW_CORNER_PREFERENCE).cast(),
            bytes,
        )
        .is_ok()
            && current != DWMWCP_ROUND
            && owned_window(child, hwnd)
        {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&DWMWCP_ROUND as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
                bytes,
            );
        }
    }
}

#[derive(Default)]
pub(super) struct Mirror {
    reported: Option<Size>,
    video: bool,
    next: Option<Instant>,
    until: Option<Instant>,
    sizing: Sizing,
}
impl Mirror {
    pub(super) fn frame(&mut self, line: &str, now: Instant) {
        match line {
            "HUA_END" => {
                *self = Self::default();
                return;
            }
            "HUA_VIDEO" => self.video = true,
            _ => {
                let Some(size) = source_size(line) else {
                    return;
                };
                self.reported = Some(size);
            }
        }
        if self.video {
            self.next = Some(now);
            self.until = Some(now + Duration::from_secs(4));
        }
    }
    pub(super) fn tick(&mut self, child: &Child, now: Instant) {
        if self.next.is_none_or(|at| now < at) {
            return;
        }
        self.next = None;
        let Some(_dpi) = DpiGuard::enter() else {
            return;
        };
        let mut after = None;
        for _ in 0..64 {
            let Ok(hwnd) = (unsafe { FindWindowExW(None, after, w!("GSTD3D11"), PCWSTR::null()) })
            else {
                break;
            };
            after = Some(hwnd);
            if !owned_window(child, hwnd) {
                continue;
            }
            let Some(g) = Geometry::measure(hwnd) else {
                continue;
            };
            if !g.layout.zoomed {
                prefer_round_corners(child, hwnd);
            }
            match self.sizing.decide(g.layout, self.reported, now) {
                Decision::Keep => return,
                Decision::Place(rect) => {
                    g.apply(child, hwnd, rect);
                    prefer_round_corners(child, hwnd);
                    return;
                }
                Decision::Settle => break,
            }
        }
        // The first heartbeat can precede creation of the sink. A static
        // iPhone screen may not deliver another one, so retry independently.
        if self.until.is_some_and(|end| now < end) {
            self.next = Some(now + Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{WS_OVERLAPPEDWINDOW, WS_POPUP};

    fn desktop() -> Layout {
        Layout {
            window: 1,
            work: RECT {
                left: 0,
                top: 0,
                right: 3840,
                bottom: 2064,
            },
            normal: RECT {
                left: 0,
                top: 0,
                right: 2020,
                bottom: 4398,
            },
            frame: (32, 78),
            zoomed: true,
            moving: false,
        }
    }
    fn settle(policy: &mut Sizing, layout: Layout, reported: Option<Size>) -> RECT {
        let now = Instant::now();
        assert_eq!(policy.decide(layout, reported, now), Decision::Settle);
        assert_eq!(
            policy.decide(layout, reported, now + Duration::from_millis(30)),
            Decision::Settle
        );
        let Decision::Place(r) = policy.decide(layout, reported, now + Duration::from_millis(130))
        else {
            panic!("expected one fit")
        };
        r
    }
    #[test]
    fn restore_oversized_maximized_200_percent_preserves_source_aspect() {
        let initial = desktop();
        assert_eq!(initial.natural(), Some((1988, 4320)));
        let mut policy = Sizing::default();
        let placed = settle(&mut policy, initial, None);
        assert_eq!(dimensions(placed), (708, 1548));
        assert_eq!((placed.left, placed.top), (1566, 258));
        assert_eq!(policy.decide(initial, None, Instant::now()), Decision::Keep);
        let client = (dimensions(placed).0 - 32, dimensions(placed).1 - 78);
        assert!((client.0 as f64 - client.1 as f64 * 994.0 / 2160.).abs() <= 0.5);
    }
    #[test]
    fn landscape_on_negative_150_percent_monitor_and_left_taskbar() {
        let screen = Layout {
            work: RECT {
                left: -2488,
                top: -220,
                right: 0,
                bottom: 1220,
            },
            normal: RECT {
                left: -2488,
                top: -220,
                right: 776,
                bottom: 1330,
            },
            frame: (24, 59),
            ..desktop()
        };
        let placed = settle(&mut Sizing::default(), screen, Some((2868, 1320)));
        let (w, h) = dimensions(placed);
        assert_eq!(w, 2488 * 65 / 100);
        assert!(h <= 1440 * 75 / 100);
        assert!((placed.left + placed.right + 2488).abs() <= 1);
        assert!((placed.top + placed.bottom - 1000).abs() <= 1);
        let workspace = shift(placed, -72, 0);
        assert_eq!(shift(workspace, 72, 0), placed);
        assert!(placed.left >= screen.work.left && placed.right <= 0);
    }
    #[test]
    fn user_resize_move_and_maximize_are_not_undone() {
        let mut policy = Sizing::default();
        let fitted = settle(&mut policy, desktop(), None);
        let mut user = Layout {
            normal: shift(fitted, -380, 80),
            zoomed: false,
            ..desktop()
        };
        assert_eq!(policy.decide(user, None, Instant::now()), Decision::Keep);
        user.normal = RECT {
            left: 10,
            top: 10,
            right: 1510,
            bottom: 805,
        };
        assert_eq!(policy.decide(user, None, Instant::now()), Decision::Keep);
        user.zoomed = true;
        assert_eq!(
            policy.decide(user, Some((2160, 994)), Instant::now()),
            Decision::Keep
        );
        assert_eq!(
            Sizing::default().decide(user, None, Instant::now()),
            Decision::Keep
        );
        let moving = Layout {
            moving: true,
            ..desktop()
        };
        assert_eq!(
            Sizing::default().decide(moving, None, Instant::now()),
            Decision::Keep
        );
    }
    #[test]
    fn explicit_rotation_preserves_center_and_runs_once() {
        let mut policy = Sizing::default();
        let portrait = settle(&mut policy, desktop(), Some((1320, 2868)));
        let normal = shift(portrait, 220, 32);
        let user = Layout {
            normal,
            zoomed: false,
            ..desktop()
        };
        assert_eq!(
            policy.decide(user, Some((994, 2160)), Instant::now()),
            Decision::Keep
        );
        let landscape = settle(&mut policy, user, Some((2868, 1320)));
        assert!((landscape.left + landscape.right - normal.left - normal.right).abs() <= 1);
        assert!((landscape.top + landscape.bottom - normal.top - normal.bottom).abs() <= 1);
        assert!(dimensions(landscape).0 > dimensions(landscape).1);
        assert_eq!(
            policy.decide(user, Some((2868, 1320)), Instant::now()),
            Decision::Keep
        );
    }
    #[test]
    fn natural_size_rotation_and_sink_replacement() {
        let mut policy = Sizing::default();
        settle(&mut policy, desktop(), None);
        let turned = Layout {
            normal: RECT {
                left: 0,
                top: 0,
                right: 4352,
                bottom: 2066,
            },
            zoomed: false,
            ..desktop()
        };
        let rect = settle(&mut policy, turned, None);
        assert!(dimensions(rect).0 > dimensions(rect).1);
        let next = Layout {
            window: 2,
            ..desktop()
        };
        assert_eq!(dimensions(settle(&mut policy, next, None)), (708, 1548));
    }
    #[test]
    fn source_frames_can_precede_video_and_never_escape_the_session() {
        let mut mirror = Mirror::default();
        let now = Instant::now();
        for bad in [
            "HUA_SIZE 0 33",
            "HUA_SIZE -1 960",
            "HUA_SIZE 1920 1080 suffix",
            "HUA_SIZE 16385 1920",
            "HUA_SIZE 80 3000",
            "HUA_ART xxxx",
        ] {
            mirror.frame(bad, now);
            assert!(mirror.reported.is_none() && mirror.next.is_none());
        }
        mirror.frame("HUA_SIZE 1320 2868", now);
        assert_eq!(mirror.reported, Some((1320, 2868)));
        assert!(mirror.next.is_none());
        mirror.frame("HUA_VIDEO", now);
        assert_eq!(mirror.next, Some(now));
        mirror.frame("HUA_END", now);
        assert!(!mirror.video && mirror.next.is_none() && mirror.reported.is_none());
    }

    #[test]
    fn accept_only_the_receivers_standard_renderer() {
        let matches = |pid, other, class: &str| {
            renderer(
                pid,
                other,
                &class.encode_utf16().collect::<Vec<_>>(),
                WS_OVERLAPPEDWINDOW.0,
                0,
            )
        };
        assert!(matches(17, 17, "GSTD3D11"));
        assert!(!matches(17, 18, "GSTD3D11"));
        assert!(!matches(0, 0, "GSTD3D11"));
        for name in [
            "wdrop.FocusedMirrorInput.08",
            "GSTD3D11-preview",
            "gstd3d11",
            "#32770",
            "",
        ] {
            assert!(!matches(17, 17, name));
        }
    }

    #[test]
    fn exclude_fullscreen_children_and_input_overlays() {
        let class: Vec<_> = "GSTD3D11".encode_utf16().collect();
        let plain = WS_OVERLAPPEDWINDOW.0;
        for style in [
            WS_POPUP.0,
            WS_CHILD.0 | plain,
            plain & !WS_CAPTION.0,
            plain & !WS_THICKFRAME.0,
        ] {
            assert!(!renderer(17, 17, &class, style, 0));
        }
        assert!(!renderer(17, 17, &class, plain, WS_EX_TOOLWINDOW.0));
    }
}
