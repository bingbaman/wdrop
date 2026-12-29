# SPDX-License-Identifier: GPL-3.0-only
"""Build and round-trip two local wdrop development installers. Python 3.11+.

Usage: python eng/pack.py <stage-with-runtime.zip-next-to-it> <release-bin> <new-dir>
Only the pinned receiver files are imported from the old stage. No release,
installation, account, Bluetooth, network, or enrollment actions are performed.
"""
from __future__ import annotations

import argparse
import hashlib
import io
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parent.parent
ENG = ROOT / "eng"
PRODUCT = "wdrop-0.8.1-beta.1"
LIMIT = 140 * 1024 * 1024  # setup/src/main.rs: upper bound on the embedded zip
Inventory = dict[str, tuple[Path, str]]


def need(ok, why: str):
    if not ok:
        raise ValueError(why)


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def canonical(name: str) -> str:
    name = name.replace("\\", "/")
    for part in name.split("/"):
        reserved = (os.path.isreserved(part) if hasattr(os.path, "isreserved")
                    else PureWindowsPath(part).is_reserved())
        need(part and part not in (".", "..") and ":" not in part and not reserved
             and not part.endswith((" ", ".")) and not any(ord(c) < 32 for c in part),
             f"Invalid relative path {name!r}")
    return name


def source(root: Path, name: str) -> Path:
    path = root / canonical(name)
    need(path.is_file() and path.resolve() == path.absolute(), f"Missing or linked input {name!r}")
    return path


def valid_hash(value: str) -> str:
    need(re.fullmatch(r"[A-Fa-f0-9]{64}", value), "Invalid SHA256 pin")
    return value.lower()


def receiver_pins() -> dict[str, str]:
    pins = {}
    for row in (ENG / "receivers.sha256").read_text("utf-8-sig").splitlines():
        value, rel = row.split(None, 1)
        name = canonical(rel)
        need(name.startswith(("Audio/", "Screen/")) and not name.startswith("Audio/runtime/"),
             f"Unexpected receiver {name}")
        need(name not in pins, f"Duplicate receiver {name}")
        pins[name] = valid_hash(value)
    need({"Audio/AirPlay.exe", "Screen/uxplay.exe"} <= pins.keys(), "Missing receiver pin")
    downloads = {}
    for row in (ENG / "screen.list").read_text("utf-8-sig").splitlines():
        value, original, target = row.split()
        canonical(original)
        name = "Screen/" + canonical(target)
        need(name not in downloads and name.lower().endswith(".dll"),
             f"Invalid downloadable library {name}")
        downloads[name] = valid_hash(value)
    expected = {k: v for k, v in pins.items() if k.startswith("Screen/") and k != "Screen/uxplay.exe"}
    need(expected and downloads == expected, "screen.list disagrees with receivers.sha256")
    return pins


def runtime_pins(stage: Path) -> dict[str, str]:
    # Use the same published .NET archive pin as the first-run downloader.
    install = (ROOT / "src" / "install.rs").read_text("utf-8-sig")
    match = re.search(r'const\s+DOTNET\s*:\s*Asset\s*=\s*\(\s*"https://builds\.dotnet\.microsoft\.com/'
                      r'[^"]+\.zip"\s*,\s*"([a-fA-F0-9]{64})"', install)
    need(match, "Missing DOTNET archive pin in src/install.rs")
    data = source(stage.parent, "runtime.zip").read_bytes()
    need(digest(data) == valid_hash(match[1]), ".NET runtime archive integrity check failed")
    pins = {}
    with zipfile.ZipFile(io.BytesIO(data)) as z:
        for item in z.infolist():
            if item.is_dir():
                continue
            name = "Audio/runtime/" + canonical(item.filename)
            need(name not in pins, f"Duplicate runtime entry {name}")
            pins[name] = digest(z.read(item))
    need("Audio/runtime/dotnet.exe" in pins, "Missing .NET executable")
    return pins


def inventory(stage: Path, binaries: Path) -> Inventory:
    files: Inventory = {}
    names = set()

    def include(name: str, path: Path, expected: str | None = None):
        key = canonical(name).casefold()
        need(key not in names, f"Duplicate item {name}")
        names.add(key)
        actual = sha(path)
        need(not expected or actual == expected, f"SHA256 mismatch in {name}")
        files[name] = (path, actual)

    for name, expected in (receiver_pins() | runtime_pins(stage)).items():
        include(name, source(stage, name), expected)

    need(stage != binaries, "Expected a fresh native release directory")
    for name in ("wdrop.exe", "Sync/wdrop-sync.exe"):
        path = source(binaries, Path(name).name)
        with path.open("rb") as stream:
            need(stream.read(2) == b"MZ", f"Invalid Windows executable {name}")
        include(name, path)
    old = stage / "wdrop.exe"
    if old.is_file() and not old.is_symlink():
        need(sha(old) != files["wdrop.exe"][1], "The old host cannot be packaged")
    for name in ("LICENSE", "THIRD_PARTY_NOTICES.md"):
        include(name, source(ROOT, name))
    notices = sorted((ROOT / "LICENSES").rglob("*"))
    need(any(path.is_file() for path in notices), "Empty license directory")
    for path in notices:
        if path.is_dir():
            continue
        name = path.relative_to(ROOT).as_posix()
        include(name, source(ROOT, name))
    return files


def payload(archive: Path, files: Inventory) -> tuple[int, str]:
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for name, (src, wanted) in sorted(files.items()):
            data = src.read_bytes()
            need(digest(data) == wanted, f"Input changed during build: {name}")
            # Use fixed timestamps; never include source paths, comments or
            # user directory metadata in the archive.
            z.writestr(zipfile.ZipInfo(name), data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
    size = archive.stat().st_size
    need(0 < size <= LIMIT, f"Payload exceeds bootstrap limit: {size}")
    return size, sha(archive)


def build(work: Path, variant: str, files: Inventory) -> Path:
    archive = work / f"{variant}.zip"
    size, expected = payload(archive, files)
    target = work / "cargo"
    env = dict(os.environ, WDROP_LEN=str(size), WDROP_SHA=expected,
               CARGO_TARGET_DIR=str(target))
    subprocess.run(["cargo", "build", "--release", "--offline", "--locked",
                    "--manifest-path", str(ROOT / "setup/Cargo.toml")],
                   cwd=ROOT / "setup", env=env, check=True)
    installer = work / f"{PRODUCT}-{variant}.exe"
    with installer.open("xb") as dst:
        for src in (target / "release/wdrop-setup.exe", archive):
            with src.open("rb") as stream:
                shutil.copyfileobj(stream, dst)
    expanded = work / ("check-" + variant)
    subprocess.run([str(installer), "--verify-expand", str(expanded)], check=True,
                   cwd=work, timeout=180)
    got = {p.relative_to(expanded).as_posix(): sha(p)
           for p in expanded.rglob("*") if p.is_file()}
    need(got == {k: v for k, (_, v) in files.items()}, f"{variant} expansion verification failed")
    print(f"{variant} verified {len(got)} files, {installer.stat().st_size:,} bytes", flush=True)
    return installer


def pack(stage: Path, binaries: Path, out: Path):
    stage = stage.resolve(strict=True)
    binaries = binaries.resolve(strict=True)
    out = out.absolute()
    need(not out.is_symlink() and (not out.exists() or (out.is_dir() and not any(out.iterdir()))),
         "Use a new, empty output directory")
    files = inventory(stage, binaries)
    audio = {}
    for row in (ENG / "audio.list").read_text("ascii").splitlines():
        h, src, rel = row.split()
        name = "Audio/" + canonical(rel)
        need(name not in audio and rel.split("/")[-1] == src, "Invalid audio entry")
        need(files[name][1] == valid_hash(h), "Audio source pin mismatch")
        audio[name] = h
    standard = {name: item for name, item in files.items()
                if name not in audio and (not name.startswith(("Screen/", "Audio/runtime/"))
                                         or name == "Screen/uxplay.exe")}
    bundled_audio = {n for n in standard if n.startswith("Audio/") and n.endswith(".dll")}
    need(bundled_audio == {"Audio/AirPlay.dll", "Audio/System.Diagnostics.EventLog.dll"},
         "The online setup can only embed the receiver and its .NET reference assembly")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="wdpack-", dir=out.parent) as tmp:
        work = Path(tmp)
        builds = [build(work, "Setup", standard), build(work, "Offline", files)]
        out.mkdir(exist_ok=True)
        for path in builds:
            dest = out / path.name
            with path.open("rb") as src, dest.open("xb") as dst:
                shutil.copyfileobj(src, dst)
            expected = sha(path)
            need(sha(dest) == expected, f"Output integrity check failed for {path.name}")
            print(f"{expected}  {path.name}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("stage", "binaries", "output"):
        parser.add_argument(key, type=Path)
    a = parser.parse_args()
    pack(a.stage, a.binaries, a.output)
