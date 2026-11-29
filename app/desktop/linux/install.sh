#!/bin/sh
set -e

data=${XDG_DATA_HOME:-$HOME/.local/share}
lib=$HOME/.local/lib/aveu
bin=$HOME/.local/bin
desktop=$data/applications/aveu.desktop
icon=$data/icons/hicolor/256x256/apps/aveu.png

refresh() {
    update-desktop-database -q "$data/applications" 2>/dev/null || true
    gtk-update-icon-cache -q -t "$data/icons/hicolor" 2>/dev/null || true
}

if [ "$1" = "--uninstall" ]; then
    rm -rf "$lib"
    rm -f "$desktop" "$icon"
    [ -L "$bin/aveu" ] && rm -f "$bin/aveu"
    refresh
    echo "aveu is uninstalled. Settings are still in $data/aveu, and sign-ins in your keyring."
    exit 0
fi

here=$(cd "$(dirname "$0")" && pwd)
[ -f "$here/aveu" ] || { echo "Run install.sh from the extracted download."; exit 1; }

mkdir -p "$lib" "$bin" "$data/applications" "$(dirname "$icon")"
cp "$here/aveu" "$lib/aveu.new"
chmod 755 "$lib/aveu.new"
mv -f "$lib/aveu.new" "$lib/aveu"
cp "$here/install.sh" "$lib/install.sh"
chmod 755 "$lib/install.sh"
cp "$here/LICENSE" "$here/THIRD_PARTY_NOTICES.md" "$lib/"
echo "Installed by install.sh. This file lets aveu update itself." > "$lib/install.txt"
ln -sf "$lib/aveu" "$bin/aveu"
sed "s|^Exec=.*|Exec=\"$lib/aveu\" %u|" "$here/aveu.desktop" > "$desktop"
cp "$here/aveu.png" "$icon"
refresh

missing=$(ldd "$lib/aveu" 2>/dev/null | awk '/not found/ { print $1 }' | tr '\n' ' ')
ldconfig=$(command -v ldconfig || echo /sbin/ldconfig)
appindicator=$("$ldconfig" -p 2>/dev/null | grep -c 'libayatana-appindicator3\|libappindicator3' || true)
video_needed=no
if ! command -v ffmpeg >/dev/null; then
    video_needed=yes
fi
if [ -n "$missing" ] || [ "$appindicator" = 0 ] || [ "$video_needed" = yes ]; then
    sudo=""
    [ "$(id -u)" = 0 ] || sudo=sudo
    echo "Installing the libraries aveu needs${missing:+ ($missing)}"
    if command -v apt-get >/dev/null; then
        gtk=libgtk-3-0
        alsa=libasound2
        if apt-cache show libgtk-3-0t64 >/dev/null 2>&1; then gtk=libgtk-3-0t64; fi
        if apt-cache show libasound2t64 >/dev/null 2>&1; then alsa=libasound2t64; fi
        $sudo apt-get install -y libwebkit2gtk-4.1-0 "$gtk" libayatana-appindicator3-1 "$alsa" ffmpeg
    elif command -v dnf >/dev/null; then
        $sudo dnf install -y webkit2gtk4.1 gtk3 libayatana-appindicator-gtk3 alsa-lib ffmpeg-free
    elif command -v pacman >/dev/null; then
        $sudo pacman -S --needed --noconfirm webkit2gtk-4.1 gtk3 libayatana-appindicator alsa-lib ffmpeg
    elif command -v zypper >/dev/null; then
        $sudo zypper --non-interactive install libwebkit2gtk-4_1-0 libgtk-3-0 libayatana-appindicator3-1 alsa ffmpeg
    else
        echo "Install these with your package manager: $missing"
        [ "$video_needed" = no ] || echo "Install FFmpeg for video playback inside aveu."
    fi
fi

echo "aveu is installed. Open aveu from your app menu, or run aveu."
echo "To uninstall: $lib/install.sh --uninstall"
