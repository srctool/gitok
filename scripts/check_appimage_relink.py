"""Verify a local Gitok AppImage with a rebuilt, visibly modified libfuse."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

DOCS = Path(__file__).resolve().parents[1] / "docs/licenses/upstream/type2-runtime"
TOOL_SHA256 = "e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03"
MARKER = "Gitok relink test: modified libfuse mounted the image"


def mark_mount(source):
    # Only the success path after fuse_kern_mount and strdup. No changes
    # to the upstream archives, the shipping runtime or the original image.
    anchor = "\treturn 0;\n\nerror_out:\n\tfuse_kern_unmount(mountpoint, fd);"
    text = source.read_text()
    if text.count(anchor) != 1 or MARKER in text:
        raise ValueError("unexpected libfuse mount implementation")
    source.write_text(text.replace(anchor, f'\tfputs("{MARKER}\\n", stderr);\n' + anchor))


def prepare(sources, build):
    subprocess.run(["sha256sum", "-c", "SHA256SUMS"], cwd=DOCS, check=True)
    subprocess.run(["sh", DOCS / "prepare-relink.sh", sources, build], check=True)
    mark_mount(build / "fuse-3.15.0/lib/fuse_lowlevel.c")


def runtime_env():
    env = os.environ.copy()
    env.pop("APPIMAGE_EXTRACT_AND_RUN", None)
    return env


def verify_launch(image, expected, *, mounted):
    env = runtime_env()
    args = [image] if mounted else [image, "--appimage-extract-and-run"]
    result = subprocess.run([*args, "--version"], check=True, timeout=90,
                            capture_output=True, text=True, env=env)
    if result.stdout.strip() != expected:
        raise ValueError(f"unexpected Gitok version: {result.stdout!r}")
    if (MARKER in result.stderr.splitlines()) != mounted:
        raise ValueError(f"unexpected libfuse marker for mounted={mounted}: {result.stderr!r}")


def verify_package(image, tool, version, work):
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        raise ValueError("full relink requires Linux x86-64")
    if not Path("/dev/fuse").is_char_device():
        raise ValueError("full relink requires /dev/fuse")
    if not os.access(tool, os.X_OK):
        raise ValueError("appimagetool must be executable")
    if hashlib.sha256(tool.read_bytes()).hexdigest() != TOOL_SHA256:
        raise ValueError("unexpected appimagetool digest")
    expected = f"Gitok {version} (local.gitok)"
    original = work / "Gitok.AppImage"
    shutil.copyfile(image, original)
    original.chmod(0o700)
    verify_launch(original, expected, mounted=False)
    subprocess.run([original, "--appimage-extract"], cwd=work, check=True,
                   stdout=subprocess.DEVNULL, env=runtime_env())
    appdir = work / "squashfs-root"
    licenses = appdir / "usr/share/licenses/gitok"
    subprocess.run(["diff", "-qr", DOCS, licenses / "type2-runtime"], check=True)
    build = work / "relink"
    prepare(licenses / "runtime-sources", build)
    out = build / "out"
    out.mkdir()
    env = dict(runtime_env(), ARCH="x86_64")
    subprocess.run(["bash", "../scripts/docker/build-with-docker.sh"],
                   cwd=out, env=env, check=True)
    local = work / "Gitok-local.AppImage"
    subprocess.run([tool, "--appimage-extract-and-run", "--runtime-file",
                    out / "runtime-x86_64", appdir, local], env=env, cwd=work, check=True)
    local.chmod(0o700)
    verify_launch(local, expected, mounted=False)
    verify_launch(local, expected, mounted=True)
    print(f"Verified {expected} via extraction and modified libfuse mount")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sources-only", type=Path, help="check preparation only, no Docker or FUSE")
    parser.add_argument("--image", type=Path, help="trusted Gitok AppImage matching this checkout")
    parser.add_argument("--tool", type=Path, help="executable appimagetool AppImage from package-linux.sh")
    parser.add_argument("--version", help="expected Gitok version without v")
    args = parser.parse_args()
    full = (args.image, args.tool, args.version)
    if (args.sources_only and any(full)) or (not args.sources_only and not all(full)):
        parser.error("use --sources-only or all of --image, --tool and --version")
    with tempfile.TemporaryDirectory(prefix="gitok-relink-") as folder:
        work = Path(folder)
        if args.sources_only:
            prepare(args.sources_only.resolve(), work / "relink")
            print("Verified source preparation and local edit only. Build and mount not tested.")
        else:
            verify_package(args.image.resolve(), args.tool.resolve(), args.version, work)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        detail = getattr(error, "stderr", None)
        reason = f"{error}\n{detail.strip()}" if detail else str(error)
        raise SystemExit(f"AppImage relink failed: {reason}") from None
