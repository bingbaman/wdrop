# wdrop-control

本组件以 GPL-3.0-only 许可发布。完整条款见 [wdrop 根目录 LICENSE](../LICENSE)。

实现参考 [Mirract / iPhoneMirror v1.8.5](https://github.com/RayrenSX/iPhoneMirror/tree/v1.8.5) 的 [BluetoothHidMouseService.cs](https://github.com/RayrenSX/iPhoneMirror/blob/v1.8.5/src/App/Services/BluetoothHidMouseService.cs) 以及该版本的[许可证](https://github.com/RayrenSX/iPhoneMirror/blob/v1.8.5/LICENSE)。上游自有代码由 RayrenSX 与相关贡献者按 GPL-3.0-only 发布。此处独立编写了 Rust 实现，参考了 HID 服务组织、键盘与相对鼠标报告和按设备定向通知的做法。未打包其可执行程序、驱动、媒体库或资源。

[GATT 服务器 API](https://learn.microsoft.com/en-us/windows/uwp/devices-sensors/gatt-server) 通过 Microsoft 的 windows 与 windows-future Rust 绑定调用。其许可证见 [windows-rs](https://github.com/microsoft/windows-rs)。

## 使用边界

只有显式开启后才建立蓝牙服务。电脑需要支持 BLE 外设模式，在 iPhone 上开启「辅助触控」并在「蓝牙」连接该电脑。核对配对设备名和蓝牙地址末六位后确认，三分钟未确认会停止广播。仅同时订阅键盘和鼠标的单台已配对设备可被确认，断线后须重新确认。配对信息由 Windows 管理，此组件不记录按键、不访问剪贴板。

点击前台 UxPlay 镜像的控制区域进入控制。蓝色边框代表控制中，F9 释放并停止。切换应用自动释放按键。输入使用相对鼠标、滚轮与实体键盘键位，输入法由 iOS 处理。没有绝对坐标触控、多指触控或手机保持锁定时的操作能力。

## 验证

在本目录运行 `cargo test --offline --locked`。离线测试使用合成输入，不广播、不配对。真机仍需逐一检查设备名称与配对、焦点边框、键鼠与滚轮、失焦和 F9 释放、蓝牙掉线及镜像进程退出。
