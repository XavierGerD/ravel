#!/bin/sh
# Builds the installer of Ravel's own app for macOS: hosts/app/build/Ravel-<version>-macOS.pkg, which puts Ravel.app in
# Applications. Not signed: macOS asks before opening it when it was downloaded (System Settings > Privacy & Security >
# Open Anyway).
#   build_pkg.sh [--no-build]     --no-build: the app already in build/, as it is
set -eu
here=$(cd "$(dirname "$0")" && pwd)
host=$(cd "$here/.." && pwd)
app="$host/build/Ravel.app"
id=com.github.xaviergerd.ravel
case "${1:-}" in
    "") "$host/build_mac.sh" ;;
    --no-build) ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$host/../../Cargo.toml")    # (the workspace's: Ravel's one version)
[ "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "$version" ] ||
    { echo "the app in build is another version than $version: leave out --no-build" >&2; exit 1; }
archs=" $(lipo -archs "$app/Contents/MacOS/Ravel") "
for a in arm64 x86_64; do case "$archs" in *" $a "*) ;; *) echo "the app has no $a code:$archs" >&2; exit 1 ;; esac; done
codesign --verify --strict "$app"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/root" "$work/pages"
# (its extended attributes left out: the package would carry them as ._ files)
ditto --norsrc --noextattr "$app" "$work/root/Ravel.app"
for f in welcome conclusion; do sed "s/@VERSION@/$version/g" "$here/pages/$f.html" > "$work/pages/$f.html"; done
sed "s/@VERSION@/$version/g; s/@ID@/$id/g" "$here/distribution.xml" > "$work/distribution.xml"
# (installed where it's asked to be, not over a copy the Mac finds elsewhere, such as build/'s)
pkgbuild --quiet --analyze --root "$work/root" "$work/parts.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$work/parts.plist"
pkgbuild --quiet --root "$work/root" --component-plist "$work/parts.plist" --install-location /Applications \
    --identifier "$id" --version "$version" "$work/ravel.pkg"
out="$host/build/Ravel-$version-macOS.pkg"
productbuild --quiet --distribution "$work/distribution.xml" --resources "$work/pages" --package-path "$work" "$out"
echo "Built: $out"
