"""Samakan versi kedua crate dengan tag tanpa memperbarui dependensi."""

import json
import re
import subprocess
import sys
from pathlib import Path


def validate(tag):
    number = r"(?:0|[1-9][0-9]*)"
    if not re.fullmatch(rf"v{number}\.{number}\.{number}", tag):
        raise SystemExit("Expected a tag like v1.2.3")
    return tag[1:]


def workspace(text):
    pattern = r'(?m)(^\[workspace\.package\]\r?\nversion = ")([^"]+)(")'
    match = re.search(pattern, text)
    if not match:
        raise SystemExit("Missing workspace version")
    return match


def number(version):
    return tuple(map(int, version.split(".")))


def updated(tag, text, packages):
    version = validate(tag)
    match = workspace(text)
    old = match[2]
    if number(version) < number(old):
        raise SystemExit("Refusing to downgrade the workspace")
    for name in ("gitok-app", "gitok-core"):
        entry = rf'(?m)(^name = "{name}"\r?\nversion = "){re.escape(old)}(")'
        packages, count = re.subn(entry, rf'\g<1>{version}\2', packages)
        if count != 1:
            raise SystemExit(f"Unexpected lock entry for {name}")
    return text[:match.start(2)] + version + text[match.end(2):], packages


def apply(tag):
    manifest = Path("Cargo.toml")
    lock = Path("Cargo.lock")
    text, packages = updated(tag, manifest.read_bytes().decode(), lock.read_bytes().decode())
    manifest.write_bytes(text.encode())
    lock.write_bytes(packages.encode())


REPO = "srctool/gitok"
SIGNING = {"APPLE_ID", "APPLE_ID_PASSWORD", "APPLE_TEAM_ID",
           "DEV_ID_CERTIFICATE", "DEV_ID_CERTIFICATE_PASSWORD"}


def output(*args):
    try:
        return subprocess.check_output(args, stderr=subprocess.PIPE, timeout=30).decode()
    except (OSError, subprocess.SubprocessError) as exc:
        command = " ".join(args)
        raise SystemExit(f"Cannot run {command}. Check access and try again.") from exc


def api(path):
    return json.loads(output("gh", "api", "--hostname", "github.com", f"repos/{REPO}/{path}"))


def passed_ci(sha):
    if not re.fullmatch("[0-9a-f]{40}", sha):
        raise SystemExit("Expected a full commit SHA")
    runs = api(f"actions/workflows/ci.yml/runs?branch=main&head_sha={sha}&status=success&per_page=100")
    return next((run for run in runs["workflow_runs"]
                 if run["head_sha"] == sha and run["head_branch"] == "main"
                 and run["event"] in ("push", "workflow_dispatch")
                 and run["conclusion"] == "success"), None)


def published(tag, sha):
    version = validate(tag)
    if api(f"commits/{tag}")["sha"] != sha:
        raise SystemExit(f"Refusing to sync a moved tag: {tag}")
    release = api(f"releases/tags/{tag}")
    if (release["tag_name"] != tag or release["draft"] or release["prerelease"]
            or not any(asset["state"] == "uploaded" and asset["size"] > 0
                       and asset["name"].startswith(f"Gitok-{version}-")
                       for asset in release["assets"])):
        raise SystemExit(f"No published packages for {tag}")
    old = workspace(Path("Cargo.toml").read_text())[2]
    if number(version) < number(old):
        print(f"Skipping {tag}. The workspace already uses {old}.")
        return
    apply(tag)


def check(tag):
    validate(tag)
    sha = output("git", "rev-parse", "--verify", "HEAD").strip()
    print(f"Checking {REPO} · {tag} · {sha}", flush=True)
    # Ignore local uncommitted edits, just like a build of the pushed tag.
    updated(tag, output("git", "show", f"{sha}:Cargo.toml"), output("git", "show", f"{sha}:Cargo.lock"))
    errors = []
    if api("git/ref/heads/main")["object"]["sha"] != sha:
        errors.append("HEAD differs from GitHub main. Check the commit before tagging.")
    if any(ref["ref"] == f"refs/tags/{tag}" for ref in api(f"git/matching-refs/tags/{tag}")):
        errors.append(f"{tag} already exists on GitHub. Keep the original tag.")
    if output("git", "tag", "--list", tag).strip():
        errors.append(f"{tag} already exists locally. Inspect the tag before pushing.")
    passed = passed_ci(sha)
    if not passed:
        errors.append(f"No successful main CI for {sha}. Check Actions before tagging.")
    else:
        print("Passed CI:", passed["html_url"])
    result = api("actions/secrets?per_page=100")
    if len(result["secrets"]) != result["total_count"]:
        errors.append("Incomplete repository secret list. Verify signing configuration manually.")
    else:
        missing = SIGNING.difference(item["name"] for item in result["secrets"])
        if missing == SIGNING:
            print("Warning: macOS packages will be labeled ad hoc without Developer ID or notarization.")
        elif missing:
            print("Warning: incomplete macOS signing configuration blocks macOS only. Missing " +
                  ", ".join(sorted(missing)))
        else:
            print("All five macOS signing secret names exist. Values were not tested.")
    if output("git", "rev-parse", "--verify", "HEAD").strip() != sha:
        errors.append("HEAD changed during verification. Run the check again.")
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Preflight passed for {sha}. No tag was created.")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--check":
        check(sys.argv[2])
    elif len(sys.argv) == 3 and sys.argv[1] == "--check-ci":
        if not passed_ci(sys.argv[2]):
            raise SystemExit(f"Wait for CI on main to pass for {sys.argv[2]} and rerun this workflow.")
    elif len(sys.argv) == 4 and sys.argv[1] == "--published":
        published(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 2:
        apply(sys.argv[1])
    else:
        raise SystemExit("Usage: python3 scripts/release-version.py [--check] vX.Y.Z")
