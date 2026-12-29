#!/bin/sh
# Buat volume berukuran eksplisit agar hdiutil tidak meremehkan ukuran
# executable universal saat menghitung ruang dari folder sumber.
set -eu
app=${1:?Expected Gitok.app}
dmg=${2:?Expected output.dmg}
icon="$app/Contents/Resources/icon.icns"
test -s "$icon"
stage=$(mktemp -d)
mount="$stage/mount"
mkdir "$mount"
trap 'rm -rf "$stage"' EXIT

# Ukuran logis (MiB) termasuk dua salinan ikon dan ruang metadata HFS+.
size=$(du -A -sm "$app" "$icon" | awk '{sum += $1} END {print sum + 64}')
hdiutil create -size "${size}m" -fs HFS+ -volname Gitok "$stage/raw.dmg"
hdiutil attach -nobrowse -mountpoint "$mount" "$stage/raw.dmg" >/dev/null
trap 'hdiutil detach "$mount" >/dev/null && rm -rf "$stage"' EXIT
ditto "$app" "$mount/Gitok.app"
ln -s /Applications "$mount/Applications"
cp "$icon" "$mount/.VolumeIcon.icns"
SetFile -a C "$mount"
hdiutil detach "$mount" >/dev/null
trap 'rm -rf "$stage"' EXIT
hdiutil convert "$stage/raw.dmg" -format UDZO -o "$dmg"

# Finder menyimpan ikon berkas di resource fork. Ikon di dalam volume
# tetap ikut terkirim walaupun server unduhan hanya menyalin data fork.
cp "$icon" "$stage/icon.icns"
cat > "$stage/icon.r" <<'REZ'
read 'icns' (-16455) "icon.icns";
REZ
Rez -i "$stage" -append "$stage/icon.r" -o "$dmg"
SetFile -a C "$dmg"
GetFileInfo -a "$dmg" | grep -q C
# Periksa byte resource yang benar-benar tersimpan, bukan hanya penanda Finder.
DeRez -only icns "$dmg" > "$stage/stored.r"
LC_ALL=C sed -n 's/^[[:space:]]*[$]"\([0-9A-Fa-f ]*\)".*/\1/p' "$stage/stored.r" | xxd -r -p > "$stage/stored.icns"
cmp "$icon" "$stage/stored.icns"
