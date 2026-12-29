// SPDX-License-Identifier: GPL-3.0-only
#![windows_subsystem = "windows"]
mod config;
mod i18n;
mod language;
use i18n::{Language, t};
mod install;
mod model;
mod shell;
mod tasks;
mod ui;
use gpui::{
    App, AppContext, Bounds, QuitMode, WindowBackgroundAppearance, WindowBounds, WindowHandle,
    WindowKind, WindowOptions, px, size,
};
use model::{Action, Model, Page};
use raw_window_handle::HasWindowHandle;
use shell::{Single, Tray};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::mpsc::{self, Sender},
    time::{Duration, Instant},
};

fn main() {
    i18n::select(Language::System);
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a = args.iter().map(String::as_str).collect::<Vec<_>>();
    let result = match a.as_slice() {
        ["--verify-media", ..] => install::verify_archives(&args[1..]),
        ["--rules", ..] => install::rules(&args[1..]),
        ["--uninstall"] => install::uninstall(),
        _ => run(args.clone()),
    };
    if let Err(e) = result {
        if !matches!(
            a.first(),
            Some(&"--rules" | &"--verify-media" | &"--preview")
        ) {
            shell::alert(&e)
        }
        std::process::exit(1)
    }
}
struct Surface {
    page: Page,
    handle: WindowHandle<ui::View>,
    hwnd: isize,
    sz: (i32, i32),
    top: bool,
    glass: bool,
    clip_key: (i32, i32, u32),
    english: bool,
}
impl Surface {
    fn close(self, cx: &mut App) {
        let _ = self.handle.update(cx, |_, w, _| w.remove_window());
    }
    fn refresh(&self, cx: &mut App) {
        let _ = self.handle.update(cx, |_, _, cx| cx.notify());
    }
}
fn options(pg: Page, sz: (i32, i32), glass: bool, cx: &mut App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(sz.0 as f32), px(sz.1 as f32)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: pg == Page::Settings,
        kind: if pg == Page::Settings {
            WindowKind::Normal
        } else {
            WindowKind::PopUp
        },
        is_resizable: false,
        is_minimizable: false,
        window_background: if glass && pg == Page::Strip {
            WindowBackgroundAppearance::Transparent
        } else if glass {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        },
        ..Default::default()
    }
}
fn dims(p: Page, model: &Model) -> (i32, i32) {
    match p {
        Page::Settings => (
            478,
            if model.prefs_view {
                694
            } else if model.setup
                || (model.snap.mirroring && model.prefs.experimental_iphone_control)
                || model.control.is_some()
                || !model.snap.pin.is_empty()
            {
                682
            } else if model.prefs.experimental_iphone_control && model.prefs.mode == 0 {
                594
            } else {
                540
            },
        ),
        Page::Player => (366, if model.compact { 165 } else { 242 }),
        Page::Hover => (406, 404),
        Page::Strip => (76, 142),
    }
}
fn stage(args: &[String], m: &mut Model) {
    let mode = args.get(1).map(|x| x.as_str()).unwrap_or("settings");
    m.prefs.appearance = if args.iter().any(|v| v == "glass") {
        2
    } else {
        0
    };
    m.setup = mode == "setup";
    m.prefs_view = mode == "preferences";
    m.snap.play = t("正在播放").into();
    m.snap.enabled = true;
    m.snap.session = true;
    m.snap.ready = true;
    m.snap.title = t("山谷来信").into();
    m.snap.caption = t("午后电台  ·  第 31 集").into();
    m.snap.artist = t("午后电台").into();
    m.snap.position = "02:18 / 05:36".into();
    m.snap.seconds = 138.;
    m.snap.duration = 336.;
    m.snap.volume = 0.46;
    m.snap.can_mute = true;
    m.snap.can_control = true;
    m.snap.drop_status = t("按需待机").into();
    m.snap.drop_installed = true;
    m.clip.running = true;
    m.clip.connected = true;
    m.clip.message = t("Mac Studio 已连接").into();
    m.linked = true;
    if mode == "mirror" || mode == "mirror-experimental" {
        m.prefs.experimental_iphone_control = mode == "mirror-experimental";
        m.prefs.absolute_pointer = true;
        m.prefs.mode = 0;
        m.snap.mirroring = true;
        m.snap.play = t("正在镜像").into();
        m.snap.decoded = (994, 2160);
    }
    if mode == "clipboard" {
        m.tab = 2;
        m.history = [
            ("text", t("明天上午十点，在咖啡馆见。")),
            ("link", "https://example.org/gallery"),
            ("file", t("录音片段.m4a")),
        ]
        .iter()
        .enumerate()
        .map(|(i, (k, v))| wdrop_sharing::ClipSummary {
            id: i as i64,
            kind: k.to_string(),
            message: v.to_string(),
            label: "Mac Studio".into(),
            created: (config::stamp() / 1000000) as i64 - 125000,
        })
        .collect()
    }
    if mode == "drop" {
        m.tab = 1;
        // Demo fixtures have no file paths. Preview mode blocks all file actions.
        if args.iter().any(|v| v == "--sample-files") {
            for (title, detail) in [
                ("Coast.heic", "HEIC  ·  2.4 MB"),
                ("Wave.m4a", "M4A  ·  641 KB"),
                ("Postcard.pdf", "PDF  ·  373 KB"),
            ] {
                m.snap.inbox.items.push(wdrop_receivers::DropItem {
                    title: title.into(),
                    detail: detail.into(),
                    ..Default::default()
                });
            }
        }
    }
    m.views[match mode {
        "player" => 2,
        "hover" | "drop" | "clipboard" => 1,
        "strip" => 3,
        _ => 0,
    }] = true;
}
fn run(args: Vec<String>) -> Result<(), String> {
    let preview = args.first().is_some_and(|a| a == "--preview");

    let onboard = args.iter().any(|v| v == "--onboard");
    let req = shell::requested(&args);
    let mut single = None;
    if !preview {
        if onboard {
            install::register()?
        }
        let Some(s) = Single::claim(req, onboard)? else {
            return Ok(());
        };
        single = Some(s);
        std::fs::create_dir_all(config::home()).map_err(|e| e.to_string())?;
    }
    let mut m = Model::new(preview, false, args.iter().any(|v| v == "--receive"));
    if preview {
        m.prefs.language = match args
            .windows(2)
            .find(|a| a[0] == "--lang")
            .map(|a| a[1].as_str())
        {
            Some("en") => Language::En,
            Some("zh") => Language::Zh,
            _ => Language::System,
        };
        i18n::select(m.prefs.language);
        stage(&args, &mut m)
    } else if onboard {
        m.setup = !m.prefs.paired_setup;
        m.views[0] = true;
    } else if !m.prefs.paired_setup && req == "show" && !args.iter().any(|v| v == "--tray") {
        m.views[0] = true;
    } else if !args.iter().any(|v| v == "--tray") || req != "show" {
        m.act(shell::event(req))
    }
    i18n::select(m.prefs.language);
    let state = Rc::new(RefCell::new(m));
    gpui_platform::application().run(move |cx| desktop(cx, state, args, preview, single));
    Ok(())
}
fn desktop(
    cx: &mut App,
    state: Rc<RefCell<Model>>,
    args: Vec<String>,
    preview: bool,
    single: Option<Single>,
) {
    #[cfg(not(feature = "snapshots"))]
    let _ = &args;
    #[cfg(feature = "snapshots")]
    let snapshot = preview && args.iter().any(|s| s == "--capture");
    cx.set_quit_mode(QuitMode::Explicit);
    let mut tray = if preview {
        None
    } else {
        match Tray::new() {
            Ok(t) => Some(t),
            Err(e) => {
                shell::alert(&e);
                cx.quit();
                return;
            }
        }
    };
    let (tx, rx) = mpsc::channel();
    let mut hover = None;
    let mut last_hover = Instant::now();
    let mut hover_anchor = (0, 0);
    let mut overflow = None;
    let mut blocked = Instant::now();
    let mut lost = None;
    let mut last_bound = None;
    #[cfg(feature = "snapshots")]
    let mut clicked = false;
    let mut surfaces: Vec<Surface> = vec![];
    let mut strip_pos = None;
    let mut sizing = None;
    let start = Instant::now();
    let event_loop = async move |cx: &mut gpui::AsyncApp| {
        loop {
            let mut actions = rx.try_iter().collect::<Vec<_>>();
            if let Some(s) = &single {
                actions.extend(s.events())
            }
            if let Some(t) = &tray {
                actions.extend(t.rx.try_iter())
            }
            let mut to_open = vec![];
            let now = Instant::now();
            let update = |cx: &mut App| {
                let mut m = state.borrow_mut();
                let mut volume = None;
                actions.retain(|a| {
                    if let Action::Volume(v) = a {
                        volume = Some(*v);
                        false
                    } else {
                        true
                    }
                });
                if let Some(v) = volume {
                    actions.push(Action::Volume(v))
                }
                for a in actions {
                    match a {
                        Action::Hover => {
                            if now >= blocked && !m.hover_pinned {
                                let (x, y) = shell::cursor();
                                hover_anchor = (x, y);
                                if hover.is_none() {
                                    overflow = shell::overflow(x, y);
                                    hover = Some(now)
                                }
                                last_hover = now;
                                lost = None;
                            }
                        }
                        Action::Bound | Action::Settings | Action::Player => {
                            hover = None;
                            blocked = now + Duration::from_millis(680);
                            m.dismiss_hover();
                            if matches!(a, Action::Bound) {
                                if last_bound
                                    .is_some_and(|v: Instant| v.elapsed().as_millis() < 420)
                                {
                                    continue;
                                }
                                last_bound = Some(now)
                            }
                            m.act(a)
                        }
                        Action::PinHover => {
                            hover = None;
                            lost = None;
                            m.act(a)
                        }
                        Action::Close(Page::Hover) => {
                            hover = None;
                            lost = None;
                            blocked = now + Duration::from_millis(700);
                            m.act(a)
                        }
                        _ => m.act(a),
                    }
                }
                if !preview {
                    if hover.is_some_and(|t: Instant| t.elapsed() >= Duration::from_millis(240))
                        && !m.views[1]
                    {
                        if last_hover.elapsed() < Duration::from_millis(700) {
                            let (x, y) = shell::cursor();
                            if (x - hover_anchor.0).abs() < 22 && (y - hover_anchor.1).abs() < 22 {
                                m.act(Action::Hover)
                            } else {
                                hover = None
                            }
                        } else {
                            hover = None
                        }
                    }
                    if m.views[1] {
                        let (x, y) = shell::cursor();
                        let icon =
                            (x - hover_anchor.0).abs() <= 22 && (y - hover_anchor.1).abs() <= 22;
                        let inside = surfaces
                            .iter()
                            .any(|s| s.page == Page::Hover && shell::rect(s.hwnd).has(x, y));
                        if m.keep_hover(icon, inside) {
                            lost = None
                        } else if lost.get_or_insert(now).elapsed()
                            > Duration::from_millis(if overflow.is_some() { 925 } else { 450 })
                        {
                            m.act(Action::Close(Page::Hover));
                            hover = None;
                            lost = None
                        }
                    } else if hover.is_some_and(|v| v.elapsed() > Duration::from_millis(400)) {
                        hover = None
                    }
                    if m.switching && !m.prefs.strip {
                        let (x, y) = shell::cursor();
                        if surfaces
                            .iter()
                            .any(|s| s.page == Page::Strip && shell::rect(s.hwnd).has(x, y))
                        {
                            sizing = Some(now)
                        } else if sizing.get_or_insert(now).elapsed() > Duration::from_secs(3) {
                            m.views[3] = false;
                            m.switching = false;
                            sizing = None
                        }
                    }
                }
                let owner = surfaces
                    .iter()
                    .find(|v| v.page == Page::Hover)
                    .or(surfaces.first())
                    .map_or(0, |v| v.hwnd);
                m.tick(cx, owner);
                #[cfg(feature = "snapshots")]
                if snapshot
                    && args.iter().any(|s| s == "--click-test")
                    && !clicked
                    && start.elapsed() > Duration::from_millis(750)
                {
                    clicked = true;
                    if let Some(s) = surfaces.first() {
                        let mode = args[1].as_str();
                        let (x, y) = match mode {
                            "settings" => (409., 79.),
                            "hover" => (205., 70.),
                            "player" => (294., 27.),
                            "preferences" if args.iter().any(|a| a == "--test-language") => {
                                if i18n::english() {
                                    (337., 278.)
                                } else {
                                    (400., 278.)
                                }
                            }
                            "preferences" => (402., 319.),
                            _ => unreachable!(),
                        };
                        eprintln!("device rect: {:?}", shell::rect(s.hwnd));
                        s.handle
                            .update(cx, |_, w, cx| {
                                use gpui::{
                                    MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput, point,
                                };
                                let position = point(px(x), px(y));
                                let button = MouseButton::Left;
                                w.simulate_mouse_move(position, cx);
                                w.dispatch_event(
                                    PlatformInput::MouseDown(MouseDownEvent {
                                        position,
                                        button,
                                        first_mouse: false,
                                        click_count: 1,
                                        modifiers: Default::default(),
                                    }),
                                    cx,
                                );
                                w.dispatch_event(
                                    PlatformInput::MouseUp(MouseUpEvent {
                                        position,
                                        button,
                                        click_count: 1,
                                        modifiers: Default::default(),
                                    }),
                                    cx,
                                );
                            })
                            .unwrap();
                    }
                }
                #[cfg(feature = "snapshots")]
                if snapshot && start.elapsed() > Duration::from_millis(1850) {
                    if args.iter().any(|s| s == "--click-test") {
                        let ok = match args[1].as_str() {
                            "settings" => m.setup,
                            "player" => m.compact,
                            "hover" => m.tab == 1,
                            "preferences" if args.iter().any(|a| a == "--test-language") => {
                                let was_en =
                                    args.windows(2).any(|a| a[0] == "--lang" && a[1] == "en");
                                i18n::english() != was_en
                            }
                            "preferences" => m.glass(),
                            _ => false,
                        };
                        eprintln!("GPUI click test = {ok}");
                        if !ok {
                            std::process::exit(8)
                        }
                    }
                    for s in &surfaces {
                        let out = std::env::current_dir().unwrap().join(format!(
                            "wdrop-{}-{}.png",
                            args[1],
                            if m.glass() { "glass" } else { "mono" }
                        ));
                        s.handle
                            .update(cx, |_, w, _| {
                                let frame = w.render_to_image().unwrap();
                                let mut f = std::fs::File::create_new(out).unwrap();
                                frame.write_to(&mut f, image::ImageFormat::Png).unwrap();
                            })
                            .unwrap();
                    }
                    m.quit = true
                }
                if preview
                    && (start.elapsed() > Duration::from_secs(38) || !m.views.iter().any(|x| *x))
                {
                    m.quit = true
                }
                if m.quit {
                    m.publish();
                    return true;
                }
                if let Some(t) = &mut tray {
                    t.refresh(m.glass(), m.on(), m.reload);
                    m.reload = false
                }
                let changed = m.changed;
                m.changed = false;
                for page in [Page::Settings, Page::Hover, Page::Player, Page::Strip] {
                    let sz = dims(page, &m);
                    let top = page != Page::Settings && (page != Page::Player || m.pin_top);
                    let mut prev = None;
                    if let Some(idx) = surfaces.iter().position(|s| s.page == page) {
                        let s = &mut surfaces[idx];
                        let clip_key = shell::clip_key(s.hwnd);
                        if clip_key != s.clip_key && clip_key.0 > 1 && clip_key.1 > 1 {
                            if !s.glass || page == Page::Strip {
                                shell::round(s.hwnd, page == Page::Strip);
                            }
                            s.clip_key = clip_key;
                        }
                        if m.open(page)
                            && s.sz == sz
                            && s.glass == m.glass()
                            && s.english == i18n::english()
                        {
                            if page == Page::Settings && m.force_focus {
                                shell::focus(s.hwnd);
                                m.force_focus = false
                            }
                            if s.top != top {
                                shell::place(s.hwnd, shell::rect(s.hwnd), top);
                                surfaces[idx].top = top;
                            }
                            if page == Page::Strip && m.prefs.strip {
                                let r = shell::rect(surfaces[idx].hwnd);
                                if strip_pos.is_some_and(|p| p != r)
                                    && !unsafe {
                                        windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(1)<0
                                    }
                                {
                                    m.act(Action::SavePos(r.x as _, r.y as _));
                                    strip_pos = Some(r)
                                }
                            }
                            if changed {
                                surfaces[idx].refresh(cx)
                            }
                            continue;
                        }
                        let old = surfaces.remove(idx);
                        prev = Some(shell::rect(old.hwnd));
                        old.close(cx);
                    }
                    if m.open(page) {
                        to_open.push((page, sz, top, m.glass(), prev))
                    }
                }
                false
            };
            let quit = cx.update(update);
            if quit {
                break;
            }
            for (page, sz, top, glass, prev) in to_open {
                let state = state.clone();
                let tx: Sender<Action> = tx.clone();
                let opening = cx.update(|cx| {
                    let opts = options(page, sz, glass, cx);
                    cx.open_window(opts, move |window, cx| {
                        let close = tx.clone();
                        window.on_window_should_close(cx, move |_, _| {
                            let _ = close.send(Action::Close(page));
                            false
                        });
                        window.set_window_title(match page {
                            Page::Settings => "wdrop",
                            Page::Hover => t("wdrop · 托盘"),
                            Page::Strip => t("wdrop · 开关"),
                            Page::Player => t("wdrop · 播放器"),
                        });
                        cx.new(|_| ui::View { state, tx, page })
                    })
                });
                match opening.await {
                    Ok(handle) => {
                        let result = cx.update(|cx| {
                            handle.update(cx, |v, w, _| {
                                let raw = w.window_handle_08();
                                if glass && page != Page::Strip {
                                    shell::native_glass(raw);
                                }
                                let r = shell::rect(raw);
                                let (x, y) = if page == Page::Hover {
                                    hover_anchor
                                } else {
                                    shell::cursor()
                                };
                                let area = shell::area(x, y);
                                let m = v.state.borrow();
                                let dest = if preview {
                                    area.at(
                                        area.x + (area.w - r.w) / 2,
                                        area.y + (area.h - r.h) / 2,
                                        r.w,
                                        r.h,
                                    )
                                } else if let Some(p) = prev {
                                    shell::area(p.x, p.y).at(p.x, p.y, r.w, r.h)
                                } else {
                                    match page {
                                        Page::Player => area.at(
                                            area.x + area.w - r.w - 24,
                                            area.y + area.h - r.h - 24,
                                            r.w,
                                            r.h,
                                        ),
                                        Page::Hover => shell::fit(area, x, y, r.w, r.h, overflow),
                                        Page::Strip => {
                                            if let (Some(x), Some(y)) = (m.prefs.x, m.prefs.y) {
                                                shell::area(x as _, y as _)
                                                    .at(x as _, y as _, r.w, r.h)
                                            } else {
                                                area.at(
                                                    area.x + area.w - r.w - 18,
                                                    area.y + area.h / 2 - r.h / 2,
                                                    r.w,
                                                    r.h,
                                                )
                                            }
                                        }
                                        Page::Settings => area.at(
                                            area.x + (area.w - r.w) / 2,
                                            area.y + (area.h - r.h) / 2,
                                            r.w,
                                            r.h,
                                        ),
                                    }
                                };
                                shell::place(raw, dest, top);
                                if !glass || page == Page::Strip {
                                    shell::round(raw, page == Page::Strip);
                                }
                                if page == Page::Strip {
                                    strip_pos = Some(dest)
                                }
                                if page == Page::Settings && !preview {
                                    shell::focus(raw)
                                }
                                raw
                            })
                        });
                        if let Ok(hwnd) = result {
                            surfaces.push(Surface {
                                page,
                                handle,
                                hwnd,
                                clip_key: shell::clip_key(hwnd),
                                english: i18n::english(),
                                sz,
                                top,
                                glass,
                            })
                        }
                    }
                    Err(e) => {
                        if !preview {
                            shell::alert(&if crate::i18n::english() {
                                format!("Could not open the window. {e}")
                            } else {
                                format!("无法打开原生界面 {e}")
                            })
                        } else {
                            eprintln!("GPUI {e}")
                        }
                        cx.update(|cx| cx.quit());
                        return;
                    }
                }
            }
            cx.background_executor()
                .timer(Duration::from_millis(if preview { 150 } else { 95 }))
                .await;
        }
        drop(tray);
        {
            let mut m = state.borrow_mut();
            m.shutdown();
        }
        drop(single);
        cx.update(|cx| cx.quit())
    };
    cx.spawn(event_loop).detach();
}
trait NativeHandle {
    fn window_handle_08(&self) -> isize;
}
impl NativeHandle for gpui::Window {
    fn window_handle_08(&self) -> isize {
        match HasWindowHandle::window_handle(self).unwrap().as_raw() {
            raw_window_handle::RawWindowHandle::Win32(h) => h.hwnd.get(),
            _ => unreachable!(),
        }
    }
}
