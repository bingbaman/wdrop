<p align="center"><a href="docs/quick-start.md"><img src="assets/wdrop-banner.png" width="100%" alt="wdrop — Connect to Windows like a Mac."></a></p>

<p align="center">English · <a href="README.zh.md">简体中文</a> · <a href="README.tr.md">Türkçe</a></p>

<p align="center">Play an iPhone podcast through your PC. Mirror the screen. Drop a photo into Windows.<br>One cat in the system tray brings AirPlay, AirDrop and a shared clipboard together.</p>

<p align="center"><b><a href="https://github.com/cc17816131626-maker/wdrop/releases/download/v0.8.1-beta.1/wdrop-0.8.1-beta.1-Setup.exe">↓ Download for Windows x64</a></b> · <a href="https://github.com/cc17816131626-maker/wdrop/releases/tag/v0.8.1-beta.1">GitHub Releases</a><br>Beta 1 · Online installer · English and Simplified Chinese</p>

<p align="center"><b><a href="docs/quick-start.md">Quick start</a></b> · <a href="docs/README.md">Docs</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="CONTRIBUTING.md">Contributing</a> · <a href="LICENSE">GPLv3 license</a></p>

<p align="center">Tried it on your PC? <a href="https://github.com/cc17816131626-maker/wdrop/issues/new/choose">Tell us what worked</a>.</p>

[Setup](docs/quick-start.md) downloads components as you enable each feature. AirDrop requires compatible Wi-Fi. The iPhone clipboard uses a paired Mac as a relay and can retain [clipboard history](docs/privacy.md). Experimental iPhone control is off by default.

<br>

<p align="center"><a href="docs/tour.md"><img src="assets/wdrop-en.gif" width="85%" alt="wdrop plays a podcast, receives files and shows clipboard history in demo mode"></a></p>


<details><summary>Preview from source</summary>

```powershell
git clone https://github.com/cc17816131626-maker/wdrop.git
cargo run --release --locked --manifest-path wdrop/Cargo.toml -- --preview hover glass --lang en
```

</details>
