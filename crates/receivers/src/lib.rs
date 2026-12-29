// SPDX-License-Identifier: GPL-3.0-only
//! Windows receiver host. No external listeners or shell commands are required
//! by the host; AirPlay sockets belong to the selected, job-scoped receiver.
use std::{
    path::PathBuf,
    sync::{
        Arc, RwLock,
        mpsc::{self, SyncSender},
    },
    thread,
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lan {
    pub name: String,
    pub ip: String,
    pub index: u32,
    pub wifi: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecentDrops {
    pub folder: PathBuf,
    pub items: Vec<DropItem>,
    pub error: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DropItem {
    pub path: PathBuf,
    pub title: String,
    pub detail: String,
    pub kind: String,
}

// Deliberately not Serialize or Debug: PIN, LAN, artwork and file names stay local.
#[derive(Clone, Default)]
pub struct Snapshot {
    pub enabled: bool,
    pub ready: bool,
    pub session: bool,
    pub streaming: bool,
    pub mirroring: bool,
    pub mirror_generation: u64,
    pub source: (u32, u32),
    pub video: (u32, u32),
    pub decoded: (u32, u32),
    pub decoded_fps: u32,
    pub transport_event: &'static str,
    pub can_control: bool,
    pub resolving: bool,
    pub muted: bool,
    pub can_mute: bool,
    pub drop_installed: bool,
    pub drop_enabled: bool,
    pub drop_busy: bool,
    pub audio_only: bool,
    pub pid: u32,
    pub uxplay_pid: Option<u32>,
    pub name: String,
    pub play: String,
    pub drop_status: String,
    pub pin: String,
    pub warning: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub caption: String,
    pub position: String,
    pub volume: f32,
    pub seconds: f64,
    pub duration: f64,
    pub cover: Option<Arc<Vec<u8>>>,
    pub network: Option<Lan>,
    pub inbox: RecentDrops,
}

#[derive(Clone)]
pub enum Command {
    Start {
        name: String,
        id: String,
        audio_only: bool,
    },
    Stop,
    Mute,
    Volume(f32),
    Prev,
    PlayPause,
    Next,
    Wake,
    Standby,
    ToggleDrop,
    RefreshDrops,
    ClearWarning,
}

pub struct Receivers {
    alive: Option<Arc<()>>,
    commands: Option<SyncSender<Command>>,
    state: Arc<RwLock<Snapshot>>,
    worker: Option<thread::JoinHandle<()>>,
}
mod desk;
mod engine;
mod host;
mod inbox;
mod net;
mod radio;
mod remote;
mod track;
pub use engine::valid_name;
pub use inbox::{open_drop, present, recent_drops, reveal};
pub use net::find_network;
impl Receivers {
    /// Starts the background monitor with reception disabled. Starting the
    /// unpaired audio-only mode and changing radio state require UI consent.
    pub fn new(base: PathBuf, home: PathBuf, name: String, id: String, audio_only: bool) -> Self {
        let state = Arc::new(RwLock::new(Snapshot {
            name,
            audio_only,
            play: "已关闭".into(),
            drop_status: "检测中".into(),
            ..Default::default()
        }));
        let (tx, rx) = mpsc::sync_channel(32);
        let snapshot = state.clone();
        let alive = Arc::new(());
        let active = Arc::downgrade(&alive);
        let worker = thread::Builder::new()
            .name("wdrop-receivers".into())
            .spawn(move || host::run(base, home, id, rx, snapshot, active))
            .ok();
        if worker.is_none() {
            state.write().unwrap().warning = "接收线程创建失败。".into();
        }
        Self {
            alive: Some(alive),
            commands: Some(tx),
            state,
            worker,
        }
    }
    pub fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .as_ref()
            .ok_or("接收器已关闭。")?
            .try_send(command)
            .map_err(|e| match e {
                mpsc::TrySendError::Full(_) => "接收器忙，请稍后重试。".into(),
                mpsc::TrySendError::Disconnected(_) => "接收进程已退出。".into(),
            })
    }
    pub fn snapshot(&self) -> Snapshot {
        self.state.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
impl Drop for Receivers {
    fn drop(&mut self) {
        self.alive.take();
        self.commands.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
