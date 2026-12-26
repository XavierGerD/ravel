#!/bin/sh
# Builds the Score Editor's Linux extension: hosts/reaper/dist/UserPlugins/reaper_ScoreEditor.so, for this machine's
# architecture (x86_64 or aarch64). Needs Rust (rustup.rs) and a C toolchain's linker (build-essential).
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
out="$here/dist/UserPlugins/reaper_ScoreEditor.so"

mkdir -p "$(dirname "$out")"
# the builder's own folders kept out of the binary (panic messages name source files): the last match wins
CARGO_ENCODED_RUSTFLAGS=$(printf '%s\037%s' "--remap-path-prefix=$HOME=/build" "--remap-path-prefix=$root=/ravel")
export CARGO_ENCODED_RUSTFLAGS
cargo build --release --locked --manifest-path "$here/reaper_linux/Cargo.toml"
cp "$root/target/release/libreaper_linux.so" "$out"
strip --strip-unneeded "$out" 2>/dev/null || true
echo "Built: $out"
