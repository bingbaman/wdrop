// SPDX-License-Identifier: GPL-3.0-only
#[path = "mirror_window.rs"]
mod mirror_window;

use crate::{
    Command, RecentDrops, Snapshot,
    engine::Engine,
    net, radio,
    remote::{self, Remote},
    track::Track,
};
use std::{
    path::PathBuf,
    sync::{
        Arc, RwLock,
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};

fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx
}
fn poll<T>(rx: &mut Option<Receiver<T>>) -> Option<T> {
    match rx.as_ref()?.try_recv() {
        Ok(v) => {
            rx.take();
            Some(v)
        }
        Err(TryRecvError::Disconnected) => {
            rx.take();
            None
        }
        Err(TryRecvError::Empty) => None,
    }
}

#[derive(Default)]
struct Controls {
    remote: Option<Remote>,
    pending: Option<String>,
    attempts: u8,
    retry: Option<Instant>,
    resolving: Option<Receiver<Option<Remote>>>,
    sending: Option<Receiver<Option<()>>>,
}
impl Controls {
    fn tick(&mut self, s: &mut Snapshot, now: Instant) {
        if let Some(found) = poll(&mut self.resolving) {
            self.remote = found;
            self.retry = Some(now + Duration::from_secs(4));
            if self.remote.is_some() || self.attempts >= 3 {
                self.pending = None;
            }
        }
        if let Some(None) = poll(&mut self.sending) {
            s.warning = "手机未响应，请在手机上操作。".into();
        }
        if self.remote.is_none()
            && self.resolving.is_none()
            && s.session
            && self.attempts < 3
            && self.retry.is_none_or(|t| now >= t)
            && let Some(lan) = s.network.clone()
            && let Some(line) = self.pending.clone()
        {
            let (pid, audio) = (s.pid, s.audio_only);
            self.attempts += 1;
            self.resolving = Some(spawn(move || Remote::find(line, lan, pid, audio)));
        }
        s.can_control = s.session && self.remote.is_some();
        s.resolving = self.resolving.is_some();
    }
}

struct Host {
    active: std::sync::Weak<()>,
    base: PathBuf,
    home: PathBuf,
    id: String,
    s: Snapshot,
    engine: Option<Engine>,
    track: Track,
    mirror: mirror_window::Mirror,
    controls: Controls,
    network_at: Instant,
    volume_at: Instant,
    started: Instant,
    radio_at: Instant,
    drop_query: Option<Receiver<(bool, String, String)>>,
    inbox_query: Option<Receiver<RecentDrops>>,
}
impl Host {
    fn stop(&mut self, warning: &str) {
        self.engine.take();
        self.track.reset(&mut self.s);
        self.mirror = mirror_window::Mirror::default();
        self.controls = Controls::default();
        self.s.pid = 0;
        self.s.uxplay_pid = None;
        self.s.enabled = false;
        self.s.ready = false;
        self.s.warning = warning.into();
    }
    fn audio(&mut self, volume: Option<f32>, mute: bool) {
        if !self.s.session || self.engine.is_none() {
            return;
        }
        let found = net::session(self.s.pid, volume, mute);
        self.s.can_mute = found.is_some();
        (self.s.volume, self.s.muted) = found.unwrap_or_default();
        if found.is_none() && (mute || volume.is_some()) {
            self.s.warning = "还没有可用的音频会话。".into();
        }
    }
    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::Start {
                name,
                id,
                audio_only,
            } => {
                if self.engine.is_some() {
                    return;
                }
                self.s.network = net::find_network();
                let Some(lan) = self.s.network.clone() else {
                    self.stop("未检测到专用局域网。");
                    return;
                };
                let name = name.trim();
                if !id.is_empty() {
                    self.id = id;
                }
                match Engine::start(&self.base, &self.home, name, &self.id, audio_only, lan) {
                    Ok(engine) => {
                        self.s.pid = engine.proc.child.id();
                        self.s.uxplay_pid = (!audio_only).then_some(self.s.pid);
                        self.s.name = name.into();
                        self.s.audio_only = audio_only;
                        self.s.enabled = true;
                        self.engine = Some(engine);
                        self.started = Instant::now();
                        self.s.warning.clear();
                    }
                    Err(e) => self.stop(&e),
                }
            }
            Command::Stop => self.stop(""),
            Command::ClearWarning => self.s.warning.clear(),
            Command::Mute => self.audio(None, true),
            Command::Volume(v) => self.audio(Some(v), false),
            Command::PlayPause | Command::Prev | Command::Next => {
                if self.s.session
                    && self.controls.sending.is_none()
                    && let Some(remote) = self.controls.remote.clone()
                {
                    self.controls.sending = Some(spawn(move || remote.send(cmd)));
                }
            }
            Command::RefreshDrops => {
                if self.inbox_query.is_none() {
                    self.inbox_query = Some(spawn(crate::recent_drops));
                }
            }
            Command::Wake | Command::Standby | Command::ToggleDrop => {
                if self.s.drop_busy {
                    return;
                }
                let wake = match cmd {
                    Command::Wake => true,
                    Command::Standby => false,
                    _ if self.s.drop_status == "按需待机" => true,
                    _ if self.s.drop_enabled => false,
                    _ => {
                        self.s.warning = "请检查投送客户端和网卡的按需模式。".into();
                        return;
                    }
                };
                self.s.drop_busy = true;
                self.s.drop_status = if wake { "正在唤醒" } else { "正在归还" }.into();
                let active = self.active.clone();
                self.drop_query = Some(spawn(move || radio::query(Some(wake), active)));
            }
        }
    }
    fn poll(&mut self, now: Instant) {
        if now >= self.network_at {
            self.network_at = now + Duration::from_secs(4);
            self.s.network = net::find_network();
            if self
                .engine
                .as_ref()
                .is_some_and(|e| self.s.network.as_ref() != Some(&e.network))
            {
                self.stop("网络已改变，接收已停止。确认当前网络后再开启。");
            }
        }
        if let Some((installed, status, warning)) = poll(&mut self.drop_query) {
            self.s.drop_busy = false;
            self.s.drop_installed = installed;
            self.s.drop_enabled = status == "无线电已开启";
            self.s.drop_status = status;
            if warning.is_empty()
                && self.s.drop_enabled
                && self.s.warning == "网卡未切换到目标状态，请检查投送客户端。"
            {
                self.s.warning.clear();
            }
            if !warning.is_empty() {
                self.s.warning = warning;
            }
            self.radio_at = now + Duration::from_secs(4);
        }
        if now >= self.radio_at && self.drop_query.is_none() {
            let active = self.active.clone();
            self.drop_query = Some(spawn(move || radio::query(None, active)));
        }
        if let Some(items) = poll(&mut self.inbox_query) {
            self.s.inbox = items;
        }
        if let Some(engine) = self.engine.as_mut() {
            for frame in engine.lines.try_iter().take(16) {
                if self.s.uxplay_pid == Some(engine.proc.child.id()) {
                    self.mirror.frame(&frame, now);
                }
                if frame == "HUA_END" {
                    self.controls = Controls::default();
                }
                if remote::parse(&frame).is_some() {
                    if self.controls.remote.is_none() && self.controls.attempts < 3 {
                        self.controls.pending = Some(frame);
                    }
                    continue;
                }
                self.track.handle(&frame, &mut self.s, now);
            }
            if self.s.uxplay_pid == Some(engine.proc.child.id()) {
                self.mirror.tick(&engine.proc.child, now);
            }
            match engine.proc.child.try_wait() {
                Ok(Some(exit)) if exit.code() == Some(21) => {
                    self.stop("接收端口被占用，请关闭其他接收器后重试。")
                }
                Ok(Some(_)) | Err(_) => self.stop("接收器已退出，请检查 Bonjour、扬声器和端口。"),
                Ok(None)
                    if !self.s.ready
                        && now.duration_since(self.started) > Duration::from_secs(14) =>
                {
                    self.stop("启动超时，接收器已停止。")
                }
                _ => {}
            }
        }
        self.track.tick(&mut self.s, now);
        self.controls.tick(&mut self.s, now);
        if self.s.session && now >= self.volume_at {
            self.volume_at = now + Duration::from_millis(1100);
            self.audio(None, false);
        }
    }
}

pub(crate) fn run(
    base: PathBuf,
    home: PathBuf,
    id: String,
    commands: Receiver<Command>,
    snapshot: Arc<RwLock<Snapshot>>,
    active: std::sync::Weak<()>,
) {
    let init = Instant::now();
    let mut desk = None;
    let mut check_desk = init;
    let mut host = Host {
        base,
        home,
        id,
        active,
        s: snapshot.read().unwrap().clone(),
        engine: None,
        controls: Default::default(),
        track: Default::default(),
        mirror: Default::default(),
        network_at: init,
        radio_at: init,
        volume_at: init,
        started: init,
        drop_query: None,
        inbox_query: None,
    };
    while host.active.strong_count() > 0 {
        host.poll(Instant::now());
        // The first-run wizard may finish migrating DeskBox after the host starts.
        if desk.is_none() && Instant::now() >= check_desk {
            desk = crate::desk::Desk::new(&host.base);
            check_desk = Instant::now() + Duration::from_secs(4);
        }
        let mut previous = snapshot.write().unwrap_or_else(|e| e.into_inner());
        let changed = host.s.play != previous.play
            || host.s.title != previous.title
            || host.s.can_control != previous.can_control
            || host.s.muted != previous.muted
            || host.s.drop_status != previous.drop_status;
        *previous = host.s.clone();
        drop(previous);
        if let Some(sink) = &mut desk {
            sink.publish(&host.s, changed, true);
        }
        let timeout = if host.engine.is_some() { 100 } else { 350 };
        match commands.recv_timeout(Duration::from_millis(timeout)) {
            Ok(cmd) if host.active.strong_count() > 0 => host.command(cmd),
            Ok(_) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    host.stop("");
    if let Some(sink) = &mut desk {
        sink.publish(&host.s, true, false);
    }
}
