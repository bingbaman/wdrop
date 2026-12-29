// SPDX-License-Identifier: GPL-3.0-only
use crate::Lan;
use std::{mem::size_of, net::Ipv4Addr, ptr::null};
use windows::{
    Win32::{
        Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER, RPC_E_CHANGED_MODE},
        Media::Audio::*,
        NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
        Networking::{
            NetworkListManager::*,
            WinSock::{AF_INET, SOCKADDR_IN},
        },
        System::Com::*,
    },
    core::{GUID, Interface},
};

struct Apartment(bool);
impl Apartment {
    fn enter() -> Option<Self> {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        if hr.is_ok() || hr == RPC_E_CHANGED_MODE {
            Some(Self(hr.is_ok()))
        } else {
            None
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn trusted_interfaces() -> Option<Vec<GUID>> {
    // The category must come from the same adapter, never from a global flag.
    unsafe {
        let manager: INetworkListManager =
            CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        let connections = manager.GetNetworkConnections().ok()?;
        let mut result = vec![];
        loop {
            let mut row = [None];
            let mut count = 0;
            connections.Next(&mut row, Some(&mut count)).ok()?;
            if count == 0 {
                break;
            }
            let entry = row[0].take()?;
            if entry.GetNetwork().and_then(|n| n.GetCategory()).ok()
                == Some(NLM_NETWORK_CATEGORY_PRIVATE)
                && let Ok(id) = entry.GetAdapterId()
            {
                result.push(id);
            }
        }
        Some(result)
    }
}

/// Return an active private Windows profile with a private IPv4 address and
/// gateway. A profile change or discovery failure also stops an active receiver.
pub fn find_network() -> Option<Lan> {
    let _com = Apartment::enter()?;
    let trusted = trusted_interfaces()?;
    let mut bytes = 16 * 1024u32;
    for _ in 0..3 {
        if bytes == 0 || bytes > 8 * 1024 * 1024 {
            return None;
        }
        // Keep a stable aligned allocation for the API's linked lists.
        let mut buffer = vec![0u64; (bytes as usize).div_ceil(8)];
        let mut ptr = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        let mut result = None;
        unsafe {
            let status = GetAdaptersAddresses(
                AF_INET.0 as u32,
                GAA_FLAG_INCLUDE_GATEWAYS,
                None,
                Some(ptr),
                &mut bytes,
            );
            if status == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if status != 0 {
                return None;
            }
            while let Some(adapter) = ptr.as_ref() {
                ptr = adapter.Next;
                let wifi = adapter.IfType == IF_TYPE_IEEE80211;
                if (!wifi && adapter.IfType != IF_TYPE_ETHERNET_CSMACD)
                    || adapter.OperStatus != IfOperStatusUp
                    || adapter.FirstGatewayAddress.is_null()
                {
                    continue;
                }
                let mut guid = GUID::zeroed();
                if ConvertInterfaceLuidToGuid(&adapter.Luid, &mut guid).is_err()
                    || !trusted.contains(&guid)
                {
                    continue;
                }
                let mut addr = adapter.FirstUnicastAddress;
                while let Some(item) = addr.as_ref() {
                    addr = item.Next;
                    if item.Address.lpSockaddr.is_null()
                        || item.Address.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32
                    {
                        continue;
                    }
                    let v4 = &*item.Address.lpSockaddr.cast::<SOCKADDR_IN>();
                    if v4.sin_family != AF_INET {
                        continue;
                    }
                    let ip = Ipv4Addr::from(v4.sin_addr.S_un.S_addr.to_ne_bytes());
                    let index = adapter.Anonymous1.Anonymous.IfIndex;
                    if !ip.is_private() || index == 0 || adapter.FriendlyName.is_null() {
                        continue;
                    }
                    let name = adapter.FriendlyName.to_string().ok()?;
                    if result.is_none() || !wifi {
                        result = Some(Lan {
                            name,
                            ip: ip.to_string(),
                            index,
                            wifi,
                        });
                    }
                    if !wifi {
                        return result;
                    }
                    break;
                }
            }
        }
        return result;
    }
    None
}

fn select_peer(
    rows: &[MIB_TCPROW_OWNER_PID],
    ip: Ipv4Addr,
    port: u16,
    pid: u32,
) -> Option<Ipv4Addr> {
    let mut peer = None;
    for row in rows {
        if row.dwOwningPid != pid
            || pid == 0
            || row.dwState != MIB_TCP_STATE_ESTAB.0 as u32
            || row.dwLocalAddr.to_ne_bytes() != ip.octets()
            || u16::from_be(row.dwLocalPort as u16) != port
        {
            continue;
        }
        let other = Ipv4Addr::from(row.dwRemoteAddr.to_ne_bytes());
        if !other.is_private() || other == ip || peer.is_some_and(|p| p != other) {
            return None;
        }
        peer = Some(other);
    }
    peer
}

pub(crate) fn source(lan: &Lan, port: u16, pid: u32) -> Option<Ipv4Addr> {
    let ip = lan.ip.parse().ok()?;
    let mut size = 4u32;
    for _ in 0..3 {
        if !(4..=16 * 1024 * 1024).contains(&size) {
            return None;
        }
        let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
        unsafe {
            let status = GetExtendedTcpTable(
                Some(buffer.as_mut_ptr().cast()),
                &mut size,
                false,
                AF_INET.0 as u32,
                TCP_TABLE_OWNER_PID_CONNECTIONS,
                0,
            );
            if status == ERROR_INSUFFICIENT_BUFFER.0 {
                continue;
            }
            let len = buffer[0] as usize;
            if status != 0 || len > (buffer.len() - 1) * 4 / size_of::<MIB_TCPROW_OWNER_PID>() {
                return None;
            }
            let rows = std::slice::from_raw_parts(buffer.as_ptr().add(1).cast(), len);
            return select_peer(rows, ip, port, pid);
        }
    }
    None
}

// Access only the receiver's ISimpleAudioVolume. No endpoint volume writes.
pub(crate) fn session(pid: u32, volume: Option<f32>, toggle: bool) -> Option<(f32, bool)> {
    if pid == 0 || volume.is_some_and(|v| !v.is_finite()) {
        return None;
    }
    let _com = Apartment::enter()?;
    let mut result = None;
    let mut target = None;
    unsafe {
        let manager: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let all = manager
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .ok()?;
        for i in 0..all.GetCount().ok()? {
            let Ok(list) = all
                .Item(i)
                .and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                .and_then(|m| m.GetSessionEnumerator())
            else {
                continue;
            };
            for n in 0..list.GetCount().unwrap_or(0) {
                let Ok(audio) = list
                    .GetSession(n)
                    .and_then(|s| s.cast::<IAudioSessionControl2>())
                else {
                    continue;
                };
                if audio.GetProcessId().ok() != Some(pid) {
                    continue;
                }
                let Ok(control) = audio.cast::<ISimpleAudioVolume>() else {
                    continue;
                };
                if let Some(v) = volume {
                    control.SetMasterVolume(v.clamp(0., 1.), null()).ok()?;
                    control.SetMute(false, null()).ok()?;
                }
                if toggle {
                    let muted = *target.get_or_insert(!control.GetMute().ok()?.as_bool());
                    control.SetMute(muted, null()).ok()?;
                }
                if result.is_none() || audio.GetState().ok() == Some(AudioSessionStateActive) {
                    result = Some((
                        control.GetMasterVolume().ok()?,
                        control.GetMute().ok()?.as_bool(),
                    ));
                }
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn require_one_receiver_owned_peer() {
        let local = Ipv4Addr::new(192, 168, 2, 3);
        let remote = Ipv4Addr::new(192, 168, 2, 5);
        let row = MIB_TCPROW_OWNER_PID {
            dwLocalAddr: u32::from_ne_bytes(local.octets()),
            dwRemoteAddr: u32::from_ne_bytes(remote.octets()),
            dwLocalPort: 17641u16.to_be() as u32,
            dwState: MIB_TCP_STATE_ESTAB.0 as u32,
            dwOwningPid: 44,
            ..Default::default()
        };
        assert_eq!(select_peer(&[row, row], local, 17641, 44), Some(remote));
        assert_eq!(select_peer(&[row], local, 17641, 1), None);
        assert_eq!(select_peer(&[row], local, 17640, 44), None);
        let mut other = row;
        other.dwRemoteAddr = u32::from_ne_bytes([192, 168, 2, 8]);
        assert_eq!(select_peer(&[other, row], local, 17641, 44), None);
        other.dwRemoteAddr = u32::from_ne_bytes([127, 0, 0, 1]);
        assert_eq!(select_peer(&[other], local, 17641, 44), None);
    }
}
