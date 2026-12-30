#!/bin/sh
# Gunakan hanya DMG lokal tepercaya dari build sendiri.
set -eu
dmg=${1:?Usage: sh scripts/check-macos-dmg.sh path/to/Gitok.dmg}
test -f "$dmg"
stage=$(mktemp -d)
stage=$(cd "$stage" && pwd -P)
mount="$stage/mount"
app="$stage/Applications/Gitok.app"
trap 'rm -rf "$stage"' EXIT
mkdir "$mount" "$stage/Applications"
hdiutil attach -readonly -nobrowse -noautoopen -mountpoint "$mount" "$dmg" >/dev/null
trap 'hdiutil detach "$mount" >/dev/null && rm -rf "$stage"' EXIT
ditto "$mount/Gitok.app" "$app"
hdiutil detach "$mount" >/dev/null
trap 'rm -rf "$stage"' EXIT

codesign --verify --strict --all-architectures "$app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
test "$("$app/Contents/MacOS/gitok" --version)" = "Gitok $version (local.gitok)"
GITOK_TEST_INSTALLED_BIN="$app/Contents/MacOS/gitok" cargo test --locked -p gitok-core --lib \
    update::install::tests::installed_window_does_not_require_gh -- --ignored --exact
