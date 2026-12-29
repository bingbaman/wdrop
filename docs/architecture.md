# How the tray works

The Windows application owns the tray icon and GPUI windows. A single instance routes commands to the active session. Long-running operations report back to the model through a worker queue. Hover opens three tabs. Pinning keeps that panel open until it is closed or unpinned.

| Entry point | Responsibility |
| --- | --- |
| [main.rs](../src/main.rs) · [ui.rs](../src/ui.rs) | Window lifecycle, preview fixtures and GPUI views |
| [model.rs](../src/model.rs) · [tasks.rs](../src/tasks.rs) | Actions, consent checks, input gating and asynchronous work |
| [i18n.rs](../src/i18n.rs) · [config.rs](../src/config.rs) | Display language, preferences and migration |
| [shell.rs](../src/shell.rs) | Win32 tray, dialogs and window placement |
| [receivers](../crates/receivers/src/lib.rs) | Tracks media sessions and inbox state, supervises external receivers, provides the DeskBox bridge |
| [sharing](../crates/sharing/src/lib.rs) | Sync helper, CrossPaste FFI, pairing, history and authenticated loopback API |
| [control](../crates/control/src/lib.rs) | Optional Bluetooth HID input, focus and release handling |
| [install.rs](../src/install.rs) · [setup](../setup/src/main.rs) | Verifies component archives and extracts a per-user installation |
| [eng](../eng/pack.py) | Pinned upstream builds, notices, packaging and isolated verification |

AirPlay and NekoDrop use separate paths. The desktop does not implement either protocol end to end. The Mac acts as a clipboard relay. The Windows process communicates with CrossPaste on the Mac, and the Mac and iPhone use Apple's Universal Clipboard. A healthy desktop connection alone cannot verify the second hop.

The app preserves internal status messages used by existing integrations. Translate only developer-owned display strings. Keep device names, incoming media, file names and clipboard contents intact. Bluetooth input is independent of screen resolution and window size.

[Build](build.md) · [Permissions](privacy.md) · [External licenses](../THIRD_PARTY_NOTICES.md)
