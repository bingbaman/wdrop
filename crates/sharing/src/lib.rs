// SPDX-License-Identifier: GPL-3.0-only
//! Blocking adapter for the native wdrop-sync child. Call from outside the UI loop.
mod api;
mod clips;
mod engine;
mod pair;
mod windows;
use api::{Api, Service};
pub use clips::{ClipPayload, ClipSummary};
use engine::{Engine, VERSION};
pub use pair::{Candidate, PairSession};
use serde_json::Value;
use std::{
    fs::File,
    io::Read,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{Process, Signals};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use zeroize::Zeroizing;

type Result<T> = std::result::Result<T, String>;
const CONFIG: &str = "Data/appConfig.json";
const PEER: &str = "peer.local.json";
const PENDING: &str = "wizard.pending.json";
const INVALID: &str = "同步配置异常，已停止";
const MISMATCH: &str = "请核对配对设备";
const OFF: &str = "已关闭";
const TIMEOUT: &str = "同步服务启动超时";

#[derive(Clone, Debug)]
pub struct ClipStatus {
    pub running: bool,
    pub connected: bool,
    pub message: String,
}
fn status(running: bool, connected: bool, message: &str) -> ClipStatus {
    ClipStatus {
        running,
        connected,
        message: message.into(),
    }
}
fn read_json(path: &Path) -> Result<Value> {
    let mut bytes = Zeroizing::new(Vec::new());
    File::open(path)
        .map_err(|_| INVALID)?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > 1024 * 1024 {
        return Err(INVALID.into());
    }
    serde_json::from_slice(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes))
        .map_err(|_| INVALID.into())
}
fn field<'a>(obj: &'a Value, k: &str) -> &'a str {
    obj[k].as_str().unwrap_or("")
}
fn valid_id(id: &str) -> bool {
    !id.trim().is_empty() && id.len() <= 128 && !id.chars().any(char::is_control)
}
fn peer(root: &Path) -> Result<Value> {
    let v = read_json(&root.join(PEER))?;
    if !valid_id(field(&v, "peerId")) {
        return Err(INVALID.into());
    }
    Ok(v)
}
fn config(v: &Value, pairing: bool) -> Result<()> {
    if !v.is_object()
        || v.get("port").is_some_and(|p| p != 13129)
        || ["enableAutoStartUp", "enableMcpServer"]
            .into_iter()
            .any(|k| v.get(k).is_some_and(|x| x != false))
        || v.get("enableEncryptSync").is_some_and(|x| x != true)
        || pairing
            && (v["enableEncryptSync"] != true
                || v["enablePasteboardListening"] != false
                || v["enableMcpServer"] != false
                || v["enableAutoStartUp"] != false
                || v["enableSkipPreLaunchPasteboardContent"] != true)
    {
        return Err(INVALID.into());
    }
    Ok(())
}
fn checked_status(api: &dyn Service, pairing: bool) -> Result<Value> {
    let s = api.call("status", None)?;
    if s["port"] != 13129
        || s["apiVersion"] != 3
        || !s["pasteboardListening"].is_boolean()
        || (pairing && s["pasteboardListening"] != false)
    {
        return Err(INVALID.into());
    }
    Ok(s)
}
fn only<'a>(devices: &'a Value, id: &str) -> Result<&'a Value> {
    let peers = devices.as_array().ok_or(MISMATCH)?;
    if peers.len() != 1
        || peers[0]["platform"] != "Macos"
        || peers[0]["appInstanceId"] != id
        || !valid_id(id)
        || peers[0]["connectState"].as_i64().is_none_or(|s| s == 4)
    {
        return Err(MISMATCH.into());
    }
    Ok(&peers[0])
}
fn health(s: &Value, devices: &Value, id: &str) -> ClipStatus {
    let Ok(peer) = only(devices, id) else {
        return status(true, false, MISMATCH);
    };
    if s["pasteboardListening"] != true {
        return status(true, false, "监听已暂停");
    }
    if peer["connectState"] != 0 {
        return status(true, false, "等待 Mac");
    }
    if peer["allowSend"] != true || peer["allowReceive"] != true {
        return status(true, false, "双向同步未开启");
    }
    status(true, true, "Mac 已连接")
}
#[derive(Clone)]
pub struct Sharing {
    root: PathBuf,
    exe: PathBuf,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Purpose {
    Run,
    Pair,
    Probe,
}
impl Purpose {
    fn arg(self) -> &'static str {
        match self {
            Self::Run => "--run",
            Self::Pair => "--pair",
            Self::Probe => "--probe",
        }
    }
    fn expired(self, elapsed: Duration) -> bool {
        match self {
            Self::Run => false,
            Self::Pair => elapsed >= Duration::from_secs(300),
            // A temporary lookup must also expire if the GUI is interrupted.
            Self::Probe => elapsed >= Duration::from_secs(30),
        }
    }
}

fn read_address(api: &dyn Service, id: &str) -> Result<String> {
    for _ in 0..12 {
        let devices = api.call("devices", None)?;
        let v = only(&devices, id)?;
        let address = field(v, "connectHostAddress");
        if pair::private_ip(address) {
            return Ok(address.into());
        }
        sleep(Duration::from_millis(400));
    }
    Err("暂未取得 Mac 的局域网地址".into())
}

fn resolve_address<S: Service>(
    prior: &Value,
    running: Option<S>,
    consent: impl FnOnce() -> Result<()>,
    launch: impl FnOnce() -> Result<S>,
) -> Result<String> {
    let id = field(prior, "peerId");
    if !valid_id(id) {
        return Err(INVALID.into());
    }
    if let Some(api) = running {
        return read_address(&api, id);
    }
    let addr = field(prior, "peerAddress");
    if pair::private_ip(addr) {
        return Ok(addr.into());
    }
    // Only the explicit authorization path can reach the launcher. A fresh
    // probe has a unique child PID. We never stop a previously running worker.
    consent()?;
    let temporary = launch()?;
    let result = read_address(&temporary, id);
    temporary.stop()?;
    result
}
impl Sharing {
    pub fn root() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("HUA/Link/CrossPaste"))
            .unwrap_or_default()
    }
    pub fn new(app_dir: &Path) -> Self {
        Self {
            root: Self::root(),
            exe: app_dir.join("Sync/wdrop-sync.exe"),
        }
    }
    pub fn linked(&self) -> bool {
        self.root.is_absolute() && self.root.join(PEER).is_file()
    }
    fn valid(&self) -> Result<()> {
        if !self.root.is_absolute() || !self.exe.is_absolute() {
            return Err(INVALID.into());
        }
        Ok(())
    }
    fn service(&self) -> Result<Api> {
        self.valid()?;
        Api::load(&self.root, &self.exe, None)
    }
    fn launch(&self, purpose: Purpose) -> Result<Api> {
        self.valid()?;
        let dir = self.root.join(VERSION).join("bin");
        if !dir.join("crosspaste_ffi.dll").is_file() || !self.exe.is_file() {
            return Err("缺少同步组件".into());
        }
        let mut child = Command::new(&self.exe)
            .arg(purpose.arg())
            .current_dir(dir)
            .env("CROSSPASTE_USER_DATA_DIR", self.root.join("Data"))
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "无法启动同步组件")?;
        for _ in 0..65 {
            if child.try_wait().map_err(|_| TIMEOUT)?.is_some() {
                return Err("同步组件退出，请核对版本、配置和其他实例".into());
            }
            if let Ok(api) = Api::load(&self.root, &self.exe, Some(child.id())) {
                if let Err(err) = checked_status(&api, purpose == Purpose::Pair) {
                    api.stop()?;
                    return Err(err);
                }
                return Ok(api);
            }
            sleep(Duration::from_millis(200));
        }
        if let Ok(p) = Process::open(child.id(), &self.exe) {
            p.stop()?;
        }
        Err(TIMEOUT.into())
    }
    /// Resolve from existing records or an active owned process only.
    pub fn existing_peer_address(&self) -> Result<String> {
        self.existing_peer_address_with_consent(|| {
            Err("旧配对缺少地址，请先确认临时启动同步服务".into())
        })
    }
    /// consent must explicitly authorize the temporary CrossPaste engine,
    /// including clipboard monitoring and synchronization, before startup.
    pub fn existing_peer_address_with_consent(
        &self,
        consent: impl FnOnce() -> Result<()>,
    ) -> Result<String> {
        self.valid()?;
        let prior = peer(&self.root)?;
        resolve_address(&prior, self.service().ok(), consent, || {
            self.launch(Purpose::Probe)
        })
    }
    pub fn check(&self, change: Option<bool>) -> Result<ClipStatus> {
        self.valid()?;
        let active = self.service().ok();
        if change == Some(false) {
            if let Some(api) = active {
                api.stop()?;
            }
            return Ok(status(false, false, OFF));
        }
        if !self.linked() {
            return Ok(status(
                false,
                false,
                if active.is_some() {
                    "正在配对"
                } else {
                    "尚未配置中转"
                },
            ));
        }
        let allowed = peer(&self.root)?;
        let api = match active {
            Some(api) => api,
            None if change == Some(true) => self.launch(Purpose::Run)?,
            None => return Ok(status(false, false, OFF)),
        };
        Ok(health(
            &checked_status(&api, false)?,
            &api.call("devices", None)?,
            field(&allowed, "peerId"),
        ))
    }
    pub fn begin_pair(&self) -> Result<PairSession> {
        self.valid()?;
        if self.service().is_ok() {
            return Err("已有同步服务在运行".into());
        }
        pair::initialize(&self.root)?;
        let api = self.launch(Purpose::Pair)?;
        Ok(PairSession::new(self.root.clone(), Box::new(api)))
    }
}

// This entry is invoked only in the separate wdrop-sync executable.
#[doc(hidden)]
pub fn worker(mode: &str) -> Result<()> {
    let root = Sharing::root();
    if !root.is_absolute() {
        return Err(INVALID.into());
    }
    let purpose = match mode {
        "--stop" => return Signals::signal(),
        "--verify" => return Engine::verified(&root).map(drop),
        "--pair" => Purpose::Pair,
        "--run" => Purpose::Run,
        "--probe" => Purpose::Probe,
        _ => return Err(INVALID.into()),
    };
    let pairing = purpose == Purpose::Pair;
    let signals = Signals::new()?;
    let allowed = if pairing {
        if root.join(PEER).try_exists().map_err(|_| INVALID)? || !root.join(PENDING).is_file() {
            return Err(INVALID.into());
        }
        None
    } else {
        Some(peer(&root)?)
    };
    config(&read_json(&root.join(CONFIG))?, pairing)?;
    let data = root.join("Data");
    if std::env::var_os("CROSSPASTE_USER_DATA_DIR").as_deref() != Some(data.as_os_str()) {
        return Err(INVALID.into());
    }
    let exe = std::env::current_exe().map_err(|_| INVALID)?;
    let engine = Engine::verified(&root)?;
    let host = engine.open()?;
    let start = Instant::now();
    let mut failures = 0;
    loop {
        if signals.signaled(if failures > 0 { 450 } else { 250 }) {
            break;
        }
        if purpose.expired(start.elapsed()) {
            break;
        }
        if !host.running()? {
            return Err("同步服务已退出".into());
        }
        let state = Api::load(&root, &exe, Some(std::process::id())).and_then(|api| {
            checked_status(&api, pairing)?;
            api.call("devices", None)
        });
        match state {
            Ok(devices) => {
                if let Some(p) = &allowed {
                    only(&devices, field(p, "peerId"))?;
                } else {
                    pair::trusted(&devices)?;
                }
                failures = 0;
            }
            Err(e) if e == INVALID || failures >= 8 => return Err(e),
            Err(_) => {
                failures += 1;
                continue;
            }
        }
        if signals.signaled(if purpose == Purpose::Probe { 750 } else { 7750 }) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
