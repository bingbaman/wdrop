// SPDX-License-Identifier: GPL-3.0-only
//! A real, focusable input surface restricted to the foreground UxPlay client
//! area. It never installs hooks, polls keyboard state or registers input sinks.
use crate::{
    gatt::err,
    hid::{Input, Report},
};
use std::{
    cell::Cell,
    mem::size_of,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::{
                GetCapture, GetFocus, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
                TRACKMOUSEEVENT, TrackMouseEvent, VK_F9,
            },
            WindowsAndMessaging::*,
        },
    },
    core::{Error, PWSTR, Result, w},
};

pub struct Receiver {
    pid: u32,
    process: OwnedHandle,
}

fn receiver_path(path: &str) -> bool {
    Path::new(path)
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("uxplay.exe"))
}
impl Receiver {
    pub fn open(pid: u32) -> Result<Self> {
        if pid == 0 || pid == std::process::id() {
            return Err(err("需要正在运行的镜像接收器"));
        }
        // Keep the handle until the worker exits. A recycled PID is never trusted.
        unsafe {
            let raw = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )?;
            let process = OwnedHandle::from_raw_handle(raw.0);
            let mut path = vec![0u16; 32768];
            let mut n = path.len() as u32;
            QueryFullProcessImageNameW(
                raw,
                PROCESS_NAME_FORMAT(0),
                PWSTR(path.as_mut_ptr()),
                &mut n,
            )?;
            if !receiver_path(&String::from_utf16_lossy(&path[..n as usize])) {
                return Err(err("目标进程不属于 UxPlay"));
            }
            Ok(Self { pid, process })
        }
    }

    pub fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(HANDLE(self.process.as_raw_handle()), 0) == WAIT_TIMEOUT }
    }

    fn frame(&self, hwnd: HWND) -> Option<Frame> {
        if hwnd.0.is_null() {
            return None;
        }
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid != self.pid
                || !IsWindowVisible(hwnd).as_bool()
                || IsIconic(hwnd).as_bool()
                || GetAncestor(hwnd, GA_ROOT) != hwnd
                || GetWindowLongPtrW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0
                || GetWindow(hwnd, GW_OWNER).is_ok()
            {
                return None;
            }
            let mut name = [0u16; 128];
            let count = GetClassNameW(hwnd, &mut name);
            // wdrop explicitly selects d3d11videosink. The standalone
            // GstD3D11 renderer registers this class for its video window.
            // A console or a pairing dialog in the same PID is not a target.
            if count <= 0 || !renderer_class(&name[..count as usize]) {
                return None;
            }
            let mut rect = RECT::default();
            let mut pos = POINT::default();
            GetClientRect(hwnd, &mut rect).ok()?;
            if !ClientToScreen(hwnd, &mut pos).as_bool() {
                return None;
            }
            let (w, h) = (rect.right, rect.bottom);
            if w < 100 || h < 100 || i64::from(w) * i64::from(h) > 16_777_216 {
                return None;
            }
            Some(Frame {
                x: pos.x,
                y: pos.y,
                w,
                h,
            })
        }
    }
}

fn renderer_class(name: &[u16]) -> bool {
    name.iter().copied().eq("GSTD3D11".encode_utf16())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Frame {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

// A fresh approval permits the original hand-off to the verified video.
// Later attempts require the *same HWND* to return to the foreground and
// settle. A declined activation must never become a focus-stealing retry loop.
struct Handoff {
    fresh: Option<Instant>,
    bound: Option<HWND>,
    settled: Option<(Frame, Instant)>,
    attempted: bool,
}

impl Handoff {
    const SETTLE: Duration = Duration::from_millis(120);
    fn new(when: Instant) -> Self {
        Self {
            fresh: Some(when + Duration::from_millis(700)),
            bound: None,
            settled: None,
            attempted: false,
        }
    }

    fn leave(&mut self, approving: bool) {
        if !approving {
            self.fresh = None;
        }
        self.settled = None;
        self.attempted = false;
    }

    fn focused(&mut self, target: HWND) {
        // A real user click can activate a newly created renderer surface.
        self.bound = Some(target);
        self.leave(false);
    }

    fn claim(&mut self, now: Instant, target: HWND, frame: Frame) -> bool {
        if self.fresh.take().is_some_and(|deadline| now <= deadline) {
            self.bound = Some(target);
            self.attempted = true;
            return true;
        }
        if self.bound != Some(target) || self.attempted {
            self.settled = None;
            return false;
        }
        let Some((last, since)) = self.settled else {
            self.settled = Some((frame, now));
            return false;
        };
        if last != frame {
            self.settled = Some((frame, now));
            return false;
        }
        if now.saturating_duration_since(since) < Self::SETTLE {
            return false;
        }
        self.attempted = true;
        true
    }
}

fn video_idle(info: &GUITHREADINFO) -> bool {
    let modal = GUI_INMOVESIZE | GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE;
    (info.flags & modal).0 == 0
        && info.hwndCapture.0.is_null()
        && info.hwndMenuOwner.0.is_null()
        && info.hwndMoveSize.0.is_null()
}

// Only inspect the renderer thread while its validated top-level window is
// foreground. A transient failure during activation is not a new visit.
fn video_ready(target: HWND) -> Option<bool> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let thread = GetWindowThreadProcessId(target, None);
        if thread == 0 || GetGUIThreadInfo(thread, &mut info).is_err() || info.hwndActive != target
        {
            return None;
        }
    }
    Some(video_idle(&info))
}

// Check actual hit testing, even when the video did not move or resize.
// An unrelated popup at this point must never trigger a promotion.
fn video_covers_input(target: HWND, f: Frame) -> bool {
    let center = POINT {
        x: f.x.saturating_add(f.w / 2),
        y: f.y.saturating_add(f.h / 2),
    };
    unsafe { WindowFromPoint(center) == target }
}

// WM_KILLFOCUS can arrive synchronously in PeekMessage. Remember a brief
// focus loss even if another activation arrives before the next poll.
thread_local! {static INTERRUPTED:Cell<bool>=const{Cell::new(false)};}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        // The control surface exists only after confirming the sole BLE peer.
        // A direct click on its visible frame is a real mouse event.
        WM_MOUSEACTIVATE => LRESULT(MA_ACTIVATE as isize),
        WM_KILLFOCUS | WM_CANCELMODE => {
            INTERRUPTED.set(true);
            unsafe { DefWindowProcW(hwnd, msg, w, l) }
        }
        WM_CLOSE => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

// Per-pixel alpha makes the frame and F9 badge visible over light/dark video.
// Inside the frame a single alpha step is enough to accept mouse messages.
fn draw(pixels: &mut [u32], width: usize, height: usize, active: bool) {
    let accent = if active { 0xff2a92ff } else { 0xff898b90 };
    pixels.fill(0x01000000);
    for (i, row) in pixels.chunks_exact_mut(width).enumerate() {
        if i < 2 || i >= height - 2 {
            row.fill(accent);
        } else {
            row[..2].fill(accent);
            row[width - 2..].fill(accent);
        }
    }
    for row in pixels.chunks_exact_mut(width).take(23).skip(2) {
        row[width - 39..width - 2].fill(0xe018181a);
    }
    for (y, bits) in [
        0b111101111,
        0b100001001,
        0b111001111,
        0b100000001,
        0b100001111,
    ]
    .into_iter()
    .enumerate()
    {
        for x in 0..9 {
            if bits & (1 << (8 - x)) != 0 {
                for i in 0..2 {
                    let index = (7 + y * 2 + i) * width + width - 29 + 2 * x;
                    pixels[index..index + 2].fill(0xffffffff);
                }
            }
        }
    }
}

fn paint(hwnd: HWND, r: Frame, active: bool) -> Result<()> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: r.w,
            biHeight: -r.h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let pos = POINT { x: r.x, y: r.y };
    let size = SIZE { cx: r.w, cy: r.h };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return Err(err("无法创建镜像控制表面"));
        }
        let result = (|| {
            let mut bits = std::ptr::null_mut();
            let bm = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let old = SelectObject(dc, bm.into());
            let result = if bits.is_null() || old.is_invalid() {
                Err(err("无法绘制控制边框"))
            } else {
                // DIB is top-down, 32 bits per pixel, with the rectangle validated above.
                let pixels =
                    std::slice::from_raw_parts_mut(bits.cast::<u32>(), (r.w * r.h) as usize);
                draw(pixels, r.w as usize, r.h as usize, active);
                let result = UpdateLayeredWindow(
                    hwnd,
                    None,
                    Some(&pos),
                    Some(&size),
                    Some(dc),
                    Some(&POINT::default()),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
                SelectObject(dc, old);
                result
            };
            let _ = DeleteObject(bm.into());
            result
        })();
        let _ = DeleteDC(dc);
        result
    }
}

// WM_MOUSE* supplies client pixels at this thread's DPI. Map the same
// centered aspect-fit rectangle that d3d11videosink paints, excluding
// caption, resize borders and black bars. Negative multi-display origins
// do not affect normalized coordinates. No accumulation of previous motion.
fn normalized(client: (i32, i32), video: (u32, u32), p: (i32, i32)) -> Option<(i32, i32)> {
    let (cw, ch) = (i64::from(client.0), i64::from(client.1));
    let (vw, vh) = (i64::from(video.0), i64::from(video.1));
    if cw < 2 || ch < 2 || vw < 2 || vh < 2 || vw > 16384 || vh > 16384 {
        return None;
    }
    let (w, h) = if cw * vh > ch * vw {
        ((ch * vw + vh / 2) / vh, ch)
    } else {
        (cw, (cw * vh + vw / 2) / vw)
    };
    let axis = |coord: i32, canvas: i64, length: i64| {
        let offset = i64::from(coord) - (canvas - length) / 2;
        if length < 2 || !(0..length).contains(&offset) {
            return None;
        }
        Some(((offset * 32767 + (length - 1) / 2) / (length - 1)) as i32)
    };
    Some((axis(p.0, cw, w)?, axis(p.1, ch, h)?))
}
fn leave_content(input: &mut Input) {
    for bit in [1, 2, 4] {
        input.button(bit, false);
    }
    input.reset_position();
}

// The Windows button mask is evidence for release only. Entering the
// mirror with a button already down must never start an iPhone gesture.
fn mask(wp: usize) -> u8 {
    (wp & 3) as u8 | ((wp & 0x10) >> 2) as u8
}
fn threshold(dpi: u32) -> i32 {
    ((dpi.clamp(96, 768) + 12) / 24) as i32
}
#[derive(Default)]
struct Gesture {
    anchor: Option<(i32, i32)>,
    follow: bool,
}

impl Gesture {
    fn event(
        &mut self,
        input: &mut Input,
        msg: u32,
        wp: usize,
        xy: (i32, i32),
        pos: (i32, i32),
        slop: i32,
    ) {
        let (down, up) = match msg {
            WM_LBUTTONDOWN => (1, 0),
            WM_RBUTTONDOWN => (2, 0),
            WM_MBUTTONDOWN => (4, 0),
            WM_LBUTTONUP => (0, 1),
            WM_RBUTTONUP => (0, 2),
            WM_MBUTTONUP => (0, 4),
            _ => (0, 0),
        };
        // Complete a missed UP at the previous coordinate, before motion.
        let missing = input.pressed() & (!mask(wp) | up);
        if missing != 0 {
            input.button(missing, false);
            if input.pressed() == 0 {
                self.anchor = None;
                if !input.absolute() {
                    input.reset_position();
                }
            }
        }
        if up != 0 {
            return;
        }
        if down != 0 {
            if input.pressed() == 0 {
                input.motion(pos);
                self.anchor = Some(xy);
            }
            input.button(down, true);
            return;
        }
        if msg == WM_MOUSEWHEEL {
            if input.absolute() && input.pressed() == 0 {
                input.motion(pos);
            }
            input.wheel((wp >> 16) as i16);
            return;
        }
        // Some phones drag content even with a zero-button absolute report.
        // Keep the OS cursor local. Never remember these samples as a future
        // press position: DOWN and WHEEL carry their own client coordinates.
        if input.absolute() && input.pressed() == 0 && !self.follow {
            return;
        }
        if input.pressed() != 0
            && let Some(origin) = self.anchor
        {
            if (origin.0 - xy.0).abs().max((origin.1 - xy.1).abs()) < slop {
                return;
            }
            self.anchor = None;
        }
        input.motion(pos);
    }
}

// Keep unfocused motion physically separate from the focused input queue.
// Ignore synthetic moves caused by showing or repositioning the layer.
#[derive(Default)]
struct Hover {
    last: Option<(i32, i32)>,
    pending: Option<((i32, i32), Instant)>,
}
impl Hover {
    fn moved(&mut self, pos: (i32, i32), now: Instant) {
        if self.last.replace(pos).is_some_and(|old| old != pos) {
            self.pending = Some((pos, now));
        }
    }
    fn take(&mut self, now: Instant) -> Option<Report> {
        let (pos, at) = self.pending.take()?;
        (now.saturating_duration_since(at) < Duration::from_millis(100)).then(|| Report::hover(pos))
    }
}

pub struct Surface {
    video_size: (u32, u32),
    video_changed: bool,
    hwnd: HWND,
    target: HWND,
    bounds: Option<Frame>,
    pub active: bool,
    tracking: bool,
    handoff: Handoff,
    gesture: Gesture,
    hover: Hover,
}

impl Surface {
    pub fn create(approved_at: Instant) -> Result<Self> {
        static CLASS: OnceLock<bool> = OnceLock::new();
        let class = w!("wdrop.FocusedMirrorInput.08");
        let module = HINSTANCE(unsafe { GetModuleHandleW(None) }?.0);
        let cursor = unsafe { LoadCursorW(None, IDC_CROSS) }?;
        if !*CLASS.get_or_init(|| unsafe {
            RegisterClassW(&WNDCLASSW {
                hInstance: module,
                lpszClassName: class,
                hCursor: cursor,
                lpfnWndProc: Some(proc),
                ..Default::default()
            }) != 0
        }) {
            return Err(Error::from_thread());
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                class,
                w!("wdrop · F9"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module),
                None,
            )?
        };
        Ok(Self {
            hwnd,
            target: HWND::default(),
            bounds: None,
            active: false,
            tracking: false,
            handoff: Handoff::new(approved_at),
            gesture: Gesture::default(),
            hover: Hover::default(),
            video_size: (0, 0),
            video_changed: false,
        })
    }

    pub fn focused(&self) -> bool {
        unsafe { GetForegroundWindow() == self.hwnd && GetFocus() == self.hwnd }
    }
    pub fn permits_input(&self, rx: &Receiver) -> bool {
        self.active
            && !INTERRUPTED.get()
            && self.bounds.is_some()
            && rx.alive()
            && rx.frame(self.target) == self.bounds
            && self.focused()
    }

    pub fn permits_hover(&self, rx: &Receiver) -> bool {
        if self.active
            || INTERRUPTED.get()
            || !self.handoff.attempted
            || self.handoff.bound != Some(self.target)
            || self.bounds.is_none()
        {
            return false;
        }
        let mut pt = POINT::default();
        unsafe {
            GetForegroundWindow() == self.target
                && rx.alive()
                && rx.frame(self.target) == self.bounds
                && video_ready(self.target) == Some(true)
                && GetCursorPos(&mut pt).is_ok()
                && WindowFromPoint(pt) == self.hwnd
        }
    }
    pub fn take_hover(&mut self) -> Option<Report> {
        self.hover.take(Instant::now())
    }
    pub fn set_follow(&mut self, input: &mut Input, enabled: bool) {
        if self.gesture.follow != enabled {
            self.reset(input);
            self.gesture.follow = enabled;
        }
    }
    fn release_capture(&self) {
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }
    fn reset(&mut self, input: &mut Input) {
        self.hover = Hover::default();
        self.gesture.anchor = None;
        self.tracking = false;
        input.clear();
        self.release_capture();
    }
    fn leave(&mut self, input: &mut Input) {
        self.gesture.anchor = None;
        self.hover = Hover::default();
        leave_content(input);
        self.release_capture();
    }
    fn track(&mut self) -> Result<()> {
        if !self.tracking {
            let mut request = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.hwnd,
                ..Default::default()
            };
            unsafe { TrackMouseEvent(&mut request) }?;
            self.tracking = true;
        }
        Ok(())
    }

    fn sync(&mut self, rx: &Receiver, input: &mut Input) -> Result<()> {
        const KEEP: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(
            SWP_NOACTIVATE.0 | SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOOWNERZORDER.0,
        );
        let hide = |surface: &mut Self, input: &mut Input| -> Result<()> {
            surface.reset(input);
            surface.active = false;
            surface.target = HWND::default();
            surface.bounds = None;
            // Remove a temporary click fallback even when the same renderer
            // subsequently returns at exactly the same coordinates.
            unsafe {
                SetWindowPos(
                    surface.hwnd,
                    Some(HWND_NOTOPMOST),
                    0,
                    0,
                    0,
                    0,
                    KEEP | SWP_HIDEWINDOW,
                )
            }
        };
        let foreground = unsafe { GetForegroundWindow() };
        let overlay = foreground == self.hwnd;
        let focused = overlay && self.focused();
        let target = if overlay { self.target } else { foreground };
        let mut frame = rx.frame(target);
        if !rx.alive() {
            frame = None;
        }
        if frame.is_none() {
            if !foreground.0.is_null() {
                let mut pid = 0;
                unsafe {
                    GetWindowThreadProcessId(foreground, Some(&mut pid));
                }
                self.handoff.leave(!overlay && pid == std::process::id());
            } else {
                self.handoff.settled = None;
            }
        } else if overlay {
            if focused {
                self.handoff.focused(target);
            }
        } else {
            match video_ready(target) {
                Some(true) => {}
                Some(false) => {
                    // Do not put a mouse target over an active nonclient drag,
                    // resize, captured pointer, or system menu.
                    self.handoff.leave(false);
                    frame = None;
                }
                None => {
                    self.handoff.settled = None;
                    frame = None;
                }
            }
        }
        if INTERRUPTED.replace(false)
            || (input.pressed() != 0 && unsafe { GetCapture() } != self.hwnd)
            || self.active && (!focused || frame != self.bounds || target != self.target)
        {
            self.reset(input);
        }
        let Some(f) = frame else {
            if self.bounds.is_some() {
                hide(self, input)?;
            }
            return Ok(());
        };
        let repaint = self.bounds != frame || focused != self.active || self.target != target;
        if repaint {
            self.hover = Hover::default();
            paint(self.hwnd, f, focused)?;
            input.reset_position();
        }
        // SetWindowPos can be necessary without a repaint: activating the
        // renderer can move it above a still visible, unchanged input layer.
        let valid = || {
            rx.alive()
                && rx.frame(target) == Some(f)
                && (overlay || video_ready(target) == Some(true))
                && unsafe { GetForegroundWindow() } == foreground
        };
        let promoted =
            unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize != 0 };
        if repaint || (overlay && promoted) || (!overlay && video_covers_input(target, f)) {
            if !valid() {
                self.handoff.settled = None;
                return hide(self, input);
            }
            let insert = if promoted && overlay {
                HWND_NOTOPMOST
            } else {
                HWND_TOP
            };
            unsafe {
                SetWindowPos(self.hwnd, Some(insert), 0, 0, 0, 0, KEEP | SWP_SHOWWINDOW)?;
            }
        }
        self.bounds = frame;
        self.target = target;
        self.active = focused;
        if overlay {
            return Ok(());
        }
        if self.handoff.claim(Instant::now(), target, f) && valid() {
            // Only the approved foreground renderer can hand off focus.
            // Never attach input queues or simulate a click to force it.
            unsafe {
                if SetForegroundWindow(self.hwnd).as_bool() && GetForegroundWindow() == self.hwnd {
                    let _ = SetFocus(Some(self.hwnd));
                    return Ok(());
                }
            }
        }
        // Windows can reject foreground activation and leave HWND_TOP below
        // the renderer. Temporarily lift only the verified client area until
        // a click, a focus change, or the start of a move/resize.
        if self.handoff.attempted && !promoted && video_covers_input(target, f) && valid() {
            unsafe {
                SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, KEEP)?;
                if GetForegroundWindow() != self.hwnd && !valid() {
                    return hide(self, input);
                }
            }
        }
        Ok(())
    }

    pub fn set_video_size(&mut self, size: (u32, u32)) {
        if self.video_size != size {
            self.video_size = size;
            self.video_changed = true;
        }
    }

    pub fn pump(&mut self, rx: &Receiver, input: &mut Input) -> Result<bool> {
        if std::mem::take(&mut self.video_changed) && input.absolute() {
            self.reset(input);
        }
        self.sync(rx, input)?;
        let mut msg = MSG::default();
        for _ in 0..96 {
            if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            if msg.message == WM_QUIT {
                return Ok(false);
            }
            if msg.hwnd != self.hwnd {
                unsafe { DispatchMessageW(&msg) };
                continue;
            }
            if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && msg.wParam.0 == VK_F9.0 as usize
            {
                return Ok(false);
            }

            if msg.message == 0x02a3
            /* WM_MOUSELEAVE */
            {
                self.tracking = false;
                self.leave(input);
                continue;
            }
            if input.pressed() != 0 && unsafe { GetCapture() } != self.hwnd {
                self.reset(input);
            }
            let lp = msg.lParam.0;
            let point = (lp as i16 as i32, (lp >> 16) as i16 as i32);
            if !INTERRUPTED.get()
                && self.focused()
                && self.bounds.is_some()
                && rx.frame(self.target) == self.bounds
            {
                self.hover = Hover::default();
                match msg.message {
                    WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                        let down = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
                        input.key((lp >> 16) as u8, lp & (1 << 24) != 0, down);
                        continue;
                    }
                    WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN
                    | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_MBUTTONUP | WM_MOUSEWHEEL => {
                        let Some(f) = self.bounds else { continue };
                        let xy = if msg.message == WM_MOUSEWHEEL {
                            (point.0 - f.x, point.1 - f.y)
                        } else {
                            point
                        };
                        let pos = if input.absolute() {
                            let Some(pos) = normalized((f.w, f.h), self.video_size, xy) else {
                                self.leave(input);
                                continue;
                            };
                            pos
                        } else {
                            if !(0..f.w).contains(&xy.0) || !(0..f.h).contains(&xy.1) {
                                self.leave(input);
                                continue;
                            }
                            xy
                        };
                        let down = matches!(
                            msg.message,
                            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN
                        );
                        if down || msg.message == WM_MOUSEMOVE {
                            self.track()?;
                        }
                        if down && input.pressed() == 0 {
                            unsafe {
                                SetCapture(self.hwnd);
                            }
                            if unsafe { GetCapture() } != self.hwnd || !self.focused() {
                                self.reset(input);
                                continue;
                            }
                        }
                        let slop = threshold(unsafe { GetDpiForWindow(self.hwnd) });
                        self.gesture
                            .event(input, msg.message, msg.wParam.0, xy, pos, slop);
                        if input.pressed() == 0 {
                            self.release_capture();
                        }
                    }
                    _ => {}
                }
            } else if (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&msg.message) {
                if msg.message == WM_MOUSEMOVE
                    && self.gesture.follow
                    && msg.wParam.0 == 0
                    && input.absolute()
                    && input.pressed() == 0
                    && self.permits_hover(rx)
                    && let Some(f) = self.bounds
                    && (msg.pt.x - f.x, msg.pt.y - f.y) == point
                    && let Some(pos) = normalized((f.w, f.h), self.video_size, point)
                {
                    self.track()?;
                    self.hover.moved(pos, Instant::now());
                } else {
                    self.hover = Hover::default();
                }
            }
            unsafe { DispatchMessageW(&msg) };
        }
        self.sync(rx, input)?;
        Ok(true)
    }
}
impl Drop for Surface {
    // This HWND was created exclusively on this worker thread.
    fn drop(&mut self) {
        unsafe {
            self.release_capture();
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(input: &mut Input) -> Vec<(u8, u16, u16)> {
        let mut values = Vec::new();
        while let Some(report) = input.pop() {
            let Report::Pointer([b, x, l, y, h, 0]) = report else {
                panic!("pointer without scroll only")
            };
            values.push((b, u16::from_le_bytes([x, l]), u16::from_le_bytes([y, h])));
        }
        values
    }
    #[test]
    fn missed_up_releases_before_any_new_position() {
        let mut i = Input::new(true);
        let mut g = Gesture {
            follow: true,
            ..Default::default()
        };
        g.event(&mut i, WM_LBUTTONDOWN, 1, (10, 30), (50, 90), 4);
        g.event(&mut i, WM_MOUSEMOVE, 0, (41, 83), (500, 600), 4);
        g.event(&mut i, WM_LBUTTONUP, 0, (42, 84), (501, 601), 4);
        assert_eq!(
            samples(&mut i),
            [(0, 50, 90), (1, 50, 90), (0, 50, 90), (0, 500, 600)]
        );
        assert_eq!(i.pressed(), 0);
    }
    #[test]
    fn a_click_with_jitter_never_drags_on_release() {
        for dpi in [96, 144, 192] {
            let mut i = Input::new(true);
            let mut g = Gesture::default();
            let t = threshold(dpi);
            assert_eq!(t, (dpi / 24) as i32);
            g.event(&mut i, WM_LBUTTONDOWN, 1, (30, 40), (300, 400), t);
            g.event(&mut i, WM_MOUSEMOVE, 1, (30 + t - 1, 40), (305, 400), t);
            g.event(&mut i, WM_LBUTTONUP, 0, (32, 40), (302, 400), t);
            assert_eq!(
                samples(&mut i),
                [(0, 300, 400), (1, 300, 400), (0, 300, 400)]
            );
        }
    }
    #[test]
    fn drag_requires_real_down_and_ends_at_last_drag_point() {
        let mut i = Input::new(true);
        let mut g = Gesture {
            follow: true,
            ..Default::default()
        };
        g.event(&mut i, WM_MOUSEMOVE, 1, (10, 30), (10, 30), 4);
        assert_eq!(samples(&mut i), [(0, 10, 30)]);
        g.event(&mut i, WM_LBUTTONDOWN, 1, (10, 30), (10, 30), 4);
        g.event(&mut i, WM_MOUSEMOVE, 1, (14, 30), (14, 30), 4);
        assert_eq!(samples(&mut i), [(1, 10, 30), (1, 14, 30)]);
        g.event(&mut i, WM_MOUSEMOVE, 1, (11, 30), (11, 30), 4);
        g.event(&mut i, WM_LBUTTONUP, 0, (12, 30), (12, 30), 4);
        assert_eq!(samples(&mut i), [(1, 11, 30), (0, 11, 30)]);
    }
    #[test]
    fn shift_is_not_a_button_and_chords_release_independently() {
        let mut i = Input::new(true);
        let mut g = Gesture::default();
        for (m, b) in [
            (WM_RBUTTONDOWN, 2),
            (WM_MBUTTONDOWN, 18),
            (WM_MOUSEMOVE, 16),
            (WM_MOUSEMOVE, 4),
        ] {
            g.event(&mut i, m, b, (3, 4), (3, 4), 4);
        }
        assert_eq!(
            samples(&mut i),
            [(0, 3, 4), (2, 3, 4), (6, 3, 4), (4, 3, 4), (0, 3, 4)]
        );
    }
    #[test]
    fn no_synthetic_down_after_exit_or_cancel() {
        for absolute in [false, true] {
            let mut i = Input::new(absolute);
            let mut g = Gesture::default();
            g.event(&mut i, WM_LBUTTONDOWN, 1, (9, 8), (9, 8), 4);
            leave_content(&mut i);
            assert_eq!(i.pressed(), 0);
            i.clear();
            g.event(&mut i, WM_MOUSEMOVE, 1, (15, 24), (15, 24), 4);
            assert_eq!(i.pressed(), 0);
            while let Some(report) = i.pop() {
                if let Report::Pointer(b) = report {
                    assert_eq!(b[0], 0);
                }
            }
        }
    }
    #[test]
    fn hover_needs_real_displacement_and_expires_without_queueing() {
        let mut h = Hover::default();
        let t = Instant::now();
        h.moved((10, 20), t);
        h.moved((10, 20), t);
        assert_eq!(h.take(t), None);
        h.moved((12, 40), t);
        h.moved((100, 200), t);
        assert_eq!(h.take(t), Some(Report::Pointer([0, 100, 0, 200, 0, 0])));
        assert_eq!(h.take(t), None);
        h.moved((13, 18), t);
        assert_eq!(h.take(t + Duration::from_millis(101)), None);
    }

    #[test]
    fn local_cursor_never_sends_unpressed_movement_even_after_release() {
        let mut i = Input::new(true);
        let mut g = Gesture::default();
        for x in 0..2048 {
            g.event(
                &mut i,
                WM_MOUSEMOVE,
                (x % 32) as usize,
                (x, 0),
                (x * 12, 500),
                6,
            );
        }
        assert_eq!(i.pop(), None);
        g.event(&mut i, WM_LBUTTONDOWN, 1, (10, 70), (123, 456), 6);
        g.event(&mut i, WM_LBUTTONUP, 0, (14, 71), (133, 457), 6);
        for y in 0..2048 {
            g.event(&mut i, WM_MOUSEMOVE, 0, (5, y), (100, y), 6);
        }
        assert_eq!(
            samples(&mut i),
            [(0, 123, 456), (1, 123, 456), (0, 123, 456)]
        );
        assert_eq!(i.pressed(), 0);
    }

    #[test]
    fn local_cursor_can_drag_then_recovers_from_lost_up_in_place() {
        let mut i = Input::new(true);
        let mut g = Gesture::default();
        g.event(&mut i, WM_LBUTTONDOWN, 1, (17, 42), (17, 42), 8);
        g.event(&mut i, WM_MOUSEMOVE, 1, (35, 84), (35, 84), 8);
        g.event(&mut i, WM_MOUSEMOVE, 0, (70, 168), (70, 168), 8);
        g.event(&mut i, WM_MOUSEMOVE, 1, (71, 177), (71, 177), 8);
        assert_eq!(
            samples(&mut i),
            [(0, 17, 42), (1, 17, 42), (1, 35, 84), (0, 35, 84)]
        );
        assert_eq!(i.pressed(), 0);
    }

    #[test]
    fn local_wheel_uses_event_position_and_relative_mode_still_moves() {
        let mut g = Gesture::default();
        let mut i = Input::new(true);
        g.event(&mut i, WM_MOUSEMOVE, 0, (25, 26), (25, 26), 4);
        g.event(&mut i, WM_MOUSEWHEEL, 120 << 16, (31, 41), (31, 41), 4);
        assert_eq!(i.pop(), Some(Report::Pointer([0, 31, 0, 41, 0, 0])));
        assert_eq!(i.pop(), Some(Report::Pointer([0, 31, 0, 41, 0, 1])));
        assert_eq!(i.pop(), None);
        let mut r = Input::new(false);
        g.event(&mut r, WM_MOUSEMOVE, 0, (4, 5), (4, 5), 4);
        g.event(&mut r, WM_MOUSEMOVE, 0, (6, 8), (6, 8), 4);
        assert_eq!(samples(&mut r), [(0, 2, 3)]);
    }

    const FRAME: Frame = Frame {
        x: -600,
        y: 25,
        w: 500,
        h: 920,
    };
    fn fake_hwnd(n: usize) -> HWND {
        HWND(n as _)
    }

    #[test]
    fn click_maps_client_to_exact_hid_coordinates_without_an_earlier_move() {
        use crate::hid::Report;
        let mut i = Input::new(true);
        for (screen, cursor, expected) in [
            ((3840, 2018), (1455, 0), [0, 0, 0, 0]),
            ((676, 1470), (675, 1468), [255, 127, 255, 127]),
            ((994, 2160), (0, 2159), [0, 0, 255, 127]),
        ] {
            i.motion(normalized(screen, (994, 2160), cursor).unwrap());
            i.button(1, true);
            leave_content(&mut i);
            for b in [0, 1, 0] {
                let Report::Pointer(bytes) = i.pop().expect("mouse event") else {
                    panic!("pointer only")
                };
                assert_eq!(bytes[0], b);
                assert_eq!(bytes[1..5], expected);
                assert_eq!(bytes[5], 0);
            }
            assert!(i.pop().is_none());
        }
    }
    #[test]
    fn portrait_desktop_and_full_screen_map_same_points() {
        let video = (994, 2160);
        for (client, first, last) in [
            ((676, 1470), (0, 0), (675, 1468)),
            ((3840, 2018), (1455, 0), (2383, 2017)),
            ((676, 1462), (1, 0), (673, 1461)),
        ] {
            assert_eq!(normalized(client, video, first), Some((0, 0)));
            assert_eq!(normalized(client, video, last), Some((32767, 32767)));
            assert_eq!(normalized(client, video, (first.0 - 1, 0)), None);
            assert_eq!(normalized(client, video, (last.0 + 1, 0)), None);
            let (x, y) = normalized(client, video, (client.0 / 2, client.1 / 2)).unwrap();
            assert!((x - 16384).abs() < 64 && (y - 16384).abs() < 64);
        }
    }
    #[test]
    fn landscape_does_not_send_bar_or_unknown_size() {
        let screen = (1000, 1000);
        assert_eq!(normalized(screen, (1920, 1080), (0, 0)), None);
        assert_eq!(
            normalized(screen, (1920, 1080), (999, 780)),
            Some((32767, 32767))
        );
        assert_eq!(normalized(screen, (1920, 1080), (500, 800)), None);
        assert_eq!(normalized(screen, (0, 0), (5, 100)), None);
        assert_eq!(normalized((0, 10), (994, 2160), (1, 2)), None);
    }
    #[test]
    fn fresh_approval_has_a_single_short_opportunity() {
        let now = Instant::now();
        let video = fake_hwnd(1);
        let mut once = Handoff::new(now);
        once.leave(true);
        assert!(once.claim(now + Duration::from_millis(240), video, FRAME));
        assert!(!once.claim(now + Duration::from_millis(300), video, FRAME));
        assert!(!once.claim(now + Duration::from_secs(3), video, FRAME));
        let mut interrupted = Handoff::new(now);
        interrupted.leave(false);
        assert!(!interrupted.claim(now, video, FRAME));
        assert!(!interrupted.claim(now + Duration::from_secs(3), video, FRAME));
        let mut expired = Handoff::new(now);
        assert!(!expired.claim(now + Duration::from_secs(1), video, FRAME));
    }

    #[test]
    fn a_real_return_rearms_exactly_one_attempt_after_stabilization() {
        let t = Instant::now();
        let video = fake_hwnd(1);
        let mut h = Handoff::new(t);
        assert!(h.claim(t, video, FRAME));
        h.focused(video);
        h.leave(false);
        assert!(!h.claim(t, video, FRAME));
        assert!(!h.claim(t + Duration::from_millis(90), video, FRAME));
        let moved = Frame { x: 21, ..FRAME };
        assert!(!h.claim(t + Duration::from_millis(100), video, moved));
        assert!(!h.claim(t + Duration::from_millis(200), video, moved));
        assert!(h.claim(t + Duration::from_millis(220), video, moved));
        // A denied SetForegroundWindow must not cause a retry every poll.
        assert!(!h.claim(t + Duration::from_secs(3), video, moved));
        h.leave(false);
        assert!(!h.claim(t + Duration::from_secs(4), video, moved));
        assert!(h.claim(t + Duration::from_secs(5), video, moved));
    }

    #[test]
    fn different_renderer_needs_a_real_activation() {
        let t = Instant::now();
        let mut h = Handoff::new(t);
        h.focused(fake_hwnd(1));
        let other = fake_hwnd(2);
        assert!(!h.claim(t, other, FRAME));
        assert!(!h.claim(t + Duration::from_secs(1), other, FRAME));
        h.focused(other);
        assert!(!h.claim(t + Duration::from_secs(2), other, FRAME));
        assert!(h.claim(t + Duration::from_secs(3), other, FRAME));
    }

    #[test]
    fn menus_capture_and_move_size_block_handoff() {
        let mut ui = GUITHREADINFO::default();
        assert!(video_idle(&ui));
        for flags in [
            GUI_INMOVESIZE,
            GUI_INMENUMODE,
            GUI_POPUPMENUMODE,
            GUI_SYSTEMMENUMODE,
        ] {
            ui.flags = flags;
            assert!(!video_idle(&ui));
        }
        for occupied in [
            GUITHREADINFO {
                hwndCapture: fake_hwnd(2),
                ..Default::default()
            },
            GUITHREADINFO {
                hwndMenuOwner: fake_hwnd(2),
                ..Default::default()
            },
            GUITHREADINFO {
                hwndMoveSize: fake_hwnd(2),
                ..Default::default()
            },
        ] {
            assert!(!video_idle(&occupied));
        }
    }
    #[test]
    fn target_requires_exact_receiver_and_renderer() {
        assert!(receiver_path("Screen/UXPLAY.exe"));
        assert!(!receiver_path("other-uxplay.exe"));
        for class in ["ConsoleWindowClass", "#32770", "GSTD3D11Extra", ""] {
            assert!(!renderer_class(&class.encode_utf16().collect::<Vec<_>>()));
        }
        assert!(renderer_class(
            &"GSTD3D11".encode_utf16().collect::<Vec<_>>()
        ));
    }

    #[test]
    fn surface_draws_distinct_focus_and_emergency_indicator() {
        let mut pixels = vec![0; 160 * 180];
        draw(&mut pixels, 160, 180, false);
        let inactive = pixels[0];
        draw(&mut pixels, 160, 180, true);
        assert_ne!(pixels[0], inactive);
        assert_eq!(pixels[80 * 160 + 80], 0x01000000);
        assert!(pixels.contains(&0xffffffff));
    }
}
