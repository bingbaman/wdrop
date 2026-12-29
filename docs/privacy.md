# Privacy and permissions

[Setup](quick-start.md) · [中文说明](quick-start.zh.md) · [Source map](architecture.md)

## Before enabling a feature

The preview uses made-up examples. In a normal session, turning on a feature can make your PC visible to nearby devices. Use a trusted private network. Only approve prompts for a device and task you recognize.

| Feature | What changes | What to check |
| --- | --- | --- |
| AirPlay | Bonjour advertises the receiver. Playing media may supply a title, artwork and timing. The mirror displays what is on your phone. | The firewall helper requests the selected local address, interface and private subnet. Audio-only mode accepts sound without a code. Stop reception when finished. |
| AirDrop | NekoDrop can install drivers, a certificate and firmware and temporarily take over a Wi-Fi adapter. | Verify compatibility and the upstream installer before approving. Received files stay in the inbox after you close the panel. |
| Clipboard | CrossPaste monitors clipboard changes when active. Both peers can retain history, including passwords, one-time codes, images and files. | Use only your own Mac. The sync library listens on all IPv4 interfaces. The Windows rule targets the paired Mac on private Ethernet. Check for broader pre-existing rules. |
| iPhone control | Optional Bluetooth discovery and keyboard/mouse reports. A separate confirmation starts input. | Off by default. The pointer may drift or drag without a click. Press F9 to stop. |
| Desktop widget | An optional configured DeskBox widget can show playback data. | Review what is visible when sharing your screen. No widget or personal configuration is bundled. |

**Turning off sync stops the session. It does not erase history.** Check the history controls on both computers and Apple’s [Universal Clipboard settings](https://support.apple.com/en-us/102430). Do not put sensitive content on a shared clipboard. Keep the Mac awake while testing.

## Local data

Windows keeps preferences in `%LOCALAPPDATA%\HUA\Link` for compatibility. The app can reuse earlier settings, device names and pairings. The installation directory is separate. Existing user data is outside the repository. External components maintain their own caches, logs, downloads, trust records and databases. Removing wdrop may leave those in place.

Builds and component setup contact upstream download services. Verify sources and pinned hashes. Keep real account details, device names, addresses, paths, pairing codes, history, logs and screenshots out of public issues. See [security reporting](../SECURITY.md).

## 中文摘要

剪贴板开启后两端可能保留文字、验证码、图片和文件。停止同步不会清除已有历史。同步库监听全部 IPv4 网卡，wdrop 申请的 Windows 防火墙规则限制在专用以太网和指定 Mac。请检查是否存在更宽的旧规则。仅音频模式无需配对码。隔空投送驱动可能接管无线网卡。镜像会展示手机画面，请勿公开个人配置、日志、历史和配对信息。
