"""Sign and notarize a prebuilt release on an ephemeral macOS runner."""
import base64
import json
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile


REQUIRED = ("MACOS_CERTIFICATE_BASE64", "MACOS_CERTIFICATE_PASSWORD",
            "APPLE_API_KEY_BASE64", "APPLE_KEY_ID", "APPLE_ISSUER_ID", "APPLE_TEAM_ID")


def run(*args, capture=False):
    """Never include arguments to security (passwords) in an error report."""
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


def notarize(archive, target, credentials):
    response = json.loads(run("xcrun", "notarytool", "submit", archive, *credentials,
                              "--wait", "--timeout", "30m", "--output-format", "json",
                              capture=True))
    if response.get("status") != "Accepted" or not response.get("id"):
        raise RuntimeError(f"Apple did not accept submission {response.get('id', 'unknown')}")
    print(f"Apple accepted {target.name} ({response['id']})")
    run("xcrun", "stapler", "staple", target)
    run("xcrun", "stapler", "validate", target)


def distribute(app, dmg, folder, keychain, certificate, credentials):
    signing = ("--force", "--sign", certificate, "--keychain", keychain, "--timestamp")
    run("codesign", *signing, "--options", "runtime", app)
    run("codesign", "--verify", "--strict", "--all-architectures", app)
    submission = folder / "submission.zip"
    run("ditto", "-c", "-k", "--keepParent", app, submission)
    notarize(submission, app, credentials)
    run("./scripts/create-macos-dmg.sh", app, dmg)
    run("codesign", *signing, dmg)
    run("codesign", "--verify", "--strict", dmg)
    notarize(dmg, dmg, credentials)


def main(stage):
    if sys.platform != "darwin" or os.getenv("GITHUB_REF_TYPE") != "tag":
        raise RuntimeError("Signing requires a macOS tag build")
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
        key = folder / "notary.p8"
        for path, field in [(p12, "MACOS_CERTIFICATE_BASE64"), (key, "APPLE_API_KEY_BASE64")]:
            path.write_bytes(base64.b64decode("".join(config[field].split()), validate=True))
            path.chmod(0o600)
        credentials = ("--key", key, "--key-id", config["APPLE_KEY_ID"],
                       "--issuer", config["APPLE_ISSUER_ID"])
        password = secrets.token_urlsafe(32)
        run("security", "create-keychain", "-p", password, keychain)
        try:
            run("security", "set-keychain-settings", "-lut", "5400", keychain)
            run("security", "unlock-keychain", "-p", password, keychain)
            run("security", "import", p12, "-k", keychain, "-P", config["MACOS_CERTIFICATE_PASSWORD"],
                "-T", "/usr/bin/codesign")
            run("security", "set-key-partition-list", "-S", "apple-tool:,apple:,codesign:",
                "-s", "-k", password, keychain, capture=True)
            listing = run("security", "find-identity", "-v", "-p", "codesigning",
                          keychain, capture=True)
            certificate = identity(listing, config["APPLE_TEAM_ID"])
            distribute(app, stage / "Gitok.dmg", folder, keychain, certificate, credentials)
        finally:
            run("security", "delete-keychain", keychain)


if __name__ == "__main__":
    main(Path(sys.argv[1]).resolve())
