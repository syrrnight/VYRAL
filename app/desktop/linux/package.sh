#!/bin/sh
set -eu

app=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$app/Cargo.toml" | head -n 1)
arch=$(uname -m)
target=${CARGO_TARGET_DIR:-"$app/target"}
case ${1-} in
    '') kind= ;;
    portable) kind=portable- ;;
    *) echo 'Usage: package.sh [portable]' >&2; exit 1 ;;
esac
archive="$target/aveu-$kind$version-linux-$arch.tar.gz"
cargo build --locked --release --manifest-path "$app/Cargo.toml" --target-dir "$target"

work=$(mktemp -d)
trap 'rm -r -- "$work"' EXIT
folder="aveu-$version"
mkdir -- "$work/$folder"
stage="$work/$folder"
install -m 755 "$target/release/aveu" "$stage/"
cp -- "$app/../../LICENSE" "$app/../../THIRD_PARTY_NOTICES.md" "$stage/"
if [ "$kind" = portable- ]; then
    cp -- "$app/linux/portable.txt" "$stage/"
else
    install -m 755 "$app/linux/install.sh" "$stage/"
    cp -- "$app/linux/aveu.desktop" "$stage/"
fi
cp -- "$app/../../core/shared-rust/assets/icon/icon.png" "$stage/aveu.png"
tar -czf "$archive" -C "$work" "$folder"
printf '%s\n' "$archive"
