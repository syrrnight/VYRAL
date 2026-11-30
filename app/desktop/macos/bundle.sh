#!/bin/sh
set -e

bin=$1
version=${2%%-*}
out=$3
kind=${4-}
[ -n "$bin" ] && [ -n "$version" ] && [ -n "$out" ] || { echo "usage: $0 <binary> <version> <out dir>"; exit 1; }
here=$(cd "$(dirname "$0")" && pwd)
icon="$here/../../../core/shared-rust/assets/icon/icon.png"
app="$out/aveu.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/aveu"
cp "$here/../../../LICENSE" "$here/../../../THIRD_PARTY_NOTICES.md" "$app/Contents/Resources/"
chmod 755 "$app/Contents/MacOS/aveu"
build_code=$(cat "$here/../build-code")
sed "s/@VERSION@/$version/g; s/@BUILD_CODE@/$build_code/g" "$here/Info.plist" > "$app/Contents/Info.plist"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
set=$tmp/aveu.iconset
mkdir "$set"
for spec in 16:16x16 32:16x16@2x 32:32x32 64:32x32@2x 128:128x128 256:128x128@2x 256:256x256; do
    sips -z "${spec%%:*}" "${spec%%:*}" "$icon" --out "$set/icon_${spec#*:}.png" >/dev/null
done
iconutil -c icns "$set" -o "$app/Contents/Resources/aveu.icns"

[ "$kind" = portable ] && cp "$here/portable.txt" "$app/Contents/Resources/portable.txt"

codesign --force --sign - "$app"
echo "Made $app"
