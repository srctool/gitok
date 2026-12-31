#!/bin/sh
# Archive a single disk image together with its Finder metadata. The DMG
# itself is already signed and stapled for a distribution build.
set -eu
dmg=${1:?Expected a disk image}
icon=${2:?Expected the production icon}
test -s "$dmg"
test -s "$icon"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
name=$(basename "$dmg")
archive="$stage/$name.zip"
copy="$stage/check/$name"

# --keepParent would add the surrounding build directory to a single-file ZIP.
ditto -c -k --sequesterRsrc "$dmg" "$archive"
ditto -x -k "$archive" "$stage/check"
cmp "$dmg" "$copy"
cmp "$dmg/..namedfork/rsrc" "$copy/..namedfork/rsrc"
GetFileInfo -a "$copy" | grep -q C
DeRez -only icns "$copy" > "$stage/icon.r"
LC_ALL=C sed -n 's/^[[:space:]]*[$]"\([0-9A-Fa-f ]*\)".*/\1/p' "$stage/icon.r" | xxd -r -p > "$stage/icon.icns"
cmp "$icon" "$stage/icon.icns"
if [ "${3:-}" = --distribution ]; then
    codesign --verify --strict "$copy"
    xcrun stapler validate "$copy"
    spctl --assess --type open --context context:primary-signature --verbose=2 "$copy"
fi
mv "$archive" "$dmg.zip"
echo "Packed: $dmg.zip"
