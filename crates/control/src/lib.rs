// SPDX-License-Identifier: GPL-3.0-only
mod gatt;
mod hid;
#[cfg(test)]
mod tests;
mod window;

use gatt::{Route, Server, Setup, Transfer, err};
use hid::{Input, NEUTRAL, Report};
use std::{
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use window::{Receiver, Surface};
use windows::{
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::Result as WinResult,
};

/// Starts no service until the caller explicitly supplies its live UxPlay child PID.
/// The main UI must show the value returned by pending_peer() for confirmation.
pub struct Control {
    worker: Option<JoinHandle<()>>,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct State {
    message: String,
    pending: Option<String>,
    pending_id: Option<String>,
    shown: bool,
    accepted_at: Option<Instant>,
}

impl State {
    fn show(&mut self) -> Option<String> {
        self.shown = self.pending.is_some();
        self.pending.clone()
    }
    fn accept(&mut self) -> Result<(), String> {
        if !self.shown
            || self.pending.is_none()
            || self.pending_id.as_deref().is_none_or(str::is_empty)
        {
            return Err("请先核对已配对设备".into());
        }
        self.pending = None;
        self.pending_id = None;
        self.accepted_at = Some(Instant::now());
        self.shown = false;
        self.message = "正在确认蓝牙连接".into();
        Ok(())
    }
}

#[derive(Default)]
struct Counts {
    sent: [AtomicU64; 2],
    motion: [AtomicU64; 3],
    pointer_down: AtomicBool,
    releases: AtomicU64,
    drags: AtomicU64,
}

// Keep only a report category and number of held pointer buttons in flight.
// No key codes, button identities, coordinates, deltas or timestamps.
#[derive(Clone, Copy)]
struct Motion {
    moved: bool,
    buttons: u32,
    scrolled: bool,
}

impl Motion {
    fn classify(report: Report) -> Option<Self> {
        let Report::Pointer(bytes) = report else {
            return None;
        };
        Some(Self {
            moved: bytes[1..5] != [0; 4],
            buttons: (bytes[0] & 7).count_ones(),
            scrolled: bytes[5] != 0,
        })
    }
}

impl Counts {
    fn increment(&self, channel: usize, down: bool) {
        // All confirmed reports, including final safety releases during Drop,
        // come through here. Count one release when the last button goes up.
        if channel == 1 && self.pointer_down.swap(down, Ordering::Relaxed) && !down {
            self.releases.fetch_add(1, Ordering::Relaxed);
        }
        self.sent[channel].fetch_add(1, Ordering::Relaxed);
    }
    fn read(&self) -> (u64, u64) {
        (
            self.sent[0].load(Ordering::Relaxed),
            self.sent[1].load(Ordering::Relaxed),
        )
    }
    fn confirm_motion(&self, buttons: &mut u32, sample: Option<Motion>) {
        if let Some(m) = sample {
            if m.moved {
                self.motion[0].fetch_add(1, Ordering::Relaxed);
                if m.buttons != 0 {
                    self.drags.fetch_add(1, Ordering::Relaxed);
                }
            }
            // Each button transition is a separate report in hid::Input.
            // Moving while dragging or releasing is not another press.
            if m.buttons > *buttons {
                self.motion[1].fetch_add(1, Ordering::Relaxed);
            }
            if m.scrolled {
                self.motion[2].fetch_add(1, Ordering::Relaxed);
            }
            *buttons = m.buttons;
        }
    }
    fn motion_counts(&self) -> (u64, u64, u64) {
        (
            self.motion[0].load(Ordering::Relaxed),
            self.motion[1].load(Ordering::Relaxed),
            self.motion[2].load(Ordering::Relaxed),
        )
    }
    fn pointer_state(&self) -> (bool, u64, u64) {
        (
            self.pointer_down.load(Ordering::Relaxed),
            self.releases.load(Ordering::Relaxed),
            self.drags.load(Ordering::Relaxed),
        )
    }
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    stopped: AtomicBool,
    sent: Counts,
    video_size: AtomicU64,
    follow: AtomicBool,
}
impl Shared {
    fn set_video_size(&self, (w, h): (u32, u32)) {
        self.video_size
            .store((u64::from(w) << 32) | u64::from(h), Ordering::Relaxed);
    }
    fn video_size(&self) -> (u32, u32) {
        let packed = self.video_size.load(Ordering::Relaxed);
        ((packed >> 32) as u32, packed as u32)
    }
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn status(&self, text: &str) {
        let mut state = self.state();
        if state.message != text {
            state.message = text.to_owned();
        }
    }
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

impl Control {
    pub fn start(receiver_pid: u32) -> Result<Self, String> {
        Self::start_with_mode(receiver_pid, false)
    }
    pub fn start_with_mode(receiver_pid: u32, absolute: bool) -> Result<Self, String> {
        let receiver = Receiver::open(receiver_pid).map_err(|e| e.message())?;
        let shared = Arc::new(Shared::default());
        shared.status("正在检查蓝牙外设支持");
        let s = shared.clone();
        let worker = thread::Builder::new()
            .name("wdrop-hid".into())
            .spawn(move || {
                let result = run(&receiver, &s, absolute);
                let message = match result {
                    _ if s.stopped() => "控制已关闭".to_owned(),
                    Ok(()) => "已退出控制".to_owned(),
                    Err(e) => format!("控制已停止 · {}", e.message()),
                };
                *s.state() = State {
                    message,
                    ..Default::default()
                };
                s.stopped.store(true, Ordering::Release);
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            worker: Some(worker),
            shared,
        })
    }

    pub fn status(&self) -> String {
        self.shared.state().message.clone()
    }
    pub fn set_video_size(&self, size: (u32, u32)) {
        self.shared.set_video_size(size);
    }
    /// Live absolute hover is opt-in and intentionally scoped to one session.
    pub fn follows_pointer(&self) -> bool {
        self.shared.follow.load(Ordering::Acquire)
    }
    pub fn approved(&self) -> bool {
        self.is_running() && self.shared.state().accepted_at.is_some()
    }
    pub fn set_follow(&self, enabled: bool) {
        if !enabled || self.approved() {
            self.shared.follow.store(enabled, Ordering::Release);
        }
    }
    pub fn is_running(&self) -> bool {
        !self.shared.stopped() && self.worker.as_ref().is_some_and(|w| !w.is_finished())
    }
    pub fn pending_peer(&self) -> Option<String> {
        self.shared.state().show()
    }

    /// Exact opaque Windows GATT identity. Only exposed while a single
    /// paired peer is pending. Never emit this value in UI or diagnostics.
    pub fn pending_id(&self) -> Option<String> {
        if !self.is_running() {
            return None;
        }
        self.shared.state().pending_id.clone()
    }

    /// Successful GATT HID reports only, ordered as (keyboard, pointer).
    /// These aggregate counts do not establish delivery to an iOS app.
    pub fn sent_counts(&self) -> (u64, u64) {
        self.shared.sent.read()
    }

    /// Counts confirmed motion reports, pointer button presses and
    /// nonzero wheel reports. A single report may cover several categories.
    pub fn motion_counts(&self) -> (u64, u64, u64) {
        self.shared.sent.motion_counts()
    }

    /// Last confirmed report with any button held, transitions to no
    /// buttons held, and movement reports with a button held, respectively.
    pub fn pointer_state(&self) -> (bool, u64, u64) {
        self.shared.sent.pointer_state()
    }

    /// Authorizes exactly the current, paired, sole subscriber. Reconnection
    /// always requires another approval. Approval is never written to disk.
    pub fn approve_peer(&self) -> Result<(), String> {
        if !self.is_running() {
            return Err("控制尚未启动".to_owned());
        }
        self.shared.state().accept()
    }
    pub fn stop(&mut self) {
        self.shared.stopped.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}
impl Drop for Control {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}

fn run(rx: &Receiver, shared: &Shared, absolute: bool) -> WinResult<()> {
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }?;
    let _apt = Apartment;
    let setup = Setup(&shared.stopped);
    shared.status("正在检查蓝牙广播能力");
    let server = setup.advertise(absolute)?;
    shared.status(server.pending.get());
    let mut offer: Option<Route> = None;
    let start = Instant::now();
    while !shared.stopped() {
        if !rx.alive() {
            return Err(err("镜像接收器已退出"));
        }
        if start.elapsed() > Duration::from_secs(180) {
            return Err(err("配对确认超时，广播已停止"));
        }
        let current = server.route()?;
        if let Some(original) = &offer {
            // Pin the initial session as well as the identity. Never silently
            // replace the client after presenting an approval to the user.
            if current
                .as_ref()
                .is_none_or(|r| !original.same_connection(r))
            {
                return Err(err("配对设备发生变化，请重新开启控制"));
            }
            let accepted_at = shared.state().accepted_at;
            if let Some(when) = accepted_at {
                return forward(rx, shared, &server, original, when, absolute);
            }
        } else if let Some(route) = current {
            let route = route.watch()?;
            if let Ok(label) = setup.paired_name(&route.id) {
                if !route.same_connection(&route) {
                    return Err(err("设备已断开，请重新确认"));
                }
                *shared.state() = State {
                    message: "请核对蓝牙设备".into(),
                    pending: Some(label),
                    pending_id: Some(route.id.clone()),
                    ..Default::default()
                };
                offer = Some(route);
            } else {
                shared.status("请完成 Windows 和 iPhone 蓝牙配对");
            }
        } else {
            shared.status(server.pending.get());
        }
        thread::park_timeout(Duration::from_millis(220));
    }
    Ok(())
}

// In absolute mode keep just the most recently submitted position, in
// volatile session state. Releasing at a synthetic (0,0) would move the phone.
#[derive(Default)]
struct Held {
    down: [bool; 2],
    absolute: bool,
    last: Option<[u8; 4]>,
    releasing: bool,
}
impl Held {
    fn neutral(&self, r: Report) -> bool {
        r == NEUTRAL[0] || (!self.absolute && r == NEUTRAL[1])
    }
    fn release(&self, lane: usize) -> Option<Report> {
        if !self.down[lane] {
            return None;
        }
        if lane == 1 && self.absolute {
            let [x0, x1, y0, y1] = self.last?;
            Some(Report::Pointer([0, x0, x1, y0, y1, 0]))
        } else {
            Some(NEUTRAL[lane])
        }
    }
    fn pop(&mut self, input: &mut Input) -> Option<(Report, bool)> {
        if self.releasing {
            if let Some(r) = self.release(0).or_else(|| self.release(1)) {
                return Some((r, true));
            }
            self.releasing = false;
            self.last = None;
        }
        input.pop().map(|r| (r, false))
    }
    fn on_submit(&mut self, r: Report) -> Option<Motion> {
        self.submitted(Self::lane(r), Self::down(r));
        let mut sample = Motion::classify(r)?;
        if self.absolute
            && let Report::Pointer([_, x0, x1, y0, y1, _]) = r
        {
            let position = Some([x0, x1, y0, y1]);
            sample.moved = self.last != position;
            self.last = position;
        }
        Some(sample)
    }
    fn lane(report: Report) -> usize {
        usize::from(matches!(report, Report::Pointer(_)))
    }
    fn down(report: Report) -> bool {
        match report {
            Report::Key(v) => v != [0; 8],
            Report::Pointer(v) => v[0] != 0,
        }
    }
    fn permits(&self, report: Report, focused: bool) -> bool {
        if self.neutral(report) {
            self.down[Self::lane(report)]
        } else {
            focused
        }
    }
    fn submitted(&mut self, lane: usize, down: bool) {
        self.down[lane] |= down;
    }
    fn confirmed(&mut self, lane: usize, down: bool, sent: &Counts) {
        self.down[lane] = down;
        sent.increment(lane, down);
    }
}

struct Delivery<'a> {
    server: &'a Server,
    route: &'a Route,
    sent: &'a Counts,
    held: Held,
    buttons: u32,
    pending: Option<(Transfer, usize, bool, Option<Motion>)>,
}
impl Delivery<'_> {
    fn poll(&mut self) -> WinResult<()> {
        if let Some((tx, lane, down, motion)) = &self.pending
            && tx.done()?
        {
            self.held.confirmed(*lane, *down, self.sent);
            self.sent.confirm_motion(&mut self.buttons, *motion);
            self.pending = None;
        }
        Ok(())
    }
}
impl Drop for Delivery<'_> {
    fn drop(&mut self) {
        if let Some((last, lane, down, motion)) = self.pending.take()
            && last.drain()
        {
            self.held.confirmed(lane, down, self.sent);
            self.sent.confirm_motion(&mut self.buttons, motion);
        }
        // F9, shutdown and failures may release a previously held button.
        // Never send an unsolicited keyboard or pointer wake-up on exit.
        for lane in 0..2 {
            if let Some(report) = self.held.release(lane)
                && let Ok(Some(tx)) = self.server.send(self.route, report, || true)
                && tx.drain()
            {
                self.held.confirmed(Held::lane(report), false, self.sent);
            }
        }
    }
}

fn forward(
    rx: &Receiver,
    shared: &Shared,
    server: &Server,
    route: &Route,
    approved_at: Instant,
    absolute: bool,
) -> WinResult<()> {
    let mut link = Delivery {
        server,
        route,
        sent: &shared.sent,
        held: Held {
            absolute,
            ..Default::default()
        },
        buttons: 0,
        pending: None,
    };
    let mut surface = Surface::create(approved_at)?;
    let mut input = Input::new(absolute);
    let mut check = Instant::now();
    while !shared.stopped() {
        if !rx.alive() {
            return Err(err("镜像接收器已退出"));
        }
        if Instant::now() >= check {
            if server.route()?.is_none_or(|r| !route.same_connection(&r)) {
                return Err(err("设备已断开或暂停，请重新确认"));
            }
            check = Instant::now() + Duration::from_millis(200);
        }
        let follows = absolute && shared.follow.load(Ordering::Acquire);
        surface.set_follow(&mut input, follows);
        surface.set_video_size(shared.video_size());
        if !surface.pump(rx, &mut input)? {
            break;
        }
        let over_video = absolute && surface.permits_hover(rx);
        let hovering = follows && over_video;
        shared.status(if surface.active {
            "控制中 · F9 退出"
        } else if hovering {
            "指针跟随 · 单击画面接管键鼠"
        } else if over_video {
            "本地准星 · 点击画面操作"
        } else {
            "已确认 · 点击镜像画面接管"
        });
        link.poll()?;
        if input.take_release() {
            link.held.releasing = true;
        }
        if link.pending.is_none()
            && let Some((report, safety)) = link.held.pop(&mut input)
        {
            if shared.stopped() {
                break;
            }
            if safety
                || link
                    .held
                    .permits(report, surface.active && surface.focused())
            {
                let lane = Held::lane(report);
                let down = Held::down(report);
                let tx = server.send(route, report, || {
                    safety
                        || link.held.neutral(report)
                        || (!shared.stopped()
                            && (!absolute || shared.follow.load(Ordering::Acquire) == follows)
                            && surface.permits_input(rx))
                })?;
                if let Some(tx) = tx {
                    let motion = link.held.on_submit(report);
                    link.pending = Some((tx, lane, down, motion));
                    check = Instant::now() + Duration::from_millis(200);
                } else {
                    input.clear();
                }
            } else if !link.held.neutral(report) {
                input.clear();
            }
        }
        // Only a dedicated, recent, buttonless move from this same renderer
        // may follow a title-bar drag. Normal input still requires focus.
        else if hovering
            && link.pending.is_none()
            && !link.held.releasing
            && link.held.down == [false; 2]
            && input.pressed() == 0
            && let Some(report) = surface.take_hover()
            && let Some(tx) = server.send(route, report, || {
                !shared.stopped()
                    && shared.follow.load(Ordering::Acquire)
                    && surface.permits_hover(rx)
            })?
        {
            let motion = link.held.on_submit(report);
            link.pending = Some((tx, 1, false, motion));
            check = Instant::now() + Duration::from_millis(200);
        }
        let delay = if surface.active || over_video || link.pending.is_some() || link.held.releasing
        {
            8
        } else {
            40
        };
        thread::park_timeout(Duration::from_millis(delay));
    }
    Ok(())
}
