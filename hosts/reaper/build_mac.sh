#!/bin/sh
# Builds the Score Editor's macOS extension and native page view: hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib
# (Apple Silicon + Intel). Needs the Xcode command line tools (xcode-select --install).
#   build_mac.sh [--rust-only arm64|x86_64 | --link-only]
#   --rust-only <arch>: only the Rust of one architecture (target/<its triple>/release/libreaper_mac.a), not linked
#   --link-only: the Rust of both already in target/ (as --rust-only left it), only linked (CI builds them apart)
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mac="$here/../../macos/score_mac/appkit"
out="$here/dist/UserPlugins/reaper_ScoreEditor.dylib"
root=$(cd "$here/../.." && pwd)
triple() { case "$1" in arm64) echo aarch64-apple-darwin ;; x86_64) echo x86_64-apple-darwin ;;
    *) echo "unknown architecture: $1 (arm64 or x86_64)" >&2; exit 2 ;; esac; }
build=yes link=yes archs="arm64 x86_64"
case "${1:-}" in
    "") ;;
    --rust-only) archs=$(triple "${2:-}" >/dev/null && echo "$2"); link=no ;;
    --link-only) build=no ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac

if [ $build = yes ]; then
    # the builder's own folders kept out of the binary (panic messages name source files): the last match wins
    # (and -Wl,-S and -install_name below: the linker would name the object files and the output by their full paths)
    CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$HOME=/build" "--remap-path-prefix=$root=/ravel")
    export CARGO_ENCODED_RUSTFLAGS
    targets=
    for a in $archs; do targets="$targets --target $(triple $a)"; done
    # (the architectures in one cargo: built side by side)
    MACOSX_DEPLOYMENT_TARGET=10.13 cargo build --release --manifest-path "$here/reaper_mac/Cargo.toml" $targets
fi
[ $link = yes ] || { echo "Built: the Rust of $archs, in target/"; exit 0; }

libs=
for a in $archs; do
    lib="$root/target/$(triple $a)/release/libreaper_mac.a"
    [ -f "$lib" ] || { echo "no $lib: build_mac.sh --rust-only $a first" >&2; exit 1; }
    libs="$libs $lib"
done
mkdir -p "$(dirname "$out")"
lipo -create $libs -output "$root/target/libreaper_mac_universal.a"
clang -arch arm64 -arch x86_64 -mmacosx-version-min=10.13 -O2 -Wall -Wextra -fobjc-arc \
    -I "$mac" -dynamiclib -Wl,-S -install_name @rpath/reaper_ScoreEditor.dylib \
    -fvisibility=hidden -framework Cocoa -framework CoreText -framework ImageIO -framework AVFoundation -framework CoreMedia -framework CoreVideo \
    -o "$out" "$here/extension/reaper_ScoreEditor.m" "$mac/score_mac.m" "$mac/score_window.m" "$mac/score_export.m" \
    "$root/target/libreaper_mac_universal.a"
codesign --force --sign - "$out"
echo "Built: $out"
