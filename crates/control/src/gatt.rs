// SPDX-License-Identifier: GPL-3.0-only
//! Windows BLE peripheral. Only a single, explicitly accepted, paired client
//! receives directed notifications. No report is broadcast to subscribers.
use crate::hid::{self, Report};
use std::{
    cell::Cell,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows::{
    Devices::Bluetooth::{
        BluetoothAdapter, BluetoothError, BluetoothLEDevice,
        GenericAttributeProfile::{
            GattCharacteristicProperties as Props, GattServiceProviderAdvertisementStatus as Ad, *,
        },
    },
    Foundation::TypedEventHandler,
    Security::Cryptography::CryptographicBuffer as Buffer,
    Win32::Foundation::E_FAIL,
    core::{Error, GUID, HSTRING, Result, RuntimeType},
};
use windows_future::{AsyncStatus, IAsyncOperation};

pub fn err(text: &str) -> Error {
    Error::new(E_FAIL, text)
}
fn radio_failure(stage: &str, error: BluetoothError) -> Error {
    let detail = match error {
        BluetoothError::RadioNotAvailable => "蓝牙无线电不可用",
        BluetoothError::ResourceInUse => "蓝牙资源被占用",
        BluetoothError::DisabledByPolicy => "系统策略禁止",
        BluetoothError::DisabledByUser => "系统蓝牙未开启",
        BluetoothError::ConsentRequired => "需要系统蓝牙授权",
        BluetoothError::NotSupported | BluetoothError::TransportNotSupported => {
            "适配器或驱动不支持"
        }
        _ => "蓝牙服务不可用",
    };
    err(&format!("{stage} · {detail}（{}）", error.0))
}

fn broadcast_status(status: Ad, elapsed: Duration, last_error: BluetoothError) -> Result<bool> {
    if matches!(status, Ad::Started | Ad::StartedWithoutAllAdvertisementData) {
        return Ok(true);
    }
    // Windows may briefly report Aborted/Success while replacing an old
    // advertisement. Do not advertise readiness before the provider is live.
    if elapsed < Duration::from_secs(5) {
        return Ok(false);
    }
    if last_error != BluetoothError::Success {
        return Err(radio_failure("无法启动蓝牙广播", last_error));
    }
    Err(err("Windows 未确认广播已启动，请检查蓝牙及外设模式"))
}

fn pending_status(keys: bool, mouse: bool) -> &'static str {
    match (keys, mouse) {
        (true, false) => "已连接键盘，等待鼠标订阅 · 请开启辅助触控",
        (false, true) => "已连接鼠标，等待键盘订阅",
        (false, false) => "已广播 · 在 iPhone 的蓝牙设置中连接此电脑",
        (true, true) => "等待蓝牙设备恢复连接",
    }
}
const fn id(n: u16) -> GUID {
    GUID::from_values(
        n as u32,
        0,
        0x1000,
        [0x80, 0, 0, 0x80, 0x5f, 0x9b, 0x34, 0xfb],
    )
}

pub struct Setup<'a>(pub &'a AtomicBool);

impl Setup<'_> {
    // Pump no user messages during setup. Cancellation also covers a radio
    // that disappeared while Windows was servicing an asynchronous request.
    fn wait<T: RuntimeType>(&self, op: IAsyncOperation<T>) -> Result<T> {
        let started = Instant::now();
        loop {
            if self.0.load(Ordering::Acquire) || started.elapsed() > Duration::from_secs(8) {
                let _ = op.Cancel();
                return Err(err("蓝牙请求已取消或超时"));
            }
            if op.Status()? != AsyncStatus::Started {
                return op.GetResults();
            }
            thread::sleep(Duration::from_millis(8));
        }
    }

    fn characteristic(
        &self,
        svc: &GattLocalService,
        uuid: u16,
        props: Props,
        value: Option<&[u8]>,
    ) -> Result<GattLocalCharacteristic> {
        let p = GattLocalCharacteristicParameters::new()?;
        p.SetCharacteristicProperties(props)?;
        if let Some(bytes) = value {
            p.SetReadProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
            p.SetStaticValue(&Buffer::CreateFromByteArray(bytes)?)?;
        }
        if props.contains(Props::WriteWithoutResponse) {
            p.SetWriteProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
        }
        let result = self.wait(svc.CreateCharacteristicAsync(id(uuid), &p)?)?;
        let error = result.Error()?;
        if error != BluetoothError::Success {
            return Err(radio_failure(
                &format!("HID 特征 {uuid:04X} 创建失败"),
                error,
            ));
        }
        result.Characteristic()
    }

    fn report(
        &self,
        svc: &GattLocalService,
        key: u8,
        neutral: &[u8],
    ) -> Result<GattLocalCharacteristic> {
        let c = self.characteristic(svc, 0x2a4d, Props::Read | Props::Notify, Some(neutral))?;
        let d = GattLocalDescriptorParameters::new()?;
        d.SetStaticValue(&Buffer::CreateFromByteArray(&[key, 1])?)?;
        d.SetReadProtectionLevel(GattProtectionLevel::EncryptionRequired)?;
        let r = self.wait(c.CreateDescriptorAsync(id(0x2908), &d)?)?;
        let error = r.Error()?;
        if error != BluetoothError::Success {
            return Err(radio_failure("蓝牙报告描述符不可用", error));
        }
        Ok(c)
    }

    pub fn advertise(&self, absolute: bool) -> Result<Server> {
        let adapter = self.wait(BluetoothAdapter::GetDefaultAsync()?)?;
        // IsPeripheralRoleSupported has false negatives on some Windows
        // drivers. Test actual GATT advertising only after the user's opt-in.
        if !adapter.IsLowEnergySupported()? {
            return Err(err("此蓝牙适配器不支持 BLE"));
        }
        let created = self.wait(GattServiceProvider::CreateAsync(id(0x1812))?)?;
        let error = created.Error()?;
        if error != BluetoothError::Success {
            return Err(radio_failure("无法建立蓝牙 HID 服务", error));
        }
        let provider = created.ServiceProvider()?;
        let svc = provider.Service()?;
        // HID 1.11, normally connectable. Report protocol only: no Boot
        // characteristics, protocol switch, or writable keyboard LED report.
        self.characteristic(&svc, 0x2a4a, Props::Read, Some(&[0x11, 1, 0, 2]))?;
        let (map, mouse_id) = if absolute {
            (hid::ABS_MAP, hid::ABS_MOUSE_ID)
        } else {
            (hid::MAP, hid::MOUSE_ID)
        };
        self.characteristic(&svc, 0x2a4b, Props::Read, Some(map))?;
        let point = self.characteristic(&svc, 0x2a4c, Props::WriteWithoutResponse, None)?;
        let keys = self.report(&svc, hid::KEY_ID, &[0; 8])?;
        let mouse = self.report(&svc, mouse_id, &[0; 6])?;

        let suspended = Arc::new(Mutex::new(None::<String>));
        let pause = suspended.clone();
        let handler =
            TypedEventHandler::<GattLocalCharacteristic, GattWriteRequestedEventArgs>::new(
                move |_, args| {
                    let args = args.ok()?;
                    let defer = args.GetDeferral()?;
                    let written = (|| -> Result<()> {
                        let request = args.GetRequestAsync()?.join()?;
                        let mut data = windows::core::Array::new();
                        Buffer::CopyToByteArray(&request.Value()?, &mut data)?;
                        let client = args.Session()?.DeviceId()?.Id()?.to_string_lossy();
                        if !client.is_empty() {
                            let mut current = pause.lock().unwrap_or_else(|e| e.into_inner());
                            match data.as_slice() {
                                [0] => *current = Some(client),
                                [1] if current.as_ref() == Some(&client) => *current = None,
                                _ => {}
                            }
                        }
                        if request.Option()? == GattWriteOption::WriteWithResponse {
                            request.Respond()?;
                        }
                        Ok(())
                    })();
                    defer.Complete()?;
                    written
                },
            );
        let token = point.WriteRequested(&handler)?;
        let params = GattServiceProviderAdvertisingParameters::new()?;
        params.SetIsConnectable(true)?;
        params.SetIsDiscoverable(true)?;
        let failure = Arc::new(AtomicI32::new(BluetoothError::Success.0));
        let record = failure.clone();
        let changed = TypedEventHandler::<
            GattServiceProvider,
            GattServiceProviderAdvertisementStatusChangedEventArgs,
        >::new(move |_, args| {
            let code = args.ok()?.Error()?;
            if code != BluetoothError::Success {
                record.store(code.0, Ordering::Release);
            }
            Ok(())
        });
        let event_token = provider.AdvertisementStatusChanged(&changed)?;
        let server = Server {
            provider,
            keys,
            mouse,
            point,
            token,
            suspended,
            event_token,
            pending: Cell::new(pending_status(false, false)),
        };
        if self.0.load(Ordering::Acquire) {
            return Err(err("蓝牙启动已取消"));
        }
        server.provider.StartAdvertisingWithParameters(&params)?;
        let start = Instant::now();
        while !self.0.load(Ordering::Acquire) {
            if broadcast_status(
                server.provider.AdvertisementStatus()?,
                start.elapsed(),
                BluetoothError(failure.load(Ordering::Acquire)),
            )? {
                return Ok(server);
            }
            thread::sleep(Duration::from_millis(35));
        }
        Err(err("蓝牙启动已取消"))
    }

    pub fn paired_name(&self, id: &str) -> Result<String> {
        let d = self.wait(BluetoothLEDevice::FromIdAsync(&HSTRING::from(id))?)?;
        if !d.DeviceInformation()?.Pairing()?.IsPaired()? {
            return Err(err("请先完成系统蓝牙配对"));
        }
        let name: String = d
            .Name()?
            .to_string_lossy()
            .chars()
            .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '’'))
            .take(32)
            .collect();
        Ok(format!(
            "{} · {:06X}",
            if name.trim().is_empty() {
                "蓝牙设备"
            } else {
                name.trim()
            },
            d.BluetoothAddress()? & 0xff_ffff
        ))
    }
}

pub struct Server {
    provider: GattServiceProvider,
    keys: GattLocalCharacteristic,
    mouse: GattLocalCharacteristic,
    point: GattLocalCharacteristic,
    token: i64,
    suspended: Arc<Mutex<Option<String>>>,
    event_token: i64,
    pub pending: Cell<&'static str>,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self
            .provider
            .RemoveAdvertisementStatusChanged(self.event_token);
        let _ = self.provider.StopAdvertising();
        let _ = self.point.RemoveWriteRequested(self.token);
    }
}

pub struct Route {
    pub id: String,
    keyboard: GattSubscribedClient,
    pointer: GattSubscribedClient,
    sessions: [GattSession; 2],
    watch: Option<SessionWatch>,
}

#[derive(Default)]
struct SessionWatch {
    closed: Arc<AtomicBool>,
    tokens: Vec<(GattSession, i64)>,
}
impl Drop for SessionWatch {
    fn drop(&mut self) {
        for (session, token) in self.tokens.drain(..) {
            let _ = session.RemoveSessionStatusChanged(token);
        }
    }
}

impl Route {
    pub fn watch(mut self) -> Result<Self> {
        let mut watch = SessionWatch::default();
        for session in &self.sessions {
            let closed = watch.closed.clone();
            let change = TypedEventHandler::<GattSession, GattSessionStatusChangedEventArgs>::new(
                move |_, args| {
                    // Latch closure forever, even if Windows subsequently
                    // reuses the same device id and reports Active again.
                    if args.ok().and_then(|a| a.Status()) != Ok(GattSessionStatus::Active) {
                        closed.store(true, Ordering::Release);
                    }
                    Ok(())
                },
            );
            let token = session.SessionStatusChanged(&change)?;
            watch.tokens.push((session.clone(), token));
        }
        self.watch = Some(watch);
        Ok(self)
    }
    fn closed(&self) -> bool {
        self.watch
            .as_ref()
            .is_none_or(|w| w.closed.load(Ordering::Acquire))
    }
    pub fn same_connection(&self, current: &Route) -> bool {
        // The original sessions must still be live. WinRT can return fresh
        // COM wrappers for the same connection; wrapper equality is not an id.
        let active = self.sessions.iter().all(|s| {
            s.SessionStatus() == Ok(GattSessionStatus::Active)
                && s.DeviceId()
                    .and_then(|d| d.Id())
                    .is_ok_and(|value| value.to_string_lossy() == self.id)
        });
        matches_binding(&self.id, &current.id, active, self.closed())
    }
}
fn matches_binding(approved: &str, actual: &str, active: bool, closed: bool) -> bool {
    !approved.is_empty() && approved == actual && active && !closed
}
fn sole_subscriber(n: u32) -> Result<bool> {
    match n {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(err("多台设备已订阅，请断开其他设备后重试")),
    }
}
fn subscriber(
    c: &GattLocalCharacteristic,
) -> Result<Option<(String, GattSubscribedClient, GattSession)>> {
    let list = c.SubscribedClients()?;
    // Do not collapse two sessions with the same identifier during reconnect.
    if !sole_subscriber(list.Size()?)? {
        return Ok(None);
    }
    let client = list.GetAt(0)?;
    let session = client.Session()?;
    if session.SessionStatus()? != GattSessionStatus::Active {
        return Ok(None);
    }
    let id = session.DeviceId()?.Id()?.to_string_lossy();
    Ok((!id.is_empty()).then_some((id, client, session)))
}

impl Server {
    pub fn route(&self) -> Result<Option<Route>> {
        match self.provider.AdvertisementStatus()? {
            Ad::Started | Ad::StartedWithoutAllAdvertisementData => {}
            _ => return Err(err("蓝牙广播已停止，请检查适配器")),
        }
        let pointers = subscriber(&self.mouse)?;
        let keyboards = subscriber(&self.keys)?;
        self.pending
            .set(pending_status(keyboards.is_some(), pointers.is_some()));
        let Some((id, pointer, pointer_session)) = pointers else {
            return Ok(None);
        };
        let Some((keyboard_id, keyboard, keyboard_session)) = keyboards else {
            return Ok(None);
        };
        if keyboard_id != id {
            return Err(err("键盘与鼠标属于不同设备，请断开其他设备"));
        }
        if self
            .suspended
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            == Some(&id)
        {
            return Ok(None);
        }
        Ok(Some(Route {
            id,
            keyboard,
            pointer,
            sessions: [keyboard_session, pointer_session],
            watch: None,
        }))
    }

    pub fn send(
        &self,
        route: &Route,
        report: Report,
        still_allowed: impl FnOnce() -> bool,
    ) -> Result<Option<Transfer>> {
        let bytes = report.bytes();
        let buffer = Buffer::CreateFromByteArray(bytes)?;
        // Resolve a fresh, directed subscriber on every submission, including
        // key/button releases. Never fall back to a stale client or broadcast.
        let current = self.route()?.ok_or_else(|| err("已确认的蓝牙设备已断开"))?;
        let (c, client) = match report {
            Report::Key(_) => (&self.keys, &current.keyboard),
            Report::Pointer(_) => (&self.mouse, &current.pointer),
        };
        if !route.same_connection(&current) || client.MaxNotificationSize()? < bytes.len() as u16 {
            return Err(err("已确认的蓝牙设备已断开"));
        }
        // Session and buffer calls can cross the WinRT boundary. Check focus
        // again immediately before issuing a directed notification.
        if route.closed() || !still_allowed() {
            return Ok(None);
        }
        let op = c.NotifyValueForSubscribedClientAsync(&buffer, client)?;
        Ok(Some(Transfer {
            op,
            len: bytes.len() as u16,
            started: Instant::now(),
        }))
    }
}

pub struct Transfer {
    op: IAsyncOperation<GattClientNotificationResult>,
    len: u16,
    started: Instant,
}

impl Transfer {
    pub fn done(&self) -> Result<bool> {
        if self.op.Status()? == AsyncStatus::Started {
            if self.started.elapsed() > Duration::from_millis(1200) {
                return Err(err("蓝牙发送超时，已退出控制"));
            }
            return Ok(false);
        }
        let result = self.op.GetResults()?;
        if !confirmed(
            result.Status()?,
            result.BytesSent()?,
            self.len,
            result.ProtocolError().is_ok(),
        ) {
            return Err(err("蓝牙报告发送失败，已退出控制"));
        }
        Ok(true)
    }

    pub fn drain(&self) -> bool {
        let until = Instant::now() + Duration::from_millis(90);
        loop {
            match self.done() {
                Ok(true) => return true,
                Ok(false) if Instant::now() < until => thread::sleep(Duration::from_millis(3)),
                _ => return false,
            }
        }
    }
}

fn confirmed(
    status: GattCommunicationStatus,
    sent: u16,
    expected: u16,
    protocol_error: bool,
) -> bool {
    status == GattCommunicationStatus::Success && !protocol_error && sent == expected
}

impl Drop for Transfer {
    fn drop(&mut self) {
        if self.op.Status() == Ok(AsyncStatus::Started) {
            let _ = self.op.Cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_id_cannot_cross_sessions_or_characteristics() {
        assert!(matches_binding("approved", "approved", true, false));
        assert!(!matches_binding("approved", "new", true, false));
        assert!(!matches_binding("approved", "approved", false, false));
        assert!(!matches_binding("approved", "approved", true, true));
        assert!(!matches_binding("", "", true, false));
    }

    #[test]
    fn missing_or_ambiguous_subscribers_are_not_destinations() {
        assert!(!sole_subscriber(0).unwrap());
        assert!(sole_subscriber(1).unwrap());
        assert!(sole_subscriber(2).is_err());
        assert!(sole_subscriber(u32::MAX).is_err());
    }

    #[test]
    fn notification_requires_full_success() {
        assert!(confirmed(GattCommunicationStatus::Success, 8, 8, false));
        assert!(confirmed(GattCommunicationStatus::Success, 6, 6, false));
        assert!(!confirmed(GattCommunicationStatus::Success, 5, 6, false));
        assert!(!confirmed(GattCommunicationStatus::Success, 8, 8, true));
        assert!(!confirmed(
            GattCommunicationStatus::Unreachable,
            6,
            6,
            false
        ));
    }

    #[test]
    fn advertising_false_negative_transition_is_tolerated() {
        for (ms, event) in [(0, Ad::Created), (1, Ad::Stopped), (30, Ad::Aborted)] {
            assert!(
                !broadcast_status(event, Duration::from_millis(ms), BluetoothError::Success)
                    .unwrap()
            );
        }
        assert!(
            broadcast_status(
                Ad::Started,
                Duration::from_millis(110),
                BluetoothError::Success
            )
            .unwrap()
        );
        assert!(
            broadcast_status(
                Ad::StartedWithoutAllAdvertisementData,
                Duration::from_secs(1),
                BluetoothError::Success
            )
            .unwrap()
        );
    }
    #[test]
    fn advertising_timeout_shows_real_error_code() {
        let e = broadcast_status(
            Ad::Aborted,
            Duration::from_secs(5),
            BluetoothError::ResourceInUse,
        )
        .unwrap_err();
        assert!(e.message().contains('2'), "{e:?}");
        assert!(
            broadcast_status(Ad::Stopped, Duration::from_secs(5), BluetoothError::Success).is_err()
        );
        assert!(
            !broadcast_status(
                Ad::Stopped,
                Duration::from_millis(4999),
                BluetoothError::Success
            )
            .unwrap()
        );
    }
    #[test]
    fn subscriber_state_hints_distinguish_missing_channel() {
        assert!(pending_status(false, false).contains("已广播"));
        assert!(pending_status(true, false).contains("等待鼠标"));
        assert!(pending_status(false, true).contains("等待键盘"));
    }
}
