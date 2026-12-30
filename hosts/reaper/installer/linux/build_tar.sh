#!/bin/sh
# Builds Ravel's package for REAPER on Linux: installer/out/Ravel-REAPER-<version>-Linux-<arch>.tar.gz. Its folder holds
# install.sh (for the user only, in ~/.config/REAPER) and the extension built (dist/UserPlugins/reaper_ScoreEditor.so:
# all of it, its fonts inside).
#   build_tar.sh [--no-build]     --no-build: the extension already in dist/UserPlugins, as it is
# The version is the workspace's (Cargo.toml, at the repository's root).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
reaper=$(cd "$here/../.." && pwd)
repo=$(cd "$reaper/../.." && pwd)
so="$reaper/dist/UserPlugins/reaper_ScoreEditor.so"
case "${1:-}" in
    "") "$reaper/build_linux.sh" ;;
    --no-build) ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac
LC_ALL=C grep -q ReaperPluginEntry "$so" || { echo "$so is no REAPER extension (no ReaperPluginEntry)" >&2; exit 1; }
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml")
name="Ravel-REAPER-$version-Linux-$(uname -m)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/$name"
mkdir -p "$root/dist/UserPlugins"
cp "$so" "$root/dist/UserPlugins/"
cp "$reaper/install.sh" "$root/"
chmod +x "$root/install.sh"
sed "s/@VERSION@/$version/g" "$here/README.txt" > "$root/README.txt"
cp "$repo/LICENSE" "$root/LICENSE.txt"
mkdir -p "$root/fonts"
cp "$repo/assets/fonts/Leland-LICENSE.txt" "$repo/assets/fonts/Lucide-LICENSE.txt" "$root/fonts/"
mkdir -p "$reaper/installer/out"
out="$reaper/installer/out/$name.tar.gz"
tar -C "$work" -czf "$out" "$name"
echo "Built: $out"
