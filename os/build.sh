#!/usr/bin/env sh
# Builds the CantleOS kernel image with the Cantle native backend.
#
#   os/build.sh
#
# Outputs:
#   os/build/cantleos.bin   Multiboot 1 kernel image (boot with QEMU -kernel)
#   os/build/cantleos.s     the generated x86 assembly
#
# Set CANTLE to choose the cantle binary (default: the workspace build under
# compiler/target, release first, then debug).
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)

cantle=${CANTLE:-}
if [ -z "$cantle" ]; then
    for candidate in "$root/compiler/target/release/cantle" "$root/compiler/target/debug/cantle"; do
        if [ -x "$candidate" ]; then
            cantle=$candidate
            break
        fi
    done
fi
if [ -z "$cantle" ] || [ ! -x "$cantle" ]; then
    echo "error: cantle binary not found; build it first with: (cd compiler && cargo build --release)" >&2
    exit 1
fi

mkdir -p "$here/build"
"$cantle" build --target i686-unknown-none "$here" -o "$here/build/cantleos.bin"
"$cantle" build --target i686-unknown-none --emit asm "$here" -o "$here/build/cantleos.s" >/dev/null
echo "kernel image: $here/build/cantleos.bin"
echo "assembly:     $here/build/cantleos.s"
