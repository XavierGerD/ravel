#!/bin/sh
# Installs Ravel's app for you only: ~/.local/bin/ravel, its menu entry and its icon (~/.local/share).
#   ./install.sh [--uninstall]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
data="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$HOME/.local/bin"
icon="$data/icons/hicolor/256x256/apps/ravel.png"
desktop="$data/applications/ravel.desktop"
case "${1:-}" in
    --uninstall)
        rm -f "$bin/ravel" "$icon" "$desktop"
        command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" 2>/dev/null || true
        echo "Removed Ravel. Your settings stay in ${XDG_CONFIG_HOME:-$HOME/.config}/Ravel."
        exit 0 ;;
    "") ;;
    *) echo "usage: ./install.sh [--uninstall]" >&2; exit 2 ;;
esac
mkdir -p "$bin" "$(dirname "$icon")" "$(dirname "$desktop")"
install -m 755 "$here/ravel" "$bin/ravel"
install -m 644 "$here/ravel.png" "$icon"
sed "s|^Exec=ravel|Exec=$bin/ravel|" "$here/ravel.desktop" > "$desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$data/icons/hicolor" 2>/dev/null || true
echo "Installed: $bin/ravel, and Ravel in your applications."
for f in /usr/share/sounds/sf2/default-GM.sf2 /usr/share/sounds/sf2/FluidR3_GM.sf2 /usr/share/soundfonts/default.sf2 /usr/share/soundfonts/FluidR3_GM.sf2; do
    [ -f "$f" ] && exit 0
done
echo "To hear the score, install a General MIDI SoundFont (Debian, Ubuntu: sudo apt install fluid-soundfont-gm; Fedora: sudo dnf install fluid-soundfont-gm)."
