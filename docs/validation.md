# Validation · 2026-12-29

## 0.8.1-beta.1 · Windows x64

The online setup expanded to 27 files in an isolated directory. Its pinned archives were supplied from a local cache. The resulting directory matched all 401 files of the offline reference by SHA-256, including the 51 additional audio DLLs. A second extraction to the same directory was rejected. The sync library loaded and the native API check passed. Cargo tests passed for the desktop (22), control (49), sharing (18) and receivers (26 including loopback). The 286-version dependency notice inventory and desktop Clippy checks passed. These checks did not install a driver, make new firewall rules, pair live devices or test a clean Windows VM. The online setup is unsigned.

## 0.8.1-dev.12

The Windows x64 source build used rustc 1.100.0. Tests ran on an isolated development machine using cached dependencies. [Build commands](build.md) describe the setup.

| Check | Result |
| --- | --- |
| `cargo build --release --locked --offline` for desktop and sync helper | Passed |
| `cargo test --release --locked --offline` in the four packages | 21 desktop, 49 control, 25 receiver and 18 sharing tests passed |
| `loopback_receiver_rtsp_info` with an isolated receiver stage | 1 additional pass, 114 total |
| `cargo clippy --release --locked --offline -- -D warnings` | Passed for desktop and control |
| `python eng/cargo_credits.py --check` | Inventory matches 283 crate versions. One license-text review remains. |
| GPUI `--preview` renders and simulated language clicks | English to Chinese and Chinese to English passed. Checked the tray, player, setup, preferences, inbox and clipboard. |
| `eng/pack.py` and `eng/verify_installers.py` | Two local builds expanded to 78 and 401 files. Repeat extraction was rejected. Verified component archives and receiver loopback. |

The media stage used existing verified engine builds. This pass did not rebuild all external engines from a cold machine, install production drivers, authorize a new firewall rule, read personal clipboard data or repeat physical iPhone control. It did not establish that every hardware combination supports concurrent use. Preview content is synthetic. No binary is published here.
