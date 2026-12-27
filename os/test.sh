#!/usr/bin/env sh
# Boots the CantleOS kernel in QEMU without a display and checks what it prints.
#
#   os/test.sh
#
# The test feeds a few shell commands to the serial port, checks the banner,
# the self-test summary and the command output, and expects the kernel to
# power the machine off itself (`shutdown` writes to QEMU's ACPI port 0x604).
# Exit status 0 means every check passed.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
qemu=${QEMU:-qemu-system-x86_64}

if [ ! -x "$(command -v "$qemu" 2>/dev/null || true)" ] && [ ! -x "$qemu" ]; then
    echo "error: $qemu not found; install QEMU (for example the package qemu-system-x86)" >&2
    exit 2
fi
if [ ! -f "$here/build/cantleos.bin" ]; then
    "$here/build.sh" >/dev/null
fi

out=$(mktemp)
trap 'rm -f "$out"' EXIT

# The commands are sent with short pauses so the 16550 receive FIFO (16 bytes)
# never overflows while the kernel is still booting.
set +e
(
    sleep 1
    printf 'help\n'; sleep 0.2
    printf 'info\n'; sleep 0.2
    printf 'fib\n'; sleep 0.2
    printf 'primes\n'; sleep 0.2
    printf 'echo hello from CantleOS\n'; sleep 0.2
    printf 'bogus\n'; sleep 0.2
    printf 'selftest\n'; sleep 0.3
    printf 'shutdown\n'
    sleep 4
) | timeout 30 "$qemu" -M pc -m 64 -kernel "$here/build/cantleos.bin" \
        -display none -serial stdio -no-reboot -monitor none >"$out" 2>&1
status=$?
set -e

cat "$out"
echo "---"
fail=0
check() {
    if grep -qF -- "$1" "$out"; then
        echo "ok   $1"
    else
        echo "FAIL missing: $1"
        fail=1
    fi
}
check "CantleOS 0.1 - a small operating system kernel"
check "Multiboot 1 verified"
check "10 of 10 self tests passed"
check "cantle> help"
check "echo TEXT  print TEXT back"
check "cantle> fib"
check "fib: 0 1 1 2 3 5 8 13 21 34 55 89"
check "primes below 100: 2 3 5 7 11 13 17 19 23 29 31 37 41 43 47 53 59 61 67 71 73 79 83 89 97"
check "unknown command: bogus"
check "hello from CantleOS"
check "allocator: kalloc returns aligned, non-overlapping blocks"
check "kernel heap: bump allocator at 2 MiB"
check "shutting down..."
if [ "$status" -eq 124 ]; then
    echo "FAIL QEMU did not exit: the kernel did not power the machine off"
    fail=1
else
    echo "ok   QEMU exited (status $status) after the kernel powered the machine off"
fi
if [ "$fail" -ne 0 ]; then
    echo "kernel test FAILED"
    exit 1
fi
echo "kernel test passed"
