"""Sign and notarize a prebuilt release on an ephemeral macOS runner."""
import base64
import json
import os
from pathlib import Path
import re
import secrets
import shlex
import subprocess
import sys
import tempfile


REQUIRED = ("DEV_ID_CERTIFICATE", "DEV_ID_CERTIFICATE_PASSWORD",
            "APPLE_ID", "APPLE_ID_PASSWORD", "APPLE_TEAM_ID")
NOTARY_PROFILE = "gitok-notary"


def run(*args, capture=False):
    """Keep security and notarytool arguments out of error reports."""
    result = subprocess.run(args, check=False, text=True, stdout=subprocess.PIPE if capture else None)
    if result.returncode:
        raise RuntimeError(f"{args[0]} failed with exit code {result.returncode}")
    return result.stdout


def identity(listing, team):
    candidates = [line.split()[1] for line in listing.splitlines()
                  if re.fullmatch(r'\s*\d+\) [0-9A-Fa-f]{40} "Developer ID Application: .+ \('
                                  + re.escape(team) + r'\)"\s*', line)]
    if len(candidates) != 1:
        raise RuntimeError("Expected one valid Developer ID Application identity for the team")
    return candidates[0]


def notarize(archive, target, keychain):
    response = json.loads(run("xcrun", "notarytool", "submit", archive,
                              "--keychain-profile", NOTARY_PROFILE, "--keychain", keychain,
                              "--wait", "--timeout", "30m", "--output-format", "json",
                              capture=True))
    if response.get("status") != "Accepted" or not response.get("id"):
        raise RuntimeError(f"Apple did not accept submission {response.get('id', 'unknown')}")
    print(f"Apple accepted {target.name} ({response['id']})")
    run("xcrun", "stapler", "staple", target)
    run("xcrun", "stapler", "validate", target)


def distribute(app, dmg, folder, keychain, certificate):
    # codesign resolves the fingerprint through the user search list. Only
    # notarytool needs the explicit path to its credentials profile.
    signing = ("--force", "--sign", certificate, "--timestamp")
    run("codesign", *signing, "--options", "runtime", app)
    run("codesign", "--verify", "--strict", "--all-architectures", app)
    submission = folder / "submission.zip"
    run("ditto", "-c", "-k", "--keepParent", app, submission)
    notarize(submission, app, keychain)
    run("./scripts/create-macos-dmg.sh", app, dmg)
    run("codesign", *signing, dmg)
    run("codesign", "--verify", "--strict", dmg)
    notarize(dmg, dmg, keychain)


def main(stage):
    repair = (os.getenv("GITHUB_EVENT_NAME") == "workflow_dispatch"
              and os.getenv("GITHUB_REF") == "refs/heads/main"
              and re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", os.getenv("REPAIR_TAG", "")))
    if sys.platform != "darwin" or not (os.getenv("GITHUB_REF_TYPE") == "tag" or repair):
        raise RuntimeError("Signing requires a macOS tag build or an approved repair from main")
    config = {name: os.environ.pop(name, "") for name in REQUIRED}
    missing = [key for key, value in config.items() if not value]
    if missing:
        raise RuntimeError("Missing signing secrets: " + ", ".join(missing))
    app = stage / "Gitok.app"
    if set(run("lipo", "-archs", app / "Contents/MacOS/gitok", capture=True).split()) != {"arm64", "x86_64"}:
        raise RuntimeError("Expected a universal Gitok application")
    with tempfile.TemporaryDirectory() as scratch:
        folder = Path(scratch)
        keychain = folder / "release.keychain-db"
        p12 = folder / "certificate.p12"
        p12.write_bytes(base64.b64decode("".join(config["DEV_ID_CERTIFICATE"].split()), validate=True))
        p12.chmod(0o600)
        password = secrets.token_urlsafe(32)
        previous = shlex.split(run("security", "list-keychains", "-d", "user", capture=True))
        run("security", "create-keychain", "-p", password, keychain)
        try:
            run("security", "set-keychain-settings", "-lut", "5400", keychain)
            run("security", "unlock-keychain", "-p", password, keychain)
            run("security", "import", p12, "-k", keychain, "-P", config["DEV_ID_CERTIFICATE_PASSWORD"],
                "-T", "/usr/bin/codesign")
            run("security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:",
                "-s", "-k", password, keychain, capture=True)
            run("security", "list-keychains", "-d", "user", "-s", keychain, *previous)
            listing = run("security", "find-identity", "-v", "-p", "codesigning",
                          keychain, capture=True)
            certificate = identity(listing, config["APPLE_TEAM_ID"])
            visible = run("security", "find-identity", "-v", "-p", "codesigning", capture=True)
            if not any(line.split()[1:2] == [certificate] for line in visible.splitlines()):
                raise RuntimeError("Imported Developer ID is missing from the keychain search list")
            run("xcrun", "notarytool", "store-credentials", NOTARY_PROFILE,
                "--apple-id", config["APPLE_ID"], "--password", config["APPLE_ID_PASSWORD"],
                "--team-id", config["APPLE_TEAM_ID"], "--keychain", keychain, "--validate")
            distribute(app, stage / "Gitok.dmg", folder, keychain, certificate)
        finally:
            try:
                run("security", "list-keychains", "-d", "user", "-s", *previous)
            finally:
                run("security", "delete-keychain", keychain)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
