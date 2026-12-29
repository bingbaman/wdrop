# SPDX-License-Identifier: GPL-3.0-only
"""Test a local build in new directories. No installation, pairing, or registry edits."""
import argparse, hashlib, os, shutil, subprocess as sp, zipfile
from pathlib import Path

def run(exe, *args, env, expected=0):
    start = sp.STARTUPINFO()
    start.dwFlags |= sp.STARTF_USESHOWWINDOW
    start.wShowWindow = 0
    code = sp.run([str(exe), *map(str, args)], cwd=exe.parent, env=env,
                  startupinfo=start, timeout=100).returncode
    if code != expected:
        raise ValueError(f"{exe.name}: {args[0]} returned {code}")

def digest(p):
    with p.open('rb') as f:
        return hashlib.file_digest(f,"sha256").hexdigest()

def files(root):
    return {p.relative_to(root).as_posix(): digest(p) for p in root.rglob("*") if p.is_file()}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("packages","media_zip","runtime_zip","crosspaste_zip","audio_zip","fresh_workdir"):
        p.add_argument(name, type=Path)
    a=p.parse_args()
    root=a.fresh_workdir.resolve()
    root.mkdir()
    env=dict(os.environ, LOCALAPPDATA=str(root/"local"),APPDATA=str(root/"roaming"))
    full=root/"bundled"
    small=root/"online"
    downloaded=root/"verified"
    for kind,path in (("Setup",small),("Offline",full)):
        exe=(a.packages/f"wdrop-0.8.1-beta.1-{kind}.exe").resolve(strict=True)
        run(exe,"--verify-expand",path,env=env)
        run(exe,"--verify-expand",path,env=env,expected=1)
        print(kind,len(files(path)),"files",exe.stat().st_size,"bytes",digest(exe),flush=True)
    partial=files(small)
    if "Screen/uxplay.exe" not in partial or "Audio/runtime/dotnet.exe" in partial or "Audio/libfdk-aac-2.dll" in partial:
        raise ValueError("wrong optional component set")
    run(small/"wdrop.exe","--verify-media",a.media_zip.resolve(),a.runtime_zip.resolve(),
        a.crosspaste_zip.resolve(),a.audio_zip.resolve(),downloaded,env=env)
    for name in ("Screen","Audio"):
        for f in (downloaded/name).rglob("*"):
            if f.is_file():
                dst=small/f.relative_to(downloaded)
                dst.parent.mkdir(exist_ok=True, parents=True)
                if dst.exists():
                    raise ValueError("overlap")
                shutil.copyfile(f,dst)
    if files(small)!=files(full):
        raise ValueError("rehydrated media mismatch")
    print("Both builds agree after media preparation.",flush=True)
    lib=root/"local/HUA/Link/CrossPaste/3.0.0.3190"
    shutil.copytree(downloaded/"CrossPaste",lib)
    run(small/"Sync/wdrop-sync.exe","--verify",env=env)
    print("Native ABI and pinned library OK.",flush=True)
    env["WDROP_RECEIVER_TEST_ROOT"]=str(full)
    sp.run(["cargo","test","--offline","--locked","--manifest-path",
            str(Path(__file__).resolve().parents[1]/"crates/receivers/Cargo.toml"),
            "--","--include-ignored","--test-threads=1"],check=True,env=env)
if __name__=="__main__":
    main()
