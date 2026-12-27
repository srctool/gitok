"""Samakan versi kedua crate dengan tag tanpa memperbarui dependensi."""

import re
import sys
from pathlib import Path


def apply(tag):
    number = r"(?:0|[1-9][0-9]*)"
    if not re.fullmatch(rf"v{number}\.{number}\.{number}", tag):
        raise SystemExit("Expected a tag like v1.2.3")
    version = tag[1:]
    manifest = Path("Cargo.toml")
    lock = Path("Cargo.lock")
    text = manifest.read_bytes().decode()
    packages = lock.read_bytes().decode()
    pattern = r'(?m)(^\[workspace\.package\]\r?\nversion = ")([^"]+)(")'
    match = re.search(pattern, text)
    if not match:
        raise SystemExit("Missing workspace version")
    old = match[2]
    if tuple(map(int, version.split("."))) < tuple(map(int, old.split("."))):
        raise SystemExit("Refusing to downgrade the workspace")
    for name in ("gitok-app", "gitok-core"):
        entry = rf'(?m)(^name = "{name}"\r?\nversion = "){re.escape(old)}(")'
        packages, count = re.subn(entry, rf'\g<1>{version}\2', packages)
        if count != 1:
            raise SystemExit(f"Unexpected lock entry for {name}")
    manifest.write_bytes((text[:match.start(2)] + version + text[match.end(2):]).encode())
    lock.write_bytes(packages.encode())


if __name__ == "__main__":
    apply(sys.argv[1])
