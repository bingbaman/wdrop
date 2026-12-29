// SPDX-License-Identifier: GPL-3.0-only
use crate::{
    CONFIG, INVALID, MISMATCH, PEER, PENDING, Result, api::Service, config, field, read_json,
    valid_id, windows::replace,
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::Write,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Candidate {
    pub id: String,
    pub name: String,
}
fn candidate(row: &Value) -> Result<Candidate> {
    let id = field(row, "appInstanceId");
    if row["platform"] != "Macos" || !valid_id(id) {
        return Err(MISMATCH.into());
    }
    let name: String = field(row, "deviceName")
        .chars()
        .filter(|ch| !ch.is_control())
        .take(52)
        .collect();
    Ok(Candidate {
        id: id.into(),
        name: if name.trim().is_empty() {
            "Mac".into()
        } else {
            name
        },
    })
}
pub(crate) fn private_ip(address: &str) -> bool {
    address
        .parse::<Ipv4Addr>()
        .is_ok_and(|ip| ip.is_private() && ip.to_string() == address)
}
fn nearby(list: &Value) -> Result<Vec<Candidate>> {
    let mut seen = HashSet::new();
    Ok(list
        .as_array()
        .ok_or(MISMATCH)?
        .iter()
        .filter(|v| v["credentialType"] == "V3_PIN")
        .filter_map(|v| candidate(v).ok())
        .filter(|c| seen.insert(c.id.clone()))
        .collect())
}
pub(crate) fn trusted(list: &Value) -> Result<Option<(Candidate, String)>> {
    let mut matched = None;
    for v in list.as_array().ok_or(MISMATCH)? {
        let state = v["connectState"].as_i64().ok_or(MISMATCH)?;
        if state == 4 {
            continue;
        }
        if matched.is_some() {
            return Err(MISMATCH.into());
        }
        let device = candidate(v)?;
        if v["allowSend"] != true || v["allowReceive"] != true {
            return Err("请先在 Mac 上允许双向同步".into());
        }
        matched = Some((device, field(v, "connectHostAddress").into()));
    }
    Ok(matched)
}
fn write_new(path: &Path, v: &Value) -> Result<()> {
    let mut file = File::create_new(path).map_err(|_| "已有配置，未覆盖")?;
    let data = serde_json::to_vec(v).map_err(|_| INVALID)?;
    file.write_all(&data)
        .and_then(|_| file.sync_all())
        .map_err(|_| "同步配置写入失败".into())
}
pub(crate) fn initialize(root: &Path) -> Result<()> {
    if root.join(PEER).try_exists().map_err(|_| INVALID)? {
        return Err("已有配对，保留原设备和历史".into());
    }
    let data = root.join("Data");
    let pending = root.join(PENDING);
    if !pending.try_exists().map_err(|_| INVALID)? {
        if data.try_exists().map_err(|_| INVALID)?
            && fs::read_dir(&data).map_err(|_| INVALID)?.next().is_some()
        {
            return Err("存在旧的同步资料，已停止自动配对".into());
        }
        fs::create_dir_all(root).map_err(|_| INVALID)?;
        write_new(&pending, &json!({}))?;
    }
    fs::create_dir_all(&data).map_err(|_| INVALID)?;
    let path = root.join(CONFIG);
    if !path.try_exists().map_err(|_| INVALID)? {
        write_new(
            &path,
            &json!({
              "language":"zh","port":13129,"enableMcpServer":false,"enableAutoStartUp":false,
              "autoDownloadUpdate":false,"enableSoundEffect":false,"enableUrlPreview":false,"enableDiscovery":true,
              "enableAutoPastePull":false,"enableRemoteShowPairingCode":false,"enableEncryptSync":true,
              "enablePasteboardListening":false,"enableSkipPreLaunchPasteboardContent":true
            }),
        )?;
    }
    config(&read_json(&path)?, true)
}

fn commit(root: &Path, device: &Candidate, address: &str) -> Result<()> {
    if !valid_id(&device.id) || !private_ip(address) {
        return Err(MISMATCH.into());
    }
    let path = root.join(CONFIG);
    let paired = root.join(PEER);
    if paired.try_exists().map_err(|_| INVALID)? {
        return Err("已有配对，未覆盖".into());
    }
    let mut cfg = read_json(&path)?;
    config(&cfg, true)?;
    cfg["enablePasteboardListening"] = true.into();
    cfg["enableEncryptSync"] = true.into();
    cfg["enableMcpServer"] = false.into();
    cfg["enableAutoStartUp"] = false.into();
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| INVALID)?
        .as_nanos();
    let old = root.join(format!("{CONFIG}.{id}.bak"));
    let next = root.join(format!("{CONFIG}.{id}.new"));
    let proposed = root.join(format!("{PEER}.{id}.new"));
    write_new(&next, &cfg)?;
    write_new(
        &proposed,
        &json!({"peerId":device.id,"peerAddress":address}),
    )?;
    replace(&path, &next, Some(&old))?;
    // hard_link is an atomic create-if-absent on the same local volume. A
    // concurrent enrollment must never be replaced by std::fs::rename.
    if fs::hard_link(&proposed, &paired).is_err() {
        replace(&path, &old, None)?;
        return Err("配对记录写入失败，已恢复原配置".into());
    }
    let _ = fs::remove_file(&proposed);
    Ok(())
}

pub struct PairSession {
    root: PathBuf,
    api: Box<dyn Service>,
    pending: Option<Zeroizing<String>>,
    found: Vec<Candidate>,
    selected: Option<String>,
    confirmed: bool,
    stopped: bool,
}
impl PairSession {
    pub(crate) fn new(root: PathBuf, api: Box<dyn Service>) -> Self {
        Self {
            root,
            api,
            pending: None,
            found: vec![],
            selected: None,
            confirmed: false,
            stopped: false,
        }
    }
    fn call(&self, path: &str, body: Option<&[u8]>) -> Result<Value> {
        if self.stopped {
            return Err("配对窗口已过期，请重新搜索".into());
        }
        self.api.call(path, body)
    }
    fn cancel(&mut self) {
        if let Some(id) = self.pending.take() {
            let body =
                Zeroizing::new(serde_json::to_vec(&json!({"sessionId":&*id})).unwrap_or_default());
            let _ = self.call("pair/cancel", Some(&body));
        }
    }
    pub fn resume(&mut self) -> Result<Option<Candidate>> {
        self.cancel();
        let device = trusted(&self.call("devices", None)?)?.map(|p| p.0);
        self.selected = device.as_ref().map(|d| d.id.clone());
        self.confirmed = device.is_some();
        Ok(device)
    }
    pub fn search(&mut self) -> Result<Vec<Candidate>> {
        self.cancel();
        self.selected = None;
        self.confirmed = false;
        self.found.clear();
        self.found = nearby(&self.call("pair/nearby?refresh=true", None)?)?;
        Ok(self.found.clone())
    }
    pub fn initiate(&mut self, device: &Candidate) -> Result<()> {
        self.cancel();
        self.confirmed = false;
        self.selected = None;
        if !self.found.contains(device) {
            return Err("请重新选择附近的 Mac".into());
        }
        let body = serde_json::to_vec(&json!({"appInstanceId":device.id})).map_err(|_| INVALID)?;
        let mut response = self.call("pair/initiate", Some(&body))?;
        let Value::String(id) = response["sessionId"].take() else {
            return Err(MISMATCH.into());
        };
        if !valid_id(&id)
            || response["appInstanceId"] != device.id
            || response["credentialType"] != "V3_PIN"
        {
            return Err(MISMATCH.into());
        }
        self.selected = Some(device.id.clone());
        self.pending = Some(Zeroizing::new(id));
        Ok(())
    }
    pub fn submit(&mut self, pin: &str) -> Result<()> {
        const EXPIRED: &str = "配对已过期，请重新搜索";
        let id = self.pending.as_deref().ok_or(EXPIRED)?;
        if pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()) {
            return Err("请输入 Mac 显示的六位数字".into());
        }
        // Serialize just the session ID. Append the already validated ASCII PIN
        // into a zero-on-drop buffer. Neither value is ever a CLI argument.
        let mut body = Zeroizing::new(Vec::with_capacity(1024));
        body.extend_from_slice(br#"{"sessionId":"#);
        serde_json::to_writer(&mut *body, id).map_err(|_| INVALID)?;
        body.extend_from_slice(br#","code":""#);
        body.extend_from_slice(pin.as_bytes());
        body.extend_from_slice(br#""}"#);
        let result = self.call("pair/submit", Some(&body))?;
        if result["paired"] != true {
            if result["retryable"] == true {
                return Err("配对码不正确，请核对 Mac 上的数字".into());
            }
            self.pending = None;
            return Err(EXPIRED.into());
        }
        self.pending = None;
        self.confirmed = true;
        Ok(())
    }
    /// The caller must validate the current private Ethernet subnet, request
    /// restricted inbound rules for this exact address, then verify those rules.
    pub fn finish(
        &mut self,
        device: &Candidate,
        approve: impl FnOnce(&str) -> Result<()>,
    ) -> Result<()> {
        if !self.confirmed || self.selected.as_deref() != Some(&device.id) {
            return Err(MISMATCH.into());
        }
        for _ in 0..16 {
            if let Some((detected, address)) = trusted(&self.call("devices", None)?)? {
                if detected.id != device.id {
                    return Err(MISMATCH.into());
                }
                if private_ip(&address) {
                    approve(&address)?;
                    // Re-read after elevation so a different device cannot take over mid-request.
                    let verified = trusted(&self.call("devices", None)?)?.ok_or(MISMATCH)?;
                    if verified.0.id != detected.id || verified.1 != address {
                        return Err(MISMATCH.into());
                    }
                    self.api.stop()?;
                    self.stopped = true;
                    return commit(&self.root, &detected, &address);
                }
            }
            sleep(Duration::from_millis(600));
        }
        Err("请确认 Mac 已开启本地网络权限，并连接专用局域网".into())
    }
}
impl Drop for PairSession {
    fn drop(&mut self) {
        self.cancel();
        if !self.stopped {
            let _ = self.api.stop();
        }
    }
}
