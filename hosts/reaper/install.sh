#!/bin/sh
# Installs Ravel's extension (the Score Editor) into REAPER on macOS or Linux, from this checkout or from the Linux
# package (its macOS package: installer/macos; on Windows use install.ps1).
#   ./install.sh [--resource-path DIR] [--uninstall]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
case "$(uname)" in
    Darwin) res="$HOME/Library/Application Support/REAPER"; ext=reaper_ScoreEditor.dylib; build=build_mac.sh ;;
    *) res="${XDG_CONFIG_HOME:-$HOME/.config}/REAPER"; ext=reaper_ScoreEditor.so; build=build_linux.sh ;;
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
    remove "$res/UserPlugins/$ext"
    remove_block ScoreEditor
    echo "Done. The removed actions stay in the Action list until you remove them there."
    exit 0
fi

# the extension is all of it: its fonts are inside, its action its own
if ! LC_ALL=C grep -q RAVEL_SCORE_EDITOR "$here/dist/UserPlugins/$ext" 2>/dev/null; then
    echo "The extension is not built, or is older than its sources: run hosts/reaper/$build first." >&2
    exit 1
fi
mkdir -p "$res/UserPlugins"
rm -f "$res/UserPlugins/$ext"
cp "$here/dist/UserPlugins/$ext" "$res/UserPlugins/"
# (what an older install left taken out, as the macOS package's postinstall does: the action's script, its block in
# __startup.lua. The extension has both itself now; the user's MIDI profiles and settings stay)
if [ -f "$res/Scripts/ScoreEditor/Score Editor.lua" ]; then rm -rf "$res/Scripts/ScoreEditor"; fi
if grep -q '^-- >>> ScoreEditor' "$startup" 2>/dev/null && grep -q '^-- <<< ScoreEditor' "$startup"; then remove_block ScoreEditor; fi
echo "Installed: $res/UserPlugins/$ext"

echo "Score Editor: opens at startup; its button is at the end of the main toolbar."
