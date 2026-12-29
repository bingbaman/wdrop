// SPDX-License-Identifier: GPL-3.0-only
use crate::Action;
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, Sender},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Security::Authorization::ConvertSidToStringSidW,
    Security::*,
    System::{DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*, Threading::*},
    UI::{Controls::Dialogs::*, Shell::*, WindowsAndMessaging::*},
};
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn ask(msg: &str) -> bool {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(&crate::i18n::message(msg)).as_ptr(),
            wide("wdrop").as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND,
        ) == IDYES
    }
}
pub fn alert(msg: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(&crate::i18n::message(msg)).as_ptr(),
            wide("wdrop").as_ptr(),
            MB_ICONWARNING | MB_SETFOREGROUND,
        );
    }
}
pub fn elevate(program: &std::path::Path, args: &str) -> Result<(), String> {
    unsafe {
        let exe = wide(&program.to_string_lossy());
        let verb = wide("runas");
        let arg = wide(args);
        let mut s: SHELLEXECUTEINFOW = zeroed();
        s.cbSize = size_of::<SHELLEXECUTEINFOW>() as _;
        s.fMask = SEE_MASK_NOCLOSEPROCESS;
        s.lpFile = exe.as_ptr();
        s.lpParameters = arg.as_ptr();
        s.lpVerb = verb.as_ptr();
        s.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut s) == 0 || s.hProcess.is_null() {
            return Err("未完成管理员授权".into());
        }
        let mut code = 1;
        WaitForSingleObject(s.hProcess, INFINITE);
        GetExitCodeProcess(s.hProcess, &mut code);
        CloseHandle(s.hProcess);
        if code == 0 {
            Ok(())
        } else {
            Err(format!("组件操作未完成（{code}），请检查专用网络和授权"))
        }
    }
}
const SIGNALS: &[&str] = &[
    "show",
    "enable-sharing",
    "clipboard",
    "toggle",
    "switch",
    "settings",
    "player",
    "mute",
    "previtem",
    "playpause",
    "nextitem",
    "control",
    "toggle-drop",
    "quit",
];
pub struct Single {
    handle: HANDLE,
    events: Vec<HANDLE>,
}
impl Drop for Single {
    fn drop(&mut self) {
        unsafe {
            for &e in &self.events {
                CloseHandle(e);
            }
            CloseHandle(self.handle);
        }
    }
}
fn identity() -> Option<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut buf = [0usize; 128];
        let mut needed = 0;
        let success = GetTokenInformation(
            token,
            TokenUser,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as _,
            &mut needed,
        );
        CloseHandle(token);
        if success == 0 {
            return None;
        }
        let mut sid = null_mut();
        if ConvertSidToStringSidW((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid, &mut sid) == 0 {
            return None;
        }
        let mut len = 0;
        while *sid.add(len) != 0 {
            len += 1
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(sid, len));
        LocalFree(sid.cast());
        Some(format!("Local\\Hua.Link.{s}"))
    }
}
pub fn active() -> bool {
    unsafe {
        let Some(id) = identity() else { return true };
        let h = OpenMutexW(SYNCHRONIZE_ACCESS, false as _, wide(&id).as_ptr());
        if h.is_null() {
            return false;
        }
        CloseHandle(h);
        true
    }
}
const SYNCHRONIZE_ACCESS: u32 = 0x00100000;
impl Single {
    pub fn claim(request: &str, installing: bool) -> Result<Option<Self>, String> {
        unsafe {
            let id = identity().ok_or("无法识别登录用户")?;
            let handle = CreateMutexW(null(), 0, wide(&id).as_ptr());
            let err = GetLastError();
            if handle.is_null() {
                return Err("无法建立会话锁".into());
            }
            let mut s = Self {
                handle,
                events: vec![],
            };
            if err == ERROR_ALREADY_EXISTS {
                if installing {
                    return Err(
                        "旧版仍在运行。请退出托盘中的旧版，再从新安装目录打开 wdrop。".into(),
                    );
                }
                let name = wide(&format!("{id}.{request}"));
                for _ in 0..25 {
                    let e = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
                    if !e.is_null() {
                        SetEvent(e);
                        CloseHandle(e);
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(40))
                }
                return Ok(None);
            }
            for event in SIGNALS {
                let e = CreateEventW(null(), 0, 0, wide(&format!("{id}.{event}")).as_ptr());
                if e.is_null() {
                    return Err("创建桌面通信事件失败".into());
                }
                s.events.push(e)
            }
            Ok(Some(s))
        }
    }
    pub fn events(&self) -> Vec<Action> {
        self.events
            .iter()
            .zip(SIGNALS)
            .filter_map(|(&e, name)| {
                if unsafe { WaitForSingleObject(e, 0) } == 0 {
                    Some(event(name))
                } else {
                    None
                }
            })
            .collect()
    }
}
pub fn requested(args: &[String]) -> &'static str {
    SIGNALS
        .iter()
        .copied()
        .find(|k| args.iter().any(|v| v == &format!("--{k}")))
        .unwrap_or("show")
}
pub fn event(s: &str) -> Action {
    match s {
        "clipboard" => Action::Share,
        "enable-sharing" => Action::EnableSharing,
        "toggle" => Action::Play,
        "control" => Action::Control,
        "toggle-drop" => Action::ToggleDrop,
        "quit" => Action::Quit,
        "switch" => Action::Switch,
        "settings" => Action::Settings,
        "player" => Action::Player,
        "mute" => Action::Mute,
        "previtem" => Action::Prev,
        "nextitem" => Action::Next,
        "playpause" => Action::Pause,
        _ => Action::Show,
    }
}
pub fn pick() -> Vec<PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 65536];
        let mut d: OPENFILENAMEW = zeroed();
        d.lStructSize = size_of::<OPENFILENAMEW>() as _;
        d.lpstrFile = buf.as_mut_ptr();
        d.nMaxFile = buf.len() as _;
        d.Flags = OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut d) == 0 {
            return vec![];
        }
        let mut files = buf
            .split(|&x| x == 0)
            .take_while(|x| !x.is_empty())
            .map(|s| PathBuf::from(OsString::from_wide(s)));
        let Some(root) = files.next() else {
            return vec![];
        };
        let selected: Vec<_> = files.map(|f| root.join(f)).collect();
        if selected.is_empty() {
            vec![root]
        } else {
            selected
        }
    }
}
pub fn copy_files(paths: Vec<PathBuf>, owner: isize) -> Result<(), String> {
    if paths.is_empty() || paths.iter().any(|p| !p.is_absolute() || !p.exists()) {
        return Err("文件已经移动或删除".into());
    }
    let data: Vec<u16> = paths
        .iter()
        .flat_map(|p| wide(&p.to_string_lossy()))
        .chain([0])
        .collect();
    unsafe {
        let size = size_of::<DROPFILES>();
        let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size + data.len() * 2);
        if h.is_null() {
            return Err("无法分配剪贴板".into());
        }
        let p = GlobalLock(h).cast::<u8>();
        if p.is_null() {
            GlobalFree(h);
            return Err("剪贴板内存不可用".into());
        }
        let head = DROPFILES {
            pFiles: size as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: 0,
            fWide: 1,
        };
        p.cast::<DROPFILES>().write_unaligned(head);
        std::ptr::copy_nonoverlapping(data.as_ptr(), p.add(size).cast::<u16>(), data.len());
        GlobalUnlock(h);
        if OpenClipboard(owner as _) == 0 {
            GlobalFree(h);
            return Err("剪贴板被占用".into());
        }
        let ok = EmptyClipboard() != 0 && !SetClipboardData(15, h).is_null();
        CloseClipboard();
        if !ok {
            GlobalFree(h);
            return Err("无法写入文件列表".into());
        }
        Ok(())
    }
}
pub fn art(glass: bool, on: bool, n: u32) -> image::RgbaImage {
    if glass {
        let bytes: &[u8] = if on {
            include_bytes!("../assets/Awake.png")
        } else {
            include_bytes!("../assets/Doze.png")
        };
        return image::load_from_memory(bytes)
            .unwrap()
            .resize_exact(n, n, image::imageops::FilterType::Lanczos3)
            .into_rgba8();
    }
    let svg = if on {
        include_str!("../assets/cat1.svg")
    } else {
        include_str!("../assets/cat0.svg")
    };
    let t = resvg::usvg::Tree::from_str(svg, &Default::default()).unwrap();
    let mut pix = resvg::tiny_skia::Pixmap::new(n, n).unwrap();
    let k = n as f32 / 96.;
    resvg::render(
        &t,
        resvg::tiny_skia::Transform::from_scale(k, k),
        &mut pix.as_mut(),
    );
    let mut buf = pix.take();
    for p in buf.as_chunks_mut::<4>().0 {
        let a = p[3];
        if a != 0 {
            for v in &mut p[..3] {
                *v = (*v as u32 * 255 / a as u32).min(255) as u8
            }
        }
    }
    image::RgbaImage::from_raw(n, n, buf).unwrap()
}
fn icon(g: bool, v: bool) -> HICON {
    unsafe {
        let n = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let mut bytes = art(g, v, n as _).into_raw();
        for b in bytes.as_chunks_mut::<4>().0 {
            b.swap(0, 2);
            let a = b[3] as u16;
            for x in &mut b[0..3] {
                *x = (*x as u16 * a / 255) as u8
            }
        }
        let mask = vec![0u8; (n * n) as usize];
        CreateIcon(
            GetModuleHandleW(null()),
            n,
            n,
            1,
            32,
            mask.as_ptr(),
            bytes.as_ptr(),
        )
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    fn overlap(self, b: Self) -> i32 {
        ((self.x + self.w).min(b.x + b.w) - self.x.max(b.x)).max(0)
            * ((self.y + self.h).min(b.y + b.h) - self.y.max(b.y)).max(0)
    }
    pub fn at(self, x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            x: x.clamp(self.x, self.x + (self.w - w).max(0)),
            y: y.clamp(self.y, self.y + (self.h - h).max(0)),
            w,
            h,
        }
    }
}
impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Self {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        }
    }
}
pub fn cursor() -> (i32, i32) {
    unsafe {
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        (p.x, p.y)
    }
}
pub fn area(x: i32, y: i32) -> Rect {
    unsafe {
        let mut m: MONITORINFO = zeroed();
        m.cbSize = size_of::<MONITORINFO>() as _;
        GetMonitorInfoW(
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            &mut m,
        );
        m.rcWork.into()
    }
}
pub fn rect(h: isize) -> Rect {
    unsafe {
        let mut r = zeroed();
        GetWindowRect(h as _, &mut r);
        r.into()
    }
}
pub fn overflow(x: i32, y: i32) -> Option<Rect> {
    unsafe {
        for cls in [
            "TopLevelWindowForOverflowXamlIsland",
            "NotifyIconOverflowWindow",
        ] {
            let h = FindWindowW(wide(cls).as_ptr(), null());
            if !h.is_null() && IsWindowVisible(h) != 0 {
                let r = rect(h as _);
                if r.has(x, y) {
                    return Some(r);
                }
            }
        }
        None
    }
}
pub fn fit(screen: Rect, x: i32, y: i32, w: i32, h: i32, panel: Option<Rect>) -> Rect {
    let near = |x, y| screen.at(x, y, w, h);
    if let Some(b) = panel {
        return [
            near(b.x - w - 8, y - h / 2),
            near(b.x + b.w + 8, y - h / 2),
            near(x - w / 2, b.y - h - 8),
            near(x - w / 2, b.y + b.h + 8),
        ]
        .into_iter()
        .min_by_key(|r| r.overlap(b))
        .unwrap();
    }
    if x < screen.x || x >= screen.x + screen.w {
        near(x, y - h / 2)
    } else {
        near(
            x - w / 2,
            if y > screen.y + screen.h / 2 {
                screen.y + screen.h - h - 5
            } else {
                screen.y + 5
            },
        )
    }
}
pub fn place(hwnd: isize, r: Rect, top: bool) {
    unsafe {
        SetWindowPos(
            hwnd as _,
            if top { HWND_TOPMOST } else { HWND_NOTOPMOST },
            r.x,
            r.y,
            r.w,
            r.h,
            SWP_NOACTIVATE,
        );
    }
}
pub fn focus_receiver(pid: u32) {
    unsafe {
        let mut hwnd = null_mut();
        for _ in 0..32 {
            hwnd = FindWindowExW(null_mut(), hwnd, wide("GSTD3D11").as_ptr(), null());
            if hwnd.is_null() {
                break;
            }
            let mut actual = 0;
            GetWindowThreadProcessId(hwnd, &mut actual);
            if actual == pid && IsWindowVisible(hwnd) != 0 && GetAncestor(hwnd, GA_ROOT) == hwnd {
                if IsIconic(hwnd) != 0 {
                    ShowWindow(hwnd, SW_RESTORE);
                }
                SetForegroundWindow(hwnd);
                break;
            }
        }
    }
}
pub fn focus(hwnd: isize) {
    unsafe {
        SetForegroundWindow(hwnd as _);
    }
}
const TRAY: u32 = WM_APP + 31;
struct Listener {
    tx: Sender<Action>,
    restart: u32,
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let data = GetWindowLongPtrW(h, GWLP_USERDATA) as *const Listener;
        if !data.is_null() {
            let s = &*data;
            if msg == s.restart {
                let _ = s.tx.send(Action::ReloadIcon);
            }
            if msg == TRAY {
                let a = match l as u32 {
                    WM_MOUSEMOVE => Action::Hover,
                    WM_LBUTTONUP => Action::Bound,
                    WM_RBUTTONUP => Action::Settings,
                    _ => return 0,
                };
                let _ = s.tx.send(a);
                return 0;
            }
        }
        DefWindowProcW(h, msg, w, l)
    }
}
pub struct Tray {
    _listener: Box<Listener>,
    data: NOTIFYICONDATAW,
    pub rx: Receiver<Action>,
    state: Option<(bool, bool)>,
}
impl Tray {
    pub fn new() -> Result<Self, String> {
        unsafe {
            let (tx, rx) = mpsc::channel();
            let name = wide("wdrop.NativeTray.08");
            let instance = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                ..zeroed()
            };
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if h.is_null() {
                return Err("无法创建托盘".into());
            }
            let s = Box::new(Listener {
                tx,
                restart: RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()),
            });
            SetWindowLongPtrW(h, GWLP_USERDATA, &*s as *const Listener as _);
            let mut data: NOTIFYICONDATAW = zeroed();
            data.cbSize = size_of::<NOTIFYICONDATAW>() as _;
            data.hWnd = h;
            data.uID = 1;
            data.uCallbackMessage = TRAY;
            data.uFlags = NIF_MESSAGE | NIF_ICON;
            Ok(Self {
                _listener: s,
                data,
                rx,
                state: None,
            })
        }
    }
    pub fn refresh(&mut self, g: bool, v: bool, force: bool) {
        if !force && self.state == Some((g, v)) {
            return;
        }
        unsafe {
            let old = self.data.hIcon;
            self.data.hIcon = icon(g, v);
            if Shell_NotifyIconW(
                if self.state.is_none() || force {
                    NIM_ADD
                } else {
                    NIM_MODIFY
                },
                &self.data,
            ) != 0
            {
                self.state = Some((g, v))
            } else {
                self.state = None
            }
            if !old.is_null() {
                DestroyIcon(old);
            }
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
            DestroyIcon(self.data.hIcon);
            SetWindowLongPtrW(self.data.hWnd, GWLP_USERDATA, 0);
            DestroyWindow(self.data.hWnd);
        }
    }
}
// Run on a short-lived STA thread. Only read back this dialog's own EDIT.
pub fn prompt(title: &str, initial: &str, secret: bool) -> Option<String> {
    unsafe {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
        let instance = GetModuleHandleW(null());
        let class = wide("wdrop.Input");
        unsafe extern "system" fn dlg(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            unsafe {
                if m == WM_COMMAND && (w == IDOK as usize || w == IDCANCEL as usize) {
                    PostQuitMessage(w as _);
                    return 0;
                }
                if m == WM_CLOSE {
                    PostQuitMessage(0);
                    return 0;
                }
                DefWindowProcW(h, m, w, l)
            }
        }
        let cls = WNDCLASSW {
            lpfnWndProc: Some(dlg),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hbrBackground: (COLOR_WINDOW + 1) as _,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&cls);
        let (x, y) = cursor();
        let scale = windows_sys::Win32::UI::HiDpi::GetDpiForSystem() as f32 / 96.;
        let px = |n: i32| (n as f32 * scale) as i32;
        let work = area(x, y);
        let r = work.at(
            work.x + work.w / 2 - px(179),
            work.y + work.h / 2 - px(79),
            px(358),
            px(158),
        );
        let h = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            wide(&crate::i18n::message(title)).as_ptr(),
            WS_SYSMENU | WS_CAPTION,
            r.x,
            r.y,
            r.w,
            r.h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            return None;
        }
        let font = CreateFontW(
            -px(15),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Microsoft YaHei UI").as_ptr(),
        );
        let child = |cls: &str, text: &str, style: u32, id: i32, x: i32, y: i32, w: i32| {
            let b = CreateWindowExW(
                0,
                wide(cls).as_ptr(),
                wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                px(x),
                px(y),
                px(w),
                px(32),
                h,
                id as _,
                instance,
                null(),
            );
            SendMessageW(b, WM_SETFONT, font as _, 1);
            b
        };
        let edit = child(
            "EDIT",
            initial,
            WS_BORDER
                | ES_AUTOHSCROLL as u32
                | if secret {
                    (ES_NUMBER | ES_PASSWORD) as u32
                } else {
                    0
                },
            100,
            18,
            16,
            312,
        );
        SendMessageW(edit, 0x00c5, if secret { 6 } else { 50 }, 0);
        child("BUTTON", crate::i18n::t("取消"), 0, IDCANCEL, 138, 64, 88);
        child(
            "BUTTON",
            crate::i18n::t("确定"),
            BS_DEFPUSHBUTTON as u32,
            IDOK,
            242,
            64,
            88,
        );
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(edit);
        SendMessageW(edit, 0xb1, 0, -1);
        let mut m = zeroed();
        let result = loop {
            let n = GetMessageW(&mut m, null_mut(), 0, 0);
            if n <= 0 {
                break n == 0 && m.wParam == IDOK as usize;
            }
            if m.message == WM_KEYDOWN && matches!(m.wParam, 13 | 27) {
                break m.wParam == 13;
            }
            if IsDialogMessageW(h, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        };
        let mut text = [0u16; 96];
        let len = GetWindowTextW(edit, text.as_mut_ptr(), 96) as usize;
        let value = if result {
            Some(String::from_utf16_lossy(&text[..len]))
        } else {
            None
        };
        text.fill(0);
        DestroyWindow(h);
        DeleteObject(font);
        value
    }
}

/// Keep the client and the compositor on the same native Windows 11 outline.
/// An HRGN clips GPUI pixels but can leave a rectangular acrylic backdrop.
pub fn native_glass(raw: isize) {
    use windows_sys::Win32::Graphics::Dwm::*;
    unsafe {
        let h = raw as HWND;
        let mut client: RECT = zeroed();
        if GetClientRect(h, &mut client) == 0 {
            return;
        }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let flat = (style & !(WS_CAPTION | WS_THICKFRAME)) | WS_POPUP;
        SetWindowLongW(h, GWL_STYLE, flat as i32);
        SetWindowPos(
            h,
            null_mut(),
            0,
            0,
            client.right,
            client.bottom,
            SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOMOVE | SWP_NOACTIVATE,
        );
        let corners = DWMWCP_ROUND;
        let border = DWMWA_COLOR_NONE;
        DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corners as *const i32).cast(),
            4,
        );
        DwmSetWindowAttribute(
            h,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            4,
        );
    }
}
pub fn clip_key(h: isize) -> (i32, i32, u32) {
    let r = rect(h);
    (r.w, r.h, unsafe {
        windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h as _)
    })
}
pub fn round(h: isize, pill: bool) {
    unsafe {
        let r = rect(h);
        if r.w <= 1 || r.h <= 1 {
            return;
        }
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h as _) as i32;
        let diameter = if pill {
            r.w.min(r.h)
        } else {
            (dpi * 42 / 96).clamp(20, 160)
        };
        let mut client: RECT = zeroed();
        let mut origin: POINT = zeroed();
        if GetClientRect(h as _, &mut client) == 0 || ClientToScreen(h as _, &mut origin) == 0 {
            return;
        }
        let x = origin.x - r.x;
        let y = origin.y - r.y;
        let clip = CreateRoundRectRgn(
            x,
            y,
            x + client.right + 1,
            y + client.bottom + 1,
            if pill { client.right } else { diameter },
            if pill { client.right } else { diameter },
        );
        if !clip.is_null() && SetWindowRgn(h as _, clip, 1) == 0 {
            DeleteObject(clip);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_origin_overflow() {
        let screen = Rect {
            x: -1920,
            y: -200,
            w: 1920,
            h: 1040,
        };
        let panel = Rect {
            x: -442,
            y: 225,
            w: 426,
            h: 590,
        };
        let b = fit(screen, -400, 270, 440, 400, Some(panel));
        assert_eq!(b.overlap(panel), 0);
        assert!(screen.has(b.x, b.y))
    }
    #[test]
    fn fits_small() {
        let s = Rect {
            x: 0,
            y: 0,
            w: 800,
            h: 600,
        };
        let r = fit(s, 780, 632, 384, 368, None);
        assert_eq!(r.x, 416);
        assert_eq!(r.y, 227)
    }
}
