# CantleOS

CantleOS is a small operating-system kernel written in Cantle and compiled to
native x86 machine code by `cantle build --target i686-unknown-none`. It is a
Multiboot 1 kernel image: QEMU (or GRUB) loads it, it takes over the serial port
and the VGA text buffer, runs a set of self tests, and drops into a tiny shell
that talks to you over COM1. `shutdown` powers the machine off again.

It is not a toy print loop: the kernel parses the Multiboot info structure,
reads the real amount of RAM from it, sets up a bump allocator on that memory,
drives two output devices and a serial input driver with an interrupt-free
polling loop, and the shell is built from ordinary Cantle functions.

```sh
os/build.sh        # builds os/build/cantleos.bin and os/build/cantleos.s
os/test.sh         # boots it headless in QEMU and checks the output
```

Both scripts expect the `cantle` binary in `compiler/target/release` (or
`debug`); set `CANTLE=/path/to/cantle` to choose another one, or
`QEMU=/path/to/qemu-system-x86_64` to choose another QEMU binary.

Boot it yourself, interactively:

```sh
qemu-system-x86_64 -M pc -m 64 -kernel os/build/cantleos.bin \
    -display none -serial stdio -no-reboot -monitor none
```

## What it looks like

```
  ===================================================
   CantleOS 0.1 - a small operating system kernel
   written in Cantle and compiled to native x86 code
  ===================================================
boot: Multiboot 1 verified, usable RAM above 1 MiB: 62 MiB
self tests:
  [ok] arithmetic: 6 * 7 == 42
  [ok] division: -7 / 2 == -3 and -7 % 2 == -1
  [ok] division by zero yields 0
  [ok] bitwise: (0xF0 | 0x0F) == 0xFF
  [ok] shift: 1 << 10 == 1024
  [ok] memory: 8, 16 and 32-bit reads and writes
  [ok] memory: memcpy, memset and memcmp
  [ok] strings: __strlen("cantle") == 6
  [ok] recursion: fib(15) == 610
  [ok] allocator: kalloc returns aligned, non-overlapping blocks
  10 of 10 self tests passed
cantle> info
CantleOS 0.1 - native Cantle kernel (target i686-unknown-none)
boot loader: Multiboot 1 (magic 0x2BADB002 verified)
usable RAM above 1 MiB: 62 MiB
screen: 80x25 VGA text buffer at 0xB8000, serial: COM1 at 0x3F8
memory layout: kernel at 1 MiB, stack 32 KiB in .bss, line buffer at 1280 (0x500)
kernel heap: bump allocator at 2 MiB, 63360 KiB, never freed (kfree_all resets it)
cantle> fib
fib: 0 1 1 2 3 5 8 13 21 34 55 89
cantle> primes
primes below 100: 2 3 5 7 11 13 17 19 23 29 31 37 41 43 47 53 59 61 67 71 73 79 83 89 97
count: 25
cantle> echo hello from CantleOS
hello from CantleOS
cantle> selftest
  ... (the same ten checks again)
  10 of 10 self tests passed
cantle> shutdown
shutting down...
```

## Shell commands

| Command | What it does |
|---|---|
| `help` | List the commands |
| `info` | Kernel, boot loader, RAM, devices and memory layout |
| `selftest` | Run the ten kernel self tests and report how many passed |
| `fib` | Print the first twelve Fibonacci numbers (computed recursively) |
| `primes` | Print every prime below 100 and the count |
| `echo TEXT` | Print TEXT back (the line buffer keeps up to 120 characters) |
| `clear` | Clear the VGA text screen |
| `shutdown` (or `exit`, `q`) | Power the machine off |

An unknown command prints `unknown command: <name>` and a hint. The line editor
handles printable characters, backspace and Enter; input arrives on COM1 and
every output line goes to both COM1 and the VGA screen.

## How it is built

`os/Cantle.toml` names `src/kernel.cnt` as the entry file. `os/build.sh` runs

```sh
cantle build --target i686-unknown-none os -o os/build/cantleos.bin
cantle build --target i686-unknown-none --emit asm os -o os/build/cantleos.s
```

The native backend emits 32-bit GNU assembly with a Multiboot 1 header (magic
`0x1BADB002`, checksum, flags 0x3), a `.code32` entry that sets `esp` to a 32 KiB
stack in `.bss`, pushes the Multiboot info pointer and magic value and calls
`main(magic, info)`. GNU `as` and `ld -m elf_i386` turn that into an ELF32 image
linked at 1 MiB with a small linker script. When `main` returns, the entry halts
in a loop.

The generated `os/build/cantleos.s` is ordinary, readable GNU assembly, so the
whole kernel can be audited at the instruction level. Nothing in the image is
C or Rust: it is Cantle source, `cantle build`, `as` and `ld`.

## Source map

`src/kernel.cnt` is one file, in sections:

| Section | Functions | Purpose |
|---|---|---|
| Serial driver | `serial_init`, `serial_tx_ready`, `serial_putc`, `serial_rx_ready`, `serial_getc`, `serial_puts` | Program COM1 (0x3F8) at 38400 baud, 8N1, polling. A received byte is stashed in `serial_pending` so the shell can peek at it without losing it. |
| VGA driver | `vga_clear`, `vga_scroll`, `vga_newline`, `vga_putc`, `vga_puts` | 80x25 text buffer at 0xB8000 (character + attribute bytes), scrolling at the bottom, `\n` and `\r` handling. |
| Console | `kputc`, `kputs`, `knewline`, `kprintln`, `kput_uint`, `kput_int` | Write to serial and VGA together; decimal printing of signed and unsigned integers. |
| Strings | `streq`, `starts_with`, `line_append`, `line_pop` | Compare and prefix-match command lines; edit the line buffer. |
| Allocator | `kalloc`, `kfree_all`, `heap_used` | Bump allocator (see below). |
| Tests | `mem_test`, `mem_copy_test`, `alloc_test`, `check`, `selftest`, `fib` | The ten self tests. |
| Shell | `cmd_help`, `cmd_info`, `cmd_fib`, `cmd_primes`, `is_prime`, `shutdown`, `run_command`, `shell` | Command dispatch, the prime sieve and the power-off sequence. |
| Entry | `main(magic, info)` | Checks the Multiboot magic, reads the memory map, sets up the heap limit, prints the banner, runs the self tests, enters the shell. |

## Memory layout

| Region | Address | Notes |
|---|---|---|
| Real-mode and BIOS data | 0x000000 - 0x0004FF | Not touched |
| Line buffer (`SCRATCH`) | 0x500 | Up to 120 bytes; the kernel lives well above it, so the shell reuses this low memory for the command line it is editing |
| Kernel image | 1 MiB (0x100000) | `.text`, `.rodata`, `.data`, `.bss`; the 32 KiB stack is the top of `.bss` |
| Kernel heap | 2 MiB (0x200000) upwards | Bump allocator; the limit is raised at boot from the Multiboot `mem_upper` value |

Globals such as `vga_row`, `vga_col`, `ram_kb`, `heap_next` and `heap_limit` live
in `.data`; `serial_pending` holds the last byte read from the serial port.

### The bump allocator

`kalloc(size)` rounds `size` up to 16 bytes and returns the current heap pointer,
or 0 when `size` is not positive, would overflow, or would run past
`heap_limit`. `kfree_all()` resets the pointer to 2 MiB and `heap_used()`
reports how much has been handed out. It never frees individual blocks — that is
the whole design, and the self test checks the properties that matter: the
returned pointers are 16-byte aligned, non-overlapping, writable, and a zero or
negative size returns 0. `main` sets `heap_limit` from the Multiboot memory map
(normally 2 MiB to the end of usable RAM), so the heap grows with the `-m`
value given to QEMU.

### Powering off

`shutdown()` writes `0x2000` to port `0x604` (QEMU's PIIX4 ACPI power-off port)
and tries the Bochs (`0xB004`) and VirtualBox (`0x4004`) ports as well, then
halts. `os/test.sh` relies on this: QEMU exits by itself after `shutdown`, and
the test fails if it has to be killed by `timeout`.

## The test (`os/test.sh`)

The script builds the kernel if needed, then pipes commands into QEMU's serial
port with short pauses between them (the 16550 receive FIFO holds 16 bytes, so a
burst sent while the kernel is still booting could overflow). It checks the
output for the banner, `Multiboot 1 verified`, `10 of 10 self tests passed`,
each command's output, the unknown-command message, the allocator self test,
the heap line in `info`, and `shutting down...`, and requires QEMU's exit status
to be 0. A run looks like:

```
ok   CantleOS 0.1 - a small operating system kernel
ok   Multiboot 1 verified
ok   10 of 10 self tests passed
...
kernel test passed
```

## Limits

CantleOS is an honest single-address-space kernel, not a protected OS:

* No paging, no virtual memory, no user mode and no system-call interface.
  Everything runs in ring 0 in one address space.
* No interrupts, timer or preemption: the serial port is polled, and the shell
  spends its time waiting for the next byte.
* No hardware drivers beyond the 16550 serial port and the VGA text buffer, and
  no filesystem, networking, processes or multitasking.
* The bump allocator never reuses memory; a long-running program that allocates
  continuously would exhaust the heap.
* The native Cantle subset applies: one file, `fn` / `const` / `var`, no
  `match`, structs, closures or packages. The kernel's memory is managed by
  hand through the `__read*` / `__write*` intrinsics.
* The image targets the 32-bit i686 Multiboot 1 path and is tested under QEMU's
  `pc` machine. It has not been tried on real hardware or under GRUB.
* Input is line-oriented and capped at 120 characters, and the line buffer sits
  at the fixed address 0x500.
