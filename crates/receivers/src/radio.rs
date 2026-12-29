// SPDX-License-Identifier: GPL-3.0-only
//! Only a LocalSystem/Administrators-owned pipe from the registered, running
//! NekoDropService process may receive wake/stop. No SCM write privileges.
use crate::inbox::drop_client;
use serde_json::Value;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    mem::{size_of, size_of_val},
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle, process::CommandExt},
    path::Path,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT},
            *,
        },
        Storage::FileSystem::{SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT},
        System::{Diagnostics::ToolHelp::*, Pipes::*, Services::*, Threading::*},
    },
    core::{PCWSTR, PWSTR, w},
};

fn registered() -> Option<u32> {
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT).ok()?;
        let service = OpenServiceW(scm, w!("NekoDropService"), SERVICE_QUERY_STATUS);
        let _ = CloseServiceHandle(scm);
        let service = service.ok()?;
        let mut state = SERVICE_STATUS_PROCESS::default();
        let bytes = std::slice::from_raw_parts_mut(
            (&mut state as *mut SERVICE_STATUS_PROCESS).cast(),
            size_of_val(&state),
        );
        let mut needed = 0;
        let result =
            QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, Some(bytes), &mut needed);
        let _ = CloseServiceHandle(service);
        result.ok()?;
        (state.dwCurrentState == SERVICE_RUNNING
            && state.dwServiceType == SERVICE_WIN32_OWN_PROCESS)
            .then_some(state.dwProcessId)
    }
}
fn matches(pid: u32, registered: Option<u32>, trusted: bool) -> bool {
    pid != 0 && registered == Some(pid) && trusted
}
fn accept(pipe: HANDLE, lookup: impl FnOnce() -> Option<u32>) -> bool {
    unsafe {
        let mut pid = 0;
        if GetNamedPipeServerProcessId(pipe, &mut pid).is_err() {
            return false;
        }
        let mut owner = PSID::default();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        if GetSecurityInfo(
            pipe,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            Some(&mut owner),
            None,
            None,
            None,
            Some(&mut descriptor),
        )
        .is_err()
        {
            return false;
        }
        let trusted = !owner.0.is_null()
            && (IsWellKnownSid(owner, WinLocalSystemSid).as_bool()
                || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool());
        LocalFree(Some(HLOCAL(descriptor.0)));
        matches(pid, lookup(), trusted)
    }
}

fn is_open(path: &Path) -> bool {
    unsafe {
        let Ok(list) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut next = Process32FirstW(list, &mut entry);
        let mut found = false;
        while next.is_ok() {
            let len = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len])
                .eq_ignore_ascii_case("nekodrop.exe")
                && let Ok(handle) = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    entry.th32ProcessID,
                )
            {
                let mut buf = vec![0u16; 32768];
                let mut length = buf.len() as u32;
                let result = QueryFullProcessImageNameW(
                    handle,
                    PROCESS_NAME_FORMAT(0),
                    PWSTR(buf.as_mut_ptr()),
                    &mut length,
                );
                let _ = CloseHandle(handle);
                if result.is_ok()
                    && std::ffi::OsString::from_wide(&buf[..length as usize])
                        .eq_ignore_ascii_case(path.as_os_str())
                {
                    found = true;
                    break;
                }
            }
            next = Process32NextW(list, &mut entry);
        }
        let _ = CloseHandle(list);
        found
    }
}

fn status(data: &Value) -> &'static str {
    if data["event"] != "state" {
        return "状态未知";
    }
    if data["deaf"] == true {
        return "接收异常";
    }
    match data["radio"].as_str() {
        Some("on") => "无线电已开启",
        Some("starting") => "正在启动",
        Some("error") => "网卡异常",
        Some("off") if data["effectiveMode"] == "ondemand" => "按需待机",
        Some("off") => "无线电已关闭",
        _ => "状态未知",
    }
}
fn allowed(data: &Value, wake: bool) -> bool {
    data["effectiveMode"] == "ondemand"
        && data["modeChanging"] == false
        && status(data)
            == if wake {
                "按需待机"
            } else {
                "无线电已开启"
            }
}
fn connect() -> Result<(File, Value), &'static str> {
    let deadline = Instant::now() + Duration::from_millis(1100);
    let mut stream = loop {
        let result = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0)
            .open(r"\\.\pipe\nekodrop");
        match result {
            Ok(file) => break file,
            Err(e) if e.raw_os_error() == Some(231) && Instant::now() < deadline => {
                sleep(Duration::from_millis(30))
            }
            _ => return Err("服务未连接"),
        }
    };
    let pipe = HANDLE(stream.as_raw_handle());
    if !accept(pipe, registered) {
        return Err("服务身份未验证");
    }
    let value = snapshot(&mut stream, deadline)?;
    Ok((stream, value))
}
fn snapshot(stream: &mut File, deadline: Instant) -> Result<Value, &'static str> {
    let pipe = HANDLE(stream.as_raw_handle());
    // A local pipe must not stall shutdown. Nonblocking semantics also bound writes.
    unsafe { SetNamedPipeHandleState(pipe, Some(&PIPE_NOWAIT), None, None) }
        .map_err(|_| "服务未连接")?;
    let mut data = vec![];
    while Instant::now() < deadline && data.len() < 64 * 1024 {
        // std::fs may report an empty PIPE_NOWAIT read as EOF. Distinguish a
        // delayed first frame from a disconnected pipe before attempting a read.
        let mut available = 0;
        unsafe { PeekNamedPipe(pipe, None, 0, None, Some(&mut available), None) }
            .map_err(|_| "服务未连接")?;
        if available == 0 {
            sleep(Duration::from_millis(20));
            continue;
        }
        let mut b = [0u8; 2048];
        match stream.read(&mut b) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&b[..n]);
                if let Some(end) = data.iter().position(|&c| c == b'\n') {
                    let line = &data[..end];
                    let json =
                        serde_json::from_slice(line.strip_prefix(&[239, 187, 191]).unwrap_or(line))
                            .map_err(|_| "状态未知")?;
                    return Ok(json);
                }
            }
            Err(e)
                if e.raw_os_error() == Some(232) || e.kind() == std::io::ErrorKind::WouldBlock =>
            {
                sleep(Duration::from_millis(20))
            }
            _ => break,
        }
    }
    Err("服务未连接")
}

pub(crate) fn query(change: Option<bool>, active: std::sync::Weak<()>) -> (bool, String, String) {
    let Some(exe) = drop_client() else {
        return (false, "未安装 NekoDrop".into(), String::new());
    };
    let mut warning = String::new();
    let guard = || {
        if active.strong_count() == 0 {
            Err("已取消")
        } else {
            Ok(())
        }
    };
    let result = (|| -> Result<&'static str, &'static str> {
        guard()?;
        let (mut pipe, mut data) = connect()?;
        let Some(wake) = change else {
            return Ok(status(&data));
        };
        if wake && allowed(&data, true) && !is_open(&exe) {
            drop(pipe);
            guard()?;
            Command::new(&exe)
                .arg("--background")
                .current_dir(exe.parent().unwrap())
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|_| "无法启动投送客户端")?;
            sleep(Duration::from_millis(2300));
            guard()?;
            (pipe, data) = connect()?;
        }
        let goal = if wake {
            "无线电已开启"
        } else {
            "按需待机"
        };
        if status(&data) == goal {
            return Ok(goal);
        }
        if !allowed(&data, wake) {
            warning = "投送网卡未处于可切换的按需模式。".into();
            return Ok(status(&data));
        }
        let payload: &[u8] = if wake {
            b"{\"do\":\"wake\"}\n"
        } else {
            b"{\"do\":\"stop\"}\n"
        };
        guard()?;
        pipe.write_all(payload).map_err(|_| "服务未连接")?;
        drop(pipe);
        let mut last = "切换中";
        // Some adapters need over 20 seconds on their first cold wake.
        for _ in 0..64 {
            sleep(Duration::from_millis(450));
            guard()?;
            let (_, state) = connect()?;
            last = status(&state);
            if last == goal {
                return Ok(goal);
            }
        }
        warning = "网卡未切换到目标状态，请检查投送客户端。".into();
        Ok(last)
    })();
    (
        true,
        result
            .unwrap_or_else(|e| {
                if change.is_some() {
                    warning = e.into();
                }
                e
            })
            .into(),
        warning,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn unrelated_local_pipe_has_no_authority() {
        use std::os::windows::io::FromRawHandle;
        use windows::{Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX, core::HSTRING};
        let name = format!(r"\\.\pipe\wdrop.receiver.test.{}", std::process::id());
        let pipe = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(&name),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                None,
            )
        };
        assert!(!pipe.is_invalid());
        let mut server = unsafe { File::from_raw_handle(pipe.0) };
        let mut client = OpenOptions::new()
            .read(true)
            .write(true)
            .security_qos_flags(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0)
            .open(&name)
            .unwrap();
        assert!(!accept(HANDLE(client.as_raw_handle()), || Some(0)));
        let server = std::thread::spawn(move || {
            sleep(Duration::from_millis(50));
            server
                .write_all(b"{\"event\":\"state\",\"radio\":\"on\"}\n")
                .unwrap();
            sleep(Duration::from_millis(100));
        });
        let data = snapshot(&mut client, Instant::now() + Duration::from_secs(2)).unwrap();
        assert_eq!(status(&data), "无线电已开启");
        server.join().unwrap();
    }
    #[test]
    fn service_identity() {
        assert!(matches(7, Some(7), true));
        assert!(!matches(0, Some(0), true));
        assert!(!matches(7, None, true));
        assert!(!matches(7, Some(8), true));
        assert!(!matches(7, Some(7), false));
    }
    #[test]
    fn only_switch_from_idle_verified_on_demand_state() {
        let mut d =
            json!({"event":"state","radio":"off","effectiveMode":"ondemand","modeChanging":false});
        assert!(allowed(&d, true));
        assert!(!allowed(&d, false));
        d["radio"] = json!("on");
        assert!(allowed(&d, false));
        assert!(!allowed(&d, true));
        for (k, v) in [
            ("event", json!("other")),
            ("modeChanging", json!(true)),
            ("effectiveMode", json!("always")),
            ("deaf", json!(true)),
        ] {
            let mut bad = d.clone();
            bad[k] = v;
            assert!(!allowed(&bad, false));
        }
    }
}
