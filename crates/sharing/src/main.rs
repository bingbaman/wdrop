// SPDX-License-Identifier: GPL-3.0-only
#![windows_subsystem = "windows"]
fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(mode) = args.next() else {
        return 1.into();
    };
    if args.next().is_some() {
        return 1.into();
    }
    match wdrop_sharing::worker(mode.to_str().unwrap_or_default()) {
        Ok(()) => 0.into(),
        Err(_) => 8.into(),
    }
}
