#!/bin/sh
# Builds Ravel's app for macOS (Apple Silicon + Intel): hosts/app/build/Ravel.app. Needs the Xcode command line tools
# (xcode-select --install). --fast: this Mac's processor alone.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
mac="$here/../../macos/score_mac/appkit"
app="$here/build/Ravel.app"
case "${1:-}" in
    "") archs="arm64 x86_64" ;;
    --fast) archs=$([ "$(sysctl -n hw.optional.arm64 2>/dev/null)" = 1 ] && echo arm64 || echo x86_64) ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$here/Cargo.toml" | head -1)
# (the builder's own folders kept out of the binary, as hosts/reaper/build_mac.sh does)
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$HOME=/build" "--remap-path-prefix=$root=/ravel")
export CARGO_ENCODED_RUSTFLAGS
targets= libs= flags=
for a in $archs; do
    target=$([ $a = arm64 ] && echo aarch64 || echo x86_64)-apple-darwin
    targets="$targets --target $target"
    libs="$libs $root/target/$target/release/libravel_app.a"
    flags="$flags -arch $a"
done
# (the architectures in one cargo: built side by side)
MACOSX_DEPLOYMENT_TARGET=10.13 cargo build --release --manifest-path "$here/Cargo.toml" $targets
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create $libs -output "$root/target/libravel_app.a"
clang $flags -mmacosx-version-min=10.13 -O2 -Wall -Wextra -fobjc-arc -Wl,-S -framework Cocoa -framework CoreText -framework ImageIO \
    -framework AVFoundation -framework AudioToolbox -framework CoreMIDI \
    -o "$app/Contents/MacOS/Ravel" "$here/appkit/main.m" "$here/appkit/ravel_app.m" "$here/appkit/ravel_sound.m" "$mac/score_mac.m" "$mac/score_window.m" "$mac/score_export.m" \
    "$root/target/libravel_app.a"
sed "s/@VERSION@/$version/g" "$here/appkit/Info.plist" > "$app/Contents/Info.plist"
cp "$here/appkit/Ravel.icns" "$app/Contents/Resources/"
cp "$here/../../assets/fonts/Leland-LICENSE.txt" "$here/../../assets/fonts/Lucide-LICENSE.txt" "$app/Contents/Resources/"
codesign --force --sign - "$app"
echo "Built: $app"
