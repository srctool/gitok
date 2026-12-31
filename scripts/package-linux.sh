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
verify_program() {
    LC_ALL=C readelf -h "$1" > "$stage/elf-header"
    grep -Eq 'Class:[[:space:]]+ELF64$' "$stage/elf-header"
    grep -Eq 'Machine:[[:space:]]+Advanced Micro Devices X86-64$' "$stage/elf-header"
    test "$("$1" --version)" = "$expected"
}

stage=$(mktemp -d)
stage=$(cd "$stage" && pwd -P)
trap 'rm -rf "$stage"' EXIT
verify_program "$program"
notices="$stage/notices"
python3 scripts/license-inventory.py --package-notices "$notices" --binary "$program"
copy_notices() {
    mkdir -p "$1"
    cp "$notices/LICENSE" "$notices/THIRD-PARTY-NOTICES.txt" "$1/"
}
verify_notices() {
    cmp "$notices/LICENSE" "$1/LICENSE"
    cmp "$notices/THIRD-PARTY-NOTICES.txt" "$1/THIRD-PARTY-NOTICES.txt"
}
root="Gitok-$version-linux-x86_64"
payload="$stage/$root"
mkdir -p "$payload" dist
copy_notices "$payload"
cp "$program" "$payload/gitok"
cp assets/local.gitok.desktop "$payload/local.gitok.desktop"
# Flatpak menolak ikon di atas 512 px. Pakai ukuran yang sama untuk hicolor.
icon="$stage/icon.png"
convert assets/icon.png -resize 512x512 -strip "$icon"
test "$(identify -format '%wx%h' "$icon")" = 512x512
cp "$icon" "$payload/local.gitok.png"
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
cp "$icon" "$appdir/local.gitok.png"
mkdir -p "$appdir/usr/share/metainfo"
cp packaging/linux/local.gitok.metainfo.xml "$appdir/usr/share/metainfo/"
cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
export LD_LIBRARY_PATH="$here/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$here/usr/bin/gitok" "$@"
EOF
chmod +x "$appdir/AppRun" "$appdir/usr/bin/gitok"
license_dir=usr/share/licenses/gitok
copy_notices "$appdir/$license_dir"
python3 scripts/appimage_libraries.py "$program" "$appdir/usr/lib" "$stage/LIBRARIES.txt"
cp "$stage/LIBRARIES.txt" "$appdir/$license_dir/"
runtime_docs=docs/licenses/upstream/type2-runtime
(cd "$runtime_docs" && sha256sum -c SHA256SUMS)
cp -R "$runtime_docs" "$appdir/$license_dir/type2-runtime"
sources="$appdir/$license_dir/runtime-sources"
mkdir "$sources"
download_source() {
    curl -fsSL --proto '=https' --retry 3 --max-time 120 -o "$sources/$1" "$2"
}
download_source type2-runtime.tar.gz \
    https://codeload.github.com/AppImage/type2-runtime/tar.gz/fedfad51acc2860b2916a1eef32ba4a500ff31ef
download_source fuse-3.15.0.tar.xz \
    https://github.com/libfuse/libfuse/releases/download/fuse-3.15.0/fuse-3.15.0.tar.xz
download_source squashfuse-0.5.2.tar.gz \
    https://github.com/vasi/squashfuse/archive/0.5.2.tar.gz
sh "$runtime_docs/prepare-relink.sh" "$sources" "$stage/relink"
runtime="$stage/runtime-x86_64"
curl -fsSL -o "$runtime" \
  https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64
echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $runtime" | sha256sum -c
tool="$stage/appimagetool"
curl -fsSL -o "$tool" \
  https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
echo "e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03  $tool" | sha256sum -c
chmod +x "$tool"
ARCH=x86_64 "$tool" --appimage-extract-and-run --runtime-file "$runtime" "$appdir" "$appimage"

# .deb
debroot="$stage/deb"
mkdir -p "$debroot/DEBIAN" "$debroot/usr/bin" \
  "$debroot/usr/share/applications" \
  "$debroot/usr/share/icons/hicolor/512x512/apps" \
  "$debroot/usr/share/metainfo"
copy_notices "$debroot/usr/share/doc/gitok"
cp "$notices/LICENSE" "$debroot/usr/share/doc/gitok/copyright"
cp "$program" "$debroot/usr/bin/gitok"
cp assets/local.gitok.desktop "$debroot/usr/share/applications/local.gitok.desktop"
cp "$icon" "$debroot/usr/share/icons/hicolor/512x512/apps/local.gitok.png"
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
mkdir -p %{buildroot}/$license_dir
cp "$notices/LICENSE" "$notices/THIRD-PARTY-NOTICES.txt" %{buildroot}/$license_dir/
cp "$program" %{buildroot}/usr/bin/gitok
cp "$PWD/assets/local.gitok.desktop" %{buildroot}/usr/share/applications/local.gitok.desktop
cp "$icon" %{buildroot}/usr/share/icons/hicolor/512x512/apps/local.gitok.png
cp "$PWD/packaging/linux/local.gitok.metainfo.xml" %{buildroot}/usr/share/metainfo/local.gitok.metainfo.xml
%files
%license /$license_dir/LICENSE
%license /$license_dir/THIRD-PARTY-NOTICES.txt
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
copy_notices "$flatpak_stage"
cp "$program" "$flatpak_stage/gitok"
cp "$icon" "$flatpak_stage/icon.png"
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
verify_notices "$check/$root"
cmp "$icon" "$check/$root/local.gitok.png"
icons=share/icons/hicolor/512x512/apps
dpkg-deb -x "$deb" "$check/deb"
verify_notices "$check/deb/usr/share/doc/gitok"
cmp "$icon" "$check/deb/usr/$icons/local.gitok.png"
cmp LICENSE "$check/deb/usr/share/doc/gitok/copyright"
mkdir "$check/rpm"
rpm2cpio "$rpm" > "$check/package.cpio"
(cd "$check/rpm" && cpio --quiet -id < "$check/package.cpio")
verify_notices "$check/rpm/$license_dir"
cmp "$icon" "$check/rpm/usr/$icons/local.gitok.png"
verify_program "$check/$root/gitok"
verify_program "$check/deb/usr/bin/gitok"
verify_program "$check/rpm/usr/bin/gitok"
# Hanya di jalur verifikasi main. Uji biner paket sebelum staging dibersihkan.
verify_window() {
    if [ "${GITOK_CHECK_PACKAGE_WINDOWS:-}" = true ]; then
        echo "Checking production window from $1"
        env -u WAYLAND_DISPLAY GITOK_TEST_INSTALLED_BIN="$1" xvfb-run --auto-servernum \
            cargo test --locked -p gitok-core --lib \
            update::install::tests::installed_window_does_not_require_gh -- --ignored --exact
    fi
}
verify_window "$check/deb/usr/bin/gitok"
verify_window "$check/rpm/usr/bin/gitok"
test "$(dpkg-deb -f "$deb" Architecture)" = amd64
test "$(rpm -qp --qf '%{ARCH}' "$rpm")" = x86_64
dpkg-deb --contents "$deb" > "$check/deb.list"
grep -q './usr/bin/gitok' "$check/deb.list"
test "$(dpkg-deb -f "$deb" Version)" = "$version"
rpm -qp --qf '%{VERSION}\n' "$rpm" | grep -qx "$version"
chmod +x "$appimage"
image_path="$PWD/$appimage"
(cd "$check" && "$image_path" --appimage-extract >/dev/null)
extracted="$check/squashfs-root/$license_dir"
verify_notices "$extracted"
verify_program "$check/squashfs-root/usr/bin/gitok"
cmp "$stage/LIBRARIES.txt" "$extracted/LIBRARIES.txt"
diff -qr "$runtime_docs" "$extracted/type2-runtime"
diff -qr "$sources" "$extracted/runtime-sources"
diff -qr "$appdir/usr/lib" "$check/squashfs-root/usr/lib"
test "$("$appimage" --appimage-extract-and-run --version)" = "$expected"
flatpak install --user -y "$flatpak"
installed=$(flatpak info --user --show-location "$flatpak_id")
verify_notices "$installed/files/share/licenses/gitok"
verify_program "$installed/files/bin/gitok"
# Uji biner di host. Pemeriksaan sandbox Flatpak di bawah tetap terpisah.
verify_window "$installed/files/bin/gitok"
test "$(identify -format '%wx%h' "$installed/files/$icons/$flatpak_id.png")" = 512x512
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
if [ "${GITOK_CHECK_PACKAGE_WINDOWS:-}" = true ]; then
    # Xvfb and the Flatpak session helper must share the same display and bus.
    env -u WAYLAND_DISPLAY xvfb-run --auto-servernum dbus-run-session -- \
        bash scripts/check-flatpak-window.sh "$flatpak_id"
fi
flatpak uninstall --user -y "$flatpak_id"

echo "Packed: $tarball"
echo "Packed: $appimage"
echo "Packed: $deb"
echo "Packed: $rpm"
echo "Packed: $flatpak"
