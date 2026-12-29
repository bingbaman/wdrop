// SPDX-License-Identifier: GPL-3.0-only
//! Session-scoped process ownership and local filesystem checks.
use crate::Result;
use std::{
    ffi::OsStr,
    net::Ipv4Addr,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT,
    },
    NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER},
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    },
    Storage::FileSystem::{GetDriveTypeW, ReplaceFileW},
    System::{RemoteDesktop::ProcessIdToSessionId, Threading::*, WindowsProgramming::DRIVE_FIXED},
};

pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}
fn owned(raw: HANDLE) -> Result<OwnedHandle> {
    if raw.is_null() {
        return Err("同步进程不可用".into());
    }
    // SAFETY: all callers pass freshly opened, non-pseudo kernel handles.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}
fn key() -> Result<String> {
    // Match earlier versions' mutex to prevent competing writers on the same profile.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err("无法识别当前用户".into());
        }
        let token = owned(token)?;
        let mut bytes = 0;
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut bytes);
        if bytes < std::mem::size_of::<TOKEN_USER>() as u32 || bytes > 65536 {
            return Err("用户信息异常".into());
        }
        let mut buf = vec![0usize; (bytes as usize).div_ceil(size_of::<usize>())];
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buf.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        ) == 0
        {
            return Err("无法读取用户标识".into());
        }
        let info = &*buf.as_ptr().cast::<TOKEN_USER>();
        let mut sid = null_mut();
        if ConvertSidToStringSidW(info.User.Sid, &mut sid) == 0 {
            return Err("用户标识无效".into());
        }
        let mut n = 0;
        while *sid.add(n) != 0 {
            n += 1
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(sid, n));
        LocalFree(sid.cast());
        Ok(format!(r"Local\Hua.Drop.Sync.{s}"))
    }
}

pub(crate) struct Signals {
    _single: OwnedHandle,
    stop: OwnedHandle,
}
impl Signals {
    pub fn new() -> Result<Self> {
        let key = key()?;
        unsafe {
            let raw = CreateMutexW(null(), 0, wide(&key).as_ptr());
            let exists = GetLastError() == ERROR_ALREADY_EXISTS;
            let single = owned(raw)?;
            if exists {
                return Err("已有同步服务在运行".into());
            }
            let stop = owned(CreateEventW(
                null(),
                0,
                0,
                wide(format!("{key}.end")).as_ptr(),
            ))?;
            Ok(Self {
                _single: single,
                stop,
            })
        }
    }
    pub fn signaled(&self, ms: u32) -> bool {
        unsafe { WaitForSingleObject(self.stop.as_raw_handle(), ms) != WAIT_TIMEOUT }
    }
    pub fn signal() -> Result<()> {
        let end = wide(format!("{}.end", key()?));
        unsafe {
            let handle = owned(OpenEventW(EVENT_MODIFY_STATE, 0, end.as_ptr()))?;
            if SetEvent(handle.as_raw_handle()) == 0 {
                return Err("无法关闭同步服务".into());
            }
            Ok(())
        }
    }
}

pub(crate) struct Process {
    pub pid: u32,
    handle: OwnedHandle,
}
impl Process {
    pub fn open(pid: u32, expected: &Path) -> Result<Self> {
        unsafe {
            let handle = owned(OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            ))?;
            let (mut session, mut own) = (0, 0);
            let mut p = vec![0u16; 32768];
            let mut len = p.len() as u32;
            if ProcessIdToSessionId(pid, &mut session) == 0
                || ProcessIdToSessionId(std::process::id(), &mut own) == 0
                || own != session
                || QueryFullProcessImageNameW(handle.as_raw_handle(), 0, p.as_mut_ptr(), &mut len)
                    == 0
                || !String::from_utf16_lossy(&p[..len as usize]).eq_ignore_ascii_case(
                    &expected
                        .to_string_lossy()
                        .trim_start_matches(r"\\?\")
                        .replace('/', "\\"),
                )
            {
                return Err("同步服务身份不符".into());
            }
            Ok(Self { pid, handle })
        }
    }
    pub fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }
    pub fn stop(&self) -> Result<()> {
        if !self.alive() {
            return Ok(());
        }
        Signals::signal()?;
        if unsafe { WaitForSingleObject(self.handle.as_raw_handle(), 10000) } != WAIT_OBJECT_0 {
            return Err("同步服务未按时关闭".into());
        }
        Ok(())
    }
    pub fn owns(&self, port: u16) -> bool {
        // MIB_TCPTABLE_OWNER_PID for AF_INET contains a count, then six DWORDs per entry.
        let mut bytes = 0u32;
        for _ in 0..4 {
            if bytes > 16 * 1024 * 1024 {
                return false;
            }
            let mut table = vec![0u32; (bytes as usize).div_ceil(4)];
            let ptr = if table.is_empty() {
                null_mut()
            } else {
                table.as_mut_ptr().cast()
            };
            let code = unsafe {
                GetExtendedTcpTable(ptr, &mut bytes, 0, 2, TCP_TABLE_OWNER_PID_LISTENER, 0)
            };
            if code == 122 {
                continue;
            }
            if code != 0 || table.is_empty() {
                return false;
            }
            return table[1..]
                .as_chunks::<6>()
                .0
                .iter()
                .take(table[0] as usize)
                .any(|r| {
                    r[5] == self.pid
                        && r[1].to_ne_bytes() == Ipv4Addr::LOCALHOST.octets()
                        && u16::from_be(r[2] as u16) == port
                })
                && self.alive();
        }
        false
    }
}
pub(crate) fn fixed(root: &str) -> bool {
    unsafe { GetDriveTypeW(wide(root).as_ptr()) == DRIVE_FIXED }
}
pub(crate) fn replace(path: &Path, next: &Path, back: Option<&Path>) -> Result<()> {
    let backup = back.map(wide);
    if unsafe {
        ReplaceFileW(
            wide(path).as_ptr(),
            wide(next).as_ptr(),
            backup.as_ref().map_or(null(), |x| x.as_ptr()),
            0,
            null(),
            null(),
        )
    } == 0
    {
        return Err("无法替换同步配置".into());
    }
    Ok(())
}
