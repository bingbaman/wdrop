// SPDX-License-Identifier: GPL-3.0-only
use crate::{config::*, shell::*};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    net::Ipv4Addr,
    os::windows::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
};
use winreg::{RegKey, enums::*};
type R<T> = Result<T, String>;
type Asset = (&'static str, &'static str, u64);
const MEDIA: Asset = (
    "https://github.com/leapbtw/uxplay-windows/releases/download/2.0.0.1736/uxplay-windows.zip",
    "9d3a51c15fc9db857351195e7eb7bbb21700d9ae25d936a54bcf8536b62cca18",
    120000000,
);
const AUDIO: Asset = (
    "https://github.com/YimingZhanshen/Airplay2OnWindows/releases/download/v1.0.0/AirPlay-win-x64.zip",
    "b0ef4db9bc7f5afc5301f87125138d97f2cc62d713d3e6a4f890b2b82d486cb1",
    125000000,
);
const AUDIO_MAP: &str = include_str!("../eng/audio.list");
const DOTNET: Asset = (
    "https://builds.dotnet.microsoft.com/dotnet/Runtime/8.0.34/dotnet-runtime-8.0.34-win-x64.zip",
    "7c605e2a187cb315d90b6b595358260443df863040d6c95597f8d8a2f2061786",
    38000000,
);
const SHARE: Asset = (
    "https://github.com/CrossPaste/crosspaste-desktop/releases/download/3.0.0.3190/crosspaste-3.0.0-3190-windows-amd64.zip",
    "9DE770E1006736F1401C2AD9BC8303EBD64323F94AD5C3C16B00AF72F87CF081",
    125000000,
);
const DROP: Asset = (
    "https://github.com/zheznanohana/nekodrop/releases/download/v3.7.4/nekodrop-3.7.4-setup.exe",
    "99B15668DB1E8C1E053A3535B5AA1220339A360A198637BCBD29639019E5AC9A",
    26000000,
);
const BONJOUR: Asset = (
    "https://download.info.apple.com/Mac_OS_X/061-8098.20100603.gthyu/BonjourPSSetup.exe",
    "7F1EC347CD429CFB25A34B2147E02231334F28290E0C28BE213415B0F99DA1A0",
    15000000,
);
const MAP: &str = include_str!("../eng/screen.list");
const FFI: &str = "bin/crosspaste_ffi.dll";
const FFI_HASH: &str = "E599CCB43CB67329F05F526078327E1BABCE117C654B53975042C8AA90D60031";
const REG: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\wdrop-0.8.1-beta.1";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
fn system() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32")
}
fn hash(mut r: impl io::Read) -> R<String> {
    let mut sha = Sha256::new();
    io::copy(&mut r, &mut sha).map_err(err)?;
    Ok(format!("{:x}", sha.finalize()))
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn trusted(p: &Path, h: &str) -> bool {
    File::open(p)
        .ok()
        .and_then(|f| hash(f).ok())
        .is_some_and(|v| v.eq_ignore_ascii_case(h))
}
fn fetch((u, h, max): Asset) -> R<PathBuf> {
    let dir = local().join("HUA/Drop/Downloads").join(h.to_uppercase());
    fs::create_dir_all(&dir).map_err(err)?;
    let dest = dir.join(u.rsplit('/').next().unwrap());
    if dest.is_file() {
        return if trusted(&dest, h) {
            Ok(dest)
        } else {
            Err("已有下载未通过完整性检查".into())
        };
    }
    let tmp = dest.with_extension(format!("{}.part", stamp()));
    let status = Command::new(system().join("curl.exe"))
        .creation_flags(0x08000000)
        .args([
            "--disable",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--fail",
            "--silent",
            "--location",
            "--retry",
            "2",
            "--max-time",
            "360",
            "--max-filesize",
            &max.to_string(),
            "--output",
        ])
        .arg(&tmp)
        .arg(u)
        .status()
        .map_err(err)?;
    if !status.success() || fs::metadata(&tmp).map_err(err)?.len() > max || !trusted(&tmp, h) {
        return Err("组件下载或校验失败。请检查网络后重试。".into());
    }
    fs::rename(&tmp, &dest).map_err(err)?;
    Ok(dest)
}
fn locked(a: Asset, p: &Path) -> R<File> {
    let mut f = File::options()
        .read(true)
        .share_mode(1)
        .open(p)
        .map_err(err)?;
    if f.metadata().map_err(err)?.len() > a.2 || !hash(&mut f)?.eq_ignore_ascii_case(a.1) {
        return Err("文件校验失败".into());
    }
    Ok(f)
}
fn prepare_archive(which: Asset, path: &Path, to: &Path) -> R<()> {
    let mut z = zip::ZipArchive::new(locked(which, path)?).map_err(err)?;
    let mut one = |src: &str, rel: &str, sha: &str| -> R<()> {
        let dst = to.join(rel);
        if dst.exists() {
            return if !sha.is_empty() && trusted(&dst, sha) {
                Ok(())
            } else {
                Err(format!("已有文件与清单不符，未覆盖 {rel}"))
            };
        }
        fs::create_dir_all(dst.parent().unwrap()).map_err(err)?;
        let tmp = dst.with_extension(format!("{}.part", stamp()));
        let mut f = File::create_new(&tmp).map_err(err)?;
        if which == AUDIO {
            // The pinned ZIP uses method 14. The entry starts with a four-byte
            // version/properties header and carries its size in the ZIP directory.
            let index = z.index_for_name(src).ok_or("Missing audio dependency")?;
            let mut entry = z.by_index_raw(index).map_err(err)?;
            let size = entry.size();
            let mut header = [0; 4];
            entry.read_exact(&mut header).map_err(err)?;
            if header[2..] != [5, 0] || size > 32 * 1024 * 1024 {
                return Err("Invalid audio entry".into());
            }
            let options = lzma_rs::decompress::Options {
                unpacked_size: lzma_rs::decompress::UnpackedSize::UseProvided(Some(size)),
                memlimit: Some(64 * 1024 * 1024),
                ..Default::default()
            };
            let mut output = io::BufWriter::new(&mut f);
            lzma_rs::lzma_decompress_with_options(
                &mut io::BufReader::new(entry),
                &mut output,
                &options,
            )
            .map_err(err)?;
            output.flush().map_err(err)?;
        } else {
            let mut entry = z.by_name(src).map_err(err)?;
            io::copy(&mut entry, &mut f).map_err(err)?;
        }
        f.flush().map_err(err)?;
        drop(f);
        if !sha.is_empty() && !trusted(&tmp, sha) {
            return Err("组件内容与清单不符".into());
        }
        fs::rename(tmp, dst).map_err(err)
    };
    if which == MEDIA || which == AUDIO {
        let manifest = if which == AUDIO { AUDIO_MAP } else { MAP };
        for row in manifest.lines() {
            let mut fields = row.split_whitespace();
            let (h, s, n) = (
                fields.next().unwrap(),
                fields.next().unwrap(),
                fields.next().unwrap(),
            );
            one(s, n, h)?
        }
    } else if which == SHARE {
        one(FFI, FFI, FFI_HASH)?;
        one("LICENSE", "LICENSE", "")?
    } else if which == DOTNET {
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(err)?;
            if !e.is_file() {
                continue;
            }
            let n = e
                .enclosed_name()
                .filter(|p| !p.to_string_lossy().contains(':'))
                .ok_or("无效运行库条目")?;
            let p = to.join(n);
            fs::create_dir_all(p.parent().unwrap()).map_err(err)?;
            io::copy(&mut e, &mut File::create_new(p).map_err(err)?).map_err(err)?;
        }
    } else {
        return Err("未知组件".into());
    }
    Ok(())
}
fn unpack_fresh(which: Asset, dest: &Path) -> R<()> {
    let tmp = dest.with_extension(format!("{}.partial", stamp()));
    let file = fetch(which)?;
    fs::create_dir_all(&tmp).map_err(err)?;
    prepare_archive(which, &file, &tmp)?;
    fs::rename(tmp, dest).map_err(err)
}
fn audio_ready(root: &Path) -> bool {
    AUDIO_MAP.lines().all(|line| {
        let fields: Vec<_> = line.split_whitespace().collect();
        trusted(&root.join(fields[2]), fields[0])
    })
}
pub fn media_present(audio: bool) -> bool {
    if audio {
        base()
            .join("Audio/runtime/host/fxr/8.0.34/hostfxr.dll")
            .is_file()
            && audio_ready(&base().join("Audio"))
    } else {
        let p = base().join("Screen");
        MAP.lines()
            .all(|line| p.join(line.split_whitespace().nth(2).unwrap()).is_file())
    }
}
pub fn prepare_media(audio: bool) -> R<()> {
    if !media_present(audio) {
        if audio {
            let audio = base().join("Audio");
            if !audio_ready(&audio) {
                prepare_archive(AUDIO, &fetch(AUDIO)?, &audio)?;
            }
            if !audio.join("runtime/host/fxr/8.0.34/hostfxr.dll").is_file() {
                unpack_fresh(DOTNET, &audio.join("runtime"))?;
            }
        } else {
            prepare_archive(MEDIA, &fetch(MEDIA)?, &base().join("Screen"))?
        }
    }
    if !audio {
        let root = base().join("Screen");
        for row in MAP.lines() {
            let f: Vec<_> = row.split_whitespace().collect();
            if !trusted(&root.join(f[2]), f[0]) {
                return Err("音视频组件校验失败".into());
            }
        }
    }
    if !system().join("dnssd.dll").is_file() {
        let path = fetch(BONJOUR)?;
        let _lock = locked(BONJOUR, &path)?;
        elevate(&path, "")?;
        if !system().join("dnssd.dll").is_file() {
            return Err("请完成 Apple Bonjour 安装".into());
        }
    }
    Ok(())
}
pub fn install_drop() -> R<()> {
    let f = fetch(DROP)?;
    let _lock = locked(DROP, &f)?;
    elevate(&f, r#"/SILENT /NORESTART /TASKS="" /LANG=zh"#)
}
pub fn prepare_share() -> R<()> {
    let p = wdrop_sharing::Sharing::root().join("3.0.0.3190");
    if !p.exists() {
        unpack_fresh(SHARE, &p)?
    }
    if trusted(&p.join(FFI), FFI_HASH) {
        Ok(())
    } else {
        Err("本机同步库校验失败".into())
    }
}
pub fn verify_archives(args: &[String]) -> R<()> {
    if args.len() != 5 {
        return Err("Expected four archives and a new directory".into());
    }
    let dest = Path::new(&args[4]);
    fs::create_dir(dest).map_err(err)?;
    for (idx, (a, p)) in [
        (MEDIA, "Screen"),
        (DOTNET, "Audio/runtime"),
        (SHARE, "CrossPaste"),
        (AUDIO, "Audio"),
    ]
    .into_iter()
    .enumerate()
    {
        prepare_archive(a, Path::new(&args[idx]), &dest.join(p))?
    }
    Ok(())
}
fn installed() -> R<()> {
    if base() != target() {
        return Err("请从已安装的 wdrop 打开此操作".into());
    }
    Ok(())
}
fn ps(body: &str) -> Command {
    let mut c = Command::new(system().join("WindowsPowerShell/v1.0/powershell.exe"));
    c.creation_flags(0x08000000).args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        body,
    ]);
    c
}
pub fn firewall(action: &str, ip: Option<&str>) -> R<()> {
    installed()?;
    let tail = match (action, ip) {
        ("sync", Some(ip)) => format!("sync {}", ip.parse::<Ipv4Addr>().map_err(err)?),
        ("play", None) | ("remove", None) => action.to_string(),
        _ => return Err("防火墙请求无效".into()),
    };
    elevate(&target().join("wdrop.exe"), &format!("--rules {tail}"))
}
pub fn rules(args: &[String]) -> R<()> {
    installed()?;
    let mut c = ps(include_str!("firewall.txt"));
    c.env("WD_BASE", target());
    c.env("WD_PEER", "");
    if args == ["remove"] {
        c.env("WD_OP", "remove");
    } else {
        let lan = wdrop_receivers::find_network().ok_or("请使用专用网络")?;
        c.env("WD_IDX", lan.index.to_string()).env("WD_IP", lan.ip);
        match args {
            [p] if p == "play" => {
                c.env("WD_OP", "play");
            }
            [s, ip] if s == "sync" && !lan.wifi => {
                let peer = ip.parse::<Ipv4Addr>().map_err(err)?;
                if !peer.is_private() {
                    return Err("无效 Mac 地址".into());
                }
                c.env("WD_OP", "sync").env("WD_PEER", peer.to_string());
            }
            _ => return Err("同步规则仅适用于专用以太网与已选 Mac".into()),
        }
    }
    if c.status().map_err(err)?.success() {
        Ok(())
    } else {
        Err("防火墙规则未通过核验".into())
    }
}
fn run_entry() -> String {
    format!("\"{}\" --tray", target().join("wdrop.exe").display())
}
pub fn login_on() -> bool {
    let Ok(k) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN) else {
        return false;
    };
    ["wdrop", "HuaDropLink"]
        .iter()
        .any(|n| k.get_value::<String, _>(n).is_ok_and(|v| v == run_entry()))
}
pub fn login(enable: bool) -> R<()> {
    installed()?;
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(RUN)
        .map_err(err)?;
    let backup = base().join("login-before.local.json");
    if enable {
        if login_on() {
            return Ok(());
        }
        let (key, old) = ["HuaDropLink", "wdrop"]
            .into_iter()
            .find_map(|s| k.get_value::<String, _>(s).ok().map(|v| (s, Some(v))))
            .unwrap_or(("wdrop", None));
        if let Some(v) = &old {
            let n = v.trim_start_matches('"');
            let end = n
                .to_lowercase()
                .find(".exe")
                .ok_or("已存在无法识别的登录项")?
                + 4;
            let path = Path::new(n.get(..end).ok_or("旧登录项无效")?);
            if !path.is_absolute()
                || !matches!(
                    path.file_name()
                        .and_then(|v| v.to_str())
                        .map(str::to_lowercase)
                        .as_deref(),
                    Some("hualink.exe" | "wdrop.exe")
                )
            {
                return Err("已存在不相关的登录项，未修改".into());
            }
            let cfg = path.parent().unwrap().join("DeskBox.local.json");
            let to = base().join("DeskBox.local.json");
            if !to.exists() && cfg.metadata().is_ok_and(|m| m.len() < 8192) {
                fs::copy(cfg, to).map_err(err)?;
            }
        }
        let data = serde_json::json!({"key":key,"before":old});
        if backup.exists() {
            if serde_json::from_slice::<serde_json::Value>(&fs::read(&backup).map_err(err)?)
                .map_err(err)?
                != data
            {
                return Err("登录项已变化，保留原备份".into());
            }
        } else {
            save(&backup, &data).map_err(err)?
        }
        k.set_value(key, &run_entry()).map_err(err)?;
    } else if login_on() {
        let v: serde_json::Value =
            serde_json::from_slice(&fs::read(&backup).map_err(err)?).map_err(err)?;
        let key = v["key"].as_str().ok_or("缺少启动备份")?;
        if !matches!(key, "wdrop" | "HuaDropLink")
            || k.get_value::<String, _>(key).ok().as_deref() != Some(&run_entry())
        {
            return Err("登录项已变化".into());
        }
        if let Some(s) = v["before"].as_str() {
            k.set_value(key, &s).map_err(err)?
        } else {
            k.delete_value(key).map_err(err)?
        }
    }
    Ok(())
}
pub fn register() -> R<()> {
    installed()?;
    let app = target().join("wdrop.exe");
    let s = app.to_string_lossy().to_string();
    let (k, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(REG)
        .map_err(err)?;
    for (n, v) in [
        ("DisplayName", "wdrop"),
        ("DisplayIcon", &s),
        ("DisplayVersion", VERSION),
        ("InstallLocation", &target().to_string_lossy()),
        ("UninstallString", &format!("\"{s}\" --uninstall")),
    ] {
        k.set_value(n, &v).map_err(err)?
    }
    let ok=ps(r#"$ErrorActionPreference='Stop';$w=New-Object -ComObject WScript.Shell;$f=Join-Path ([Environment]::GetFolderPath('Programs')) 'wdrop 0.8.1 Beta.lnk';if(!(Test-Path -LiteralPath $f)){$s=$w.CreateShortcut($f);$s.TargetPath=$env:WD_EXE;$s.Save()}"#).env("WD_EXE",app).status().map_err(err)?;
    if !ok.success() {
        return Err("开始菜单快捷方式创建失败".into());
    }
    Ok(())
}
pub fn uninstall() -> R<()> {
    installed()?;
    if active() {
        return Err("请先从托盘退出正在运行的 wdrop".into());
    }
    if !ask(
        "撤销本版本的防火墙规则、恢复登录设置并备份程序目录？\n不会删除配对、剪贴板历史和独立的系统组件。",
    ) {
        return Ok(());
    }
    wdrop_sharing::Sharing::new(&base()).check(Some(false))?;
    let saved = local()
        .join("HUA/Drop/Backups")
        .join(format!("wdrop-{}", stamp()));
    fs::create_dir_all(&saved).map_err(err)?;
    firewall("remove", None)?;
    login(false)?;
    let link = PathBuf::from(std::env::var_os("APPDATA").ok_or("缺少用户目录")?)
        .join("Microsoft/Windows/Start Menu/Programs/wdrop 0.8.1 Beta.lnk");
    if link.is_file() {
        fs::rename(link, saved.join("wdrop 0.8.1 Beta.lnk")).map_err(err)?
    }
    let k = RegKey::predef(HKEY_CURRENT_USER);
    if k.open_subkey(REG).is_ok() {
        k.delete_subkey(REG).map_err(err)?
    }
    let child=ps(r#"$ErrorActionPreference='Stop';Wait-Process -Id ([int]$env:WD_PID) -ErrorAction SilentlyContinue;Move-Item -LiteralPath $env:WD_OLD -Destination $env:WD_BACKUP -ErrorAction Stop"#).current_dir(&saved).env("WD_PID",std::process::id().to_string()).env("WD_OLD",target()).env("WD_BACKUP",saved.join("program")).spawn().map_err(err)?;
    drop(child);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinned() {
        let mut names = std::collections::HashSet::new();
        for row in MAP.lines() {
            let fields: Vec<_> = row.split_whitespace().collect();
            assert_eq!(fields.len(), 3);
            assert!(fields[0].len() == 64 && fields[0].bytes().all(|b| b.is_ascii_hexdigit()));
            let p = Path::new(fields[2]);
            assert!(
                p.is_relative()
                    && p.components()
                        .all(|c| matches!(c, std::path::Component::Normal(_)))
            );
            assert!(names.insert(p));
        }
        assert!(names.len() > 80)
    }
    #[test]
    fn audio_pins_cover_the_codec_and_are_safe() {
        let mut seen = std::collections::HashSet::new();
        for line in AUDIO_MAP.lines() {
            let f: Vec<_> = line.split_whitespace().collect();
            assert_eq!(f.len(), 3);
            assert_eq!(f[0].len(), 64);
            assert!(f[0].bytes().all(|c| c.is_ascii_hexdigit()));
            assert!(f[2].ends_with(".dll"));
            assert!(
                Path::new(f[2])
                    .components()
                    .all(|c| matches!(c, std::path::Component::Normal(_)))
            );
            assert!(seen.insert(f[2]));
            assert_eq!(f[1], f[2].rsplit('/').next().unwrap());
        }
        assert!(seen.contains("libfdk-aac-2.dll"));
        assert!(!seen.contains("AirPlay.dll"));
    }
    #[test]
    fn damaged_download() {
        let dir = std::env::temp_dir().join(format!("wdrop-digest-{}", stamp()));
        fs::create_dir(&dir).unwrap();
        let input = dir.join("bad.zip");
        fs::write(&input, "invalid").unwrap();
        let dst = dir.join("bad");
        assert!(prepare_archive(MEDIA, &input, &dst).is_err());
        assert!(!dst.exists())
    }
    #[test]
    fn fixed_sources() {
        for (s, d, n) in [SHARE, MEDIA, DROP, DOTNET, BONJOUR, AUDIO] {
            assert!(s.starts_with("https://"));
            assert!(d.len() == 64 && d.bytes().all(|b| b.is_ascii_hexdigit()));
            assert!(n <= 125000000)
        }
    }
}
