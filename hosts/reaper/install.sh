#!/bin/sh
# Installs Ravel's extension (the Score Editor) into REAPER on macOS, from this checkout
# (its package: installer/macos; on Windows use install.ps1).
#   ./install.sh [--resource-path DIR] [--uninstall]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "$(uname)" in
    Darwin) res="$HOME/Library/Application Support/REAPER" ;;
    *) res="${XDG_CONFIG_HOME:-$HOME/.config}/REAPER" ;;
esac
uninstall=0
while [ $# -gt 0 ]; do
    case "$1" in
        --resource-path) res=$2; shift 2 ;;
        --uninstall) uninstall=1; shift ;;
        -h|--help) sed -n '2,4p' "$0"; exit 0 ;;
        *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
    esac
done
if [ "$(uname)" != Darwin ] && [ "$uninstall" = 0 ]; then
    echo "The Score Editor isn't built for Linux yet: there is nothing to install." >&2
    exit 1
fi

if [ ! -f "$res/reaper.ini" ]; then
    echo "No REAPER resource folder at $res (no reaper.ini). Start REAPER once, or pass --resource-path (REAPER: Options > Show REAPER resource path)." >&2
    exit 1
fi
if pgrep -ix reaper >/dev/null 2>&1; then
    echo "Close REAPER first: it only loads new scripts and plug-ins at startup." >&2
    exit 1
fi

startup="$res/Scripts/__startup.lua"
remove_block() {  # name
    [ -f "$startup" ] && grep -q ">>> $1" "$startup" || return 0
    awk -v n="$1" '$0 ~ "^-- >>> " n { skip = 1 } !skip { print } $0 ~ "^-- <<< " n { skip = 0 }' "$startup" > "$startup.tmp"
    mv "$startup.tmp" "$startup"
    echo "Removed the $1 startup block from $startup"
}
remove() {  # path
    if [ -e "$1" ]; then rm -rf "$1"; echo "Removed: $1"; fi
}

if [ "$uninstall" = 1 ]; then
    remove "$res/Scripts/ScoreEditor"
    remove "$res/UserPlugins/reaper_ScoreEditor.dylib"
    remove_block ScoreEditor
    echo "Done. The removed actions stay in the Action list until you remove them there."
    exit 0
fi

# the extension is all of it: its fonts are inside, its action its own
if ! LC_ALL=C grep -q RAVEL_SCORE_EDITOR "$here/dist/UserPlugins/reaper_ScoreEditor.dylib" 2>/dev/null; then
    echo "The extension is not built, or is older than its sources: run hosts/reaper/build_mac.sh first." >&2
    exit 1
fi
mkdir -p "$res/UserPlugins"
rm -f "$res/UserPlugins/reaper_ScoreEditor.dylib"
cp "$here/dist/UserPlugins/reaper_ScoreEditor.dylib" "$res/UserPlugins/"
# (an older install's script and startup block taken out, as the package does)
sh "$here/installer/macos/scripts/postinstall" "" "$res/UserPlugins"
echo "Installed: $res/UserPlugins/reaper_ScoreEditor.dylib"

echo "Score Editor: opens at startup; its button is at the end of the main toolbar."
