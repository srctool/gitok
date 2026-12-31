#!/bin/sh
# Bangun Gitok.app untuk Apple silicon dan Intel, lalu kemas zip dan dmg ke dist/.
# TARGETS="aarch64-apple-darwin" mengemas untuk satu jenis Mac saja.
set -eu
cd "$(dirname "$0")/.."
export TARGETS="${TARGETS:-aarch64-apple-darwin x86_64-apple-darwin}"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
distribution=false
case "$#:${1:-}" in
    0:|1:--ad-hoc)
        if [ "${GITHUB_REF_TYPE:-}" = tag ] && [ "${1:-}" != --ad-hoc ]; then
            echo "A release tag requires --distribution or explicitly labeled --ad-hoc packaging." >&2
            exit 1
        fi
        ./build-app.sh --production "$stage"
        app="$stage/Gitok.app"
        ;;
    2:--distribution)
        distribution=true
        app="$2/Gitok.app"
        test -s "$2/Gitok.dmg"
        ;;
    *) echo "Usage: $0 [--distribution SIGNED_FOLDER | --ad-hoc]" >&2; exit 2 ;;
esac

version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
slices=$(lipo -archs "$app/Contents/MacOS/gitok")
arch=$slices
case "$arch" in
    "arm64 x86_64"|"x86_64 arm64") arch=universal ;;
    arm64|x86_64) ;;
    *) echo "Unsupported macOS architecture: $arch" >&2; exit 1 ;;
esac
out=${GITOK_DIST_DIR:-dist}
zip="$out/Gitok-$version-macos-$arch.zip"
dmg="$out/Gitok-$version-macos-$arch.dmg"
mkdir -p "$out"
rm -f "$zip" "$dmg" "$dmg.zip"
ditto -c -k --norsrc --noextattr --keepParent "$app" "$zip"

if [ "$distribution" = true ]; then
    test "$arch" = universal
    ditto "$2/Gitok.dmg" "$dmg"
    codesign --verify --strict "$dmg"
    xcrun stapler validate "$dmg"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
else
    ./scripts/create-macos-dmg.sh "$app" "$dmg"
fi

# Yang diunduh orang harus tetap bertanda tangan sah, bisa jalan, dan berkanal production.
verify_app() {
    codesign --verify --strict --all-architectures "$1"
    if [ "$distribution" = true ]; then
        xcrun stapler validate "$1"
        spctl --assess --type execute --verbose=2 "$1"
    fi
    program="$1/Contents/MacOS/gitok"
    cmp "$app/Contents/MacOS/gitok" "$program"
    test "$(lipo -archs "$program")" = "$slices"
    test "$(plutil -extract CFBundleIdentifier raw "$1/Contents/Info.plist")" = local.gitok
    test "$(plutil -extract CFBundleShortVersionString raw "$1/Contents/Info.plist")" = "$version"
    test "$("$program" --version)" = "Gitok $version (local.gitok)"
    cmp assets/icon.icns "$1/Contents/Resources/icon.icns"
    cmp LICENSE "$1/Contents/Resources/LICENSE"
    cmp "$app/Contents/Resources/THIRD-PARTY-NOTICES.txt" "$1/Contents/Resources/THIRD-PARTY-NOTICES.txt"
}
check="$stage/check"
ditto -x -k "$zip" "$check"
verify_app "$check/Gitok.app"

mount="$stage/mount"
mkdir "$mount"
hdiutil attach -nobrowse -readonly -mountpoint "$mount" "$dmg" >/dev/null
trap 'hdiutil detach "$mount" >/dev/null && rm -rf "$stage"' EXIT
verify_app "$mount/Gitok.app"
cmp "$mount/.VolumeIcon.icns" "$mount/Gitok.app/Contents/Resources/icon.icns"
GetFileInfo -a "$mount" | grep -q C
test -L "$mount/Applications"
hdiutil detach "$mount" >/dev/null
trap 'rm -rf "$stage"' EXIT
echo "Packed: $zip"
echo "Packed: $dmg"
if [ "${1:-}" != --ad-hoc ]; then
    sh scripts/wrap-macos-dmg.sh "$dmg" "$app/Contents/Resources/icon.icns" "${1:-}"
fi
