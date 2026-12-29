#!/bin/sh
# Bangun Gitok.app untuk Apple silicon dan Intel, lalu kemas zip dan dmg ke dist/.
# TARGETS="aarch64-apple-darwin" mengemas untuk satu jenis Mac saja.
set -eu
cd "$(dirname "$0")/.."
export TARGETS="${TARGETS:-aarch64-apple-darwin x86_64-apple-darwin}"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
./build-app.sh --production "$stage"
app="$stage/Gitok.app"

version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
arch=$(lipo -archs "$app/Contents/MacOS/gitok")
case "$arch" in *" "*) arch=universal ;; esac
zip="dist/Gitok-$version-macos-$arch.zip"
dmg="dist/Gitok-$version-macos-$arch.dmg"
mkdir -p dist
rm -f "$zip" "$dmg"
ditto -c -k --norsrc --noextattr --keepParent "$app" "$zip"

image="$stage/dmg"
mkdir "$image"
ditto "$app" "$image/Gitok.app"
ln -s /Applications "$image/Applications"
hdiutil create -volname Gitok -srcfolder "$image" -ov -format UDZO "$dmg"

# Yang diunduh orang harus tetap bertanda tangan sah, bisa jalan, dan berkanal production.
verify_notices() {
    cmp LICENSE "$1/Contents/Resources/LICENSE"
    cmp "$app/Contents/Resources/THIRD-PARTY-NOTICES.txt" "$1/Contents/Resources/THIRD-PARTY-NOTICES.txt"
}
check="$stage/check"
ditto -x -k "$zip" "$check"
codesign --verify --strict "$check/Gitok.app"
verify_notices "$check/Gitok.app"
test "$(plutil -extract CFBundleIdentifier raw "$check/Gitok.app/Contents/Info.plist")" = local.gitok
test "$("$check/Gitok.app/Contents/MacOS/gitok" --version)" = "Gitok $version (local.gitok)"

mount="$stage/mount"
mkdir "$mount"
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$dmg" >/dev/null
trap 'hdiutil detach "$mount" >/dev/null && rm -rf "$stage"' EXIT
codesign --verify --strict "$mount/Gitok.app"
verify_notices "$mount/Gitok.app"
test "$(plutil -extract CFBundleIdentifier raw "$mount/Gitok.app/Contents/Info.plist")" = local.gitok
test "$("$mount/Gitok.app/Contents/MacOS/gitok" --version)" = "Gitok $version (local.gitok)"
test -L "$mount/Applications"
hdiutil detach "$mount" >/dev/null
trap 'rm -rf "$stage"' EXIT
echo "Packed: $zip"
echo "Packed: $dmg"
