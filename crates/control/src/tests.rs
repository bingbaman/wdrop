// SPDX-License-Identifier: GPL-3.0-only
use super::*;
use hid::{Input, Report};

#[test]
fn video_dimensions_are_a_single_snapshot() {
    let s = Shared::default();
    assert_eq!(s.video_size(), (0, 0));
    for size in [(1080, 1920), (1920, 1080), (u32::MAX, u32::MAX), (0, 0)] {
        s.set_video_size(size);
        assert_eq!(s.video_size(), size);
    }
    assert!(Control::start_with_mode(0, true).is_err());
}

#[test]
fn absolute_origin_requires_focus_and_cannot_imply_a_release() {
    let mut h = Held {
        absolute: true,
        ..Default::default()
    };
    let origin = Report::Pointer([0; 6]);
    assert!(!h.neutral(origin));
    assert!(h.permits(origin, true));
    assert!(!h.permits(origin, false));
    assert!(h.release(1).is_none());
    h.on_submit(Report::Pointer([1, 1, 0, 1, 0, 0]));
    assert!(!h.permits(origin, false));
    assert!(h.release(1).is_some_and(|r| r != origin));
}

#[test]
fn absolute_safety_release_holds_the_latest_submitted_location() {
    let mut h = Held {
        absolute: true,
        ..Default::default()
    };
    let counts = Counts::default();
    let mut i = Input::new(true);
    h.on_submit(Report::Pointer([1, 1, 0, 1, 0, 0]));
    h.confirmed(1, true, &counts);
    // Simulate a pending drag followed by focus loss. No coordinates are logged.
    let drag = Report::Pointer([1, 5, 1, 2, 1, 0]);
    h.on_submit(drag);
    i.clear();
    h.releasing = i.take_release();
    assert!(h.releasing && !i.take_release());
    h.confirmed(1, true, &counts);
    let (r, safety) = h.pop(&mut i).unwrap();
    assert!(safety && !Held::down(r) && r.bytes()[1..5] == drag.bytes()[1..5]);
    assert!(
        h.on_submit(r)
            .is_some_and(|m| !m.moved && !m.scrolled && m.buttons == 0)
    );
    assert!(h.release(1) == Some(r)); // F9 during an unconfirmed release
    h.confirmed(1, false, &counts);
    assert!(h.pop(&mut i).is_none() && h.last.is_none());
}

#[test]
fn absolute_key_and_pointer_exit_release_both_before_new_input() {
    let mut h = Held {
        absolute: true,
        ..Default::default()
    };
    let sent = Counts::default();
    let mut i = Input::new(true);
    h.on_submit(Report::Key([1, 0, 0, 0, 0, 0, 0, 0]));
    h.on_submit(Report::Pointer([1, 0, 0, 0, 0, 0]));
    i.clear();
    h.releasing = i.take_release();
    i.key(42, false, true);
    for lane in 0..2 {
        let (r, safety) = h.pop(&mut i).unwrap();
        assert!(safety && Held::lane(r) == lane && !Held::down(r));
        h.confirmed(lane, false, &sent);
    }
    assert!(h.pop(&mut i).is_some_and(|(r, s)| !s && Held::down(r)));
}

#[test]
fn pointer_state_only_counts_successful_reports_and_full_releases() {
    let control = Control {
        shared: Arc::new(Shared::default()),
        worker: None,
    };
    let counts = &control.shared.sent;
    let mut h = Held::default();
    let mut buttons = 0;
    let mut send = |r: Report, confirmed: bool| {
        let motion = h.on_submit(r);
        if confirmed {
            h.confirmed(Held::lane(r), Held::down(r), counts);
            counts.confirm_motion(&mut buttons, motion);
        }
    };
    let press = Report::Pointer([1, 0, 0, 0, 0, 0]);
    let drag = Report::Pointer([1, 1, 0, 0, 0, 0]);
    send(press, false);
    assert_eq!(control.pointer_state(), (false, 0, 0));
    send(press, true);
    send(drag, false);
    send(NEUTRAL[0], true);
    assert_eq!(control.pointer_state(), (true, 0, 0));
    send(drag, true);
    send(Report::Pointer([3, 0, 0, 0, 0, 1]), true);
    send(press, true); // Still holding one button.
    send(NEUTRAL[1], false);
    assert_eq!(control.pointer_state(), (true, 0, 1));
    send(NEUTRAL[1], true);
    send(NEUTRAL[1], true);
    send(Report::Pointer([0, 1, 0, 0, 0, 0]), true);
    assert_eq!(control.pointer_state(), (false, 1, 1));
    assert_eq!(control.motion_counts(), (2, 2, 1));
}

#[test]
fn pointer_state_tracks_confirmed_focus_loss_and_exit_without_phantom_drags() {
    let counts = Counts::default();
    let mut h = Held {
        absolute: true,
        ..Default::default()
    };
    let mut buttons = 0;
    for n in 1..=2 {
        for r in [
            Report::Pointer([0, 1, 0, 0, 0, 0]),
            Report::Pointer([1, 1, 0, 0, 0, 0]),
            Report::Pointer([1, 2, 0, 0, 0, 0]),
        ] {
            let motion = h.on_submit(r);
            h.confirmed(1, Held::down(r), &counts);
            counts.confirm_motion(&mut buttons, motion);
        }
        let release = h.release(1).unwrap();
        assert_eq!(counts.pointer_state(), (true, n - 1, n));
        if n == 1 {
            // Focus loss follows the normal submission and completion path.
            let motion = h.on_submit(release);
            h.confirmed(1, false, &counts);
            counts.confirm_motion(&mut buttons, motion);
        } else {
            // F9 or shutdown confirms a drained release without a motion sample.
            h.confirmed(Held::lane(release), false, &counts);
        }
        assert_eq!(counts.pointer_state(), (false, n, n));
        assert!(h.release(1).is_none());
    }
}

#[test]
fn pointer_counters_confirm_delivery_not_queued_motion_or_drag_repeats() {
    let counts = Counts::default();
    let mut held = 0;
    let mut i = Input::default();
    i.motion((0, 0));
    i.motion((-257, 256));
    i.button(1, true);
    i.motion((-201, 230));
    i.key(30, false, true);
    i.button(2, true);
    i.button(2, false);
    i.wheel(-240);
    i.button(1, false);
    i.button(1, true);
    i.button(1, false);
    assert_eq!(counts.motion_counts(), (0, 0, 0));
    while let Some(r) = i.pop() {
        counts.confirm_motion(&mut held, Motion::classify(r));
    }
    assert_eq!(counts.motion_counts(), (2, 3, 1));
    assert_eq!(held, 0);
    let _unconfirmed = Motion::classify(Report::Pointer([1, 0, 1, 0, 0, 1]));
    assert_eq!(counts.motion_counts(), (2, 3, 1));
    for release in NEUTRAL {
        counts.confirm_motion(&mut held, Motion::classify(release));
    }
    assert_eq!(counts.motion_counts(), (2, 3, 1));
}

#[test]
fn pointer_counters_ignore_directions_and_button_identity() {
    let counts = Counts::default();
    let mut held = 0;
    for report in [
        Report::Pointer([4, 0, 1, 0, 0, 0]),
        Report::Pointer([4, 0, 0, 0, 255, 255]),
        Report::Pointer([4, 0, 0, 0, 0, 1]),
        Report::Key([2, 0, 0, 0, 0, 0, 0, 0]),
        NEUTRAL[1],
    ] {
        counts.confirm_motion(&mut held, Motion::classify(report));
    }
    assert_eq!(counts.motion_counts(), (2, 1, 2));
}

#[test]
fn zero_and_own_pid_fail_before_any_bluetooth_call() {
    assert!(Control::start(0).is_err());
    assert!(Control::start(std::process::id()).is_err());
}

#[test]
fn true_presses_are_counted_only_on_success_and_release_once() {
    let state = Shared::default();
    let mut held = Held::default();
    let key = Report::Key([0, 0, 4, 0, 0, 0, 0, 0]);
    let pointer = Report::Pointer([1, 0, 0, 0, 0, 0]);
    assert!(!held.permits(key, false));
    assert!(!held.permits(pointer, false));
    assert!(held.permits(key, true));
    assert!(held.permits(pointer, true));
    assert!(!held.permits(NEUTRAL[0], false));
    assert!(!held.permits(NEUTRAL[1], false));
    for r in [key, pointer] {
        held.submitted(Held::lane(r), Held::down(r));
    }
    assert_eq!(state.sent.read(), (0, 0));
    held.confirmed(0, true, &state.sent);
    assert_eq!(state.sent.read(), (1, 0));
    held.confirmed(1, true, &state.sent);
    assert_eq!(state.sent.read(), (1, 1));
    for (lane, release) in NEUTRAL.into_iter().enumerate() {
        assert!(held.permits(release, false));
        held.submitted(lane, false);
        assert!(held.permits(release, false));
        held.confirmed(lane, false, &state.sent);
        assert!(!held.permits(release, false));
    }
    assert_eq!(state.sent.read(), (2, 2));
}

#[test]
fn relative_motion_does_not_create_background_reports() {
    let mut held = Held::default();
    let sent = Counts::default();
    for r in [
        Report::Pointer([0, 1, 0, 0, 0, 0]),
        Report::Pointer([0, 0, 0, 0, 0, 1]),
    ] {
        assert!(!held.permits(r, false));
        held.submitted(Held::lane(r), Held::down(r));
        held.confirmed(Held::lane(r), Held::down(r), &sent);
    }
    assert!(!held.permits(NEUTRAL[1], false));
    assert_eq!(sent.read(), (0, 2));
}

#[test]
fn approval_needs_visible_offer_and_is_single_use() {
    let mut s = State::default();
    assert!(s.accept().is_err());
    assert!(s.show().is_none());
    s.pending = Some("test".into());
    assert!(s.show().is_some());
    assert!(s.accept().is_err());
    s.pending_id = Some("paired-device".into());
    s.shown = false;
    assert!(s.accept().is_err());
    assert_eq!(s.show().as_deref(), Some("test"));
    assert!(s.accept().is_ok());
    assert!(s.pending.is_none());
    assert!(s.pending_id.is_none());
    assert!(s.accepted_at.is_some());
    assert!(s.accept().is_err());
}

#[test]
fn keyboard_modifiers_repeat_and_release() {
    let mut i = Input::default();
    i.key(42, false, true);
    i.key(30, false, true);
    i.key(30, false, true);
    i.key(30, false, false);
    i.key(42, false, false);
    assert_eq!(i.pop(), Some(Report::Key([2, 0, 0, 0, 0, 0, 0, 0])));
    assert_eq!(i.pop(), Some(Report::Key([2, 0, 4, 0, 0, 0, 0, 0])));
    assert_eq!(i.pop(), Some(Report::Key([2, 0, 0, 0, 0, 0, 0, 0])));
    assert_eq!(i.pop(), Some(NEUTRAL[0]));
    assert_eq!(i.pop(), None);
}

#[test]
fn extended_right_and_emergency_key() {
    let mut i = Input::default();
    i.key(67, false, true); // F9
    i.key(67, false, false);
    assert_eq!(i.pop(), None);
    i.key(77, true, true);
    assert_eq!(i.pop(), Some(Report::Key([0, 0, 0x4f, 0, 0, 0, 0, 0])));
}

#[test]
fn click_drag_movement_order_and_signed_axes() {
    let mut i = Input::default();
    i.motion((1, 3));
    i.motion((10, 1));
    i.motion((14, 0));
    i.button(1, true);
    i.motion((270, 1));
    i.button(1, false);
    assert_eq!(i.pop(), Some(Report::Pointer([0, 13, 0, 253, 255, 0])));
    assert_eq!(i.pop(), Some(Report::Pointer([1, 0, 0, 0, 0, 0])));
    assert_eq!(i.pop(), Some(Report::Pointer([1, 0, 1, 1, 0, 0])));
    assert_eq!(i.pop(), Some(NEUTRAL[1]));
    assert_eq!(i.pop(), None);
}

#[test]
fn partial_scroll_deltas_preserve_direction() {
    let mut i = Input::default();
    i.wheel(-40);
    i.wheel(-79);
    assert_eq!(i.pop(), None);
    i.wheel(-1);
    i.wheel(240);
    assert_eq!(i.pop(), Some(Report::Pointer([0, 0, 0, 0, 0, 255])));
    assert_eq!(i.pop(), Some(Report::Pointer([0, 0, 0, 0, 0, 2])));
}

#[test]
fn focus_loss_drops_queued_keys_and_releases() {
    let mut i = Input::default();
    i.key(30, false, true);
    i.button(1, true);
    i.motion((0, 0));
    i.motion((10, 1));
    i.clear();
    assert_eq!(i.pop(), Some(NEUTRAL[0]));
    assert_eq!(i.pop(), Some(NEUTRAL[1]));
    i.motion((30, 22));
    i.key(30, false, false);
    assert_eq!(i.pop(), None);
}

#[test]
fn overflow_fails_safe() {
    let mut i = Input::default();
    for n in 0..49 {
        i.button(1, n % 2 == 0);
    }
    assert_eq!(i.pop(), Some(NEUTRAL[0]));
    assert_eq!(i.pop(), Some(NEUTRAL[1]));
    assert_eq!(i.pop(), None);
}

#[test]
fn report_descriptor_matches_the_transport() {
    // Parse HID short items so a changed report size/count cannot silently
    // diverge from directed GATT payload lengths.
    let mut sizes = [0; 3];
    let (mut id, mut count, mut bits, mut collections) = (0, 0, 0, 0);
    let mut s = hid::MAP;
    while !s.is_empty() {
        let tag = s[0];
        let n = [0, 1, 2, 4][(tag & 3) as usize];
        let val = if n > 0 { s[1] as usize } else { 0 };
        match tag & 0xfc {
            0x84 => id = val,
            0x94 => count = val,
            0x74 => bits = val,
            0x80 => sizes[id] += count * bits,
            0xa0 => collections += 1,
            0xc0 => collections -= 1,
            _ => {}
        }
        s = &s[1 + n..];
    }
    assert_eq!(collections, 0);
    assert_eq!(
        sizes,
        [
            0,
            NEUTRAL[0].bytes().len() * 8,
            NEUTRAL[1].bytes().len() * 8
        ]
    );
}
