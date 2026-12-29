<p align="center"><a href="docs/quick-start.zh.md"><img src="assets/wdrop-banner.png" width="100%" alt="wdrop — Connect to Windows like a Mac."></a></p>

<p align="center"><a href="README.md">English</a> · 简体中文 · <a href="README.tr.md">Türkçe</a></p>

<p align="center">连接 Windows，像连接 Mac 一样。<br>让电脑接着播手机里的播客，镜像 iPhone 屏幕，收照片、粘贴文字，都从托盘里的小猫开始。</p>

```powershell
git clone https://github.com/cc17816131626-maker/wdrop.git
cargo run --release --locked --manifest-path wdrop/Cargo.toml -- --preview hover glass --lang zh
```

<p align="center">源码预览 · Windows x64 · Rust + GPUI · 支持简体中文和英文</p>

<p align="center"><b><a href="docs/quick-start.zh.md">快速开始</a></b> · <a href="docs/README.md">文档</a> · <a href="CHANGELOG.md">更新日志</a> · <a href="CONTRIBUTING.md">参与贡献</a> · <a href="LICENSE">GPLv3 许可</a></p>

<p align="center">在哪款电脑上试过？<a href="https://github.com/cc17816131626-maker/wdrop/issues/new/choose">分享你的使用体验</a>。</p>

上面的命令用模拟数据打开**界面预览**。[连接真机](docs/quick-start.zh.md)需要另外准备组件。隔空投送需要兼容的无线网卡。iPhone 剪贴板通过已配对的 Mac 中转，两端可能保留[剪贴板历史](docs/privacy.md)。实验性反控默认关闭。

<br>

<p align="center"><a href="docs/tour.md"><img src="assets/wdrop-zh.gif" width="85%" alt="wdrop 界面演示，依次展示隔空播放、隔空投送与共享剪贴板"></a></p>
