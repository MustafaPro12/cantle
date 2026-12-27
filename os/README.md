# CantleOS

CantleOS is a small operating-system kernel written in Cantle. The native
backend (`cantle build --target i686-unknown-none`) compiles it to a 32-bit
x86 Multiboot 1 image; QEMU boots that image directly with `-kernel`. There is
no C, no assembly source and no library underneath: every instruction is
generated from `os/src/kernel.cnt` (about 3,000 lines) plus the intrinsics
documented in [docs/NATIVE.md](../docs/NATIVE.md).

The kernel brings up the CPU from the Multiboot entry point to an interactive
shell:

* COM1 serial port (16550 UART) and the 80x25 VGA text buffer as consoles
* Multiboot 1 boot information: RAM size and the memory map
* CPUID: vendor, brand string, family/model/stepping and feature flags
* GDT with kernel and user code/data segments plus a TSS, IDT with 256 gates
* 32 exception stubs with a panic screen (register dump on serial and VGA)
* 8259 PIC remapped to vectors 0x20-0x2F, 8253/8254 PIT at 100 Hz
* PS/2 keyboard driver (scancode set 1: shift, enter, backspace)
* paging: identity map of the first 64 MiB with 4 KiB pages
* bitmap physical-frame allocator (4 KiB frames, zeroed on allocation) and a
  small contiguous `kalloc` on top of it
* a tiny in-RAM filesystem (16 files x 1024 bytes)
* a ring 3 demo that calls the kernel through `int 0x80` and returns
* 25 self tests, a line-based shell on serial and keyboard, and power off and
  reset commands

## Quick start

```sh
# build the kernel image (os/build/cantleos.bin) and its assembly
os/build.sh

# run it with the serial console on the terminal
qemu-system-x86_64 -M pc -m 64 -kernel os/build/cantleos.bin \
    -display none -serial stdio -no-reboot -monitor none

# run the automated test suite (boot, shell, keyboard, fault, reboot, power off)
os/test.sh
```

`os/build.sh` uses the `cantle` binary from `compiler/target/release` (or
`debug`), or the one named by `CANTLE=/path/to/cantle`. `os/test.sh` needs
`qemu-system-x86_64` and `python3`; without python3 it falls back to a reduced
serial-only check. The full serial transcript of the last test run is written
to `os/build/qemu-transcript.txt`.

A typical boot looks like this (from a `-m 64` QEMU machine):

```
   CantleOS 0.2 - a small operating system kernel
   written in Cantle and compiled to native x86 code
boot: Multiboot 1 verified, usable RAM above 1 MiB: 62 MiB
cpu: vendor AuthenticAMD, brand QEMU Virtual CPU version 2.5+
cpu: family 15 model 11 stepping 1, features: fpu tsc msr pae cmov mmx sse sse2
sse: enabled (CR0.EM cleared, CR4.OSFXSR and CR4.OSXMMEXCPT set)
gdt: base 0x0010F300, limit 47 loaded (null, kernel code/data, user code/data, TSS)
idt: base 0x0010F346 loaded (256 gates: 32 exceptions, 16 IRQs, int 0x80)
pic: remapped to 0x20/0x28, mask 0x000000FC
pit: channel 0 at 100 Hz (divisor 11931)
keyboard: PS/2 controller enabled, scancode set 1, shift/enter/backspace mapped
paging: enabled (CR0.PG=1, CR3 0x00114000), identity map of 0x00000000-0x04000000 (64 MiB, 4 KiB pages)
frames: 15840 frames of 4 KiB managed (63360 KiB from 0x00200000 to 0x03FE0000)
fs: 16 slots x 1024 bytes in RAM
interrupts: enabled
self tests:
  [ok] arithmetic: 6 * 7 == 42, 100 - 58 == 42
  ...
  25 of 25 self tests passed
commands:
  help              show this list
  ...
cantle>
```

## Architecture

```
                       QEMU -kernel (Multiboot 1)
                                  |
                          _start (generated)
                     cli, stack_top, push ebx/eax
                                  |
                        main(magic, info) in kernel.cnt
                                  |
   +------------------------------+-----------------------------------------+
   |  serial_init   vga_clear     consoles: COM1 0x3F8, VGA 0xB8000         |
   |  multiboot_parse             RAM size + memory map from the info struct|
   |  cpu_detect                  CPUID vendor, brand, features             |
   |  sse_init                    CR0.EM=0, CR4.OSFXSR|OSXMMEXCPT           |
   |  gdt_init + tss_init         GDT 6 entries, TSS, lgdt, ltr             |
   |  idt_init                    256 gates + 32 stubs, lidt                |
   |  pic_init                    remap 0x20/0x28, unmask IRQ0 and IRQ1     |
   |  pit_init                    channel 0, divisor 11931 = 100 Hz         |
   |  kbd_init                    PS/2 controller, scancode set 1 maps      |
   |  paging_init + paging_enable identity map 0..64 MiB, CR3, CR0.PG      |
   |  frame_init                  bitmap allocator over usable RAM         |
   |  fs_init                     in-RAM filesystem                        |
   |  sti                         interrupts on                            |
   |  selftest                    25 checks                                |
   |  shell                       serial polling + keyboard ring buffer    |
   +------------------------------+-----------------------------------------+
                                  |
              +-------------------+-------------------+
              |                                       |
        interrupt path                          syscall path
   IRQ0 0x20 -> irq_timer -> ticks++ -> EOI    int 0x80 (DPL 3) -> isr_syscall
   IRQ1 0x21 -> irq_keyboard -> kbd_buf        -> syscall_dispatch (1 write, 2 exit)
   vector N  -> isr_N -> exception_dispatch    -> __isr_return (iret to ring 3
              -> panic screen, cli/hlt            or back to ring 0)
```

### Source layout

`os/src/kernel.cnt` is one file, divided by comment banners in this order:
serial port and console output, string helpers, shell line buffer, GDT and
TSS, IDT and exceptions, PIC, PIT, PS/2 keyboard, CPUID, Multiboot parsing,
paging, frame allocator, in-RAM filesystem, ring 3 syscalls, self tests, shell
commands and the shell loop, `main`. There are no other source files.

## Descriptor tables

The GDT holds six 8-byte descriptors:

| Selector | Descriptor | Access byte | Notes |
|---|---|---|---|
| `0x00` | null | `0x00` | required by the CPU |
| `0x08` | kernel code | `0x9A` | ring 0, 4 GiB flat, 4 KiB granularity |
| `0x10` | kernel data | `0x92` | ring 0, 4 GiB flat |
| `0x18` | user code | `0xFA` | ring 3, used by the ring 3 demo |
| `0x20` | user data | `0xF2` | ring 3 |
| `0x28` | TSS | `0x89` | 32-bit available TSS, 104 bytes |

`gdt_init` fills the table, loads it with `lgdt`, reloads `ds/es/fs/gs/ss` with
`0x10` (`__load_data_segments`) and marks the TSS busy with `ltr 0x28`. The TSS
only carries `esp0` (top of a 16 KiB kernel stack) and `ss0 = 0x10`: that is
how the CPU finds a kernel stack when an interrupt arrives while running in
ring 3.

The IDT has 256 8-byte gates, all interrupt gates (`0x8E`). Vectors 0-31 point
at the generated stubs `isr_0` ... `isr_31`, vectors `0x20`-`0x2F` at the PIC
handlers (`irq_timer` on 0x20, `irq_keyboard` on 0x21, a default handler that
just sends EOI on the rest), and vector `0x80` at `isr_syscall` with DPL 3 so
ring 3 code may call it.

## Interrupts and exceptions

Each exception stub calls `exception_dispatch(vector)`. It runs `pusha`,
saves `cr2` and `cr3`, prints a panic screen on both the serial port and the
VGA buffer, and halts:

```
============================================================
  KERNEL PANIC: unhandled CPU exception
============================================================
  vector:  6 (invalid opcode (#UD))
  eip:     0x0010C8A6
  cs:      0x00000008
  eflags:  0x00000206
  cr2:     0x00000000
  cr3:     0x00114000
  eax:     0x00000006
  ...
  system:  CantleOS 0.2, paging enabled
  the machine is halted. reset it or power it off.
```

The shell command `fault` executes `ud2` to show the screen. There is no
recovery: an exception in kernel mode stops the machine.

The 8259 PICs are remapped to `0x20`/`0x28`, then all IRQs are masked except
IRQ0 (timer) and IRQ1 (keyboard): master mask `0xFC`, slave mask `0xFF`. Every
handler sends a non-specific EOI to the master (and the slave when needed).
The timer handler increments `ticks` at 100 Hz (10 ms per tick, PIT divisor
11931) and sends EOI; the shell turns that into `uptime` seconds and the
`ticks` counter.

## Keyboard and serial

The PS/2 keyboard is polled only through IRQ1. `kbd_handle` reads the scancode
from port `0x60`, skips `0xE0` extended prefixes (arrow keys are ignored),
tracks Shift (`0x2A`/`0x36` down, `0xAA`/`0xB6` up), drops key-release codes
(bit 7 set), and translates the remaining make codes with two 128-byte lookup
tables: `kbd_map` for the unshifted US layout and `kbd_shift_map` for shifted
characters. Enter becomes `10`, Backspace `8`, Tab `9`. Characters go into a
128-byte ring buffer that `shell` drains. Scancodes are counted in `kbd_keys`.

The serial port is polled from the shell loop (no IRQ4): `serial_try_getc`
reads the line status register and returns a byte when one is waiting. Both
inputs feed the same line editor, which keeps the current line at address
`0x500` (below the EBDA), echoes characters, handles backspace and runs the
command on Enter. When neither input has a character the shell executes
`sti; hlt`, so the CPU sleeps until the next timer or keyboard interrupt
instead of busy-waiting.

## Paging

`paging_init` builds a single page directory and 16 page tables in `.bss`
(aligned at run time) and fills them as an identity map: virtual address `x`
maps to physical address `x` for the first 64 MiB (`0x00000000`-`0x03FFFFFF`),
using 4 KiB pages with flags `present | writable | user` (`0x7`). `paging_enable`
loads `cr3` with the directory address and sets `cr0.PG`. The boot message and
`info` print the `cr3` value and the mapped range; `paging_translate(va)` walks
the tables in software (used by the self test) and returns the physical
address or `-1` when a page is not mapped.

The map covers exactly 64 MiB, so a machine with more RAM still only has the
first 64 MiB accessible, and the frame allocator never hands out frames above
that limit.

## Physical frame allocator

One bit per 4 KiB frame, `1` = used, `0` = free. The bitmap is 16384 bytes and
can describe 131072 frames (512 MiB of address space). Frames managed by the
kernel start at 2 MiB - the image, its `.bss` and the legacy low memory stay
reserved - and end at the smaller of the top of usable RAM (from the Multiboot
memory map) and 64 MiB. With `-m 64` that is 15840 frames from `0x00200000` to
`0x03FE0000`.

`frame_alloc` finds a free bit, marks it used, zeroes the 4096 bytes and
returns the address; `frame_release` clears the bit. `frame_alloc_run` /
`frame_free_run` allocate and free contiguous runs; `kalloc(size)` and
`kfree(p, size)` are a thin layer on top of them for contiguous, zeroed
blocks. `mem_stats()` returns a `MemStats` struct and the `mem` command prints
it, together with a small allocate/free demo that shows the same two addresses
every time.

## In-RAM filesystem

Sixteen files, each up to 1024 bytes, names up to 31 characters, all in `.bss`
(`fs_names`, `fs_sizes`, `fs_used`, `fs_data`, 17 KiB in total). There is no
directory tree, no persistence and no permissions: the filesystem lives in RAM
and is gone after a reset. Commands: `fs ls`, `fs create NAME`,
`fs write NAME TEXT`, `fs cat NAME`, `fs rm NAME`.

## Ring 3 demo

`usermode` builds an interrupt frame (`eip`, `cs = 0x1B`, `eflags = 0x202`,
`esp`, `ss = 0x23`) and executes `iret`, which drops the CPU to ring 3 on a
4 KiB user stack. The ring 3 function `user_program` cannot touch ports or
disable interrupts; it calls the kernel only through `int 0x80`:

| `syscall_nr` | Meaning |
|---|---|
| 1 | write: print `syscall_str` on the kernel console |
| 2 | exit: return to ring 0 (the handler rewrites the saved frame so `iret` lands in `user_exit_trampoline`) |

Arguments travel in globals (`syscall_nr`, `syscall_str`), because the demo has
no libc or calling convention of its own. After the exit syscall the kernel is
back in ring 0 and the shell continues. This is a demonstration of the
mechanism, not a process model: there is one user program, no loader, and user
pages are the same pages the kernel uses.

## Shell commands

| Command | What it does |
|---|---|
| `help` | list the commands |
| `info` | CPU, memory, GDT/IDT, PIC, timer, keyboard, paging, frames, filesystem, syscalls |
| `uptime` | seconds since boot and the tick count at 100 Hz |
| `ticks` | the PIT tick counter |
| `echo TEXT` | print `TEXT` back |
| `fib` | the first 12 Fibonacci numbers |
| `primes` | the primes below 100 and how many there are |
| `mem` | frame allocator statistics and a `kalloc`/`kfree` demo |
| `peek ADDR` | read a 32-bit word from a hex address |
| `poke ADDR VALUE` | write a 32-bit word to a hex address |
| `fs ...` | `ls`, `create`, `write`, `cat`, `rm` |
| `selftest` | run the 25 kernel self tests again |
| `fault` | execute `ud2` to show the exception panic screen |
| `usermode` | drop to ring 3, call `int 0x80`, come back |
| `reboot` | reset the machine (port `0xCF9` and the 8042 reset line) |
| `shutdown` | power the machine off (QEMU `0x604`, Bochs `0xB004`, VirtualBox `0x4004`) |
| `clear` | clear the VGA text buffer |

Unknown commands print `unknown command: <line>` and a hint.

## Self tests

The 25 checks run at boot and again on `selftest`. They cover the language
features the kernel relies on (arithmetic, division guards, bitwise operators,
floats with SSE, casts, strings, arrays, structs, enums and `match`, control
flow, recursion, globals, memory intrinsics) and the hardware state: GDT
descriptors, TSS fields, IDT gates and handler addresses, PIC mask, PIT ticking
(the check waits for two real timer interrupts with `hlt`), `cr0.PG`/`cr3`,
page table contents, frame allocation, zeroing and reuse, `kalloc`
contiguity, the keyboard translation tables, and the filesystem.

## Memory layout

| Address | Contents |
|---|---|
| `0x00000500` | shell line buffer (`LINE_MAX` = 120 bytes) |
| `0x000B8000` | VGA text buffer (80 x 25 cells) |
| `0x00100000` | kernel image: `.multiboot`, `.text`, `.rodata`, `.data`, `.bss` |
| end of image | `.bss`: GDT, IDT, TSS, 16 KiB user kernel stack, page directory and 16 page tables (68 KiB), frame bitmap (16 KiB), filesystem (17 KiB), keyboard buffers, then the 32 KiB kernel stack |
| `0x00200000` | first physical frame the allocator hands out |
| `0x04000000` | end of the identity map (64 MiB) |

## Limits

* One address space, one CPU, no scheduler: the shell is the only task and it
  runs with interrupts enabled only while sleeping in `hlt`.
* Paging is an identity map with user-accessible pages. There is no
  higher-half kernel, no per-process page directory, no protection between
  kernel and user, no demand paging and no swap.
* The frame allocator manages at most 64 MiB (the mapped range), even on a
  machine with more RAM. `kalloc` has no free-list reuse beyond the bitmap and
  no guard pages.
* The filesystem is 16 fixed slots in RAM with no directories, no
  persistence and no permissions.
* Ring 3 is a demo: one hard-coded program, two syscalls, globals for
  arguments, and a crash in ring 3 lands on the same panic screen as a kernel
  crash.
* The keyboard driver supports scancode set 1 with a US layout, Shift, Enter,
  Backspace and Tab. Arrow keys and other extended keys are ignored, Caps Lock
  and other layouts are not handled.
* Serial input is polled, not interrupt-driven; the 16550 FIFO is not used.
* Exceptions always halt. There is no fault recovery, no demand loading and no
  debugger interface.
* Only the PIT, PIC and PS/2 controller are supported; no APIC, HPET, SMP or
  ACPI.
* Floating point (SSE) is enabled for the self tests, but the kernel does not
  save SSE registers across interrupts because no interrupt handler uses them.
* The image is linked at 1 MiB and must fit below 2 MiB together with its
  `.bss`; it is currently about 71 KiB on disk and roughly 400 KiB with `.bss`.
