# 快速开始

[English](quick-start.md) · [文档索引](README.md)

## 安装到 Windows x64

[下载在线安装包](https://github.com/cc17816131626-maker/wdrop/releases/download/v0.8.1-beta.1/wdrop-0.8.1-beta.1-Setup.exe)。先退出旧版，双击运行，向导会自动打开。首次使用需要联网下载所选组件。测试版未签名，请核对[发布页的 SHA256SUMS](https://github.com/cc17816131626-maker/wdrop/releases/tag/v0.8.1-beta.1)。普通用户可以直接跳到[连接真机](#连接真机)。

## 先看界面

以下步骤仅适用于从源码预览的开发者。

在 Windows x64 上准备 Git、[Rust MSVC 工具链](https://rustup.rs/)、Visual Studio 生成工具中的「使用 C++ 的桌面开发」及 Windows SDK。在可写的短路径打开 PowerShell。

```powershell
git clone https://github.com/cc17816131626-maker/wdrop.git
cd wdrop
cargo run --locked --release -- --preview hover glass --lang zh
```

首次运行会下载依赖并编译 GPUI。预览窗口约 38 秒后自动关闭。可以切换标签页，配对、真实收发与设备操作停用。将 `hover` 换成 `preferences`、`player` 或 `clipboard` 预览其他界面。用 `--preview drop glass --sample-files --lang zh` 查看模拟收件列表。

正式运行时默认使用液态玻璃。打开「连接设置 → 偏好设置 → 语言」，可选择跟随系统、简体中文或 English。中文 Windows 默认选简体中文，其他显示语言默认选英文。

## 连接真机

通过安装向导配置所需功能。请使用可信专用网络，先了解[权限与历史记录](privacy.md)。

- **隔空播放**。右键托盘猫，进入「安装与配对」，选择「配置并接收」。核对 Bonjour 和防火墙提示。播音乐时点 iPhone 控制中心播放卡片右上角的输出按钮。投画面时点[屏幕镜像](https://support.apple.com/zh-cn/102661)。选中设置页显示的名称，按提示输入配对码。仅音频模式没有配对码。
- **隔空投送**。先核对 [NekoDrop](https://github.com/zheznanohana/nekodrop) 支持的网卡，再决定是否安装驱动和证书。鼠标悬停打开「隔空投送」，用手机分享一张测试照片。点击「收件文件夹」查看文件。唤醒网卡可能短暂中断 Wi-Fi，建议其他功能走有线网络。
- **共享剪贴板**。在同一专用局域网的 Mac 上启动 [CrossPaste](https://github.com/CrossPaste/crosspaste-desktop)，Windows 使用专用以太网。在「安装与配对 → 搜索 Mac」核对设备并输入六位码。要连 iPhone，还需要 Mac 和 iPhone 之间已启用[通用剪贴板](https://support.apple.com/zh-cn/102430)。先用无敏感内容的文字分两段测试。文件和媒体能否粘贴取决于设备和目标应用。

## 托盘与排查

悬停打开面板，图钉常驻，× 关闭。左键默认切换隔空播放，偏好设置里也能改成播放器、静音、隔空投送或剪贴板。关闭设置后仍在托盘运行，点「退出」才会退出程序。

找不到接收端时，检查专用网络、Bonjour、路由器设备隔离及当前接收名称。投送缺失先查无线网卡。剪贴板单向可用时，分别测 Windows ↔ Mac 和 Mac ↔ iPhone，核对配对地址、接力与本地网络权限。

**iPhone 反控仍有误拖动和指针偏移风险，暂不推荐。** 保持实验性功能关闭即可正常镜像。误触时按 F9 停止，再去偏好设置关闭。
