"""Plan and publish only missing assets for verified Gitok release builds."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys


SUFFIXES = {
    "windows": ("windows-x64.zip", "windows-x64-portable.zip", "windows-x64-setup.exe"),
    "linux": ("linux-x86_64.tar.gz", "linux-x86_64.AppImage", "linux-amd64.deb",
              "linux-x86_64.rpm", "linux-x86_64.flatpak"),
    "macos": ("macos-universal.zip", "macos-universal.dmg"),
}


def packages(tag, platform, ad_hoc=False):
    suffixes = SUFFIXES[platform]
    if platform == "macos":
        if ad_hoc:
            suffixes = [name.replace("universal.", "universal-ad-hoc.") for name in suffixes]
        elif not os.getenv("REPAIR_TAG"):
            # A repair checks out a historic tag whose packaging script may
            # predate the Finder archive. Keep its original two-asset contract.
            suffixes = (*suffixes, "macos-universal.dmg.zip")
    return [f"Gitok-{tag[1:]}-{name}" for name in suffixes]


def inventory(tag):
    result = subprocess.run(["gh", "release", "view", tag, "--json", "assets"],
                            capture_output=True, text=True, timeout=60)
    if result.returncode:
        if result.stderr.strip() == "release not found":
            return None
        raise RuntimeError(f"Cannot inspect {tag}: {result.stderr.strip()}")
    return {asset["name"]: asset["state"] == "uploaded" and asset["size"] > 0
            for asset in json.loads(result.stdout)["assets"]}


def missing(tag, platform, assets, ad_hoc):
    assets = assets or {}
    if platform == "macos" and ad_hoc:
        signed = packages(tag, platform)
        if all(assets.get(name) for name in signed):
            return []
        if any(name in assets for name in signed):
            raise RuntimeError("Restore signing to complete the existing signed macOS release.")
    names = packages(tag, platform, ad_hoc)
    for name in names:
        if assets.get(name) is False:
            raise RuntimeError(f"Inspect incomplete GitHub asset {name}. It will not be overwritten.")
    return [name for name in names if name not in assets]


def plan(tag, ad_hoc):
    assets = inventory(tag)
    with open(os.environ["GITHUB_OUTPUT"], "a") as out:
        for platform in SUFFIXES:
            try:
                needed = bool(missing(tag, platform, assets, ad_hoc))
            except RuntimeError as error:
                # Report this platform's issue at publication without blocking the others.
                print(f"::warning::{error}")
                needed = True
            print(f"{platform}={str(needed).lower()}", file=out)


def publish_platform(tag, sha, platform, ad_hoc):
    # Re-read before every upload, including retries of a failed Publish job.
    assets = inventory(tag)
    names = missing(tag, platform, assets, ad_hoc)
    if not names:
        print(f"{platform} already complete.")
        return
    files = []
    for name in names:
        path = Path("dist") / platform / name
        if path.is_symlink() or not path.is_file() or not path.stat().st_size:
            raise RuntimeError(f"Missing or empty package {name}")
        label = ""
        if platform == "macos" and ad_hoc:
            label = f"#{name} (no Developer ID or Apple notarization)"
        files.append(str(path) + label)
    actual = subprocess.check_output(
        ["gh", "api", f"repos/{os.environ['GH_REPO']}/commits/{tag}", "--jq", ".sha"],
        text=True, timeout=60).strip()
    if actual != sha:
        raise RuntimeError(f"Refusing to publish. {tag} no longer points to {sha}.")
    if assets is None and os.getenv("REPAIR_TAG"):
        raise RuntimeError("The release no longer exists. Refusing to recreate it during repair.")
    if assets is None:
        subprocess.run(["gh", "release", "create", tag, "--verify-tag", "--title", tag, *files],
                       check=True, timeout=300)
    else:
        subprocess.run(["gh", "release", "upload", tag, *files], check=True, timeout=300)
    if missing(tag, platform, inventory(tag), ad_hoc):
        raise RuntimeError(f"Incomplete upload for {platform}. Retry this workflow.")
    print(f"Verified {platform} assets on {tag}.")


def publish(tag, sha, platforms, ad_hoc):
    failures = []
    for platform in platforms:
        try:
            publish_platform(tag, sha, platform, ad_hoc)
        except (OSError, RuntimeError, subprocess.SubprocessError, ValueError) as error:
            print(f"::error::{platform} publication failed. {error}", flush=True)
            failures.append(platform)
    if failures:
        raise SystemExit("Retry publication for " + ", ".join(failures))


if __name__ == "__main__":
    repair = os.getenv("REPAIR_TAG")
    ref = repair or os.environ["GITHUB_REF_NAME"]
    if repair:
        if (os.environ.get("GITHUB_REF") != "refs/heads/main"
                or os.environ.get("GITHUB_EVENT_NAME") != "workflow_dispatch"
                or sys.argv[1:] != ["publish"] or os.environ.get("AD_HOC") != "false"
                or os.environ.get("MACOS") != "success"
                or any(os.environ.get(platform) == "success" for platform in ("WINDOWS", "LINUX"))):
            raise SystemExit("Only a signed macOS repair may publish from main.")
    elif os.environ["GITHUB_REF_TYPE"] != "tag":
        raise SystemExit("Expected a release tag.")
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", ref):
        raise SystemExit("Expected a release tag.")
    mode = os.environ["AD_HOC"]
    if mode not in ("true", "false"):
        raise SystemExit("Missing macOS signing mode.")
    if sys.argv[1:] == ["plan"]:
        plan(ref, mode == "true")
    elif sys.argv[1:] == ["publish"]:
        ready = [p for p in SUFFIXES if os.environ[p.upper()] == "success"]
        publish(ref, os.environ["SHA"], ready, mode == "true")
    else:
        raise SystemExit("Expected plan or publish.")
