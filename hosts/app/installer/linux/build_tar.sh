#!/bin/sh
# Builds Ravel's app for Linux: hosts/app/build/Ravel-<version>-Linux-<arch>.tar.gz, its folder the app (ravel), its
# menu entry and icon, install.sh. Needs Rust, and GTK 4 and ALSA's development files (Debian, Ubuntu: libgtk-4-dev
# libasound2-dev; Fedora: gtk4-devel alsa-lib-devel).
#   build_tar.sh [--no-build]     --no-build: the app already in target/release, as it is
set -eu
here=$(cd "$(dirname "$0")" && pwd)
host=$(cd "$here/../.." && pwd)
repo=$(cd "$host/../.." && pwd)
case "${1:-}" in
    "")
        CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$HOME=/build" "--remap-path-prefix=$repo=/ravel")
        export CARGO_ENCODED_RUSTFLAGS
        cargo build --release --locked --manifest-path "$host/Cargo.toml" --bin ravel ;;
    --no-build) ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
esac
version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml")    # (the workspace's: Ravel's one version)
name="Ravel-$version-Linux-$(uname -m)"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root="$work/$name"
mkdir -p "$root/fonts"
cp "$repo/target/release/ravel" "$root/ravel"
strip "$root/ravel" 2>/dev/null || true
cp "$here/ravel.png" "$here/ravel.desktop" "$here/install.sh" "$root/"
chmod +x "$root/install.sh" "$root/ravel"
sed "s/@VERSION@/$version/g" "$here/README.txt" > "$root/README.txt"
cp "$repo/LICENSE" "$root/LICENSE.txt"
cp "$repo/assets/fonts/Leland-LICENSE.txt" "$repo/assets/fonts/Lucide-LICENSE.txt" "$root/fonts/"
mkdir -p "$host/build"
out="$host/build/$name.tar.gz"
tar -C "$work" -czf "$out" "$name"
echo "Built: $out"
