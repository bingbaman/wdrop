// SPDX-License-Identifier: GPL-3.0-only
//! Narrow, version-pinned ABI for CrossPaste AppHost. The public interface is
//! crates/crosspaste-ffi/src/host.rs at CrossPaste 3.0.0.3190, UniFFI 0.32.
//! No C# shim, desktop process, extra tray, hotkeys or bundled .NET runtime.
use crate::Result;
use libloading::os::windows::Library;
use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, os::windows::fs::OpenOptionsExt, path::Path};
use windows_sys::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32;

const NATIVE: &str = "e599ccb43cb67329f05f526078327e1babce117c654b53975042c8aa90d60031";
const MANAGED: &str = "25abcc820d8ce08b1c1ed9419936040ef2c88f8595d87ec3c15597a3288bbc77";
const CLI: &str = "32c59a24ca235bb8f891f3950cdfae30962b55083bc94cd2136e4ec6ea8f6f19";
const BAD: &str = "同步库缺失或版本校验失败";
pub(crate) const VERSION: &str = "3.0.0.3190";

fn verify(file: &Path, hash: &str) -> Result<File> {
    let mut input = File::options()
        .read(true)
        .share_mode(1)
        .open(file)
        .map_err(|_| BAD)?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 32768];
    loop {
        let n = input.read(&mut buf).map_err(|_| BAD)?;
        if n == 0 {
            break;
        }
        sha.update(&buf[..n]);
    }
    if format!("{:x}", sha.finalize()) != hash {
        return Err(BAD.into());
    }
    Ok(input)
}

#[repr(C)]
#[derive(Default)]
struct Buffer {
    capacity: u64,
    len: u64,
    data: *mut u8,
}
#[repr(C)]
#[derive(Default)]
struct Status {
    code: i8,
    error: Buffer,
}
type Start = unsafe extern "C" fn(*mut Status) -> u64;
type CloneHandle = unsafe extern "C" fn(u64, *mut Status) -> u64;
type Release = unsafe extern "C" fn(u64, *mut Status);
type Running = unsafe extern "C" fn(u64, *mut Status) -> i8;
type FreeBuffer = unsafe extern "C" fn(Buffer, *mut Status);
type Checksum = unsafe extern "C" fn() -> u16;
type Contract = unsafe extern "C" fn() -> u32;

pub(crate) struct Engine {
    start: Start,
    clone_handle: CloneHandle,
    release: Release,
    running: Running,
    shutdown: Release,
    free_buffer: FreeBuffer,
    _dll: Library,
    _lock: File,
}
impl Engine {
    pub fn verified(root: &Path) -> Result<Self> {
        let bin = root.join(VERSION);
        // Optional files in a 0.7 installation are never executed by this backend.
        for (name, hash) in [
            ("bin/CrossPaste.Core.dll", MANAGED),
            ("app/bin/crosspaste-cli.exe", CLI),
        ] {
            let file = bin.join(name);
            if file.try_exists().map_err(|_| BAD)? {
                verify(&file, hash)?;
            }
        }
        let file = bin
            .join("bin/crosspaste_ffi.dll")
            .canonicalize()
            .map_err(|_| BAD)?;
        let lock = verify(&file, NATIVE)?;
        // SAFETY: absolute locked path, exact SHA-256, system DLL search only.
        // Signatures and checksums match the generated bindings for this release.
        unsafe {
            let dll =
                Library::load_with_flags(&file, LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|_| BAD)?;
            macro_rules! symbol {
                ($name:literal,$ty:ty) => {
                    *dll.get::<$ty>($name).map_err(|_| BAD)?
                };
            }
            if symbol!(b"ffi_crosspaste_ffi_uniffi_contract_version", Contract)() != 30
                || symbol!(
                    b"uniffi_crosspaste_ffi_checksum_constructor_apphost_start",
                    Checksum
                )() != 64138
                || symbol!(
                    b"uniffi_crosspaste_ffi_checksum_method_apphost_is_running",
                    Checksum
                )() != 29629
                || symbol!(
                    b"uniffi_crosspaste_ffi_checksum_method_apphost_shutdown",
                    Checksum
                )() != 24171
            {
                return Err(BAD.into());
            }
            Ok(Self {
                start: symbol!(b"uniffi_crosspaste_ffi_fn_constructor_apphost_start", Start),
                clone_handle: symbol!(b"uniffi_crosspaste_ffi_fn_clone_apphost", CloneHandle),
                release: symbol!(b"uniffi_crosspaste_ffi_fn_free_apphost", Release),
                running: symbol!(
                    b"uniffi_crosspaste_ffi_fn_method_apphost_is_running",
                    Running
                ),
                shutdown: symbol!(b"uniffi_crosspaste_ffi_fn_method_apphost_shutdown", Release),
                free_buffer: symbol!(b"ffi_crosspaste_ffi_rustbuffer_free", FreeBuffer),
                _dll: dll,
                _lock: lock,
            })
        }
    }
    fn complete(&self, status: Status) -> Result<()> {
        if status.code == 0 {
            return Ok(());
        }
        if !status.error.data.is_null() {
            // UniFFI owns this allocation. Do not decode or log internal errors.
            unsafe {
                (self.free_buffer)(status.error, &mut Status::default());
            }
        }
        Err("同步库调用失败".into())
    }
    pub fn open(&self) -> Result<Host<'_>> {
        let mut s = Status::default();
        let handle = unsafe { (self.start)(&mut s) };
        self.complete(s)?;
        if handle == 0 {
            return Err("未能启动同步库".into());
        }
        Ok(Host {
            engine: self,
            handle,
        })
    }
}
pub(crate) struct Host<'a> {
    engine: &'a Engine,
    handle: u64,
}
impl Host<'_> {
    // UniFFI consumes one cloned Arc handle per method call.
    fn arg(&self) -> Result<u64> {
        let mut s = Status::default();
        let h = unsafe { (self.engine.clone_handle)(self.handle, &mut s) };
        self.engine.complete(s)?;
        if h == 0 {
            return Err("同步库句柄无效".into());
        }
        Ok(h)
    }
    pub fn running(&self) -> Result<bool> {
        let mut s = Status::default();
        let running = unsafe { (self.engine.running)(self.arg()?, &mut s) };
        self.engine.complete(s)?;
        Ok(running == 1)
    }
}
impl Drop for Host<'_> {
    fn drop(&mut self) {
        if let Ok(arg) = self.arg() {
            let mut s = Status::default();
            unsafe {
                (self.engine.shutdown)(arg, &mut s);
            }
            let _ = self.engine.complete(s);
        }
        let mut s = Status::default();
        unsafe {
            (self.engine.release)(self.handle, &mut s);
        }
        let _ = self.engine.complete(s);
    }
}
