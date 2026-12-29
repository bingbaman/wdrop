# Build wdrop on Windows x64

The desktop, sync helper and installer have separate locks. For distributable builds, map absolute paths in every Rust compilation, including Setup. For example, set `$env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build/home"+[char]31+"--remap-path-prefix=$PWD=/build/wdrop"` before building. The audio build uses MSBuild PathMap. Verify the expanded binaries for machine-specific paths. Start in a fresh checkout on Windows with Git, the x64 MSVC Rust toolchain, Visual Studio C++ tools and the Windows SDK. The source preview was tested with Rust 1.100.0. Use Python 3.11+ for packaging. Keep the checkout and scratch path short.

## Desktop and isolated tests

```powershell
cargo build --release --locked
cargo run --release --locked -- --preview hover glass --lang en
cargo test --release --locked
cargo test --release --locked --lib --manifest-path crates/receivers/Cargo.toml
cargo test --release --locked --lib --manifest-path crates/control/Cargo.toml
cargo test --release --locked --lib --manifest-path crates/sharing/Cargo.toml
cargo clippy --release --locked -- -D warnings
```

The receiver loopback fixture is opt-in. Only set `WDROP_RECEIVER_TEST_ROOT` to an isolated stage that contains the verified receiver builds. Do not point it at live data. Run snapshots from an empty directory, as they use create-new files. See [the artwork guide](../design/README.md).

## Advanced build with external components

These steps are for maintainers. The desktop alone cannot receive a live stream without its engines. Prepare an isolated **sibling** directory and inspect all download pins before you run scripts. You will need the .NET SDK, Windows tar with Zstandard support, curl and a working C++ build environment. [prepare.py](../eng/receivers/prepare.py) fetches pinned MSYS2 UCRT64 packages and external sources. Download availability, toolchain changes and upstream licensing can affect reproducibility.

```powershell
$repo = (Get-Location).Path
cargo fetch --locked --manifest-path setup/Cargo.toml
cargo build --release --locked --manifest-path crates/sharing/Cargo.toml --bin wdrop-sync
New-Item -ItemType Directory ../wdrop-bin, ../wdrop-build
Copy-Item target/release/wdrop.exe ../wdrop-bin/
Copy-Item crates/sharing/target/release/wdrop-sync.exe ../wdrop-bin/
Set-Location ../wdrop-build
$env:HUA_OUT = Join-Path (Get-Location) stage
python "$repo/eng/receivers/prepare.py"
python "$repo/eng/receivers/build_mirror.py"
python "$repo/eng/receivers/build_audio.py"
```

Stop at the first failed command. These paths assume Cargo's default target directories. Keep `stage/Screen` and `stage/Audio` together. Save the [x64 .NET 8.0.34 runtime](https://builds.dotnet.microsoft.com/dotnet/Runtime/8.0.34/dotnet-runtime-8.0.34-win-x64.zip) as `runtime.zip` in the build directory. Compare its SHA-256 against `DOTNET` in [install.rs](../src/install.rs) **before extraction**. Extract it into `stage/Audio/runtime`. Keep the ZIP next to `stage`.

```powershell
$env:WDROP_RECEIVER_TEST_ROOT = $env:HUA_OUT
cargo test --locked --release --manifest-path "$repo/crates/receivers/Cargo.toml" --lib loopback_receiver_rtsp_info -- --ignored
python "$repo/eng/pack.py" ./stage ../wdrop-bin ../wdrop-packages
```

The packer verifies [receiver digests](../eng/receivers.sha256), [the media list](../eng/screen.list) and installation contents. A new toolchain may produce different bytes. Investigate mismatches and review the upstream sources before changing any pins. The process uses offline Cargo for the installer. Cache its dependencies first.

For the optional installer integration test, obtain the matching CrossPaste Windows archive from the pinned URL in `install.rs`. Verify the hash. Run from the same sibling directory with Bonjour available and local test ports free.

```powershell
python "$repo/eng/verify_installers.py" ../wdrop-packages ./uxplay-windows.zip ./runtime.zip ./crosspaste-3.0.0-3190-windows-amd64.zip ./AirPlay-win-x64.zip ../wdrop-test
```

Verification uses a fresh data directory and expansion-only mode. The online package downloads the external audio DLLs from the pinned upstream archive, the screen runtime and other selected components on demand. The offline variant includes more media files and is used only as a local reference fixture. NekoDrop, drivers and other optional components can still require network access and system consent. Local validation does not clear either installer for redistribution. See [release review](../RELEASING.md).
