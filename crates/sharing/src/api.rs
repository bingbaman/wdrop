// SPDX-License-Identifier: GPL-3.0-only
//! The 3.0.0.3190 v3 endpoint is local to the owned worker. No redirects,
//! system proxy, system credentials, command-line parameters, or payload logging.
use crate::{
    Result, read_json,
    windows::{Process, wide},
};
use serde_json::Value;
use std::{
    ffi::c_void,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Networking::WinHttp::*;
use zeroize::Zeroizing;

pub(crate) trait Service: Send {
    fn call(&self, route: &str, post: Option<&[u8]>) -> Result<Value>;
    fn stop(&self) -> Result<()>;
}
pub(crate) struct Api {
    process: Process,
    port: u16,
    token: Zeroizing<String>,
}

pub(crate) fn loopback(ep: &Value, expected: u32) -> Result<u16> {
    let bad = "配对服务身份不符";
    if expected == 0 || ep["pid"] != expected || ep["apiVersion"] != 3 {
        return Err(bad.into());
    }
    let digits = ep["socketPath"]
        .as_str()
        .and_then(|v| v.strip_prefix("tcp://127.0.0.1:"))
        .ok_or(bad)?;
    let port = digits.parse::<u16>().map_err(|_| bad)?;
    if port < 1024 || port.to_string() != digits {
        return Err(bad.into());
    }
    Ok(port)
}
impl Api {
    pub fn load(root: &Path, exe: &Path, expected: Option<u32>) -> Result<Self> {
        let mut ep = read_json(&root.join("Data/cli-endpoint.json"))?;
        let pid = ep["pid"]
            .as_u64()
            .and_then(|x| u32::try_from(x).ok())
            .ok_or("同步服务尚未就绪")?;
        let port = loopback(&ep, expected.unwrap_or(pid))?;
        let process = Process::open(pid, exe)?;
        let Value::String(token) = ep["authToken"].take() else {
            return Err("本机认证信息无效".into());
        };
        let token = Zeroizing::new(token);
        if token.len() != 64 || !token.bytes().all(|x| x.is_ascii_hexdigit()) {
            return Err("本机认证信息无效".into());
        }
        Ok(Self {
            process,
            port,
            token,
        })
    }
}

const FAILED: &str = "本机同步组件未响应或配对已过期";
struct Http(*mut c_void);
impl Http {
    fn new(handle: *mut c_void) -> Result<Self> {
        if handle.is_null() {
            Err(FAILED.into())
        } else {
            Ok(Self(handle))
        }
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn check(code: i32) -> Result<()> {
    if code == 0 {
        Err(FAILED.into())
    } else {
        Ok(())
    }
}

impl Service for Api {
    fn stop(&self) -> Result<()> {
        self.process.stop()
    }
    fn call(&self, route: &str, post: Option<&[u8]>) -> Result<Value> {
        if !self.process.owns(self.port) {
            return Err("本机同步端口身份不符".into());
        }
        let body = post.unwrap_or_default();
        let verb = wide(if post.is_some() { "POST" } else { "GET" });
        let url = wide(format!("/cli/{route}"));
        let mut headers = Zeroizing::new(wide(
            "Content-Type: application/json\r\nX-CrossPaste-Cli-Token: ",
        ));
        headers.pop();
        headers.extend(self.token.encode_utf16());
        headers.extend([13, 10, 0]);
        let long = route.starts_with("pair/") && route != "pair/cancel";
        let mut bytes = Zeroizing::new(Vec::new());
        // SAFETY: WinHTTP is used in synchronous mode only. Body, URL, and
        // headers outlive each request, handles close in reverse creation order.
        unsafe {
            let session = Http::new(WinHttpOpen(
                wide("wdrop").as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                null(),
                null(),
                0,
            ))?;
            check(WinHttpSetTimeouts(
                session.0,
                1000,
                1500,
                2000,
                if long { 30000 } else { 2700 },
            ))?;
            let conn = Http::new(WinHttpConnect(
                session.0,
                wide("127.0.0.1").as_ptr(),
                self.port,
                0,
            ))?;
            let req = Http::new(WinHttpOpenRequest(
                conn.0,
                verb.as_ptr(),
                url.as_ptr(),
                null(),
                null(),
                null(),
                0,
            ))?;
            let disabled = WINHTTP_DISABLE_COOKIES
                | WINHTTP_DISABLE_REDIRECTS
                | WINHTTP_DISABLE_AUTHENTICATION;
            check(WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disabled).cast(),
                4,
            ))?;
            let ptr = if body.is_empty() {
                null()
            } else {
                body.as_ptr().cast()
            };
            check(WinHttpSendRequest(
                req.0,
                headers.as_ptr(),
                (headers.len() - 1) as u32,
                ptr,
                body.len() as u32,
                body.len() as u32,
                0,
            ))?;
            check(WinHttpReceiveResponse(req.0, null_mut()))?;
            let mut status = 0u32;
            let mut len = 4u32;
            check(WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut len,
                null_mut(),
            ))?;
            if !(200..300).contains(&status) {
                return Err(FAILED.into());
            }
            let mut chunk = Zeroizing::new([0u8; 8192]);
            let mut n = 0;
            loop {
                check(WinHttpReadData(
                    req.0,
                    chunk.as_mut_ptr().cast(),
                    chunk.len() as u32,
                    &mut n,
                ))?;
                if n == 0 {
                    break;
                }
                if bytes.len() + n as usize > 16 * 1024 * 1024 {
                    return Err("数据超出预览限制".into());
                }
                bytes.extend_from_slice(&chunk[..n as usize]);
            }
        }
        serde_json::from_slice(&bytes).map_err(|_| "本机接口响应无效".into())
    }
}
