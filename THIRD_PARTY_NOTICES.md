# Third-party notices · 第三方声明

wdrop publishes its original source under [GPL-3.0-only](LICENSE).
The individual upstream projects keep their own licenses. This tree includes
adaptation scripts and license texts. It does not ship their executables,
drivers, certificates, codecs or services.

The Windows sync helper loads the CrossPaste FFI library directly. Review
the combined program, matching source and network access obligations under
[AGPLv3 section 13](LICENSES/CrossPaste-AGPL3.txt) before distributing that combination.
The process boundary alone does not settle those obligations. The Mirract
reference is documented in [the control crate](crates/control/NOTICE.md).
See [the build guide](docs/build.md) for exact inputs and [the release
checklist](RELEASING.md) for open reviews.

本项目自研源码采用 GPL-3.0-only。第三方项目保留原许可。源码仓库不提供打包好的外部组件。
发布任何组合制品前，还需按实际版本、依赖关系及分发方式逐项核验。

| 模块 | 当前使用方式 | 上游与许可 |
| --- | --- | --- |
| 桌面界面 | 原生 Rust 桌面实现。此仓库不包含 React Bits Pro 源码、组件或下载。 | [GPUI 0.3.0](https://crates.io/crates/gpui) 及平台实现，Apache-2.0。编译依赖参见 LICENSES/rust-libraries.txt。 |
| 运行库 | 纯音频接收器使用独立 .NET 8.0.34。主程序和同步宿主为 Rust。 | [官方声明](LICENSES/DotNet-Notices.txt)，8.0 具体声明在 Audio/runtime 内。 |
| Windows 音量 | 纯音频外部引擎包含 NAudio.Core 与 NAudio.Wasapi 2.2.1 | [NAudio 2.2.1](https://github.com/naudio/NAudio/blob/v2.2.1/license.txt)，[MIT](LICENSES/NAudio-MIT.txt)。上游许可文件署名 Mark Heath 2020，NuGet 元数据署名 © Mark Heath 2023。随应用分发时附声明。 |
| 投送 | 外置服务、命名管道与官方客户端。未附服务、驱动、固件或证书 | [NekoDrop 3.7.4](https://github.com/zheznanohana/nekodrop/releases/tag/v3.7.4)；[旧文件](https://github.com/zheznanohana/nekodrop/blob/7241036f0b6722e22d64293ec78034ed057125b3/app/NekoDrop.Contracts/PipeTrust.cs) 标为 [GPL-2.0-only](LICENSES/NekoDrop-GPL2.txt)。用户选择安装后由向导下载官方版本。 |
| 剪贴板 | 独立 Rust 同步进程直接加载校验后的上游 FFI。通过认证回环 API 访问状态和配对。 | [CrossPaste 3.0.0.3190](https://github.com/CrossPaste/crosspaste-desktop/blob/3.0.0.3190/LICENSE)，[AGPLv3](LICENSES/CrossPaste-AGPL3.txt)。按包含受保护库的组合评估 Sync、对应源码及第 13 条。独立进程本身不能确定作品边界。 |
| 音频与镜像 | 外置接收器。eng/receivers/build_mirror.py 含基于上游的替换片段，2026-12-29 调整网卡、配对提示、配置隔离和播放状态回报。另加尺寸、解码帧计数与连接事件，未记录画面或输入内容 | [UxPlay 固定提交](https://github.com/FDH2/UxPlay/tree/026f9ba0a59d41002958e32f594c50d4be12c687)，[GPL-3.0-or-later](LICENSES/UxPlay-GPL3.txt)。保留 [llhttp](LICENSES/llhttp-MIT.txt) 与 [playfair](LICENSES/UxPlay-lib-playfair.md) 的单独声明。 |
| 仅音频 | 外置接收器。eng/receivers/build_audio.py 含基于上游的替换片段，2026-12-29 调整监听地址、名称、音频输出和播放状态回报 | [Airplay2OnWindows 固定提交](https://github.com/YimingZhanshen/Airplay2OnWindows/tree/8e1e03d35f9e8b3254c4ffc529c2ef78b0995847)，[MIT](LICENSES/Airplay2OnWindows-MIT.txt)。FDK-AAC 另有[许可与专利声明](LICENSES/FDK-AAC-NOTICE.txt)。 |
| 外部媒体运行库 | 构建脚本可另取 [uxplay-windows 2.0.0.1736](https://github.com/leapbtw/uxplay-windows/releases/tag/2.0.0.1736) 中的运行库，此仓库不含 DLL | 参考[软件包声明](LICENSES/uxplay-windows.rtf)。打包 FFmpeg 时须按[实际配置](https://ffmpeg.org/legal.html)核对。GStreamer 插件、Bonjour、OpenSSL、MSYS2 和其他传递依赖另行核查。 |
| 桌面组件 | DeskBox 可选，通过本机标准输入输出向指定组件推送播放状态 | 本目录没有 DeskBox 本体、组件包或真实组件配置。单独取得相应分发权后才可随包提供。 |
| 蓝牙控制 | 参考 [Mirract v1.8.5](https://github.com/RayrenSX/iPhoneMirror/tree/v1.8.5) 的 HID 设计，Rust 实现相对鼠标与实验性绝对坐标报告 | RayrenSX 和贡献者，GPL-3.0-only。详见 LICENSES/Mirract-reference.md。 |


## Windows online setup 0.8.1-beta.1

The setup EXE includes the desktop, the sync host, the modified UxPlay and
Airplay2OnWindows executables, the .NET EventLog reference assembly and
these notices. The [tagged source and build instructions](https://github.com/cc17816131626-maker/wdrop/tree/v0.8.1-beta.1/docs/build.md)
include the exact receiver revisions and build scripts. See the pinned upstreams
above and [receiver inputs](https://github.com/cc17816131626-maker/wdrop/blob/v0.8.1-beta.1/eng/receivers/prepare.py).
For Microsoft System.Diagnostics.EventLog see the included .NET notices and
[.NET sources](https://github.com/dotnet/runtime/tree/v8.0.0/src/libraries/System.Diagnostics.EventLog).
The Windows desktop and installer do not include CrossPaste's FFI DLL,
NekoDrop, Wi-Fi drivers, Bonjour, the external GStreamer plugins or FDK AAC.
When selected, these dependencies are downloaded from the pinned upstreams.
For the optional CrossPaste component, see [its complete upstream project](https://github.com/CrossPaste/crosspaste-desktop/tree/3.0.0.3190)
and the [matching sync host source](https://github.com/cc17816131626-maker/wdrop/tree/v0.8.1-beta.1/crates/sharing).
Do not distribute a locally assembled offline image without reviewing its additional components.

## Artwork and names

The cat designs, banner and demo sources are in [design](design/README.md).
The banner uses [Fraunces](https://github.com/undercasetype/Fraunces) under the
[SIL Open Font License](https://github.com/google/fonts/blob/main/ofl/fraunces/OFL.txt).
No font binaries are bundled. The presentation takes inspiration from
[reverse-api-engineer](https://github.com/kalil0321/reverse-api-engineer).
Its artwork, code and demo footage are not bundled.

The optional MP4 render uses a [separately licensed recording](design/fast-cut.md). The repository contains the silent animations and excludes that audio.

AirPlay, AirDrop, iPhone and Mac are trademarks of Apple Inc. Windows is a
trademark of Microsoft. wdrop is an independent project with no endorsement
from those companies or the upstream projects.
