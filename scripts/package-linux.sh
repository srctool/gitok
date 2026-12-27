#!/bin/sh
# Bangun Gitok production untuk Linux x86-64, lalu kemas lima format ke dist/.
set -eu
cd "$(dirname "$0")/.."

if [ "$(uname -s)" != Linux ]; then
    echo "scripts/package-linux.sh hanya untuk Linux." >&2
    exit 1
fi
arch=$(uname -m)
if [ "$arch" != x86_64 ]; then
    echo "Paket Linux saat ini hanya untuk x86_64, bukan $arch." >&2
    exit 1
fi

export PATH="$HOME/.cargo/bin:$PATH"
export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked -p gitok-app --features production

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
program="$CARGO_TARGET_DIR/release/gitok"
expected="Gitok $version (local.gitok)"
test "$("$program" --version)" = "$expected"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root="Gitok-$version-linux-x86_64"
payload="$stage/$root"
mkdir -p "$payload" dist
cp "$program" "$payload/gitok"
cp assets/local.gitok.desktop "$payload/local.gitok.desktop"
cp assets/icon.png "$payload/local.gitok.png"
chmod +x "$payload/gitok"

tarball="dist/Gitok-$version-linux-x86_64.tar.gz"
appimage="dist/Gitok-$version-linux-x86_64.AppImage"
deb="dist/Gitok-$version-linux-amd64.deb"
rpm="dist/Gitok-$version-linux-x86_64.rpm"
flatpak="dist/Gitok-$version-linux-x86_64.flatpak"
rm -f "$tarball" "$appimage" "$deb" "$rpm" "$flatpak"
tar -C "$stage" -czf "$tarball" "$root"

# AppImage: program dan pustaka yang dibawanya, tanpa glibc milik sistem.
appdir="$stage/AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/lib"
cp "$program" "$appdir/usr/bin/gitok"
cp assets/local.gitok.desktop "$appdir/local.gitok.desktop"
cp assets/icon.png "$appdir/local.gitok.png"
cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
export LD_LIBRARY_PATH="$here/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$here/usr/bin/gitok" "$@"
EOF
chmod +x "$appdir/AppRun" "$appdir/usr/bin/gitok"
python3 - "$program" "$appdir/usr/lib" <<'PY'
import os, subprocess, sys
program, dest = sys.argv[1], sys.argv[2]
skip = (
    "ld-linux", "libc.so", "libm.so", "libdl.so", "libpthread.so", "librt.so",
    "libresolv.so", "libutil.so", "libanl.so", "libnsl.so", "libBrokenLocale",
)
seen = set()
queue = [program]
while queue:
    current = queue.pop()
    out = subprocess.check_output(["ldd", current], text=True, stderr=subprocess.DEVNULL)
    for line in out.splitlines():
        if "=>" not in line:
            continue
        path = line.split("=>", 1)[1].strip().split(" ", 1)[0]
        if not path.startswith("/") or path in seen:
            continue
        name = os.path.basename(path)
        if name.startswith(skip):
            continue
        seen.add(path)
        target = os.path.join(dest, name)
        if not os.path.exists(target):
            subprocess.check_call(["cp", "-L", path, target])
        queue.append(path)
PY
tool="$stage/appimagetool"
curl -fsSL -o "$tool" \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
echo "e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03  $tool" | sha256sum -c
chmod +x "$tool"
ARCH=x86_64 "$tool" --appimage-extract-and-run "$appdir" "$appimage"

# .deb
debroot="$stage/deb"
mkdir -p "$debroot/DEBIAN" "$debroot/usr/bin" \
  "$debroot/usr/share/applications" \
  "$debroot/usr/share/icons/hicolor/512x512/apps" \
  "$debroot/usr/share/metainfo"
cp "$program" "$debroot/usr/bin/gitok"
cp assets/local.gitok.desktop "$debroot/usr/share/applications/local.gitok.desktop"
cp assets/icon.png "$debroot/usr/share/icons/hicolor/512x512/apps/local.gitok.png"
cp packaging/linux/local.gitok.metainfo.xml "$debroot/usr/share/metainfo/local.gitok.metainfo.xml"
chmod 755 "$debroot/usr/bin/gitok"
cat > "$debroot/DEBIAN/control" <<EOF
Package: gitok
Version: $version
Section: vcs
Priority: optional
Architecture: amd64
Depends: git, libxkbcommon0, libxkbcommon-x11-0, libfontconfig1, libfreetype6, libwayland-client0, libx11-6, libxcb1, libvulkan1, xdg-utils
Maintainer: Gitok <https://github.com/srctool/gitok>
Description: Git client for repositories and submodules
 Gitok opens one project or a workspace of repositories, including nested
 submodules.
EOF
dpkg-deb --build --root-owner-group "$debroot" "$deb"

# .rpm
rpmroot="$stage/rpm"
mkdir -p "$rpmroot/BUILD" "$rpmroot/RPMS" "$rpmroot/SOURCES" "$rpmroot/SPECS" "$rpmroot/SRPMS"
cat > "$rpmroot/SPECS/gitok.spec" <<EOF
Name: gitok
Version: $version
Release: 1
Summary: Git client for repositories and submodules
License: Apache-2.0
URL: https://github.com/srctool/gitok
Requires: git, libxkbcommon, libxkbcommon-x11, fontconfig, freetype, libwayland-client, libX11, libxcb, vulkan-loader, xdg-utils
%description
Gitok opens one project or a workspace of repositories, including nested
submodules.
%install
mkdir -p %{buildroot}/usr/bin
mkdir -p %{buildroot}/usr/share/applications
mkdir -p %{buildroot}/usr/share/icons/hicolor/512x512/apps
mkdir -p %{buildroot}/usr/share/metainfo
cp "$program" %{buildroot}/usr/bin/gitok
cp "$PWD/assets/local.gitok.desktop" %{buildroot}/usr/share/applications/local.gitok.desktop
cp "$PWD/assets/icon.png" %{buildroot}/usr/share/icons/hicolor/512x512/apps/local.gitok.png
cp "$PWD/packaging/linux/local.gitok.metainfo.xml" %{buildroot}/usr/share/metainfo/local.gitok.metainfo.xml
%files
/usr/bin/gitok
/usr/share/applications/local.gitok.desktop
/usr/share/icons/hicolor/512x512/apps/local.gitok.png
/usr/share/metainfo/local.gitok.metainfo.xml
EOF
rpmbuild --define "_topdir $rpmroot" -bb "$rpmroot/SPECS/gitok.spec"
built_rpm=$(find "$rpmroot/RPMS" -name 'gitok-*.rpm' | head -1)
test -n "$built_rpm"
cp "$built_rpm" "$rpm"

# Flatpak. ID aplikasi harus berisi sedikitnya dua titik.
flatpak_id="io.github.srctool.Gitok"
flatpak_stage="$stage/flatpak"
mkdir -p "$flatpak_stage"
cp "$program" "$flatpak_stage/gitok"
cp assets/icon.png "$flatpak_stage/icon.png"
cp packaging/linux/local.gitok.yml "$flatpak_stage/local.gitok.yml"
sed "s/^Icon=local.gitok$/Icon=$flatpak_id/" assets/local.gitok.desktop \
  > "$flatpak_stage/$flatpak_id.desktop"
sed -e "s#<id>local.gitok</id>#<id>$flatpak_id</id>#" \
  -e "s#local.gitok.desktop#$flatpak_id.desktop#" \
  packaging/linux/local.gitok.metainfo.xml \
  > "$flatpak_stage/$flatpak_id.metainfo.xml"
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y flathub org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08
flatpak-builder --user --force-clean --state-dir="$stage/flatpak-builder" \
  --repo="$stage/repo" "$stage/flatpak-build" \
  "$flatpak_stage/local.gitok.yml"
flatpak build-bundle "$stage/repo" "$flatpak" "$flatpak_id"

# Setiap paket harus berisi program production dengan versi yang sama.
check="$stage/check"
mkdir "$check"
tar -C "$check" -xzf "$tarball"
test "$("$check/$root/gitok" --version)" = "$expected"
dpkg-deb --contents "$deb" > "$check/deb.list"
grep -q './usr/bin/gitok' "$check/deb.list"
test "$(dpkg-deb -f "$deb" Version)" = "$version"
rpm -qp --qf '%{VERSION}\n' "$rpm" | grep -qx "$version"
chmod +x "$appimage"
test "$("$appimage" --appimage-extract-and-run --version)" = "$expected"
flatpak install --user -y "$flatpak"
# flatpak run membutuhkan bus sistem. Di lingkungan tanpa systemd, nyalakan dulu.
if [ ! -S /run/dbus/system_bus_socket ]; then
    command -v dbus-daemon >/dev/null
    mkdir -p /run/dbus
    dbus-daemon --system --fork
fi
if [ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then
    command -v dbus-run-session >/dev/null
    flatpak_version=$(dbus-run-session -- flatpak run --command=gitok "$flatpak_id" --version)
else
    flatpak_version=$(flatpak run --command=gitok "$flatpak_id" --version)
fi
test "$flatpak_version" = "$expected"
flatpak uninstall --user -y "$flatpak_id"

echo "Packed: $tarball"
echo "Packed: $appimage"
echo "Packed: $deb"
echo "Packed: $rpm"
echo "Packed: $flatpak"
