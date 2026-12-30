#!/bin/sh
# Builds Ravel's installer for REAPER on macOS: installer/out/Ravel-REAPER-<version>-macOS.pkg. It puts one file,
# the extension, in this user's REAPER/UserPlugins (no password asked). Not signed: macOS asks before opening it
# when it was downloaded (System Settings > Privacy & Security > Open Anyway).
#   build_pkg.sh [--no-build]     --no-build: the extension already in dist/, as it is
# The version is the workspace's (Cargo.toml, at the repository's root).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
host=$(cd "$here/../.." && pwd)
fonts="$host/../../assets/fonts"
id=com.github.xaviergerd.ravel.reaper
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$host/../../Cargo.toml")
case "${1:-}" in
    "") "$host/build_mac.sh" ;;
    --no-build) ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/root" "$work/pages" "$host/installer/out"
# (its extended attributes left out: the package would carry them as ._ files)
cp -X "$host/dist/UserPlugins/reaper_ScoreEditor.dylib" "$work/root/"
xattr -c "$work/root/reaper_ScoreEditor.dylib"
LC_ALL=C grep -q RAVEL_SCORE_EDITOR "$work/root/reaper_ScoreEditor.dylib" ||
    { echo "the extension in dist is older than its sources (no action of its own): leave out --no-build" >&2; exit 1; }
archs=" $(lipo -archs "$work/root/reaper_ScoreEditor.dylib") "
for a in arm64 x86_64; do case "$archs" in *" $a "*) ;; *) echo "the extension has no $a code:$archs" >&2; exit 1 ;; esac; done
codesign --verify --strict "$work/root/reaper_ScoreEditor.dylib"

for f in welcome conclusion; do sed "s/@VERSION@/$version/g" "$here/pages/$f.html" > "$work/pages/$f.html"; done
# the fonts inside the extension, with their licenses
{
    echo '<!doctype html><html><head><meta charset="utf-8"><style>:root{color-scheme:light dark}body{font:13px -apple-system,sans-serif}pre{white-space:pre-wrap;font-size:11px}</style></head><body>'
    echo '<p>Ravel contains the fonts Leland, Leland Text (MuseScore) and Lucide. Nothing is added to your Mac’s fonts. Their licenses:</p>'
    for f in Leland Lucide; do
        echo "<h3>$f</h3><pre>"; sed 's/&/\&amp;/g; s/</\&lt;/g; s/>/\&gt;/g' "$fonts/$f-LICENSE.txt"; echo '</pre>'
    done
    echo '</body></html>'
} > "$work/pages/fonts.html"
sed "s/@VERSION@/$version/g; s/@ID@/$id/g" "$here/distribution.xml" > "$work/distribution.xml"

pkgbuild --quiet --root "$work/root" --install-location "/Library/Application Support/REAPER/UserPlugins" \
    --scripts "$here/scripts" --identifier "$id" --version "$version" "$work/ravel.pkg"
out="$host/installer/out/Ravel-REAPER-$version-macOS.pkg"
productbuild --quiet --distribution "$work/distribution.xml" --resources "$work/pages" --package-path "$work" "$out"
echo "Built: $out"
