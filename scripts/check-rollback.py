"""Uji penggantian manual di folder sementara dengan dua build lokal tepercaya."""

import argparse
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

# Nama arsip, executable di dalam folder aplikasi, lokasi konfigurasi.
LAYOUTS = {
    "darwin": ("macos-universal.zip", "Contents/MacOS/gitok", "Library/Application Support/local.gitok"),
    "win32": ("windows-x64.zip", "Gitok.exe", "AppData/Roaming/Gitok"),
    "linux": ("linux-x86_64.tar.gz", "gitok", ".config/gitok"),
}


def version(archive, suffix):
    number = r"(?:0|[1-9][0-9]*)"
    match = re.fullmatch(rf"Gitok-({number}\.{number}\.{number})-{re.escape(suffix)}", archive.name)
    if not match or not archive.is_file():
        raise ValueError(f"Expected a local Gitok X.Y.Z {suffix} package: {archive}")
    return match[1]


def extract(archive, dest):
    dest.mkdir()
    if sys.platform == "darwin":
        subprocess.run(["ditto", "-x", "-k", archive, dest], check=True)
        app = dest / "Gitok.app"
        subprocess.run(["codesign", "--verify", "--strict", app], check=True)
        return app
    if sys.platform == "linux":
        subprocess.run(["tar", "-xzf", archive, "-C", dest], check=True)
        return dest / archive.name.removesuffix(".tar.gz")
    shutil.unpack_archive(archive, dest, "zip")
    return dest


def exercise(root, previous, candidate, portable=False):
    suffix, binary, folder = LAYOUTS[sys.platform]
    if portable:
        if sys.platform != "win32":
            raise ValueError("Portable archives are only available for Windows")
        suffix = "windows-x64-portable.zip"
    old = version(previous, suffix)
    new = version(candidate, suffix)
    if tuple(map(int, old.split("."))) >= tuple(map(int, new.split("."))):
        raise ValueError("The second package must be newer than the first")
    home = root / "home"
    env = dict(os.environ, HOME=str(home), USERPROFILE=str(home),
               APPDATA=str(home / "AppData/Roaming"), XDG_CONFIG_HOME=str(home / ".config"))
    active = root / "Gitok"
    backup = root / "previous"
    extract(previous, root / "original").rename(active)
    config = active / "data" if portable else home / folder
    config.mkdir(parents=True)
    settings = config / "settings.json"
    settings.write_bytes(b'{"split_diff":true}\n')
    (config / "settings.json.bak").write_bytes(b'{"split_diff":false}\n')
    snapshot = root / "settings-backup"
    shutil.copytree(config, snapshot)

    def verify(app, expected):
        if (app / "portable").is_file() != portable:
            raise ValueError("Unexpected portable marker")
        result = subprocess.check_output([app / binary, "--version"], env=env, text=True)
        if result.strip() != f"Gitok {expected} (local.gitok)":
            raise ValueError(f"Unexpected production version: {result!r}")
        for saved in snapshot.iterdir():
            if saved.read_bytes() != (config / saved.name).read_bytes():
                raise ValueError(f"{saved.name} changed during package replacement")

    verify(active, old)
    # Unduhan terputus. Jangan timpa instalasi dengan arsip yang belum lengkap.
    partial = root / candidate.name
    with candidate.open("rb") as source:
        partial.write_bytes(source.read(1024))
    print("Testing a deliberately truncated archive. An extraction error is expected.", flush=True)
    try:
        extract(partial, root / "partial")
    except (subprocess.CalledProcessError, shutil.ReadError):
        verify(active, old)
    else:
        raise ValueError("Truncated package was accepted")

    staged = extract(candidate, root / "staged")
    if portable and (staged / "data").exists():
        raise ValueError("Portable package must not supply user data")
    verify(staged, new)
    # Simulasikan sumber yang hilang saat aplikasi lama sudah dipindahkan.
    active.rename(backup)
    try:
        (root / "missing").rename(active)
    except FileNotFoundError:
        backup.rename(active)
    verify(active, old)

    if portable:
        shutil.copytree(snapshot, staged / "data")
    active.rename(backup)
    staged.rename(active)
    verify(active, new)
    active.rename(root / "replaced")
    backup.rename(active)
    verify(active, old)
    print(f"Verified {old} -> {new} -> {old}, interrupted extraction and failed replacement")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--portable", action="store_true")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        exercise(Path(temp), args.previous.resolve(), args.candidate.resolve(), args.portable)
