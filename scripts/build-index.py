#!/usr/bin/env python3
"""Regenerates packages/index.json from the package directories in this repository.

The registry index is the file `cantle install`, `cantle search`, `cantle info`
and `cantle update` read. Each entry records the package name, version,
description, search tags, the directory relative to the registry root, a
checksum over every shipped file and the list of those files.

Checksum algorithm (must match `package_checksum` in the Cantle CLI):
    for each file, sorted by relative path:
        "<relative/path>\\n<sha256 hex of the file bytes>\\n"
    checksum = "sha256:" + sha256 hex of the concatenation

Usage:
    python3 scripts/build-index.py            # write packages/index.json
    python3 scripts/build-index.py --check    # exit 1 when the index is stale
    python3 scripts/build-index.py --root DIR # use another repository root
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys
from pathlib import Path

# Curated search tags for the packages shipped with Cantle. Packages that are
# not listed here get keywords derived from their description.
CURATED_TAGS = {
    "algo": ["algorithms", "sorting", "search", "text"],
    "auth": ["security", "passwords", "sessions", "jwt", "server"],
    "cli": ["cli", "arguments", "terminal", "help"],
    "collections": ["lists", "maps", "functional", "data"],
    "db": ["database", "storage", "json", "persistence", "server"],
    "game": ["game", "2d", "canvas", "sprites", "physics", "tiles"],
    "http": ["web", "http", "server", "routes", "framework"],
    "json": ["json", "parser", "serialization", "data"],
    "mathx": ["math", "numbers", "statistics", "primes"],
    "random": ["random", "seeded", "shuffle", "sampling"],
    "strings": ["text", "strings", "formatting", "case"],
    "term": ["terminal", "ansi", "colors", "tables"],
    "time": ["time", "dates", "clock", "stopwatch"],
}

SKIP_NAMES = {"target", "Cantle.lock"}


def parse_manifest(path: Path) -> dict:
    """Reads the `[package]` table of a Cantle.toml file (flat strings and arrays only)."""
    section = None
    data: dict = {}
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("[") and line.endswith("]"):
            section = line[1:-1].strip()
            continue
        if section != "package" or "=" not in line:
            continue
        key, value = line.split("=", 1)
        key = key.strip()
        value = value.strip()
        if value.startswith('"') and value.endswith('"'):
            data[key] = value[1:-1]
        elif value.startswith("[") and value.endswith("]"):
            items = [v.strip().strip('"') for v in value[1:-1].split(",") if v.strip()]
            data[key] = items
    return data


def package_files(root: Path) -> list:
    """Every shipped file of a package as a sorted list of relative paths."""
    out = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if not d.startswith(".") and d not in SKIP_NAMES)
        for name in sorted(filenames):
            if name.startswith(".") or name in SKIP_NAMES:
                continue
            full = Path(dirpath) / name
            rel = full.relative_to(root).as_posix()
            out.append(rel)
    return sorted(out)


def package_checksum(root: Path, files: list) -> str:
    buf = ""
    for rel in sorted(files):
        digest = hashlib.sha256((root / rel).read_bytes()).hexdigest()
        buf += rel + "\n" + digest + "\n"
    return "sha256:" + hashlib.sha256(buf.encode("utf-8")).hexdigest()


def derive_tags(description: str) -> list:
    tags = []
    for word in "".join(c if c.isalnum() else " " for c in description).split():
        if len(word) < 4:
            continue
        lower = word.lower()
        if lower not in tags:
            tags.append(lower)
        if len(tags) == 6:
            break
    return tags


def build_entry(root: Path, pkg_dir: Path) -> dict:
    manifest = parse_manifest(pkg_dir / "Cantle.toml")
    name = manifest.get("name") or pkg_dir.name
    description = manifest.get("description", "")
    entry = manifest.get("entry", "src/main.cnt")
    if not (pkg_dir / entry).is_file():
        raise SystemExit(f"package `{name}`: entry file `{entry}` is missing")
    files = package_files(pkg_dir)
    tags = CURATED_TAGS.get(name) or derive_tags(description)
    return {
        "name": name,
        "version": manifest.get("version", "0.0.0"),
        "description": description,
        "tags": tags,
        "path": pkg_dir.name,
        "checksum": package_checksum(pkg_dir, files),
        "files": files,
    }


def render(index: dict) -> str:
    return json.dumps(index, indent=2, ensure_ascii=False) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description="Regenerate packages/index.json")
    parser.add_argument("--root", default=None, help="repository root (default: parent of scripts/)")
    parser.add_argument("--out", default=None, help="index path (default: <root>/packages/index.json)")
    parser.add_argument("--check", action="store_true", help="only verify that the index is up to date")
    args = parser.parse_args()

    root = Path(args.root).resolve() if args.root else Path(__file__).resolve().parent.parent
    packages_dir = root / "packages"
    out_path = Path(args.out) if args.out else packages_dir / "index.json"
    if not packages_dir.is_dir():
        raise SystemExit(f"no packages directory at {packages_dir}")

    entries = []
    for pkg_dir in sorted(p for p in packages_dir.iterdir() if p.is_dir()):
        if pkg_dir.name.startswith(".") or not (pkg_dir / "Cantle.toml").is_file():
            continue
        entries.append(build_entry(root, pkg_dir))
    entries.sort(key=lambda e: e["name"])
    text = render({"schema": 1, "packages": entries})

    if args.check:
        current = out_path.read_text(encoding="utf-8") if out_path.exists() else ""
        if current != text:
            print(f"{out_path} is out of date; run scripts/build-index.py")
            return 1
        print(f"{out_path} is up to date ({len(entries)} packages)")
        return 0

    out_path.write_text(text, encoding="utf-8")
    print(f"wrote {out_path} with {len(entries)} packages:")
    for e in entries:
        print(f"  {e['name']} {e['version']}  {e['checksum'][:19]}…  ({len(e['files'])} files)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
