# Contributing to wdrop

Start with the [Windows preview](docs/quick-start.md) and the [source map](docs/architecture.md). Small pull requests with one behavior change are easiest to review.

## Before opening a pull request

- Describe how to reproduce the issue, what should change and how you tested it. Separate preview tests from tests on real hardware.
- Format affected Rust packages with `cargo fmt`. Run the relevant [locked tests](docs/build.md). Keep live networking, devices and clipboard tests opt-in.
- Check both languages and both themes for UI changes. Use fictional sample data. Keep translations at the display boundary. Preserve protocol and stored values.
- Avoid new runtime downloads without a source URL, version, checksum, license and consent flow. Ship no proprietary component, token, signing key, device history or private environment file.
- Submit only changes you can license under the project's [GPL-3.0-only](LICENSE) terms. Keep upstream notices and explain third-party contributions.

Please report security concerns through [SECURITY.md](SECURITY.md).
