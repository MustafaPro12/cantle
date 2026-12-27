#!/usr/bin/env bash
# Builds the Cantle web runtime for wasm32-unknown-unknown and copies the
# module next to this script as cantle_web_runtime.wasm. `cantle build
# --target web` embeds that file into every page it generates, so rebuild it
# after changing the interpreter, this crate or the JS host.
#
#   ./build.sh            build and copy
#   ./build.sh --no-opt   skip wasm-opt even when it is installed
#
# wasm-opt (Binaryen) is optional: the build works without it, the module is
# just about 100 KB larger.
set -euo pipefail
cd "$(dirname "$0")"

rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true

CARGO_PROFILE_RELEASE_PANIC=abort CARGO_PROFILE_RELEASE_STRIP=symbols \
    cargo build --release --target wasm32-unknown-unknown --lib

built=target/wasm32-unknown-unknown/release/cantle_web_runtime.wasm
out=cantle_web_runtime.wasm
cp "$built" "$out"

if [ "${1:-}" != "--no-opt" ] && command -v wasm-opt >/dev/null 2>&1; then
    wasm-opt -Oz --enable-bulk-memory --enable-bulk-memory-opt \
        --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
        --enable-reference-types --enable-multivalue --strip-debug --strip-producers \
        "$out" -o "$out.opt"
    mv "$out.opt" "$out"
    echo "optimised with wasm-opt -Oz"
fi

echo "built $out ($(wc -c < "$out") bytes)"
