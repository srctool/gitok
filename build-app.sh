#!/bin/sh
# Build lokal selalu Gitok Dev. Hanya scripts/package-macos.sh yang meminta production.
# TARGETS="aarch64-apple-darwin x86_64-apple-darwin" menggabungkan beberapa jenis Mac.
set -eu
cd "$(dirname "$0")"
PATH="$HOME/.cargo/bin:$PATH"
export MACOSX_DEPLOYMENT_TARGET=12.0
mode=dev
case "$#:${1:-}" in
    0:)
        name="Gitok Dev"
        bundle=local.gitok.dev
        icon=assets/icon-dev.icns
        executable=gitok-dev
        app="$name.app"
        set --
        ;;
    2:--production|2:--prepare-release)
        mode=$1
        name=Gitok
        bundle=local.gitok
        icon=assets/icon.icns
        executable=gitok
        app="$2/$name.app"
        # Selalu di folder sementara yang baru, tidak pernah menimpa yang terpasang.
        mkdir "$app"
        set -- --features production
        ;;
    *) echo "Usage: ./build-app.sh (local) or ./scripts/package-macos.sh (release)" >&2; exit 2 ;;
esac

# Jangan sampai membungkus binary lama bila Cargo punya target-dir lain.
export CARGO_TARGET_DIR="$PWD/target"
if [ -z "${TARGETS:-}" ]; then
    cargo build --release --locked -p gitok-app "$@"
    program=target/release/gitok
else
    for target in $TARGETS; do
        cargo build --release --locked -p gitok-app "$@" --target "$target"
    done
    set --
    for target in $TARGETS; do
        set -- "$@" "target/$target/release/gitok"
    done
    program="target/$executable-combined"
    lipo -create "$@" -output "$program"
fi
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$program" "$contents/MacOS/$executable.new"
mv -f "$contents/MacOS/$executable.new" "$contents/MacOS/$executable"   # aman walau aplikasinya sedang terbuka
cp "$icon" "$contents/Resources/icon.icns"
if [ "$bundle" = local.gitok ]; then
    python3 scripts/license-inventory.py --package-notices "$contents/Resources" --binary "$program"
fi
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleDisplayName</key><string>$name</string>
<key>CFBundleName</key><string>$name</string>
<key>CFBundleIdentifier</key><string>$bundle</string>
<key>CFBundleExecutable</key><string>$executable</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>NSHighResolutionCapable</key><true/>
<key>NSDesktopFolderUsageDescription</key><string>$name reads the repositories you open here.</string>
<key>NSDocumentsFolderUsageDescription</key><string>$name reads the repositories you open here.</string>
<key>NSDownloadsFolderUsageDescription</key><string>$name reads the repositories you open here.</string>
</dict></plist>
PLIST
# Tag ditandatangani setelah kompilasi, di langkah terpisah yang menerima secrets.
if [ "$mode" != --prepare-release ]; then
    codesign --force --sign - "$app"
fi
echo "Done: $app"
