// SPDX-License-Identifier: GPL-3.0-only
//! Optional, host-initiated telemetry over private stdio only. The state is
//! allow-listed: no PIN, peer addresses, covers, clipboard or file information.
use crate::{
    Snapshot,
    engine::{Managed, read_lines},
    present,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn export(s: &Snapshot, online: bool) -> Value {
    json!({
        "epoch":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs(),
        "device":s.name,"play":if online{&s.play}else{"已退出"},
        "mode":if s.audio_only{"仅音频"}else{"音频与镜像"},
        "drop":s.drop_status,"online":online,"enabled":online&&s.enabled,
        "session":s.session,"muted":s.muted,"canControl":s.can_control&&s.session,
        "title":if s.session{&s.title}else{""},
        "artist":if s.session{&s.caption}else{""},
        "position":if s.session{&s.position}else{""}
    })
}
struct Settings {
    path: PathBuf,
    widget: String,
}
impl Settings {
    fn parse(data: &Value) -> Option<Self> {
        let path = PathBuf::from(data["DeskBox"].as_str()?);
        if !path.is_absolute() || !path.file_name()?.eq_ignore_ascii_case("DeskBox.exe") {
            return None;
        }
        let widget = data["WidgetId"].as_str()?;
        if widget.len() != 36
            || !widget.bytes().enumerate().all(|(i, c)| {
                if matches!(i, 8 | 13 | 18 | 23) {
                    c == b'-'
                } else {
                    c.is_ascii_hexdigit()
                }
            })
        {
            return None;
        }
        Some(Self {
            path,
            widget: widget.into(),
        })
    }
    fn load(base: &Path) -> Option<Self> {
        let config = base.join("DeskBox.local.json");
        if !config.is_file() || fs::metadata(&config).ok()?.len() > 16 * 1024 {
            return None;
        }
        let raw = fs::read(config).ok()?;
        let data =
            serde_json::from_slice(raw.strip_prefix(&[239, 187, 191]).unwrap_or(&raw)).ok()?;
        let settings = Self::parse(&data)?;
        present(&settings.path).then_some(settings)
    }
}

struct Server {
    proc: Managed,
    lines: Receiver<String>,
    seq: u32,
}
impl Server {
    fn start(config: &Settings, deadline: Instant) -> Option<Self> {
        let mut cmd = Command::new(&config.path);
        cmd.arg("--mcp")
            .current_dir(config.path.parent()?)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut proc = Managed::start(&mut cmd).ok()?;
        let lines = read_lines(proc.child.stdout.take()?, 1024 * 1024, false);
        let mut server = Self {
            proc,
            lines,
            seq: 0,
        };
        server.call(
            "initialize",
            json!({"protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"wdrop","version":env!("CARGO_PKG_VERSION")}}),
            deadline,
        )?;
        server.write(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))?;
        Some(server)
    }
    fn write(&mut self, msg: Value) -> Option<()> {
        let stdin = self.proc.child.stdin.as_mut()?;
        let mut line = serde_json::to_vec(&msg).ok()?;
        line.push(b'\n');
        stdin.write_all(&line).ok()?;
        stdin.flush().ok()
    }
    fn call(&mut self, method: &str, params: Value, deadline: Instant) -> Option<Value> {
        self.seq = self.seq.wrapping_add(1);
        self.write(json!({"jsonrpc":"2.0","id":self.seq,"method":method,"params":params}))?;
        loop {
            let line = self
                .lines
                .recv_timeout(deadline.checked_duration_since(Instant::now())?)
                .ok()?;
            let mut doc: Value = serde_json::from_str(line.trim_start_matches('\u{feff}')).ok()?;
            if doc["id"] != self.seq {
                continue;
            }
            if !doc["error"].is_null() {
                return None;
            }
            return doc.get_mut("result").map(Value::take);
        }
    }
    fn push(&mut self, settings: &Settings, state: Value, deadline: Instant) -> Option<()> {
        let result = self.call(
            "tools/call",
            json!({"name":"deskbox_push_widget_data",
            "arguments":{"widgetId":settings.widget,"state":state}}),
            deadline,
        )?;
        pushed(&result).then_some(())
    }
}
fn pushed(result: &Value) -> bool {
    result["isError"] != true
        && result["content"][0]["text"]
            .as_str()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .is_some_and(|d| d["pushed"] == true)
}

pub(crate) struct Desk {
    wake: SyncSender<()>,
    pending: Arc<Mutex<Option<Value>>>,
    done: Receiver<()>,
    last: Instant,
}
impl Desk {
    pub fn new(base: &Path) -> Option<Self> {
        let config = Settings::load(base)?;
        let (wake, rx) = mpsc::sync_channel(1);
        let (done_tx, done) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(None::<Value>));
        let slot = pending.clone();
        thread::spawn(move || {
            let mut bridge = None;
            let mut next = Instant::now();
            while rx.recv().is_ok() {
                let Some(state) = slot.lock().unwrap().take() else {
                    continue;
                };
                let closing = state["online"] == false;
                if Instant::now() >= next {
                    let deadline = Instant::now() + Duration::from_secs(5);
                    if bridge.is_none() {
                        bridge = Server::start(&config, deadline);
                    }
                    if bridge
                        .as_mut()
                        .and_then(|b| b.push(&config, state, deadline))
                        .is_none()
                    {
                        bridge = None;
                        next = Instant::now() + Duration::from_secs(6);
                    }
                }
                if closing {
                    break;
                }
            }
            drop(bridge);
            let _ = done_tx.send(());
        });
        Some(Self {
            wake,
            pending,
            done,
            last: Instant::now() - Duration::from_secs(5),
        })
    }
    pub fn publish(&mut self, s: &Snapshot, force: bool, online: bool) {
        if online && !force && self.last.elapsed() < Duration::from_secs(4) {
            return;
        }
        self.last = Instant::now();
        *self.pending.lock().unwrap() = Some(export(s, online));
        let _ = self.wake.try_send(());
        if !online {
            let _ = self.done.recv_timeout(Duration::from_millis(750));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn export_is_explicit_and_contains_no_local_secrets() {
        let s = Snapshot {
            session: true,
            pin: "test-only".into(),
            title: "test-song".into(),
            warning: "test-only".into(),
            pid: 76543,
            cover: Some(Arc::new(vec![1, 2])),
            ..Default::default()
        };
        let data = export(&s, true);
        assert_eq!(data.as_object().unwrap().len(), 13);
        assert_eq!(data["title"], "test-song");
        assert!(!data.to_string().contains("test-only"));
        assert!(data["pid"].is_null() && data["cover"].is_null());
        assert_eq!(export(&s, false)["play"], "已退出");
    }
    #[test]
    fn validate_result_body_before_accepting_push() {
        let mut ok = json!({"content":[{"text":"{\"pushed\":true}"}]});
        assert!(pushed(&ok));
        ok["isError"] = json!(true);
        assert!(!pushed(&ok));
        assert!(!pushed(&json!({"content":[{"text":"{\"pushed\":false}"}]})));
    }
    #[test]
    fn settings_scope() {
        let mut cfg = json!({"DeskBox":"C:\\test\\DeskBox.exe","WidgetId":"11111111-2222-3333-4444-555555555555"});
        assert!(Settings::parse(&cfg).is_some());
        cfg["DeskBox"] = json!("C:\\test\\other.exe");
        assert!(Settings::parse(&cfg).is_none());
        cfg["DeskBox"] = json!("DeskBox.exe");
        assert!(Settings::parse(&cfg).is_none());
    }
}
