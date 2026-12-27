#!/bin/sh
# Rebuilds games/cantle_games.wasm from the Cantle sources in this repository.
#
#   games/player/build.sh
#
# The player crate bundles packages/random, packages/game and the six games in
# examples/games with include_str!, so the module always runs the current
# Cantle sources. Requires the Rust toolchain with the wasm32-unknown-unknown
# target (`rustup target add wasm32-unknown-unknown`). wasm-opt (Binaryen) is
# used when it is on PATH to shrink the module; without it the unoptimised
# cargo output is copied instead.
set -eu

here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
games=$(dirname -- "$here")
out="$games/cantle_games.wasm"
raw="$here/target/wasm32-unknown-unknown/release/cantle_games.wasm"

# `panic = "abort"` and `strip` are set through the environment because the
# release profile in Cargo.toml is shared with `cargo test --release`, whose
# test harness needs unwinding.
CARGO_PROFILE_RELEASE_PANIC=abort \
CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --release --manifest-path "$here/Cargo.toml" --target wasm32-unknown-unknown --lib

if command -v wasm-opt >/dev/null 2>&1; then
    wasm-opt -Oz \
        --enable-bulk-memory --enable-bulk-memory-opt \
        --enable-nontrapping-float-to-int --enable-sign-ext \
        --enable-mutable-globals --enable-reference-types --enable-multivalue \
        --strip-debug --strip-producers \
        "$raw" -o "$out"
else
    echo "wasm-opt not found: copying the cargo output without the size pass" >&2
    cp "$raw" "$out"
fi

size=$(wc -c < "$out" | tr -d ' ')
echo "wrote $out ($size bytes)"
