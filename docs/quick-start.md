# Quick start

[简体中文](quick-start.zh.md) · [Guide index](README.md)

## Install on Windows x64

[Download Setup](https://github.com/cc17816131626-maker/wdrop/releases/download/v0.8.1-beta.1/wdrop-0.8.1-beta.1-Setup.exe). Close older versions, run Setup and choose the features you need. The unsigned beta installs for your Windows user. Check [SHA256SUMS](https://github.com/cc17816131626-maker/wdrop/releases/tag/v0.8.1-beta.1) before running it. Internet access is needed for first use. No developer tools are needed.

## Preview

The steps below are optional for developers.

On Windows x64, install Git, a current [Rust MSVC toolchain](https://rustup.rs/), Visual Studio Build Tools with **Desktop development with C++**, and the Windows SDK. Open PowerShell in a short, writable path.

```powershell
git clone https://github.com/cc17816131626-maker/wdrop.git
cd wdrop
cargo run --locked --release -- --preview hover glass --lang en
```

The first build fetches crates and compiles GPUI. The sample window closes after about 38 seconds. The three tabs work. Pairing, file and device actions are disabled in this mode. Try a different starting view with the same executable.

```powershell
.\target\release\wdrop.exe --preview preferences glass --lang zh
.\target\release\wdrop.exe --preview drop glass --sample-files --lang en
.\target\release\wdrop.exe --preview clipboard glass --lang en
```

Omit `glass` for the monochrome preview. The installed UI defaults to Liquid Glass. In **Settings → Preferences → Language**, select **System**, **简体中文** or **English**. System selects Simplified Chinese for Chinese Windows display languages and English otherwise.

## Connect

Use the installed app on a trusted private network. Read [what is stored](privacy.md) before enabling sharing.

1. **AirPlay** — Right-click the tray cat, open **Setup**, then select **Set up**. Review the Bonjour and firewall prompts. For music, select the receiver in the iPhone playback panel. For video, use [Control Center → Screen Mirroring](https://support.apple.com/en-us/102661). Select the name shown in Settings and enter the code if prompted. **Audio only** has no pairing code.
2. **AirDrop** — Install [NekoDrop](https://github.com/zheznanohana/nekodrop) from Setup after checking adapter support. Review its driver and certificate prompts. Hover over the cat and open **AirDrop**. Choose a file on iPhone and share it to the PC. The panel lists received files. Click **Open inbox** to find them. Waking the adapter may interrupt Wi-Fi.
3. **Clipboard** — Start [CrossPaste](https://github.com/CrossPaste/crosspaste-desktop) on a Mac on the same private LAN. Use private Ethernet on Windows. Choose **Setup → Find Mac**, verify the peer and enter its six-digit code. Test with a harmless sentence. For iPhone, also configure [Universal Clipboard](https://support.apple.com/en-us/102430) between the Mac and iPhone. Check both directions separately. Media and file behavior varies by app.

**Tray shortcuts.** Hover for the three tabs. Pin the panel to keep it visible, or close it with ×. Left-click toggles AirPlay by default. Preferences can assign Player, Mute, AirDrop or Clipboard instead. Closing Settings keeps wdrop running. Select **Quit** to leave.

## If something is missing

- **No receiver** — Check the private network, Bonjour service and receiver status. A guest network or multicast isolation can prevent discovery. Check the displayed receiver name, especially after upgrading.
- **No file arrives** — Check NekoDrop and the adapter first. Prefer wired Ethernet for the other features when using a dedicated Wi-Fi adapter.
- **Clipboard works on only two devices** — Test Mac ↔ iPhone and Windows ↔ Mac separately. Review Handoff, local network access and the paired Mac address. Do not disable the firewall to debug.
- **The phone pointer drags items** — Press F9 and disable experimental control in Preferences. Ordinary mirroring works with it off.
