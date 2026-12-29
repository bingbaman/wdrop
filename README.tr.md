<p align="center"><a href="docs/quick-start.md"><img src="assets/wdrop-banner.png" width="100%" alt="wdrop — Connect to Windows like a Mac."></a></p>

<p align="center"><a href="README.md">English</a> · <a href="README.zh.md">简体中文</a> · Türkçe</p>

<p align="center">iPhone’daki bir podcast’i bilgisayarında dinle, ekranını yansıt veya Windows’a bir fotoğraf gönder.<br>Sistem tepsisindeki kediyle AirPlay, AirDrop ve paylaşılan panoya eriş.</p>

<p align="center"><b><a href="https://github.com/cc17816131626-maker/wdrop/releases/download/v0.8.1-beta.1/wdrop-0.8.1-beta.1-Setup.exe">↓ Windows x64 için indir</a></b> · <a href="https://github.com/cc17816131626-maker/wdrop/releases/tag/v0.8.1-beta.1">GitHub Releases</a><br>Beta 1 · Çevrimiçi kurulum · İngilizce ve Basitleştirilmiş Çince</p>

<p align="center"><b><a href="docs/quick-start.md">Hızlı başlangıç</a></b> · <a href="docs/README.md">Belgeler</a> · <a href="CHANGELOG.md">Değişiklikler</a> · <a href="CONTRIBUTING.md">Katkıda bulun</a> · <a href="LICENSE">GPLv3 lisansı</a></p>

<p align="center">Bilgisayarında denedin mi? <a href="https://github.com/cc17816131626-maker/wdrop/issues/new/choose">Deneyimini paylaş</a>.</p>

[Kurulum](docs/quick-start.md), özellikleri etkinleştirdikçe gerekli bileşenleri indirir. AirDrop için uyumlu Wi-Fi gerekir. iPhone panosu için eşleştirilmiş bir Mac aracılık eder. [Pano geçmişi](docs/privacy.md) iki bilgisayarda da saklanabilir. Deneysel iPhone kontrolü varsayılan olarak kapalıdır.

<br>

<p align="center"><a href="docs/tour.md"><img src="assets/wdrop-en.gif" width="85%" alt="wdrop arayüzünde müzik çalar, alınan dosyalar ve pano geçmişi"></a></p>


<details><summary>Kaynak koddan önizleme</summary>

```powershell
git clone https://github.com/cc17816131626-maker/wdrop.git
cargo run --release --locked --manifest-path wdrop/Cargo.toml -- --preview hover glass --lang en
```

</details>
