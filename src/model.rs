// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    config::{self, Prefs},
    install, shell,
    tasks::{Job, Reply, Worker},
};
use gpui::{App, ClipboardItem, Image, ImageFormat};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use wdrop_control::Control;
use wdrop_receivers::{Command, Receivers, Snapshot};
use wdrop_sharing::{Candidate, ClipStatus, ClipSummary, Sharing};
#[derive(Copy, Clone, Debug, Hash, Eq, PartialEq)]
pub enum Page {
    Settings,
    Hover,
    Player,
    Strip,
}
#[derive(Clone)]
pub enum Action {
    Show,
    EnableSharing,
    Share,
    Play,
    Switch,
    Settings,
    Player,
    Mute,
    Prev,
    Next,
    Pause,
    Hover,
    Bound,
    ReloadIcon,
    Quit,
    Close(Page),
    Tab(u8),
    Binding(&'static str),
    Style(u8),
    SetLanguage(crate::i18n::Language),
    Strip,
    Auto,
    Mode(u8),
    Volume(f32),
    Compact,
    Pin,
    PinHover,
    Stop,
    ToggleDrop,
    InstallDrop,
    OpenDrop,
    Send(Vec<PathBuf>),
    Reveal(PathBuf),
    Rename,
    Login,
    Pair,
    Select(Candidate),
    CancelPair,
    Filter(String),
    Search,
    Copy(i64, String),
    Dismiss,
    Setup,
    Prepare,
    Control,
    ControlHere,
    ControlExperiment(bool),
    PointerMode(bool),
    ToggleHover,
    Approve(String),
    SavePos(f64, f64),
    Preferences,
    OpenSetup,
}
pub fn png(bytes: Vec<u8>) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes))
}
pub struct Model {
    pub prefs: Prefs,
    pub snap: Snapshot,
    pub tab: u8,
    pub clip: ClipStatus,
    pub history: Vec<ClipSummary>,
    pub thumbs: HashMap<i64, Arc<Image>>,
    pub candidates: Vec<Candidate>,
    pub filter: String,
    pub query: String,
    pub linked: bool,
    pub login: bool,
    pub pin_top: bool,
    /// Scoped to this open panel. Never restore an old clipboard tab at login.
    pub hover_pinned: bool,
    pub compact: bool,
    pub setup: bool,
    pub prefs_view: bool,
    pub preview: bool,
    pub views: [bool; 4],
    pub control: Option<Control>,
    pub ctrl_msg: String,
    pub pending: Option<String>,
    pub note: String,
    pub busy: String,
    pub cover: Option<Arc<Image>>,
    pub quit: bool,
    pub reload: bool,
    pub cats: Vec<Arc<gpui::RenderImage>>,
    pub changed: bool,
    receiver: Option<Receivers>,
    worker: Option<Worker>,
    ticks: u64,
    latest: Instant,
    share_at_start: bool,
    play_at_start: bool,
    playing_pid: Option<u32>,
    pub force_focus: bool,
    pub switching: bool,
}
impl Model {
    pub fn new(preview: bool, onboard: bool, receive: bool) -> Self {
        let base = config::base();
        let home = config::home();
        let prefs = if preview {
            Prefs::default()
        } else {
            Prefs::load(&home)
        };
        let linked = !preview && Sharing::new(&base).linked();
        let worker = (!preview).then(Worker::new);
        let receiver = (!preview).then(|| {
            Receivers::new(
                base,
                home.clone(),
                prefs.name.clone(),
                prefs.id.clone(),
                prefs.mode == 1,
            )
        });
        let snap = receiver
            .as_ref()
            .map(Receivers::snapshot)
            .unwrap_or_default();
        let mut views = [false; 4];
        views[3] = prefs.strip;
        let cats = (0..4)
            .map(|i| {
                let mut art = shell::art(i >= 2, i % 2 == 1, 160);
                for pixel in art.pixels_mut() {
                    pixel.0.swap(0, 2)
                }
                Arc::new(gpui::RenderImage::new([image::Frame::new(art)]))
            })
            .collect();
        let mut m = Self {
            views,
            clip: ClipStatus {
                running: false,
                connected: false,
                message: if linked && !prefs.sharing_setup {
                    "待核对 Mac 授权"
                } else if linked {
                    "正在检查"
                } else {
                    "尚未配对"
                }
                .into(),
            },
            history: vec![],
            thumbs: HashMap::new(),
            candidates: vec![],
            filter: "".into(),
            query: "".into(),
            linked,
            login: !preview && install::login_on(),
            pin_top: true,
            hover_pinned: false,
            compact: false,
            prefs_view: false,
            setup: onboard || !prefs.paired_setup,
            preview,
            control: None,
            ctrl_msg: String::new(),
            pending: None,
            note: String::new(),
            busy: String::new(),
            cover: None,
            quit: false,
            reload: false,
            cats,
            changed: true,
            receiver,
            worker,
            ticks: 0,
            latest: Instant::now(),
            share_at_start: linked && prefs.clipboard_enabled && prefs.sharing_setup,
            play_at_start: (receive || prefs.receive) && prefs.paired_setup && prefs.mode == 0,
            playing_pid: None,
            force_focus: false,
            switching: false,
            prefs,
            snap,
            tab: 0,
        };
        if onboard {
            m.notify("已准备好。选择下方需要的功能。")
        }
        m
    }
    pub fn cat(&self, on: bool) -> Arc<gpui::RenderImage> {
        self.cats[usize::from(self.glass()) * 2 + usize::from(on)].clone()
    }
    pub fn glass(&self) -> bool {
        self.prefs.appearance == 2
    }
    pub fn open(&self, p: Page) -> bool {
        self.views[p as usize]
    }
    fn show(&mut self, p: Page, b: bool) {
        self.views[p as usize] = b;
        self.changed = true;
        if p == Page::Settings && b {
            self.force_focus = true;
            self.dismiss_hover()
        }
    }
    fn bound_action(&self) -> Action {
        match self.prefs.target.as_str() {
            "player" => Action::Player,
            "mute" => Action::Mute,
            "drop" => Action::ToggleDrop,
            "clip" => Action::Share,
            _ => Action::Play,
        }
    }
    pub fn binding_hint(&self) -> &'static str {
        match self.bound_action() {
            Action::Player => "单击托盘猫猫，显示或隐藏悬浮播放器。",
            Action::Mute => "单击托盘猫猫，静音或恢复隔空播放的声音。",
            Action::ToggleDrop => "单击托盘猫猫，确认后唤醒投送网卡或让它回到待机。",
            Action::Share => "单击托盘猫猫，开启或关闭与 Mac 的剪贴板同步。",
            _ if self.prefs.mode == 1 => "单击托盘猫猫，开启或关闭 iPhone 音频接收。",
            _ => "单击托盘猫猫，开启或关闭 iPhone 音频和屏幕镜像接收。",
        }
    }
    pub fn on(&self) -> bool {
        match self.prefs.target.as_str() {
            "player" => self.views[2],
            "mute" => self.snap.muted,
            "drop" => self.snap.drop_enabled,
            "clip" => self.clip.running,
            _ => self.snap.enabled,
        }
    }
    fn job(&mut self, j: Job, label: &'static str) {
        if let Some(w) = &mut self.worker {
            if w.request(j, label) {
                self.busy = label.to_owned();
                self.changed = true
            } else if !label.is_empty() {
                self.notify("上一项操作还在进行，请稍后重试")
            }
        }
    }
    fn send(&mut self, c: Command) {
        if let Some(r) = &self.receiver
            && let Err(e) = r.send(c)
        {
            self.notify(e)
        }
    }
    fn save(&mut self) {
        if !self.preview && self.prefs.save().is_err() {
            self.notify("偏好保存失败")
        }
    }
    fn notify(&mut self, s: impl Into<String>) {
        self.note = s.into();
        self.latest = Instant::now();
        self.changed = true
    }
    fn begin(&mut self, rule: bool) {
        let audio = self.prefs.mode == 1;
        if audio
            && !shell::ask("纯音频模式没有配对码，专用局域网内的设备可直接推送声音。确认开启？")
        {
            return;
        }
        if rule || !install::media_present(audio) {
            self.job(
                Job::Play(audio, rule),
                if audio {
                    "准备纯音频组件，请留意系统提示"
                } else {
                    "准备音视频组件，请留意系统提示"
                },
            )
        } else {
            self.start()
        }
    }
    fn start(&mut self) {
        self.send(Command::Start {
            name: self.prefs.name.clone(),
            id: self.prefs.id.clone(),
            audio_only: self.prefs.mode == 1,
        });
    }
    fn set_control_experiment(&mut self, enable: bool) {
        // Disabling immediately drains held input and invalidates any pending
        // approval, even if the preference cannot be written to disk.
        if !enable {
            self.end_control();
        }
        if self.prefs.experimental_iphone_control == enable {
            return;
        }
        self.prefs.experimental_iphone_control = enable;
        if !self.preview && self.prefs.save().is_err() {
            self.prefs.experimental_iphone_control = false;
            self.notify(if enable {
                "无法保存设置，反控仍关闭"
            } else {
                "本次反控已停止，关闭状态未能保存"
            });
        }
    }
    fn end_control(&mut self) {
        if let Some(mut c) = self.control.take() {
            c.stop()
        }
        self.ctrl_msg.clear();
        self.pending = None;
        self.playing_pid = None
    }
    fn stop(&mut self) {
        self.end_control();
        self.send(Command::Stop);
        self.show(Page::Player, false);
        self.prefs.receive = false;
        self.save()
    }
    fn clear_history(&mut self) {
        self.history.clear();
        self.thumbs.clear();
        self.query.clear();
        self.filter.clear();
        if let Some(w) = &self.worker {
            w.purge()
        }
    }
    pub fn keep_hover(&self, over_tray: bool, over_panel: bool) -> bool {
        self.hover_pinned || over_tray || over_panel || !self.busy.is_empty()
    }
    pub fn dismiss_hover(&mut self) {
        if !self.hover_pinned {
            self.hide_hover();
        }
    }
    fn hide_hover(&mut self) {
        self.hover_pinned = false;
        if self.open(Page::Hover) || self.tab == 2 {
            self.clear_history()
        }
        self.tab = 0;
        self.views[1] = false
    }
    fn share(&mut self, on: bool) {
        if !self.linked || !self.prefs.sharing_setup {
            self.prefs_view = false;
            self.setup = true;
            self.show(Page::Settings, true);
            self.notify("请先在安装与配对中确认共享设备")
        } else {
            self.job(Job::Share(Some(on)), "切换共享剪贴板")
        }
    }
    pub fn act(&mut self, a: Action) {
        use Action::*;
        self.changed = true;
        // All entry points, including IPC and delayed UI events, reach this guard.
        if !self.prefs.experimental_iphone_control
            && matches!(
                a,
                Control | ControlHere | Approve(_) | PointerMode(_) | ToggleHover
            )
        {
            self.end_control();
            if matches!(a, Control | ControlHere) {
                self.setup = false;
                self.prefs_view = true;
                self.show(Page::Settings, true);
                self.notify("iPhone 反控已关闭，可在「实验性功能」中开启");
            }
            return;
        }
        if self.preview
            && !matches!(
                a,
                Quit | Tab(_)
                    | Compact
                    | Pin
                    | PinHover
                    | Style(_)
                    | SetLanguage(_)
                    | Close(_)
                    | Setup
                    | Preferences
                    | ControlExperiment(_)
                    | OpenSetup
                    | Dismiss
                    | Filter(_)
                    | Player
                    | Settings
                    | Strip
                    | Auto
                    | Binding(_)
                    | Show
            )
        {
            return;
        }
        match a {
            Preferences => {
                self.prefs_view = !self.prefs_view;
                self.setup = false;
                self.show(Page::Settings, true)
            }
            OpenSetup => {
                self.prefs_view = false;
                self.setup = true;
                self.show(Page::Settings, true)
            }
            Show => {
                if self.snap.session {
                    self.show(Page::Player, true)
                } else {
                    self.show(Page::Settings, true)
                }
            }
            EnableSharing => self.share(true),
            Share => self.share(!self.clip.running),
            Play => {
                if self.snap.enabled {
                    self.stop()
                } else if !self.prefs.paired_setup {
                    self.act(OpenSetup)
                } else {
                    self.begin(false)
                }
            }
            Prepare => {
                self.play_at_start = false;
                self.begin(true)
            }
            Switch => {
                self.show(Page::Strip, !self.views[3] || self.prefs.strip);
                self.switching = !self.prefs.strip
            }
            Settings => {
                self.prefs_view = false;
                self.setup = false;
                self.show(Page::Settings, true)
            }
            Player => {
                self.dismiss_hover();
                self.show(Page::Player, !self.views[2])
            }
            Mute => self.send(Command::Mute),
            Prev => self.send(Command::Prev),
            Next => self.send(Command::Next),
            Pause => self.send(Command::PlayPause),
            Hover => self.show(Page::Hover, true),
            Bound => self.act(self.bound_action()),
            ReloadIcon => self.reload = true,
            Quit => {
                self.end_control();
                if !self.preview {
                    if self.worker.as_ref().is_some_and(|w| w.busy.is_some()) {
                        self.notify("正在完成当前操作，请稍后再退出");
                        return;
                    }
                    if let Err(e) = Sharing::new(&config::base()).check(Some(false)) {
                        self.notify(format!("同步进程未退出，{e}"));
                        return;
                    }
                }
                self.quit = true;
            }
            Close(Page::Hover) => self.hide_hover(),
            Close(p) => {
                self.show(p, false);
                if p == Page::Strip && self.prefs.strip {
                    self.prefs.strip = false;
                    self.save()
                }
                if p == Page::Settings && !self.candidates.is_empty() {
                    self.act(CancelPair)
                }
            }
            PinHover => {
                if self.open(Page::Hover) {
                    self.hover_pinned = !self.hover_pinned;
                }
            }
            Tab(t) => {
                if !self.open(Page::Hover) || t > 2 {
                    return;
                }
                self.tab = t;
                self.clear_history();
                if t == 1 {
                    self.send(Command::RefreshDrops)
                }
                if t == 2 && self.clip.running {
                    self.job(Job::History, "")
                }
            }
            Binding(s) => {
                self.prefs.target = s.into();
                self.save()
            }
            SetLanguage(lang) => {
                self.prefs.language = lang;
                crate::i18n::select(lang);
                self.save()
            }
            Style(v) => {
                self.prefs.appearance = v;
                self.save()
            }
            Strip => {
                self.switching = false;
                self.prefs.strip = !self.prefs.strip;
                self.show(Page::Strip, self.prefs.strip);
                self.save()
            }
            Auto => {
                self.prefs.show_player = !self.prefs.show_player;
                self.save()
            }
            Mode(i) => {
                if self.snap.enabled || !self.busy.is_empty() {
                    self.notify("切换模式前请等待操作完成并停止接收")
                } else {
                    self.prefs.mode = i;
                    self.prefs.receive = false;
                    self.save()
                }
            }
            Volume(v) => self.send(Command::Volume(v.clamp(0., 1.))),
            Compact => self.compact = !self.compact,
            Pin => self.pin_top = !self.pin_top,
            Stop => self.stop(),
            ToggleDrop => {
                if !self.snap.drop_installed {
                    self.prefs_view = false;
                    self.setup = true;
                    self.show(Page::Settings, true);
                    self.notify("请先安装 NekoDrop")
                } else if shell::ask("切换投送网卡可能中断传输或短暂断开 Wi-Fi。继续吗？")
                {
                    self.send(Command::ToggleDrop)
                }
            }
            InstallDrop => {
                if shell::ask(
                    "下载并启动官方 NekoDrop 3.7.4 安装程序？\n需要管理员权限、测试证书和驱动，可能下载固件并短暂中断 Wi-Fi。",
                ) {
                    self.job(Job::InstallDrop, "正在安装 NekoDrop")
                }
            }
            OpenDrop => {
                if self.snap.drop_installed {
                    if let Err(e) = wdrop_receivers::open_drop(&[]) {
                        self.notify(e)
                    }
                } else {
                    self.act(OpenSetup)
                }
            }
            Send(files) => {
                if !self.snap.drop_installed {
                    self.act(OpenSetup)
                } else {
                    self.job(Job::Send(files), "正在选择要发送的文件")
                }
            }
            Reveal(p) => self.job(Job::Reveal(p), "正在打开文件位置"),
            Rename => {
                if !self.snap.enabled {
                    self.job(Job::Rename(self.prefs.name.clone()), "编辑设备名称")
                } else {
                    self.notify("请先停止接收再修改名称")
                }
            }
            Login => {
                if self.login
                    || shell::ask(
                        "设为登录时启动？\n若发现旧版登录项，将先备份，再接替并沿用其 DeskBox 配置。",
                    )
                {
                    self.job(Job::Login(!self.login), "正在更新登录设置")
                }
            }
            Pair => {
                if shell::ask(
                    "准备 CrossPaste 并选择一台 Mac 配对？\n受上游限制，同步库监听所有 IPv4 网卡。只会为专用以太网中的指定 Mac 请求防火墙授权，确认后两端保存历史。",
                ) {
                    self.job(Job::Search, "正在检查同步库并搜索 Mac")
                }
            }
            Select(c) => {
                self.candidates.clear();
                self.job(Job::Candidate(c), "核对 Mac 并完成配对")
            }
            CancelPair => {
                self.candidates.clear();
                self.job(Job::Cancel, "取消配对")
            }
            Filter(s) => self.filter = s,
            Search => self.job(Job::Filter(self.query.clone()), "搜索剪贴板"),
            Copy(id, k) => self.job(Job::Copy(id, k), "正在取回内容"),
            Dismiss => {
                self.note.clear();
                self.send(Command::ClearWarning)
            }
            Setup => {
                self.prefs_view = false;
                if self.views[0] {
                    if self.setup && !self.candidates.is_empty() {
                        self.act(CancelPair)
                    }
                    self.setup = !self.setup
                } else {
                    self.setup = true;
                    self.show(Page::Settings, true)
                }
            }
            ControlExperiment(enable) => {
                // No command-line, DeskBox, tray or pairing event can opt in.
                if self.prefs_view && self.views[0] && !self.setup {
                    self.set_control_experiment(enable)
                }
            }
            ToggleHover => {
                if self.prefs.absolute_pointer
                    && self.pending.is_none()
                    && let Some(c) = self.control.as_ref()
                    && c.is_running()
                {
                    c.set_follow(!c.follows_pointer());
                }
            }
            PointerMode(value) => {
                if self.control.is_some() {
                    self.notify("请先停止键鼠控制，再切换定位方式")
                } else if self.prefs.absolute_pointer != value
                    && shell::ask(
                        "切换定位方式会改变蓝牙鼠标描述，可能需要在手机上重新配对。继续吗？",
                    )
                {
                    self.prefs.absolute_pointer = value;
                    self.save();
                }
            }
            Control | ControlHere => {
                if self.control.is_some() {
                    self.end_control()
                } else if let Some(pid) = self.snap.uxplay_pid.filter(|_| self.snap.mirroring) {
                    if matches!(a, ControlHere)
                        || shell::ask(
                            "允许 wdrop 暂时作为蓝牙键鼠被发现？\n请在 iPhone 开启辅助触控，从蓝牙设置配对。还需在本机确认设备才会发送输入。F9 可停止控制。",
                        )
                    {
                        match wdrop_control::Control::start_with_mode(
                            pid,
                            self.prefs.absolute_pointer,
                        ) {
                            Ok(c) => {
                                c.set_video_size(self.snap.decoded);
                                self.playing_pid = Some(pid);
                                self.control = Some(c)
                            }
                            Err(e) => self.notify(e),
                        }
                    }
                } else {
                    self.notify("请先开启音频与镜像接收，并在 iPhone 发起屏幕镜像")
                }
            }
            Approve(peer) => {
                if let Some(c) = &self.control {
                    if c.pending_peer() != Some(peer) {
                        self.notify("设备状态有变，请重新核对")
                    } else if let Err(e) = c.approve_peer() {
                        self.notify(e)
                    } else if let Some(pid) = self.playing_pid {
                        self.pending = None;
                        self.ctrl_msg = "已确认 · 等待镜像窗口".into();
                        shell::focus_receiver(pid)
                    }
                }
            }
            SavePos(x, y) => {
                self.prefs.x = Some(x);
                self.prefs.y = Some(y);
                self.save()
            }
        }
    }
    fn reply(&mut self, r: Result<Reply, String>, cx: &mut App, owner: isize) {
        self.busy = self
            .worker
            .as_ref()
            .and_then(|w| w.busy)
            .unwrap_or("")
            .to_string();
        self.changed = true;
        match r {
            Err(e) => {
                self.notify(e);
                if !self.views.iter().any(|x| *x) {
                    self.show(Page::Settings, true)
                }
            }
            Ok(r) => match r {
                Reply::Play(audio, rule) => {
                    if rule {
                        self.prefs.paired_setup = true;
                        self.setup = false;
                        self.save()
                    }
                    if audio != (self.prefs.mode == 1) {
                        self.notify("接收模式已更改，请重新开启接收。");
                        return;
                    }
                    if !self.snap.enabled {
                        self.start()
                    }
                    self.notify("接收组件已就绪")
                }
                Reply::Drop => self.notify("请核对投送状态，必要时重启电脑"),
                Reply::Login(v) => {
                    self.login = v;
                    self.notify("登录设置已保存")
                }
                Reply::Share(c, requested, approved) => {
                    self.linked = Sharing::new(&config::base()).linked();
                    if self.linked && requested == Some(c.running) {
                        self.prefs.sharing_setup |= approved;
                        self.prefs.clipboard_enabled = c.running;
                        self.save()
                    }
                    if !c.running {
                        self.clear_history()
                    }
                    self.clip = c;
                }
                Reply::Candidates(c) => {
                    if self.setup && self.views[0] {
                        self.candidates = c
                    } else {
                        self.job(Job::Cancel, "")
                    }
                }
                Reply::Cancel => {}
                Reply::History(rows, thumbs) => {
                    if self.views[1] && self.tab == 2 && self.clip.running {
                        self.history = rows;
                        self.thumbs = thumbs.into_iter().map(|(k, v)| (k, png(v))).collect()
                    }
                }
                Reply::Photo(v) => {
                    cx.write_to_clipboard(ClipboardItem::new_image(&Image::from_bytes(
                        ImageFormat::Png,
                        v,
                    )));
                    self.notify("已复制图片")
                }
                Reply::Files(p) => match shell::copy_files(p, owner) {
                    Ok(_) => self.notify("已复制文件"),
                    Err(e) => self.notify(e),
                },
                Reply::Text(t) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(t));
                    self.notify("已复制")
                }
                Reply::Name(s) => {
                    self.prefs.name = s;
                    self.save()
                }
                Reply::Filter(q) => {
                    if self.views[1] && self.tab == 2 {
                        self.query = q
                    }
                }
            },
        }
    }
    pub fn tick(&mut self, cx: &mut App, owner: isize) {
        self.ticks += 1;
        if self.preview {
            if self.ticks == 4 {
                self.changed = true
            }
            return;
        }
        if self.latest.elapsed() > Duration::from_secs(7) && !self.note.is_empty() {
            self.note.clear();
            self.changed = true
        }
        if let Some(reply) = self.worker.as_mut().and_then(Worker::poll) {
            self.reply(reply, cx, owner)
        }
        if let Some(r) = &self.receiver {
            let n = r.snapshot();
            if n.ready && !self.snap.ready && n.enabled && !n.audio_only && !self.prefs.receive {
                self.prefs.receive = true;
                self.save()
            }
            if n.session && !n.mirroring && !self.snap.session && self.prefs.show_player {
                self.show(Page::Player, true)
            }
            if n.pin != self.snap.pin && !n.pin.is_empty() {
                self.setup = false;
                self.prefs_view = false;
                self.show(Page::Settings, true)
            }
            if n.warning != self.snap.warning
                && !n.warning.is_empty()
                && !self.views.iter().any(|x| *x)
            {
                self.show(Page::Settings, true)
            }
            if n.cover != self.snap.cover {
                self.cover = n.cover.as_ref().map(|b| png((**b).clone()))
            }
            if (n.uxplay_pid != self.playing_pid
                || !n.mirroring
                || n.mirror_generation != self.snap.mirror_generation)
                && self.control.is_some()
            {
                self.end_control()
            }
            if n.enabled != self.snap.enabled
                || n.pin != self.snap.pin
                || n.warning != self.snap.warning
                || n.session != self.snap.session
                || n.title != self.snap.title
                || n.decoded != self.snap.decoded
                || n.mirroring != self.snap.mirroring
            {
                self.changed = true
            }
            self.snap = n
        }
        if let Some(c) = self.control.as_ref() {
            c.set_video_size(self.snap.decoded);
            let s = c.status();
            if s != self.ctrl_msg {
                self.changed = true
            }
            self.ctrl_msg = s;
            let previous = self.pending.is_some();
            self.pending = c.pending_peer();
            let prompt = !previous && self.pending.is_some();
            if !c.is_running() {
                let status = self.ctrl_msg.clone();
                self.end_control();
                self.notify(status)
            } else if prompt {
                self.setup = false;
                self.prefs_view = false;
                self.show(Page::Settings, true);
            }
        }
        if self.ticks.is_multiple_of(10) {
            self.changed = true
        }
        if self.worker.as_ref().is_some_and(|w| w.busy.is_none()) && self.candidates.is_empty() {
            if self.play_at_start {
                self.play_at_start = false;
                self.begin(false)
            } else if self.share_at_start {
                self.share_at_start = false;
                self.job(Job::Share(Some(true)), "正在恢复共享")
            } else if self.ticks % 47 == 8 && self.linked && self.prefs.sharing_setup {
                self.job(Job::Share(None), "")
            } else if self.ticks % 30 == 7
                && self.open(Page::Hover)
                && self.tab == 2
                && self.clip.running
            {
                self.job(Job::History, "")
            }
        }
        if self.ticks % 25 == 4 && self.views[1] && self.tab == 1 {
            self.send(Command::RefreshDrops)
        }
        if self.ticks % 10 == 1 || self.quit {
            self.publish()
        }
    }
    pub fn publish(&self) {
        if self.preview {
            return;
        }
        let s = &self.snap;
        let t = config::stamp() / 1_000_000_000;
        let (keyboard, mouse) = self
            .control
            .as_ref()
            .map(|c| c.sent_counts())
            .unwrap_or_default();
        let (motion, presses, wheels) = self
            .control
            .as_ref()
            .map(|c| c.motion_counts())
            .unwrap_or_default();
        let (held, releases, dragged) = self
            .control
            .as_ref()
            .map(|c| c.pointer_state())
            .unwrap_or_default();
        let mut state = serde_json::json!({"pointerHeld":held, "pointerReleases":releases, "dragMoves":dragged,"epoch":t as u64,"device":self.prefs.name,"play":if self.quit{"已退出"}else{&s.play},"mode":if self.prefs.mode==1{"仅音频"}else{"音频与镜像"},"drop":s.drop_status,"online":!self.quit,"hasTitle":!s.title.is_empty(),"hasArt":s.cover.is_some(),"hasProgress":s.duration>0.,"remoteAvailable":s.can_control,"playerVisible":self.views[2],"stripVisible":self.views[3],"switchTarget":self.prefs.target,"switchOn":self.on(),"popupVisible":self.views[1],"clipboardRunning":self.clip.running,"clipboardConnected":self.clip.connected,
            "session":s.session,"mirroring":s.mirroring,"receiving":s.enabled,
            "experimentalIphoneControl":self.prefs.experimental_iphone_control,"controlRunning":self.control.is_some(),"controlPending":self.pending.is_some(),
            "videoSource":s.source,"videoSize":s.video,"decodedSize":s.decoded,"decodedFps":s.decoded_fps,
            "transportEvent":s.transport_event,"mirrorGeneration":s.mirror_generation,
            "absolutePointer":self.prefs.absolute_pointer,"liveHover":self.control.as_ref().is_some_and(|c| c.follows_pointer()),"pointerMoves":motion,"pointerPresses":presses,"wheelReports":wheels,
            "mouseReports":mouse,"keyboardReports":keyboard,
            "controlStatus":self.ctrl_msg,"dropEnabled":s.drop_enabled});
        state["popupPinned"] = self.hover_pinned.into();
        let _ = config::save(&config::home().join("link.json"), &state);
    }
}
impl Model {
    pub fn shutdown(&mut self) {
        self.end_control();
        self.worker.take();
        self.receiver.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tray_selection_updates_the_explanation_without_invoking_the_action() {
        let mut m = Model::new(true, false, false);
        m.snap.enabled = true;
        m.clip.running = true;
        for (key, word) in [
            ("receive", "屏幕镜像"),
            ("player", "悬浮播放器"),
            ("mute", "静音"),
            ("drop", "投送网卡"),
            ("clip", "剪贴板同步"),
        ] {
            m.act(Action::Binding(key));
            assert!(m.binding_hint().contains(word));
            assert!(matches!(
                (key, m.bound_action()),
                ("receive", Action::Play)
                    | ("player", Action::Player)
                    | ("mute", Action::Mute)
                    | ("drop", Action::ToggleDrop)
                    | ("clip", Action::Share)
            ));
            assert!(m.snap.enabled && m.clip.running && !m.snap.muted && !m.snap.drop_enabled);
            assert!(!m.open(Page::Player));
        }
        m.prefs.mode = 1;
        m.act(Action::Binding("receive"));
        assert!(m.binding_hint().contains("音频") && !m.binding_hint().contains("镜像"));
    }
    #[test]
    fn pinned_hover_survives_tabs_leave_settings_and_player() {
        let mut m = Model::new(true, false, false);
        m.act(Action::PinHover);
        assert!(!m.hover_pinned);
        m.views[1] = true;
        assert!(
            !m.keep_hover(false, false) && m.keep_hover(true, false) && m.keep_hover(false, true)
        );
        m.act(Action::PinHover);
        for t in [1, 2, 0] {
            m.act(Action::Tab(t));
            m.dismiss_hover();
            m.act(Action::Settings);
            m.act(Action::Player);
            assert!(m.keep_hover(false, false) && m.open(Page::Hover));
            assert_eq!(m.tab, t);
        }
        let top = m.pin_top;
        m.act(Action::PinHover);
        assert_eq!(m.pin_top, top);
        assert!(!m.keep_hover(false, false) && m.keep_hover(false, true));
        m.dismiss_hover();
        assert!(!m.open(Page::Hover));
    }
    #[test]
    fn close_resets_pinned_panel_only_and_forgets_clipboard_view() {
        let mut m = Model::new(true, false, false);
        m.views = [false, true, true, true];
        m.snap.enabled = true;
        m.snap.drop_enabled = true;
        m.clip.running = true;
        m.act(Action::PinHover);
        m.act(Action::Tab(2));
        m.filter = "image".into();
        m.query = "synthetic".into();
        m.act(Action::Close(Page::Hover));
        m.act(Action::Tab(2));
        m.act(Action::PinHover);
        assert!(!m.hover_pinned && !m.open(Page::Hover) && m.tab == 0);
        assert!(m.query.is_empty() && m.filter.is_empty());
        assert!(m.snap.enabled && m.snap.drop_enabled && m.clip.running);
        assert!(m.open(Page::Player) && m.open(Page::Strip));
        m.views[1] = true;
        assert!(!m.keep_hover(false, false));
    }
    #[test]
    fn binding_has_independent_sources() {
        let mut m = Model::new(true, false, false);
        m.snap.enabled = true;
        assert!(m.on());
        m.act(Action::Binding("mute"));
        assert!(!m.on());
        m.snap.muted = true;
        assert!(m.on());
        m.act(Action::Binding("drop"));
        assert!(!m.on());
        m.snap.drop_enabled = true;
        assert!(m.on());
        m.act(Action::Binding("clip"));
        assert!(!m.on());
        assert!(m.snap.enabled && m.snap.drop_enabled && m.snap.muted);
    }
    #[test]
    fn hiding_hover_forgets_shelf() {
        let mut m = Model::new(true, false, false);
        m.views[1] = true;
        m.tab = 2;
        m.query = "synthetic".into();
        m.filter = "image".into();
        m.history.push(ClipSummary {
            id: 1,
            kind: "text".into(),
            message: "synthetic".into(),
            created: 0,
            label: "sample".into(),
        });
        m.act(Action::Settings);
        assert!(m.views[0] && !m.views[1]);
        assert_eq!(m.tab, 0);
        assert!(m.history.is_empty() && m.query.is_empty() && m.filter.is_empty());
    }
    #[test]
    fn migration_needs_new_scope() {
        let mut m = Model::new(true, false, false);
        m.prefs.paired_setup = true;
        m.linked = true;
        m.prefs.clipboard_enabled = true;
        m.share(true);
        assert!(m.setup && m.views[0]);
        assert!(!m.clip.running && !m.prefs.sharing_setup);
    }
    #[test]
    fn experiment_blocks_all_control_events_and_ipc() {
        let mut m = Model::new(true, false, false);
        m.snap.mirroring = true;
        m.snap.enabled = true;
        m.prefs.absolute_pointer = true;
        m.act(Action::ControlExperiment(true));
        assert!(!m.prefs.experimental_iphone_control);
        for action in [
            shell::event("control"),
            Action::ControlHere,
            Action::PointerMode(false),
            Action::Approve("test".into()),
            Action::ToggleHover,
        ] {
            m.pending = Some("test".into());
            m.playing_pid = Some(123);
            m.act(action);
            assert!(m.control.is_none() && m.pending.is_none() && m.playing_pid.is_none());
            assert!(!m.prefs.experimental_iphone_control && m.prefs.absolute_pointer);
        }
        assert!(m.prefs_view && m.views[0] && !m.setup && m.snap.enabled && m.snap.mirroring);
    }
    #[test]
    fn experiment_never_auto_starts_and_off_closes_pending_approval_only() {
        let mut m = Model::new(true, false, false);
        m.snap.mirroring = true;
        m.snap.enabled = true;
        m.snap.drop_enabled = true;
        m.clip.running = true;
        m.act(Action::Preferences);
        m.act(Action::ControlExperiment(true));
        assert!(m.prefs.experimental_iphone_control && m.control.is_none() && m.pending.is_none());
        m.pending = Some("test".into());
        m.ctrl_msg = "pending".into();
        m.playing_pid = Some(123);
        m.act(Action::ControlExperiment(false));
        assert!(
            !m.prefs.experimental_iphone_control
                && m.pending.is_none()
                && m.ctrl_msg.is_empty()
                && m.playing_pid.is_none()
        );
        assert!(m.snap.enabled && m.snap.mirroring && m.snap.drop_enabled && m.clip.running);
        m.act(Action::Approve("test".into()));
        assert!(m.control.is_none() && !m.prefs.experimental_iphone_control);
    }
    #[test]
    fn preview_guard() {
        let mut m = Model::new(true, false, false);
        for action in [
            Action::Play,
            Action::Pair,
            Action::Control,
            Action::Login,
            Action::ToggleDrop,
            Action::Share,
            Action::Prepare,
        ] {
            m.act(action)
        }
        assert!(
            m.worker.is_none() && m.receiver.is_none() && !m.clip.running && m.control.is_none()
        )
    }
}
