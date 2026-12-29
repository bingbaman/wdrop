// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use serde_json::json;
use std::{
    cell::RefCell,
    collections::VecDeque,
    fs,
    io::Write,
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
use tempfile::{TempDir, tempdir_in};

fn sandbox() -> TempDir {
    let temp = std::env::current_exe().unwrap();
    tempdir_in(temp.parent().unwrap()).unwrap()
}
fn device() -> Value {
    json!({"appInstanceId":"approved","platform":"Macos","credentialType":"V3_PIN","deviceName":"Mac\nStudio",
 "connectState":0,"allowSend":true,"allowReceive":true,"connectHostAddress":"192.168.17.4"})
}
fn cli() -> Value {
    json!({"apiVersion":3,"pasteboardListening":false,"port":13129})
}
struct Fixture {
    replies: RefCell<VecDeque<(&'static str, Value)>>,
    stopped: Arc<AtomicBool>,
}
impl Service for Fixture {
    fn stop(&self) -> Result<()> {
        assert!(self.replies.borrow().is_empty());
        assert!(!self.stopped.swap(true, Ordering::SeqCst));
        Ok(())
    }
    fn call(&self, route: &str, body: Option<&[u8]>) -> Result<Value> {
        let (expected, response) = self.replies.borrow_mut().pop_front().unwrap();
        assert_eq!(route, expected);
        match route {
            "pair/initiate" => assert_eq!(
                serde_json::from_slice::<Value>(body.unwrap()).unwrap()["appInstanceId"],
                "approved"
            ),
            "pair/submit" | "pair/cancel" => {
                let data = serde_json::from_slice::<Value>(body.unwrap()).unwrap();
                assert!(data["sessionId"] == "s");
                if route == "pair/submit" {
                    assert!(data["code"].as_str().is_some_and(
                        |code| code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit())
                    ))
                }
            }
            _ => assert!(body.is_none()),
        }
        Ok(response)
    }
}
fn fixture(root: &Path, steps: Vec<(&'static str, Value)>) -> (PairSession, Arc<AtomicBool>) {
    pair::initialize(root).unwrap();
    let flag = Arc::new(AtomicBool::new(false));
    let mock = Fixture {
        replies: RefCell::new(steps.into()),
        stopped: flag.clone(),
    };
    (PairSession::new(root.to_owned(), Box::new(mock)), flag)
}
fn session() -> Value {
    json!({"appInstanceId":"approved","sessionId":"s","credentialType":"V3_PIN"})
}
fn address_fixture(row: Value) -> (Fixture, Arc<AtomicBool>) {
    let stopped = Arc::new(AtomicBool::new(false));
    (
        Fixture {
            replies: RefCell::new(vec![("devices", json!([row]))].into()),
            stopped: stopped.clone(),
        },
        stopped,
    )
}
#[test]
fn legacy_probe_needs_separate_consent_and_never_starts_on_denial() {
    let dir = sandbox();
    let old = json!({"peerId":"approved"});
    fs::write(dir.path().join(PEER), serde_json::to_vec(&old).unwrap()).unwrap();
    let a = Sharing {
        root: dir.path().to_owned(),
        exe: dir.path().join("missing.exe"),
    };
    assert!(a.existing_peer_address().unwrap_err().contains("临时启动"));
    assert_eq!(
        resolve_address::<Fixture>(
            &old,
            None,
            || Err("cancel".into()),
            || panic!("unauthorized start")
        )
        .unwrap_err(),
        "cancel"
    );
}
#[test]
fn existing_address_does_not_prompt_or_start() {
    let old = json!({"peerId":"approved","peerAddress":"192.168.17.4"});
    assert_eq!(
        resolve_address::<Fixture>(
            &old,
            None,
            || panic!("unexpected prompt"),
            || panic!("unexpected start")
        )
        .unwrap(),
        "192.168.17.4"
    );
}
#[test]
fn active_worker_is_not_stopped_by_probe() {
    let old = json!({"peerId":"approved"});
    for row in [device(), json!({"platform":"other"})] {
        let ok = row["platform"] == "Macos";
        let (worker, stopped) = address_fixture(row);
        let result = resolve_address(
            &old,
            Some(worker),
            || panic!("unexpected prompt"),
            || panic!("duplicate worker"),
        );
        assert_eq!(result.is_ok(), ok);
        assert!(!stopped.load(Ordering::SeqCst));
    }
}
#[test]
fn authorized_probe_stops_temporary_worker_on_success_and_error() {
    let old = json!({"peerId":"approved"});
    for row in [device(), json!({"platform":"other"})] {
        let ok = row["platform"] == "Macos";
        let (worker, stopped) = address_fixture(row);
        let approved = std::cell::Cell::new(false);
        let result = resolve_address(
            &old,
            None,
            || {
                approved.set(true);
                Ok(())
            },
            || {
                assert!(approved.get());
                Ok(worker)
            },
        );
        assert_eq!(result.is_ok(), ok);
        assert!(stopped.load(Ordering::SeqCst));
    }
}
#[test]
fn legacy_probe_expires_if_gui_goes_away() {
    assert!(!Purpose::Probe.expired(Duration::from_secs(29)));
    assert!(Purpose::Probe.expired(Duration::from_secs(30)));
    assert!(!Purpose::Pair.expired(Duration::from_secs(30)));
    assert!(!Purpose::Run.expired(Duration::from_secs(300)));
}
#[test]
fn pairing_commit_preserves_backup_and_uses_approved_mac_only() {
    let dir = sandbox();
    let mut android = device();
    android["platform"] = "Android".into();
    let mut older = device();
    older["credentialType"] = "V2_SAS".into();
    let (mut s, stopped) = fixture(
        dir.path(),
        vec![
            ("devices", json!([])),
            (
                "pair/nearby?refresh=true",
                json!([android, older, device(), device()]),
            ),
            ("pair/initiate", session()),
            ("pair/submit", json!({"paired":false,"retryable":true})),
            ("pair/submit", json!({"paired":true})),
            ("devices", json!([device()])),
            ("devices", json!([device()])),
        ],
    );
    let cfg = dir.path().join(CONFIG);
    assert_eq!(read_json(&cfg).unwrap()["enablePasteboardListening"], false);
    assert!(s.resume().unwrap().is_none());
    let choices = s.search().unwrap();
    assert_eq!(choices.len(), 1);
    let mac = choices.first().unwrap();
    assert_eq!(mac.name, "MacStudio");
    s.initiate(mac).unwrap();
    assert!(s.submit("１２３４５６").is_err());
    assert!(s.submit("2").is_err());
    assert!(s.submit("12345\n").is_err());
    assert!(s.submit(&"1".repeat(6)).is_err());
    assert!(s.finish(mac, |_| panic!("not yet approved")).is_err());
    s.submit(&"2".repeat(6)).unwrap();
    s.finish(mac, |ip| {
        assert_eq!(ip, "192.168.17.4");
        assert!(!dir.path().join(PEER).exists());
        assert_eq!(read_json(&cfg)?["enablePasteboardListening"], false);
        Ok(())
    })
    .unwrap();
    assert!(stopped.load(Ordering::SeqCst));
    assert_eq!(peer(dir.path()).unwrap()["peerId"], "approved");
    assert_eq!(read_json(&cfg).unwrap()["enablePasteboardListening"], true);
    let backup = fs::read_dir(dir.path().join("Data"))
        .unwrap()
        .flatten()
        .map(|x| x.path())
        .find(|p| p.extension().is_some_and(|ext| ext == "bak"))
        .unwrap();
    assert_eq!(
        read_json(&backup).unwrap()["enablePasteboardListening"],
        false
    );
    assert!(pair::initialize(dir.path()).is_err());
}
#[test]
fn cancel_on_drop_and_on_search() {
    let dir = sandbox();
    let (mut s, flag) = fixture(
        dir.path(),
        vec![
            ("pair/nearby?refresh=true", json!([device()])),
            ("pair/initiate", session()),
            ("pair/cancel", json!({})),
            ("pair/nearby?refresh=true", json!([device()])),
            ("pair/initiate", session()),
            ("pair/cancel", json!({})),
        ],
    );
    for _ in 0..2 {
        let m = s.search().unwrap().remove(0);
        s.initiate(&m).unwrap();
    }
    drop(s);
    assert!(flag.load(Ordering::SeqCst));
}
#[test]
fn expired_pin_invalidates_session() {
    let dir = sandbox();
    let (mut s, _) = fixture(
        dir.path(),
        vec![
            ("pair/nearby?refresh=true", json!([device()])),
            ("pair/initiate", session()),
            ("pair/submit", json!({"paired":false,"retryable":false})),
        ],
    );
    let m = s.search().unwrap().remove(0);
    s.initiate(&m).unwrap();
    for _ in 0..2 {
        assert!(s.submit(&"0".repeat(6)).is_err());
    }
}
#[test]
fn resume_after_firewall_denial_keeps_listening_off() {
    let dir = sandbox();
    let (mut s, _) = fixture(
        dir.path(),
        vec![
            ("devices", json!([device()])),
            ("devices", json!([device()])),
        ],
    );
    let mac = s.resume().unwrap().unwrap();
    assert!(s.finish(&mac, |_| Err("denied".into())).is_err());
    drop(s);
    assert!(!dir.path().join(PEER).exists());
    assert_eq!(
        read_json(&dir.path().join(CONFIG)).unwrap()["enablePasteboardListening"],
        false
    );
    let (mut retry, _) = fixture(
        dir.path(),
        vec![
            ("devices", json!([device()])),
            ("devices", json!([device()])),
            ("devices", json!([device()])),
        ],
    );
    let mac = retry.resume().unwrap().unwrap();
    retry.finish(&mac, |_| Ok(())).unwrap();
}
#[test]
fn changed_device_after_approval_fails_closed() {
    let dir = sandbox();
    let mut other = device();
    other["appInstanceId"] = "other".into();
    let (mut s, _) = fixture(
        dir.path(),
        vec![
            ("devices", json!([device()])),
            ("devices", json!([device()])),
            ("devices", json!([other])),
        ],
    );
    let mac = s.resume().unwrap().unwrap();
    assert!(s.finish(&mac, |_| Ok(())).is_err());
    assert!(!dir.path().join(PEER).exists());
}
#[test]
fn rejects_untrusted_records() {
    for k in [
        "platform",
        "appInstanceId",
        "allowSend",
        "allowReceive",
        "connectState",
    ] {
        let mut d = device();
        d[k] = Value::Null;
        assert!(pair::trusted(&json!([d])).is_err());
    }
    assert!(pair::trusted(&json!([device(), device()])).is_err());
    let mut pending = device();
    pending["connectState"] = 4.into();
    assert!(pair::trusted(&json!([pending])).unwrap().is_none());
    for bad in ["::1", "127.0.0.1", "8.8.8.8", "10.0.0.1/16", "0.0.0.0"] {
        assert!(!pair::private_ip(bad));
    }
}
#[test]
fn blocks_profile_overwrite_and_unsafe_settings() {
    let dir = sandbox();
    let data = dir.path().join("Data");
    fs::create_dir(&data).unwrap();
    fs::write(data.join("existing"), "old").unwrap();
    assert!(pair::initialize(dir.path()).is_err());
    assert!(!dir.path().join(CONFIG).exists());
    let clean = sandbox();
    pair::initialize(clean.path()).unwrap();
    let good = read_json(&clean.path().join(CONFIG)).unwrap();
    for (key, v) in [
        ("enableMcpServer", true.into()),
        ("enableAutoStartUp", true.into()),
        ("enablePasteboardListening", true.into()),
        ("enableSkipPreLaunchPasteboardContent", false.into()),
        ("enableEncryptSync", false.into()),
        ("port", 13130.into()),
    ] {
        let mut unsafe_cfg = good.clone();
        unsafe_cfg[key] = v;
        assert!(config(&unsafe_cfg, true).is_err())
    }
}
#[test]
fn health_checks_match_only_peer() {
    let mut s = cli();
    let peers = json!([device()]);
    assert!(!health(&s, &peers, "approved").connected);
    s["pasteboardListening"] = true.into();
    assert!(health(&s, &peers, "approved").connected);
    assert!(!health(&s, &peers, "other").connected);
    let mut denied = device();
    denied["allowReceive"] = false.into();
    assert!(!health(&s, &json!([denied]), "approved").connected);
}
#[test]
fn status_and_history_not_requested_before_pairing() {
    let dir = sandbox();
    let app = Sharing {
        root: dir.path().to_owned(),
        exe: dir.path().join("absent.exe"),
    };
    assert!(!app.check(None).unwrap().running);
    assert!(!app.linked());
    assert!(app.history().is_err());
    assert!(app.fetch(1, "image").is_err());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
#[test]
fn clip_previews_and_payloads_are_scoped() {
    let id = 77;
    let text = json!({"id":id,"typeName":"text","preview":"a\nb","content":"opaque","createTime":28,"size":6,"source":"c:\\fake\\example.exe"});
    let s = clips::parse(&text).unwrap();
    assert_eq!(s.message, "a b");
    assert!(s.label.starts_with("example.exe"));
    let dir = sandbox();
    assert_eq!(
        clips::decode(&text, id, "text", dir.path())
            .unwrap()
            .text
            .as_deref(),
        Some("opaque")
    );
    assert!(clips::decode(&text, id + 1, "text", dir.path()).is_err());
    assert!(clips::decode(&text, id, "image", dir.path()).is_err());
    let temp = dir.path().join("item.png");
    fs::write(&temp, b"synthetic").unwrap();
    let image = json!({"id":id,"filePaths":[temp],"typeName":"image"});
    assert_eq!(
        clips::decode(&image, id, "image", dir.path())
            .unwrap()
            .files[0],
        temp
    );
    assert!(clips::decode(&image, id, "image", &dir.path().join("other")).is_err());
    for invalid in [r"\\host\share", r"C:\x\..\file", r"C:\file:stream", "local"] {
        let item = json!({"id":id,"filePaths":[invalid],"typeName":"file"});
        assert!(clips::decode(&item, id, "file", dir.path()).is_err());
    }
}
#[test]
fn endpoint_rejects_wrong_pid_version_host_protocol_and_port() {
    let mut v = json!({"socketPath":"tcp://127.0.0.1:1234","pid":98,"apiVersion":3});
    assert_eq!(api::loopback(&v, 98).unwrap(), 1234);
    assert!(api::loopback(&v, 97).is_err());
    v["apiVersion"] = 2.into();
    assert!(api::loopback(&v, 98).is_err());
    v["apiVersion"] = 3.into();
    for url in [
        "http://127.0.0.1:5000",
        "tcp://localhost:5000",
        "tcp://127.0.0.1:900",
        "tcp://127.0.0.1:65536",
        "tcp://127.0.0.1:1234/path",
        "tcp://user@127.0.0.1:1234",
    ] {
        v["socketPath"] = url.into();
        assert!(api::loopback(&v, 98).is_err());
    }
}
#[test]
fn windows_uses_only_authenticated_loopback_owned_by_child() {
    let dir = sandbox();
    let path = dir.path().join("Data");
    fs::create_dir(&path).unwrap();
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let pid = std::process::id();
    let exe = std::env::current_exe().unwrap();
    let ep = json!({"socketPath":format!("tcp://{}",socket.local_addr().unwrap()),"pid":pid,"apiVersion":3,"authToken":format!("{pid:064x}")});
    fs::write(
        path.join("cli-endpoint.json"),
        serde_json::to_vec(&ep).unwrap(),
    )
    .unwrap();
    assert!(Api::load(dir.path(), &dir.path().join("other.exe"), Some(pid)).is_err());
    let api = Api::load(
        dir.path(),
        Path::new(&exe.to_string_lossy().replace('\\', "/")),
        Some(pid),
    )
    .unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = socket.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let mut data = vec![];
        loop {
            let mut buf = [0; 4096];
            let n = stream.read(&mut buf).unwrap();
            assert_ne!(n, 0);
            data.extend_from_slice(&buf[..n]);
            if data.windows(4).any(|s| s == b"\r\n\r\n") {
                break;
            }
        }
        let request = String::from_utf8(data).unwrap().to_ascii_lowercase();
        assert!(request.starts_with("get /cli/status "));
        assert!(request.contains("x-crosspaste-cli-token: "));
        let resp = cli().to_string();
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",resp.len(),resp).unwrap();
    });
    assert_eq!(checked_status(&api, true).unwrap(), cli());
    handle.join().unwrap();
}
#[test]
fn invalid_native_file_is_rejected_before_library_load() {
    let dir = sandbox();
    let path = dir.path().join(VERSION).join("bin");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("crosspaste_ffi.dll"), b"not a library").unwrap();
    assert!(Engine::verified(dir.path()).is_err());
}
