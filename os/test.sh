#!/usr/bin/env sh
# Boots the CantleOS kernel in QEMU without a display and checks what it does.
#
#   os/test.sh
#
# Three QEMU sessions are started:
#
#   1. serial session: waits for the boot markers (CPU, GDT, IDT, PIC, PIT,
#      paging, frame allocator), runs the shell commands over the serial port
#      (help, info, uptime, ticks, echo, fib, primes, mem, peek/poke, fs,
#      selftest, usermode, bogus), types lines on the PS/2 keyboard through the
#      QEMU monitor (`sendkey`) and asks the kernel to power the machine off
#      with `shutdown`. The test also checks that QEMU exits by itself.
#   2. fault session: runs `fault` (ud2) and checks the panic screen with the
#      register dump, then kills QEMU.
#   3. reboot session: runs `reboot` and checks that QEMU exits (-no-reboot).
#
# Every wait has a timeout, and the script exits 0 only if every check passed.
# The full serial transcript is written to os/build/qemu-transcript.txt.
#
# python3 drives the serial and monitor sockets. Without python3 a reduced
# shell-only check runs (no keyboard, fault or reboot session).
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

if command -v python3 >/dev/null 2>&1; then
    exec python3 - "$here" "$qemu" <<'PYEOF'
import os
import re
import select
import socket
import subprocess
import sys
import tempfile
import time

here, qemu = sys.argv[1], sys.argv[2]
kernel = os.path.join(here, "build", "cantleos.bin")
transcript_path = os.path.join(here, "build", "qemu-transcript.txt")
failures = []
passed = 0
transcript = []


def check(name, ok, detail=""):
    """Records one check and prints its result."""
    global passed
    if ok:
        passed += 1
        print("ok   " + name)
    else:
        failures.append(name)
        print("FAIL " + name + ((" (" + detail + ")") if detail else ""))


def check_in(name, text, needle):
    check(name, needle in text, "missing %r" % needle)


def connect(path, timeout):
    """Connects to a unix socket, retrying until the timeout."""
    end = time.time() + timeout
    last = None
    while time.time() < end:
        try:
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.connect(path)
            return s
        except OSError as e:  # socket not created yet
            last = e
            time.sleep(0.05)
    raise RuntimeError("could not connect to %s: %s" % (path, last))


class VM:
    """One QEMU instance with a serial socket and an optional monitor socket."""

    def __init__(self, tmpdir, tag, monitor=False):
        self.ser_path = os.path.join(tmpdir, tag + ".serial")
        self.mon_path = os.path.join(tmpdir, tag + ".monitor")
        self.buf = ""
        self.mon_buf = ""
        args = [
            qemu, "-M", "pc", "-m", "64", "-kernel", kernel,
            "-display", "none", "-no-reboot",
            "-serial", "unix:%s,server,nowait" % self.ser_path,
        ]
        if monitor:
            args += ["-monitor", "unix:%s,server,nowait" % self.mon_path]
        else:
            args += ["-monitor", "none"]
        self.proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.ser = connect(self.ser_path, 10)
        self.ser.setblocking(False)
        self.mon = None
        if monitor:
            self.mon = connect(self.mon_path, 10)
            self.mon.setblocking(False)

    def pump(self, seconds):
        """Reads whatever arrives on the serial and monitor sockets."""
        end = time.time() + seconds
        while True:
            left = end - time.time()
            if left <= 0:
                return
            socks = [self.ser] + ([self.mon] if self.mon else [])
            ready, _, _ = select.select(socks, [], [], min(left, 0.05))
            for s in ready:
                try:
                    data = s.recv(65536)
                except BlockingIOError:
                    continue
                if not data:
                    continue
                text = data.decode("utf-8", "replace")
                if s is self.ser:
                    self.buf += text
                else:
                    self.mon_buf += text

    def wait_for(self, marker, timeout, start=None):
        """Waits until `marker` appears in the serial output after `start`."""
        if start is None:
            start = 0
        end = time.time() + timeout
        while True:
            if self.buf.find(marker, start) >= 0:
                return True
            if time.time() >= end or self.proc.poll() is not None:
                self.pump(0.2)
                return self.buf.find(marker, start) >= 0
            self.pump(0.1)

    def wait_prompt(self, timeout=15, start=None):
        return self.wait_for("cantle> ", timeout, start)

    def boot(self, timeout=25):
        """Waits for the first shell prompt and returns the boot text."""
        ok = self.wait_prompt(timeout, 0)
        return ok, self.buf

    def send(self, line, timeout=15):
        """Sends one shell command over the serial port, returns its output."""
        start = len(self.buf)
        self.ser.sendall((line + "\n").encode())
        self.wait_prompt(timeout, start)
        end = self.buf.find("cantle> ", start)
        if end < 0:
            end = len(self.buf)
        return self.buf[start:end]

    def sendkey(self, keys):
        """Types a key sequence on the PS/2 keyboard through the monitor."""
        self.mon.sendall(("sendkey " + keys + "\n").encode())
        self.pump(0.15)

    def wait_exit(self, timeout):
        end = time.time() + timeout
        while time.time() < end:
            self.pump(0.05)
            if self.proc.poll() is not None:
                self.pump(0.2)
                return self.proc.returncode
        return None

    def close(self):
        if self.proc.poll() is None:
            self.proc.kill()
        self.proc.wait()
        self.ser.close()
        if self.mon:
            self.mon.close()


def wait_for_boot(vm, tag):
    ok, boot = vm.boot()
    check("%s: boot reaches the cantle> prompt" % tag, ok, "timed out after 25 s")
    transcript.append("=== %s: boot ===\n%s" % (tag, boot))
    return ok, boot


def main():
    tmpdir = tempfile.mkdtemp(prefix="cantleos-test-")

    # ---- session 1: boot, serial shell, keyboard, shutdown -----------------
    vm = VM(tmpdir, "session1", monitor=True)
    try:
        ok, boot = wait_for_boot(vm, "boot")
        if not ok:
            transcript.append("=== session 1 (truncated) ===\n" + vm.buf)
            return

        check_in("boot: banner", boot, "CantleOS 0.2 - a small operating system kernel")
        check_in("boot: Multiboot 1 verified", boot, "boot: Multiboot 1 verified")
        check_in("boot: CPUID vendor string", boot, "cpu: vendor ")
        check("boot: CPUID brand string", re.search(r"cpu: vendor \S+, brand \S+", boot) is not None)
        check_in("boot: CPUID family/model/features", boot, "features: fpu tsc")
        check_in("boot: SSE enabled", boot, "sse: enabled (CR0.EM cleared")
        check_in("boot: GDT loaded with 6 entries", boot, "limit 47 loaded (null, kernel code/data, user code/data, TSS)")
        check_in("boot: IDT loaded with 256 gates", boot, "loaded (256 gates: 32 exceptions, 16 IRQs, int 0x80)")
        check_in("boot: PIC remapped", boot, "pic: remapped to 0x20/0x28, mask 0x000000FC")
        check_in("boot: PIT at 100 Hz", boot, "pit: channel 0 at 100 Hz (divisor 11931)")
        check_in("boot: PS/2 keyboard ready", boot, "keyboard: PS/2 controller enabled, scancode set 1")
        check_in("boot: paging enabled", boot, "paging: enabled (CR0.PG=1")
        check_in("boot: identity map of 64 MiB", boot, "identity map of 0x00000000-0x04000000 (64 MiB, 4 KiB pages)")
        check_in("boot: frame bitmap sized from RAM", boot, "frames: 15840 frames of 4 KiB managed")
        check_in("boot: in-RAM filesystem", boot, "fs: 16 slots x 1024 bytes in RAM")
        check_in("boot: interrupts enabled", boot, "interrupts: enabled")
        check_in("boot: all 25 self tests pass", boot, "25 of 25 self tests passed")
        check("boot: no self test failed", "[FAIL]" not in boot)

        out = vm.send("help")
        check_in("help: lists echo", out, "echo TEXT         print TEXT back")
        check_in("help: lists fs", out, "fs ...            in-RAM filesystem: ls, create, write, cat, rm")
        check_in("help: lists selftest", out, "selftest          run the kernel self tests")
        check_in("help: lists usermode", out, "usermode          drop to ring 3")
        check_in("help: lists shutdown", out, "shutdown          power the machine off")

        out = vm.send("info")
        check_in("info: kernel identity", out, "CantleOS 0.2 - native Cantle kernel (target i686-unknown-none)")
        check_in("info: boot protocol", out, "boot: Multiboot 1 verified (magic 0x2BADB002)")
        check_in("info: memory detection", out, "memory: usable RAM above 1 MiB: 64384 KiB (62 MiB)")
        check_in("info: Multiboot memory map", out, "memory map: ")
        check_in("info: CPU", out, "cpu: family ")
        check_in("info: GDT", out, "gdt: base 0x")
        check_in("info: IDT and PIC", out, "limit 2047, 256 gates; PIC remapped to 0x20/0x28")
        check_in("info: timer ticks", out, "timer: PIT channel 0 at 100 Hz, ticks ")
        check_in("info: paging and page tables", out, "16 page tables, 4 KiB pages")
        check_in("info: frame allocator", out, "frames: 15840 total, 0 used, 15840 free")
        check_in("info: filesystem", out, "fs: 0 of 16 files used")
        check_in("info: syscall counter", out, "syscalls: 0 int 0x80 calls")

        out = vm.send("uptime")
        m = re.search(r"uptime: (\d+)\.(\d\d) s \((\d+) ticks at 100 Hz\)", out)
        check("uptime: seconds and ticks at 100 Hz", m is not None, out.strip())

        out = vm.send("ticks")
        m = re.search(r"ticks: (\d+) \(PIT channel 0, 100 Hz, 10 ms per tick\)", out)
        check("ticks: PIT counter format", m is not None, out.strip())
        first = int(m.group(1)) if m else -1
        vm.pump(0.35)
        out = vm.send("ticks")
        m = re.search(r"ticks: (\d+) ", out)
        second = int(m.group(1)) if m else -1
        check("ticks: the timer interrupt keeps firing", second > first > 0, "first %d, second %d" % (first, second))

        out = vm.send("echo hello from CantleOS")
        check_in("echo: prints its argument", out, "\nhello from CantleOS")

        out = vm.send("fib")
        check_in("fib: first 12 Fibonacci numbers", out, "fib: 0 1 1 2 3 5 8 13 21 34 55 89")

        out = vm.send("primes")
        check_in("primes: primes below 100", out, "primes below 100: 2 3 5 7 11 13 17 19 23 29 31 37 41 43 47 53 59 61 67 71 73 79 83 89 97")
        check_in("primes: count", out, "count: 25")

        out = vm.send("mem")
        check_in("mem: frame statistics", out, "frames: total 15840, used 0, free 15840")
        check_in("mem: kalloc demo addresses", out, "demo: kalloc(3000) -> 0x00200000, kalloc(9000) -> 0x00201000")
        check_in("mem: kalloc demo frees everything", out, "demo: freed, used frames back to 0")

        out = vm.send("poke 0x700 0xCAFEBABE")
        check_in("poke: writes a 32-bit word", out, "poke 0x00000700 <- 0xCAFEBABE")
        out = vm.send("peek 0x700")
        check_in("peek: reads the word back", out, "peek 0x00000700 = 0xCAFEBABE (low byte 0x000000BE)")
        out = vm.send("peek zz")
        check_in("peek: rejects bad hex", out, "peek: usage: peek ADDR (hex)")

        out = vm.send("fs ls")
        check_in("fs: starts empty", out, "fs: (empty)")
        out = vm.send("fs create notes")
        check_in("fs: create", out, "fs: created notes")
        out = vm.send("fs create notes")
        check_in("fs: duplicate name rejected", out, "fs: file already exists: notes")
        out = vm.send("fs write notes hello")
        check_in("fs: write", out, "fs: wrote 5 bytes to notes")
        out = vm.send("fs cat notes")
        check_in("fs: cat", out, "\nhello")
        out = vm.send("fs ls")
        check_in("fs: ls shows the file", out, "notes  5 bytes")
        check_in("fs: ls shows usage", out, "fs: 1 of 16 files, 5 of 16384 bytes used")
        out = vm.send("fs rm notes")
        check_in("fs: rm", out, "fs: removed notes")
        out = vm.send("fs cat notes")
        check_in("fs: removed file is gone", out, "fs: no such file: notes")

        out = vm.send("selftest", timeout=20)
        check_in("selftest: 25 of 25 passed", out, "25 of 25 self tests passed")
        check("selftest: no failed check", "[FAIL]" not in out)
        for name in (
            "floats: arithmetic, comparison and casts",
            "structs: by value, by pointer and nested",
            "enums and match: payloads, tags and wildcards",
            "gdt: loaded, 6 entries, kernel and user descriptors",
            "tss: present in the GDT, esp0 and ss0 set",
            "idt: loaded, 256 gates, IRQ0 gate points at irq_timer",
            "pit: 100 Hz timer interrupts advance the tick counter",
            "paging: identity map covers 0..64 MiB with 4 KiB pages",
            "allocator: frames allocate, zero, free and are reused",
            "keyboard: scancode set 1 translation with shift",
            "filesystem: create, write, read and remove",
        ):
            check_in("selftest: " + name, out, "[ok] " + name)

        out = vm.send("usermode", timeout=15)
        check_in("usermode: drops to ring 3", out, "usermode: dropping to ring 3 (cs=0x1b, ss=0x23, eflags=0x202)")
        check_in("usermode: int 0x80 write", out, "usermode: ring 3 syscall write: hello from ring 3")
        check_in("usermode: int 0x80 exit reports ring 3 cs", out, "cs 0x0000001B")
        check_in("usermode: returns to ring 0", out, "usermode: back in ring 0, returning to the shell")
        out = vm.send("echo shell alive after usermode")
        check_in("usermode: shell still works afterwards", out, "\nshell alive after usermode")

        # PS/2 keyboard: type "echo keyboard" and Enter with the QEMU monitor.
        start = len(vm.buf)
        vm.sendkey("e-c-h-o-spc-k-e-y-b-o-a-r-d")
        vm.sendkey("ret")
        got = vm.wait_prompt(20, start)
        typed = vm.buf[start:]
        check("keyboard: typed line reaches the shell", got, "no prompt after sendkey")
        check_in("keyboard: echo typed on the keyboard", typed, "keyboard\r\n")
        check("keyboard: typed keys are echoed on the prompt line", typed.startswith("echo keyboard"), repr(typed[:40]))
        # shift makes upper case and symbols; backspace edits the line.
        start = len(vm.buf)
        vm.sendkey("e-c-h-o-spc-a-b-c-backspace-backspace-x-y-z")
        vm.sendkey("ret")
        got = vm.wait_prompt(20, start)
        typed = vm.buf[start:]
        check("keyboard: backspace line reaches the shell", got, "no prompt after sendkey")
        check_in("keyboard: backspace removes characters", typed, "axyz\r\n")
        start = len(vm.buf)
        vm.sendkey("shift-k-e-y-shift-1")
        vm.sendkey("ret")
        got = vm.wait_prompt(20, start)
        typed = vm.buf[start:]
        check("keyboard: shifted line reaches the shell", got, "no prompt after sendkey")
        check_in("keyboard: shift produces upper case and symbols", typed, "unknown command: KEY!")

        out = vm.send("bogus")
        check_in("bogus: unknown command", out, "unknown command: bogus")
        check_in("bogus: hint", out, "type `help` for the list of commands")

        out = vm.send("shutdown")
        check_in("shutdown: prints a message", out, "shutting down...")
        code = vm.wait_exit(8)
        check("shutdown: QEMU exits after power off", code is not None, "QEMU still running after 8 s")
        transcript.append("=== session 1 (serial shell) ===\n" + vm.buf)
    finally:
        vm.close()

    # ---- session 2: CPU exception panic screen -----------------------------
    vm = VM(tmpdir, "session2")
    try:
        ok, boot = wait_for_boot(vm, "fault session")
        if ok:
            out = vm.send("fault", timeout=10)
            check_in("fault: announces ud2", out, "fault: executing ud2 to raise an invalid opcode exception")
            check_in("fault: panic screen", out, "KERNEL PANIC: unhandled CPU exception")
            check_in("fault: vector 6 with its name", out, "vector:  6 (invalid opcode (#UD))")
            check_in("fault: eip in the register dump", out, "eip:     0x")
            check_in("fault: cs in the register dump", out, "cs:      0x00000008")
            check_in("fault: cr2 and cr3 in the dump", out, "cr2:     0x")
            check_in("fault: general registers in the dump", out, "eax:     0x")
            check_in("fault: paging state on the panic screen", out, "system:  CantleOS 0.2, paging enabled")
            check_in("fault: machine halts", out, "the machine is halted")
            check("fault: no return after the exception", "the exception returned" not in out)
        transcript.append("=== session 2 (fault) ===\n" + vm.buf)
    finally:
        vm.close()

    # ---- session 3: reboot resets the machine ------------------------------
    vm = VM(tmpdir, "session3")
    try:
        ok, boot = wait_for_boot(vm, "reboot session")
        if ok:
            start = len(vm.buf)
            vm.ser.sendall(b"reboot\n")
            vm.pump(0.3)
            code = vm.wait_exit(8)
            check_in("reboot: prints a message", vm.buf[start:], "rebooting...")
            check("reboot: QEMU exits on the reset (-no-reboot)", code is not None, "QEMU still running after 8 s")
        transcript.append("=== session 3 (reboot) ===\n" + vm.buf)
    finally:
        vm.close()

    try:
        os.rmdir(tmpdir)
    except OSError:
        pass


try:
    main()
except Exception as exc:  # a crash in the driver is a test failure, not a pass
    failures.append("driver error: %r" % (exc,))
    print("FAIL driver error: %r" % (exc,))
finally:
    try:
        with open(transcript_path, "w") as f:
            f.write("\n".join(transcript))
        print("--- transcript: %s" % transcript_path)
    except OSError:
        pass

print("---")
if failures:
    print("kernel test FAILED (%d checks failed, %d passed)" % (len(failures), passed))
    sys.exit(1)
print("kernel test passed (%d checks)" % passed)
PYEOF
fi

# ---- fallback without python3: serial session only -------------------------
echo "note: python3 not found, running the serial-only fallback checks" >&2
out=$(mktemp)
trap 'rm -f "$out"' EXIT
set +e
(
    sleep 1.5
    printf 'info\n'; sleep 0.3
    printf 'uptime\n'; sleep 0.2
    printf 'ticks\n'; sleep 0.2
    printf 'echo hello from CantleOS\n'; sleep 0.2
    printf 'fib\n'; sleep 0.2
    printf 'primes\n'; sleep 0.2
    printf 'mem\n'; sleep 0.3
    printf 'poke 0x700 0xCAFEBABE\n'; sleep 0.2
    printf 'peek 0x700\n'; sleep 0.2
    printf 'fs create notes\n'; sleep 0.2
    printf 'fs write notes hello\n'; sleep 0.2
    printf 'fs cat notes\n'; sleep 0.2
    printf 'fs rm notes\n'; sleep 0.2
    printf 'selftest\n'; sleep 0.5
    printf 'bogus\n'; sleep 0.2
    printf 'shutdown\n'
    sleep 5
) | timeout 40 "$qemu" -M pc -m 64 -kernel "$here/build/cantleos.bin" \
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
check "CantleOS 0.2 - a small operating system kernel"
check "boot: Multiboot 1 verified"
check "gdt: base 0x"
check "idt: base 0x"
check "pic: remapped to 0x20/0x28"
check "pit: channel 0 at 100 Hz"
check "paging: enabled (CR0.PG=1"
check "identity map of 0x00000000-0x04000000 (64 MiB"
check "interrupts: enabled"
check "25 of 25 self tests passed"
check "fib: 0 1 1 2 3 5 8 13 21 34 55 89"
check "primes below 100: 2 3 5 7 11 13 17 19 23 29 31 37 41 43 47 53 59 61 67 71 73 79 83 89 97"
check "peek 0x00000700 = 0xCAFEBABE (low byte 0x000000BE)"
check "fs: created notes"
check "fs: wrote 5 bytes to notes"
check "hello"
check "fs: removed notes"
check "unknown command: bogus"
check "shutting down..."
if [ "$status" -eq 124 ]; then
    echo "FAIL QEMU did not exit: the kernel did not power the machine off"
    fail=1
else
    echo "ok   QEMU exited (status $status) after the kernel powered the machine off"
fi
if [ "$fail" -ne 0 ]; then
    echo "kernel test FAILED (serial-only fallback: keyboard, fault and reboot were not checked)"
    exit 1
fi
echo "kernel test passed (serial-only fallback: keyboard, fault and reboot were not checked)"
