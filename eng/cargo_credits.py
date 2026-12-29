#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Generate Windows build credits from locked, already cached Cargo packages.
No dependency fetch, lockfile changes, build, or target executable is needed.
Run with --check to check the shipped inventory without writing any files.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "LICENSES/rust-libraries.txt"
TARGET = "x86_64-pc-windows-msvc"
APPS = {"D": "Cargo.toml", "I": "setup/Cargo.toml", "S": "crates/sharing/Cargo.toml"}
NAMES = re.compile(
    r"^(?:unlicen[cs]e|licen[cs]es?|copyright|copying|notices?|authors|"
    r"third[-_ ]?party(?:[-_ ]?(?:notices?|licen[cs]es?))?)(?:[_. -]|$)", re.I
)
# Workspace-root MIT files not shipped in these .crate archives. Verified at
# the commits from .cargo_vcs_info.json. The permission paragraphs matched the
# hash below after switching whitespace runs to a single ASCII space.
MIT_SHA = "fe2a9817987f862eaced948f0468c7f51d2fedfc48c5c505b246a49a3870e9a5"
ROOT_MIT = {
    "a55d3e1a18bb9ef0e4bccc9083fb13c3e0ad8969": ("AccessKit/accesskit", "LICENSE-MIT", ""),
    "c88605b96d04431f9c3c792464a0f2f253480e94": ("AccessKit/accesskit", "LICENSE-MIT", ""),
    "db98d26a1a90076a7a894262dcb51117eef643c8": ("nical/lyon", "LICENSE-MIT", "Copyright (c) 2013 Nicolas Silva"),
    "56219c95c658d4f39de7b190d98e57d5773ba241": ("nical/lyon", "LICENSE-MIT", "Copyright (c) 2013 Nicolas Silva"),
    "8271551172eb6fa4cba47369aedd93790c623df9": (
        "aclysma/profiling", "LICENSE-MIT", "Copyright (c) 2020 Philip Degarmo and other contributors"
    ),
    "93f414cd572b5c2781df93dbdc068ed13443d05a": ("nical/rust_debug", "LICENSE", "Copyright (c) 2019 Nicolas Silva"),
    "d0ab9cf7344d702d2d24774d31e5237bde989c14": (
        "DioxusLabs/taffy", "LICENSE", "Copyright (c) 2018 Visly Inc.\nCopyright (c) 2026 Taffy Authors"
    ),
}


def cargo(manifest: str, *args: str) -> str:
    cmd = ["cargo", *args, "--locked", "--offline", "--manifest-path", manifest]
    proc = subprocess.run(cmd, cwd=ROOT, capture_output=True, check=False)
    if proc.returncode:
        raise ValueError(f"{manifest}: cargo {args[0]} failed. Check lockfile and local Cargo cache.")
    return proc.stdout.decode("utf-8")


def resolved(manifest: str) -> dict[tuple[str, str], dict]:
    metadata = json.loads(cargo(manifest, "metadata", "--format-version", "1", "--filter-platform", TARGET))
    tree = cargo(manifest, "tree", "--target", TARGET, "--edges", "normal,build",
                 "--prefix", "none", "--format", "{p}", "--charset", "ascii", "--color", "never")
    included = set()
    for line in tree.splitlines():
        m = re.match(r"^([A-Za-z0-9_-]+) v([^ ]+)", line)
        if not m:
            raise ValueError("Unrecognized Cargo tree line")
        included.add(m.groups())
    packages = {}
    for p in metadata["packages"]:
        key = p["name"], p["version"]
        if key not in included:
            continue
        if key in packages:
            raise ValueError(f"Ambiguous package source for {key}")
        if p["source"] is None:
            if not p["name"].startswith("wdrop") or not Path(p["manifest_path"]).resolve().is_relative_to(ROOT):
                raise ValueError(f"Unclassified local dependency {key}")
        elif not p["source"].startswith("registry+https://github.com/rust-lang/crates.io-index"):
            raise ValueError(f"Unclassified upstream source for {key}")
        packages[key] = p
    if included - packages.keys():
        raise ValueError("cargo tree and cargo metadata disagree")
    return {k: p for k, p in packages.items() if p["source"]}


def documents(package: dict) -> dict[str, str]:
    base = Path(package["manifest_path"]).resolve().parent
    files = []
    if package["license_file"]:
        files.append(base / package["license_file"])
    for parent, dirs, names in os.walk(base):
        dirs.sort()
        for name in sorted(names):
            path = Path(parent) / name
            if NAMES.match(name) or path.parent.name.lower() in {"licenses", "licences"}:
                files.append(path)
    result = {}
    for f in sorted(set(files)):
        if not f.resolve().is_relative_to(base) or f.is_symlink() or f.stat().st_size > 4_000_000:
            raise ValueError(f"Review non-standard notice file in {package['name']}")
        doc = f.read_text(encoding="utf-8-sig").strip()
        if not doc or "\0" in doc:
            raise ValueError(f"Empty or binary notice in {package['name']}")
        result[f.relative_to(base).as_posix()] = doc
    return result


def normalized(text: str) -> str:
    return " ".join(text.split())


def mit_terms(notices) -> str:
    for files in notices.values():
        for text in files.values():
            pos = text.find("Permission is hereby granted")
            if pos >= 0:
                terms = text[pos:]
                if hashlib.sha256(normalized(terms).encode()).hexdigest() == MIT_SHA:
                    return terms
    raise ValueError("Expected cached permission text unavailable")


def missing(package: dict, terms: str) -> dict[str, str]:
    vcs = Path(package["manifest_path"]).parent / ".cargo_vcs_info.json"
    rev = json.loads(vcs.read_text(encoding="utf-8"))["git"]["sha1"]
    if rev in ROOT_MIT and "MIT" in package["license"]:
        repo, file, header = ROOT_MIT[rev]
        url = "https://github.com/" + repo
        if package["repository"] != url:
            raise ValueError("Unexpected MIT source")
        return {f"{url}/blob/{rev}/{file}": f"{header}\n\n{terms}".strip()}
    if (package["name"], package["version"], rev, package["license"]) == (
        "seahash", "4.1.0", "94b632aeac099031c373599313d5b5f0acbbaec0", "MIT"
    ):
        if package["authors"] != ["ticki <ticki@users.noreply.github.com>", "Tom Almeida <tom@tommoa.me>"]:
            raise ValueError("Unexpected SeaHash attribution")
        return {
            "https://docs.rs/crate/seahash/4.1.0/source/Cargo.toml.orig "
            "(MIT declaration, credited to package authors, standard MIT text)":
            "Copyright (c) ticki, Tom Almeida and SeaHash contributors\n\n" + terms
        }
    raise ValueError(f"Review missing license for {package['name']} {package['version']}")


def render() -> tuple[bytes, int, int]:
    packages = {}
    scopes = defaultdict(list)
    for scope, manifest in APPS.items():
        for key, p in resolved(manifest).items():
            if key in packages and p["id"] != packages[key]["id"]:
                raise ValueError(f"Multiple sources for {key}")
            scopes[key].append(scope)
            packages[key] = p
    notices = {k: documents(packages[k]) for k in sorted(packages)}
    terms = mit_terms(notices)
    texts, by_body = [], {}
    lines = [
        "wdrop | Rust dependency credits | " + TARGET,
        f"{len(packages)} package versions. D desktop, I installer, S synchronization worker.",
        "Cargo default features as resolved by each lockfile. Normal and build edges, including",
        "procedural macros and build tools. Dev-only dependencies are excluded. A listing",
        "does not imply that every component is linked into the resulting binaries.",
        "Sources: https://crates.io/crates/<name>/<version>. Each package lists the license",
        "expression from its metadata, authors if present, and notice text references.",
        "Equivalent texts differing only in whitespace share one reference. Some upstream",
        "archives include notices for tests or optional components. These are retained.",
        "The reviewed repository-root MIT files referenced by URL supplied the missing",
        "workspace notices. See the SeaHash entry for the separate package metadata attribution.",
        "Generated with eng/cargo_credits.py. This inventory does not replace a license review.",
    ]
    for key, docs in notices.items():
        p = packages[key]
        if not any((NAMES.match(Path(k).name) or k.lower() in {"licenses/mit.txt", "licenses/apache-2.0.txt"})
                   and not k.upper().startswith(("AUTHORS", "COPYRIGHT", "NOTICE"))
                   for k in docs):
            docs.update(missing(p, terms))
        lines += ["", f"{key[0]} {key[1]} [{''.join(scopes[key])}] | {p['license'] or 'see attached notice'}"]
        if p["authors"]:
            lines.append("Authors: " + ", ".join(p["authors"]))
        for file, text in docs.items():
            body = normalized(text)
            if body not in by_body:
                texts.append(text)
                by_body[body] = len(texts)
            lines.append(f"  [{by_body[body]}] {file}")
    for i, text in enumerate(texts, 1):
        lines += ["", f"============== [{i}] ==============", text]
    output = "\n".join(lines) + "\n"
    if re.search(r"(?i)(?:\b[A-Z]:[\\/]|/users/|/home/|\\\\[^\\\s]+\\|file://|\.cargo[\\/]registry)", output):
        raise ValueError("Potential machine-local path detected in output")
    return output.encode("utf-8"), len(packages), len(texts)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    try:
        data, count, unique = render()
        if args.check:
            if not OUT.exists() or OUT.read_bytes() != data:
                raise ValueError("Stale Rust credits. Rerun eng/cargo_credits.py.")
        elif not OUT.exists() or OUT.read_bytes() != data:
            OUT.write_bytes(data)
    except OSError as err:
        raise SystemExit(f"Local file access failed ({err.errno}). Check Cargo and cached sources.") from None
    except (ValueError, KeyError) as err:
        raise SystemExit(str(err)) from None
    print(f"{count} crate versions / {unique} notice texts / {len(data)} bytes / {data.count(b'REVIEW:')} manual reviews")


if __name__ == "__main__":
    main()
