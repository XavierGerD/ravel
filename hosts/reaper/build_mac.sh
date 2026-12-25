#!/bin/sh
# Builds the Score Editor's macOS extension and native page view: hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.dylib
# (Apple Silicon + Intel). Needs the Xcode command line tools (xcode-select --install).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
mac="$here/../../macos/score_mac/appkit"
out="$here/dist/UserPlugins/reaper_ScoreEditor.dylib"

mkdir -p "$(dirname "$out")"
# the builder's own folders kept out of the binary (panic messages name source files): the last match wins
# (and -Wl,-S and -install_name below: the linker would name the object files and the output by their full paths)
root=$(cd "$here/../.." && pwd)
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$HOME=/build" "--remap-path-prefix=$root=/ravel")
export CARGO_ENCODED_RUSTFLAGS
# (the architectures in one cargo: built side by side)
MACOSX_DEPLOYMENT_TARGET=10.13 cargo build --release --manifest-path "$here/reaper_mac/Cargo.toml" \
    --target aarch64-apple-darwin --target x86_64-apple-darwin
lipo -create "$root/target/aarch64-apple-darwin/release/libreaper_mac.a" \
    "$root/target/x86_64-apple-darwin/release/libreaper_mac.a" \
    -output "$root/target/libreaper_mac_universal.a"
clang -arch arm64 -arch x86_64 -mmacosx-version-min=10.13 -O2 -Wall -Wextra -fobjc-arc \
    -I "$mac" -dynamiclib -Wl,-S -install_name @rpath/reaper_ScoreEditor.dylib \
    -fvisibility=hidden -framework Cocoa -framework CoreText -framework ImageIO \
    -o "$out" "$here/extension/reaper_ScoreEditor.m" "$mac/score_mac.m" "$mac/score_window.m" "$mac/score_export.m" \
    "$root/target/libreaper_mac_universal.a"
codesign --force --sign - "$out"
echo "Built: $out"
