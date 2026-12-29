// SPDX-License-Identifier: GPL-3.0-only
use crate::{Lan, inbox::system_dir};
use std::{
    io::{BufRead, BufReader, Read},
    mem::size_of_val,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::{JobObjects::*, Threading::CREATE_NO_WINDOW},
    },
    core::PCWSTR,
};

/// Kill the entire receiver subtree on close, including abrupt host termination.
pub(crate) struct Managed {
    pub child: Child,
    job: Option<OwnedHandle>,
}
impl Managed {
    pub(crate) fn start(cmd: &mut Command) -> Result<Self, String> {
        let failed = "无法托管接收进程。";
        unsafe {
            let handle = CreateJobObjectW(None, PCWSTR::null()).map_err(|_| failed)?;
            let job = OwnedHandle::from_raw_handle(handle.0);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            )
            .map_err(|_| failed)?;
            let mut child = cmd
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|_| "无法启动组件，请检查安装是否完整。")?;
            if AssignProcessToJobObject(handle, HANDLE(child.as_raw_handle())).is_err() {
                let _ = child.kill();
                let _ = child.wait();
                return Err(failed.into());
            }
            Ok(Self {
                child,
                job: Some(job),
            })
        }
    }
}
impl Drop for Managed {
    fn drop(&mut self) {
        self.job.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub(crate) fn read_lines(
    input: impl Read + Send + 'static,
    limit: usize,
    hua_only: bool,
) -> Receiver<String> {
    let (tx, rx) = mpsc::sync_channel(8);
    thread::spawn(move || {
        let mut reader = BufReader::new(input);
        loop {
            let mut row = vec![];
            match reader
                .by_ref()
                .take((limit + 1) as u64)
                .read_until(b'\n', &mut row)
            {
                Ok(0) | Err(_) => break,
                Ok(n) if n > limit => {
                    if row.last() != Some(&b'\n') && reader.skip_until(b'\n').is_err() {
                        break;
                    }
                    continue;
                }
                _ => {}
            }
            if hua_only && !row.starts_with(b"HUA_") {
                continue;
            }
            while let Some(b'\r' | b'\n') = row.last() {
                row.pop();
            }
            if let Ok(line) = String::from_utf8(row)
                && tx.send(line).is_err()
            {
                break;
            }
        }
    });
    rx
}

pub fn valid_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= 46
        && !name.contains(['@', '.', ':', '\\', '/', '"'])
        && !name.chars().any(char::is_control)
}
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 17
        && id.starts_with("02:")
        && id.split(':').count() == 6
        && id
            .split(':')
            .all(|part| part.len() == 2 && part.bytes().all(|b| b.is_ascii_hexdigit()))
}
pub(crate) struct Engine {
    pub proc: Managed,
    pub lines: Receiver<String>,
    pub network: Lan,
}
fn command(
    base: &Path,
    home: &Path,
    name: &str,
    id: &str,
    audio: bool,
    lan: &Lan,
    test: bool,
) -> Result<Command, String> {
    if !valid_name(name) {
        return Err("请填写最多 46 字节的设备名，避开 @、点号、冒号和斜线。".into());
    }
    if !valid_id(id) {
        return Err("设备标识无效。".into());
    }
    let ip = lan
        .ip
        .parse::<std::net::Ipv4Addr>()
        .map_err(|_| "无效的网络地址。")?;
    if lan.index == 0
        || if test {
            !ip.is_loopback()
        } else {
            !ip.is_private()
        }
    {
        return Err("仅允许专用网络。".into());
    }
    let exe = base.join(if audio {
        "Audio/AirPlay.exe"
    } else {
        "Screen/uxplay.exe"
    });
    let dir = exe.parent().ok_or("找不到接收目录。")?;
    let mut cmd = Command::new(&exe);
    cmd.current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .env("HUALINK_IP", &lan.ip)
        .env("HUALINK_IF", lan.index.to_string())
        .env("HUALINK_NAME", name)
        .env("HUALINK_PLAYER", "1")
        .env("HUALINK_TEST", if test { "1" } else { "0" });
    let port = if test { "18760" } else { "17640" };
    if audio {
        let runtime = dir.join("runtime");
        if runtime.join("host/fxr").is_dir() {
            cmd.env("DOTNET_ROOT_X64", runtime);
        }
        cmd.env("AirPlayReceiver__Instance", name)
            .env("AirPlayReceiver__DeviceMacAddress", id)
            .env("AirPlayReceiver__AirTunesPort", port)
            .env(
                "AirPlayReceiver__AirPlayPort",
                if test { "18761" } else { "17641" },
            );
    } else {
        cmd.env("GST_PLUGIN_SYSTEM_PATH_1_0", dir.join("lib/gstreamer-1.0"))
            .env("GST_PLUGIN_PATH_1_0", "")
            .env("GST_REGISTRY_FORK", "no")
            .env("GST_REGISTRY", home.join("cache.bin"))
            .args([
                "-n",
                "HUA",
                "-nh",
                "-m",
                id,
                "-p",
                port,
                "-pin",
                "-s",
                "3840x2160@60",
                "-fps",
                "60",
                "-avdec",
                "-vs",
                "d3d11videosink",
                "-as",
                "wasapi2sink",
            ]);
    }
    Ok(cmd)
}
impl Engine {
    pub fn start(
        base: &Path,
        home: &Path,
        name: &str,
        id: &str,
        audio: bool,
        network: Lan,
    ) -> Result<Self, String> {
        let mut cmd = command(base, home, name, id, audio, &network, false)?;
        if !Path::new(cmd.get_program()).is_file() {
            return Err(if audio {
                "请先安装纯音频接收器。"
            } else {
                "请先安装镜像接收器。"
            }
            .into());
        }
        if !system_dir(false).is_some_and(|d| d.join("dnssd.dll").is_file()) {
            return Err("未找到 Bonjour，请检查服务。".into());
        }
        let mut proc = Managed::start(&mut cmd)?;
        let lines = read_lines(
            proc.child.stderr.take().ok_or("接收状态不可用。")?,
            4_194_340,
            true,
        );
        Ok(Self {
            proc,
            lines,
            network,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_settings() {
        assert!(valid_id("02:AB:11:00:21:44"));
        for bad in ["02:12:34:56:78:9", "02:A1:09:C3:4F:HH", "12:12:12:12:12:12"] {
            assert!(!valid_id(bad));
        }
        for name in [
            "  ",
            "test:\n",
            "x.y",
            "@a",
            "一二三四五六七八九十一二三四五六",
        ] {
            assert!(!valid_name(name));
        }
    }
    #[test]
    fn receiver_modes_are_isolated() {
        let net = Lan {
            ip: "127.0.0.1".into(),
            index: u32::MAX,
            ..Default::default()
        };
        let make = |audio, test| {
            command(
                Path::new("base"),
                Path::new("home"),
                "雨夜",
                "02:12:34:56:78:9A",
                audio,
                &net,
                test,
            )
        };
        assert!(make(false, false).is_err());
        let mirror = make(false, true).unwrap();
        assert!(mirror.get_args().any(|arg| arg == "-pin"));
        let args = mirror.get_args().collect::<Vec<_>>();
        assert!(
            args.windows(2)
                .any(|a| a[0] == "-s" && a[1] == "3840x2160@60")
        );
        assert!(args.windows(2).any(|a| a[0] == "-fps" && a[1] == "60"));
        assert!(mirror.get_args().any(|arg| arg == "18760"));
        let audio = make(true, true).unwrap();
        assert!(
            audio
                .get_envs()
                .any(|(k, v)| k == "AirPlayReceiver__AirTunesPort" && v == Some("18760".as_ref()))
        );
    }
    #[test]
    fn pipe_header_and_bounded_lines() {
        let data = b"noise\nHUA_AUDIO\r\nHUA_ART 0123456789012345678\nHUA_END\n";
        let valid: Vec<_> = read_lines(&data[..], 13, true).into_iter().collect();
        assert_eq!(valid, vec!["HUA_AUDIO", "HUA_END"]);
    }
    #[test]
    #[ignore = "Requires WDROP_RECEIVER_TEST_ROOT with isolated patched receiver binaries and free loopback ports 18760/18761"]
    fn loopback_receiver_rtsp_info() {
        use std::{
            fs,
            io::Write,
            net::{Ipv4Addr, SocketAddr, TcpStream},
            path::PathBuf,
            time::{Duration, Instant},
        };
        let root = PathBuf::from(
            std::env::var_os("WDROP_RECEIVER_TEST_ROOT").expect("isolated receiver fixture path"),
        );
        assert!(root.is_absolute() && root.is_dir());
        let lan = Lan {
            ip: "127.0.0.1".into(),
            index: u32::MAX,
            ..Default::default()
        };
        for audio in [true, false] {
            let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, if audio { 18760 } else { 18761 }));
            assert!(
                TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err(),
                "test port already in use"
            );
            let mut cmd = command(
                &root,
                &root,
                "wdrop Test Room",
                "02:01:02:03:04:05",
                audio,
                &lan,
                true,
            )
            .unwrap();
            let mut proc = Managed::start(&mut cmd).unwrap();
            let lines = read_lines(proc.child.stderr.take().unwrap(), 4_194_340, true);
            let deadline = Instant::now() + Duration::from_secs(15);
            loop {
                let line = lines
                    .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .expect("missing HUA_READY");
                if line == "HUA_READY" {
                    break;
                }
            }
            let mut socket = loop {
                assert!(Instant::now() < deadline, "test listener unavailable");
                if let Ok(socket) = TcpStream::connect_timeout(&addr, Duration::from_millis(200)) {
                    break socket;
                }
                thread::sleep(Duration::from_millis(80));
            };
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            socket.write_all(b"GET /info RTSP/1.0\r\nCSeq: 1\r\nActive-Remote: 321\r\nUser-Agent: AirPlay/620.8.2\r\n\r\n").unwrap();
            let mut reader = BufReader::new(socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("RTSP/1.0 200"));
            let mut length = 0;
            for _ in 0..80 {
                line.clear();
                assert!(reader.read_line(&mut line).unwrap() > 0);
                if line.trim().is_empty() {
                    break;
                }
                if let Some((header, val)) = line.split_once(':')
                    && header.eq_ignore_ascii_case("content-length")
                {
                    length = val.trim().parse::<usize>().unwrap();
                }
            }
            assert!((20..=1024 * 1024).contains(&length));
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            assert!(body.starts_with(b"bplist00") || body.starts_with(b"<?xml"));
            if audio && let Some(before) = crate::net::session(proc.child.id(), None, false) {
                // Only exercise this isolated receiver's audio session, never an endpoint.
                let toggled = crate::net::session(proc.child.id(), None, true);
                let restored = crate::net::session(proc.child.id(), None, true);
                assert_eq!(toggled.map(|v| v.1), Some(!before.1));
                assert_eq!(restored, Some(before));
                println!("Isolated receiver session mute and restore verified.");
            }
            let name = b"wdrop Test Room";
            let utf16: Vec<_> = "wdrop Test Room"
                .encode_utf16()
                .flat_map(|c| c.to_be_bytes())
                .collect();
            assert!(
                body.windows(name.len()).any(|s| s == name)
                    || body.windows(utf16.len()).any(|s| s == utf16)
            );
            fs::write(
                root.join(if audio { "Audio.plist" } else { "Screen.plist" }),
                body,
            )
            .unwrap();
            drop(reader);
            drop(proc);
            assert!(
                TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err(),
                "receiver still running"
            );
        }
    }
}
