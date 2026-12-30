#!/bin/sh
# Builds Ravel's app for macOS (Apple Silicon + Intel): hosts/app/build/Ravel.app. Needs the Xcode command line tools
# (xcode-select --install).
#   build_mac.sh [--fast | --rust-only arm64|x86_64 | --link-only]
#   --fast: this Mac's processor alone
#   --rust-only <arch>: only the Rust of one architecture (target/<its triple>/release/libravel_app.a), not linked
#   --link-only: the Rust of both already in target/ (as --rust-only left it), only linked (CI builds them apart)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
mac="$here/../../macos/score_mac/appkit"
app="$here/build/Ravel.app"
triple() { case "$1" in arm64) echo aarch64-apple-darwin ;; x86_64) echo x86_64-apple-darwin ;;
    *) echo "unknown architecture: $1 (arm64 or x86_64)" >&2; exit 2 ;; esac; }
build=yes link=yes archs="arm64 x86_64"
case "${1:-}" in
    "") ;;
    --fast) archs=$([ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] && echo arm64 || echo x86_64) ;;
    --rust-only) archs=$(triple "${2:-}" >/dev/null && echo "$2"); link=no ;;
    --link-only) build=no ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$root/Cargo.toml")    # (the workspace's: Ravel's one version)
if [ $build = yes ]; then
    # (the builder's own folders kept out of the binary, as hosts/reaper/build_mac.sh does)
    CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$HOME=/build" "--remap-path-prefix=$root=/ravel")
    export CARGO_ENCODED_RUSTFLAGS
    targets=
    for a in $archs; do targets="$targets --target $(triple $a)"; done
    # (the architectures in one cargo: built side by side)
    MACOSX_DEPLOYMENT_TARGET=10.13 cargo build --release --manifest-path "$here/Cargo.toml" $targets
fi
[ $link = yes ] || { echo "Built: the Rust of $archs, in target/"; exit 0; }

libs= flags=
for a in $archs; do
    lib="$root/target/$(triple $a)/release/libravel_app.a"
    [ -f "$lib" ] || { echo "no $lib: build_mac.sh --rust-only $a first" >&2; exit 1; }
    libs="$libs $lib"
    flags="$flags -arch $a"
done
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create $libs -output "$root/target/libravel_app.a"
clang $flags -mmacosx-version-min=10.13 -O2 -Wall -Wextra -fobjc-arc -Wl,-S -framework Cocoa -framework CoreText -framework ImageIO -framework CoreMedia -framework CoreVideo \
    -framework AVFoundation -framework AudioToolbox -framework CoreMIDI \
    -o "$app/Contents/MacOS/Ravel" "$here/appkit/main.m" "$here/appkit/ravel_app.m" "$here/appkit/ravel_sound.m" "$mac/score_mac.m" "$mac/score_window.m" "$mac/score_export.m" \
    "$root/target/libravel_app.a"
sed "s/@VERSION@/$version/g" "$here/appkit/Info.plist" > "$app/Contents/Info.plist"
cp "$here/appkit/Ravel.icns" "$app/Contents/Resources/"
cp "$here/../../assets/fonts/Leland-LICENSE.txt" "$here/../../assets/fonts/Lucide-LICENSE.txt" "$app/Contents/Resources/"
codesign --force --sign - "$app"
echo "Built: $app"
