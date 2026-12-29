# Changelog

## 0.8.1-beta.1 · 2026-12-29

First public Windows x64 online installer. The bilingual setup opens automatically. Each feature fetches pinned components as needed. Audio dependencies use a per-file allowlist and an archive digest. The beta has a separate installation directory and private-network rule names. See [the setup guide](docs/quick-start.md).

## 0.8.1-dev.12 · 2026-12-29

First public source snapshot of the Rust + GPUI Windows client.

- Switch between English, Simplified Chinese and the Windows display language in Preferences. Existing configurations retain their pairing data and tray action.
- Preview playback, a sample inbox and clipboard history without connecting a phone. Use `--preview drop glass --sample-files` to populate the file list.
- Keep AirPlay, AirDrop and clipboard sharing independent. Pin the hover panel, close it or pop out a separate player.
- Restrict optional iPhone mouse and keyboard input to an experimental setting. Pointer alignment and unintended drags are unresolved.

[Release notes](docs/releases/0.8.1-dev.12.md) · [Build from source](docs/build.md)
