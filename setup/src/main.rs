// SPDX-License-Identifier: GPL-3.0-only
#![windows_subsystem = "windows"]
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::{self, Cursor, Read, Seek, SeekFrom},
    path::PathBuf,
    process::Command,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
#[path = "../../src/language.rs"]
mod language;
fn translate(s: &str) -> &str {
    if !language::system_english() {
        return s;
    }
    match s {
        "wdrop  ·  安装" => "wdrop  ·  Setup",
        "该版本目录已存在。请从开始菜单打开，或先通过系统设置卸载后再安装。" => {
            "This version is already installed. Open wdrop from the Start menu or uninstall it in Windows Settings before reinstalling."
        }
        "安装数据过大" => "The installer payload is too large.",
        "安装包内容不完整，请重新获取。" => {
            "The installer is incomplete. Download it again."
        }
        "无效安装位置" => "Invalid installation location.",
        "无效路径" => "Invalid path.",
        "不允许的安装项" => "The installer contains a disallowed item.",
        "安装包缺少组件" => "The installer is missing a component.",
        "无效的启动参数" => "Invalid launch arguments.",
        "缺少用户目录" => "User folder not found.",
        "将 wdrop 0.8.1-beta.1 安装到当前用户目录？\n\n安装前请退出旧版 HUA Link 或 wdrop。首次启用功能需联网下载相应组件，系统可能要求确认。蓝牙控制和剪贴板配对由你单独开启。" => {
            "Install wdrop 0.8.1-beta.1 for this user?\n\nQuit any older version of HUA Link or wdrop first. The first use of each feature downloads its components and may require Windows approval. Bluetooth control and clipboard pairing are optional and must be enabled separately."
        }
        _ => s,
    }
}
fn dialog(t: &str, flags: u32) -> i32 {
    let w = |s: &str| translate(s).encode_utf16().chain([0]).collect::<Vec<_>>();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            w(t).as_ptr(),
            w("wdrop  ·  安装").as_ptr(),
            flags,
        )
    }
}
type Res<T> = Result<T, Box<dyn std::error::Error>>;
fn unpack(dest: PathBuf) -> Res<PathBuf> {
    if dest.exists() {
        return Err("该版本目录已存在。请从开始菜单打开，或先通过系统设置卸载后再安装。".into());
    }
    let mut f = File::open(env::current_exe()?)?;
    let n: usize = env!("WDROP_LEN").parse()?;
    if n > 140 * 1024 * 1024 {
        return Err("安装数据过大".into());
    }
    f.seek(SeekFrom::End(-(n as i64)))?;
    let mut b = Vec::with_capacity(n);
    f.read_to_end(&mut b)?;
    if format!("{:x}", Sha256::digest(&b)) != env!("WDROP_SHA") {
        return Err("安装包内容不完整，请重新获取。".into());
    }
    let mut z = zip::ZipArchive::new(Cursor::new(b))?;
    let tmp = dest.with_extension(format!("stage-{}", std::process::id()));
    fs::create_dir_all(dest.parent().ok_or("无效安装位置")?)?;
    fs::create_dir(&tmp)?;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let name = e.enclosed_name().ok_or("无效路径")?;
        if name.to_string_lossy().contains(':') || !e.is_file() {
            return Err("不允许的安装项".into());
        }
        let out = tmp.join(name);
        fs::create_dir_all(out.parent().unwrap())?;
        let mut f = File::create_new(out)?;
        io::copy(&mut e, &mut f)?;
    }
    for required in [
        "wdrop.exe",
        "Screen/uxplay.exe",
        "Sync/wdrop-sync.exe",
        "Audio/AirPlay.exe",
        "LICENSE",
    ] {
        if !tmp.join(required).is_file() {
            return Err("安装包缺少组件".into());
        }
    }
    fs::rename(tmp, &dest)?;
    Ok(dest.join("wdrop.exe"))
}
fn run() -> Res<()> {
    let a: Vec<_> = env::args_os().skip(1).collect();
    if a.len() == 2 && a[0] == "--verify-expand" {
        unpack(a[1].clone().into())?;
        return Ok(());
    }
    if !a.is_empty() {
        return Err("无效的启动参数".into());
    }
    let dest = PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("缺少用户目录")?)
        .join("Programs/wdrop/0.8.1-beta.1");
    if dialog(
        "将 wdrop 0.8.1-beta.1 安装到当前用户目录？\n\n安装前请退出旧版 HUA Link 或 wdrop。首次启用功能需联网下载相应组件，系统可能要求确认。蓝牙控制和剪贴板配对由你单独开启。",
        MB_OKCANCEL | MB_ICONINFORMATION,
    ) != IDOK
    {
        return Ok(());
    }
    let app = unpack(dest)?;
    Command::new(app).arg("--onboard").spawn()?;
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        if env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new("--verify-expand")) {
            dialog(&e.to_string(), MB_ICONERROR);
        }
        std::process::exit(1)
    }
}
