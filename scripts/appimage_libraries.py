"""Salin pustaka AppImage dan catat paket Debian asal beserta atribusinya."""
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

SYSTEM = (
    "ld-linux", "libc.so", "libm.so", "libdl.so", "libpthread.so", "librt.so",
    "libresolv.so", "libutil.so", "libanl.so", "libnsl.so", "libBrokenLocale",
)


def dependencies(output):
    for line in output.splitlines():
        if "=>" not in line:
            continue
        path = line.split("=>", 1)[1].strip().split(" (0x", 1)[0]
        if not path.startswith("/"):
            raise ValueError(f"Cannot resolve library: {line.strip()}")
        if not Path(path).name.startswith(SYSTEM):
            yield Path(path)


def package_for(path):
    # ldd dapat menampilkan /lib, sementara dpkg merekam /usr/lib, atau sebaliknya.
    candidates = [str(path), str(path.resolve())]
    for candidate in candidates.copy():
        if candidate.startswith("/usr/lib/"):
            candidates.append(candidate[4:])
        elif candidate.startswith("/lib/"):
            candidates.append("/usr" + candidate)
    for candidate in dict.fromkeys(candidates):
        result = subprocess.run(
            ["dpkg-query", "-S", candidate], capture_output=True, text=True
        )
        if result.returncode:
            continue
        for line in result.stdout.splitlines():
            owner, _, file = line.partition(": ")
            if file == candidate and re.fullmatch(r"[a-z0-9.+-]+(:[a-z0-9-]+)?", owner):
                version = subprocess.check_output(
                    ["dpkg-query", "-W", "-f=${Version}", owner], text=True
                )
                return owner, version
    raise ValueError(f"No Debian package owns {path}")


def bundle(program, dest, output, doc=Path("/usr/share/doc"),
           common=Path("/usr/share/common-licenses")):
    queue = [program]
    copied = {}
    notices = {}
    while queue:
        current = queue.pop()
        listing = subprocess.check_output(
            ["ldd", str(current)], text=True, env={**os.environ, "LC_ALL": "C"}
        )
        for path in dependencies(listing):
            if path.name in copied:
                if not copied[path.name][0].samefile(path):
                    raise ValueError(f"Conflicting libraries: {path.name}")
                continue
            owner, version = package_for(path)
            source = doc / owner.split(":")[0] / "copyright"
            if not source.is_file() or not source.stat().st_size:
                raise ValueError(f"Missing notice for {owner}: {source}")
            notices[owner] = source
            copied[path.name] = path, owner, version
            shutil.copyfile(path, dest / path.name)
            queue.append(path)
    if not copied:
        raise ValueError("No bundled libraries found")
    lines = ["AppImage shared libraries", ""]
    for name, (_, owner, version) in sorted(copied.items()):
        lines.append(f"{name}  {owner}  {version}")
    with output.open("wb") as file:
        file.write(("\n".join(lines) + "\n").encode())
        for owner, path in sorted(notices.items()):
            file.write(f"\n===== {owner} =====\n".encode())
            file.write(path.read_bytes())
        # Berkas copyright Debian sering merujuk ke teks bersama di luar AppDir.
        for path in sorted(common.iterdir()):
            if path.is_file() and not path.is_symlink():
                file.write(f"\n===== /usr/share/common-licenses/{path.name} =====\n".encode())
                file.write(path.read_bytes())


if __name__ == "__main__":
    bundle(*(Path(arg) for arg in sys.argv[1:]))
