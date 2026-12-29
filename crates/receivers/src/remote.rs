// SPDX-License-Identifier: GPL-3.0-only
//! DACP control only goes back to a single, currently connected receiver peer.
//! Never follow HTTP redirects, proxy requests or trust a port from metadata.
use crate::{Command, Lan, inbox::system_dir, net::source};
use libloading::Library;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs},
    ptr::null_mut,
    time::Duration,
};
use windows::Win32::Networking::WinSock::{POLLIN, SOCKET, WSAPOLLFD, WSAPoll};

type Ref = *mut c_void;
type Callback = unsafe extern "system" fn(
    Ref,
    u32,
    u32,
    i32,
    *const c_char,
    *const c_char,
    u16,
    u16,
    *const u8,
    Ref,
);
type Resolve = unsafe extern "system" fn(
    *mut Ref,
    u32,
    u32,
    *const c_char,
    *const c_char,
    *const c_char,
    Callback,
    Ref,
) -> i32;
type Sock = unsafe extern "system" fn(Ref) -> i32;
type Process = unsafe extern "system" fn(Ref) -> i32;
type Release = unsafe extern "system" fn(Ref);
struct Service {
    index: u32,
    host: String,
    port: u16,
}
unsafe extern "system" fn resolved(
    _: Ref,
    _: u32,
    index: u32,
    error: i32,
    _: *const c_char,
    host: *const c_char,
    port: u16,
    _: u16,
    _: *const u8,
    ctx: Ref,
) {
    // Called synchronously by DNSServiceProcessResult, while Service is live.
    if error != 0 || ctx.is_null() || host.is_null() {
        return;
    }
    unsafe {
        let service = &mut *ctx.cast::<Service>();
        if service.index == index {
            service.host = CStr::from_ptr(host).to_string_lossy().into_owned();
            service.port = u16::from_be(port);
        }
    }
}
fn resolve_dacp(id: &str, lan: &Lan, ip: Ipv4Addr) -> Option<u16> {
    let name = CString::new(format!("iTunes_Ctrl_{id}")).ok()?;
    let mut service = Service {
        index: lan.index,
        host: String::new(),
        port: 0,
    };
    unsafe {
        // An absolute System32 path prevents DLL search via a working directory.
        let library = Library::new(system_dir(false)?.join("dnssd.dll")).ok()?;
        let resolve = library.get::<Resolve>(b"DNSServiceResolve\0").ok()?;
        let socket = library.get::<Sock>(b"DNSServiceRefSockFD\0").ok()?;
        let process = library.get::<Process>(b"DNSServiceProcessResult\0").ok()?;
        let release = library.get::<Release>(b"DNSServiceRefDeallocate\0").ok()?;
        let mut sd = null_mut();
        if resolve(
            &mut sd,
            0,
            lan.index,
            name.as_ptr(),
            c"_dacp._tcp".as_ptr(),
            c"local.".as_ptr(),
            resolved,
            (&mut service as *mut Service).cast(),
        ) != 0
            || sd.is_null()
        {
            return None;
        }
        let fd = socket(sd);
        let mut evt = WSAPOLLFD {
            fd: SOCKET(fd as usize),
            events: POLLIN,
            ..Default::default()
        };
        let ok = fd >= 0
            && WSAPoll(&mut evt, 1, 2200) > 0
            && evt.revents.0 & POLLIN.0 != 0
            && process(sd) == 0;
        release(sd);
        if !ok {
            return None;
        }
    }
    if service.port < 1024 || !service.host.to_ascii_lowercase().ends_with(".local.") {
        return None;
    }
    let known = (service.host.as_str(), service.port)
        .to_socket_addrs()
        .ok()?
        .any(|peer| peer.ip() == IpAddr::V4(ip));
    known.then_some(service.port)
}
pub(crate) fn parse(line: &str) -> Option<(&str, &str)> {
    let (id, key) = line.strip_prefix("HUA_REMOTE ")?.split_once(' ')?;
    if !(1..=16).contains(&id.len())
        || !id.bytes().all(|v| v.is_ascii_hexdigit())
        || !(1..=10).contains(&key.len())
        || !key.bytes().all(|v| v.is_ascii_digit())
        || key.parse::<u32>().is_err()
    {
        return None;
    }
    Some((id, key))
}

#[derive(Clone)]
pub(crate) struct Remote {
    key: String,
    lan: Lan,
    pid: u32,
    port: u16,
    peer: Ipv4Addr,
    listener: u16,
}
impl Remote {
    pub fn find(line: String, lan: Lan, pid: u32, audio_only: bool) -> Option<Self> {
        let (id, token) = parse(&line)?;
        let listener = if audio_only { 17640 } else { 17641 };
        let peer = source(&lan, listener, pid)?;
        let port = resolve_dacp(id, &lan, peer)?;
        if source(&lan, listener, pid) != Some(peer) {
            return None;
        }
        Some(Self {
            key: token.into(),
            lan,
            pid,
            port,
            peer,
            listener,
        })
    }
    pub fn send(&self, command: Command) -> Option<()> {
        let op = match command {
            Command::PlayPause => "playpause",
            Command::Prev => "previtem",
            Command::Next => "nextitem",
            _ => return None,
        };
        if source(&self.lan, self.listener, self.pid) != Some(self.peer) {
            return None;
        }
        let timeout = Duration::from_secs(3);
        let addr = SocketAddr::new(self.peer.into(), self.port);
        let mut socket = TcpStream::connect_timeout(&addr, timeout).ok()?;
        socket.set_write_timeout(Some(timeout)).ok()?;
        socket.set_read_timeout(Some(timeout)).ok()?;
        if socket.local_addr().ok()?.ip().to_string() != self.lan.ip
            || source(&self.lan, self.listener, self.pid) != Some(self.peer)
        {
            return None;
        }
        write!(socket,"GET /ctrl-int/1/{op} HTTP/1.1\r\nHost: {addr}\r\nActive-Remote: {}\r\nConnection: close\r\n\r\n",self.key).ok()?;
        let mut line = String::new();
        BufReader::new(socket)
            .take(1024)
            .read_line(&mut line)
            .ok()?;
        let mut fields = line.split_whitespace();
        if !line.ends_with('\n') || !matches!(fields.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
            return None;
        }
        let status = fields.next()?.parse::<u16>().ok()?;
        (200..300).contains(&status).then_some(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_invalid_remote_frames() {
        assert!(parse("HUA_REMOTE ABC123 4294967295").is_some());
        for bad in [
            "HUA_REMOTE XY 1",
            "HUA_REMOTE 00000000000000001 1",
            "HUA_REMOTE 2A 1\r\nX:",
            "HUA_REMOTE 2A 4294967296",
            "HUA_REMOTE 1 01 1",
        ] {
            assert!(parse(bad).is_none());
        }
    }
}
