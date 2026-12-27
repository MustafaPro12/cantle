# Native builds with `cantle build`

`cantle run` executes a program with the interpreter. `cantle build` compiles a
Cantle program ahead of time to x86 machine code instead: no interpreter, no
libc and no runtime. The assembler text is handed to GNU `as` and the object
file to GNU `ld`; the result is either a freestanding Linux executable or a
32-bit kernel image that boots directly under QEMU.

The native backend is a separate, smaller front end (`compiler/crates/cantle-codegen`).
It reads the same Cantle syntax but accepts a deliberately narrow, statically
typed subset, so anything it cannot compile is reported with an explicit
diagnostic instead of being mis-compiled.

## Quick start

```sh
cd compiler && cargo build --release
cd ..

# A 64-bit Linux executable
./compiler/target/release/cantle build examples/native/hello.cnt
./hello

# Keep the generated assembly, or write it to standard output
./compiler/target/release/cantle build --emit asm examples/native/hello.cnt
./compiler/target/release/cantle build --emit asm -o - examples/native/hello.cnt | head

# A bootable kernel image, then boot it
./compiler/target/release/cantle build --target i686-unknown-none os
qemu-system-x86_64 -M pc -m 64 -kernel kernel.bin -display none -serial stdio -no-reboot -monitor none
```

On a machine that is not x86-64, the Linux target still builds, but running the
binary needs an emulator such as `qemu-x86_64 ./hello`. The kernel target only
needs `qemu-system-x86_64`.

## Command line

```
cantle build [options] [file.cnt|dir]

    --target <triple>     Target to build for (default: x86_64-linux)
    --emit <asm|bin>      asm: GNU as text; bin: executable or kernel image (default: bin)
    -o, --output <path>   Output path; `-o -` writes assembly to standard output
    --print-targets       List the supported targets and exit
    -h, --help            Show this help
```

Both `--target x86_64-linux` and `--target=x86_64-linux` forms are accepted, and
so are `--emit` and `-o`. Without a path, `cantle build` uses the nearest
`Cantle.toml` project (the same lookup as `cantle run`). Standard input (`-`) is
not accepted.

Default output names: with `--emit asm`, `<stem>.s`; with `--emit bin`, `<stem>`
for a Linux target and `<stem>.bin` for a kernel target. `-o -` is only valid
with `--emit asm`.

On success the command prints either

```
wrote hello.s (345 lines of assembly, target x86_64-linux)
```

or, for a binary,

```
built hello for x86_64-linux (9112 bytes)
run it with: ./hello
```

and for a kernel it ends with `boot it with: qemu-system-x86_64 -kernel hello.bin -nographic`
instead. Exit codes follow the rest of the CLI: 0 on success, 1 for a compile
error (printed as `error: <message>` with a `--> file:line:col` location), 2 for
a usage error.

## Targets

| Target | Output | Entry | Notes |
|---|---|---|---|
| `x86_64-linux` (default) | static ELF64 executable | `_start`: calls `main`, then exits with `main`'s return value through the `exit` system call | Runs on Linux with no libc. `__syscall3` is available for raw system calls. |
| `i686-unknown-none` | 32-bit ELF kernel image with a Multiboot 1 header | Multiboot entry: sets up a 32 KiB stack in `.bss`, passes the Multiboot magic and info pointer to `main(magic, info)`, then halts in a loop | Loaded at 1 MiB. Port I/O, memory reads/writes, `__cli`, `__sti`, `__halt` and `__nop` are available. |

The toolchain is found through the environment variables `CANTLE_AS` and
`CANTLE_LD` when they are set; otherwise the backend uses
`x86_64-linux-gnu-as` / `x86_64-linux-gnu-ld` (or `as` / `ld`) and, for the
32-bit kernel, passes `-m elf_i386` to the linker and a small linker script that
places the image at 1 MiB.

## The native subset

A native program is a single file with three kinds of top-level item:

```cantle
const MAX = 100                 // compile-time constant, folded where it is used
var counter = 0                 // global variable, in .data or .bss
fn main() -> Int { 0 }          // function; the entry point must exist
```

Functions, `let` / `var` bindings, assignment (`=`, `+=`, `-=`, `*=`, `/=`, `%=`,
and the bitwise forms `&=`, `|=`, `^=`, `<<=`, `>>=`), `if` / `else if` / `else`
(as a statement or an expression), `while`, `loop`, `break`, `continue` and
`return` all work. Expressions cover 64-bit signed integers (decimal, `0x`,
`0b`, `0o`, with `_` separators), booleans, string literals with the usual
escapes, unary `-`, `!` and `~`, the arithmetic, comparison, logical and bitwise
operators, function calls and `&name` for the address of a variable or global.
Type annotations, `-> Type` return types and the `inout` / `mut` / `shared`
parameter modifiers are accepted and skipped: every value is a 64-bit word.

Everything else is rejected with a message that says what to do instead:

| Not in the native subset | Diagnostic |
|---|---|
| `use`, packages, modules | `use` is not supported in native builds: the native backend compiles a single file, without packages |
| `struct`, `enum`, `impl`, `type`, `mod`, `extern`, `test` | only `fn`, `const` and `var` declarations are supported at the top level of a native build |
| top-level `let` | use `const` for a constant or `var` for a global variable |
| `match` | rewrite it with `if` / `else if` |
| nested `fn`, closures | nested functions are not supported in native builds |
| destructuring `let (a, b) = ...` | declare one variable per `let` |
| string interpolation `"{x}"` | build the text from separate strings |
| `loop` used as an expression | only supported as a statement |

Two structural limits keep pathological input from exhausting the compiler's
stack: an expression or block may nest at most **256 levels**, and an expression
tree may be at most **256 levels deep**. Going past either limit is a normal
compile error (`expression is too complex: it nests more than 256 levels deep;
split it up with let bindings or a loop`), never a crash. A 200-term sum or a
200-branch `else if` ladder still compiles.

## Intrinsics

Intrinsics are ordinary-looking function calls whose names start with `__`. They
are the only way a native program touches the outside world. Each has a fixed
arity and is checked at compile time; calling one on a target that does not
provide it is an error.

| Intrinsic | Arguments | Result | Targets | Meaning |
|---|---|---|---|---|
| `__strlen(p)` | pointer | bytes | both | Length of a NUL-terminated byte string |
| `__read8(p)` `__read16(p)` `__read32(p)` `__read64(p)` | address | value | both | Read 1, 2, 4 or 8 bytes (`__read64` is 64-bit only) |
| `__write8(p, v)` `__write16(p, v)` `__write32(p, v)` `__write64(p, v)` | address, value | unit | both | Write 1, 2, 4 or 8 bytes (`__write64` is 64-bit only) |
| `__memcpy(dst, src, n)` | addresses, count | unit | both | Copy `n` bytes |
| `__memset(dst, byte, n)` | address, byte, count | unit | both | Fill `n` bytes |
| `__memcmp(a, b, n)` | addresses, count | Int | both | 0 when equal, otherwise the byte from `a` minus the byte from `b` at the first difference |
| `__inb(port)` `__inw(port)` `__inl(port)` | port | value | kernel | Read 1, 2 or 4 bytes from an I/O port |
| `__outb(port, v)` `__outw(port, v)` `__outl(port, v)` | port, value | unit | kernel | Write 1, 2 or 4 bytes to an I/O port |
| `__halt()` | - | unit | kernel | `hlt`: stop the CPU until the next interrupt |
| `__cli()` `__sti()` | - | unit | kernel | Disable / enable interrupts |
| `__nop()` | - | unit | kernel | Do nothing |
| `__syscall3(nr, a, b, c)` | number, three arguments | value | Linux | Raw Linux system call; returns the kernel's result |

Intrinsics are unsafe by construction: the compiler does not know what a
pointer points to, so reading or writing a bad address faults, exactly as it
would in C or assembly. Programs that need memory beyond globals and the stack
lay out a region themselves (the CantleOS kernel in `os/` does this with a bump
allocator on top of the memory map Multiboot hands it).

## How a program is laid out

* `const` declarations are evaluated at compile time and folded into the code
  that uses them; they occupy no storage.
* `var` globals go to `.data` when they have an initial value and `.bss`
  otherwise. They are visible to every function.
* String literals are emitted to `.rodata` as NUL-terminated bytes, so `&` on a
  string, `__strlen` and the write intrinsics work on them directly.
* Locals and arguments live on the machine stack: callers push arguments right
  to left and the callee reads them from its frame. The kernel target's stack
  is 32 KiB in `.bss`, which is enough for the kernel and its self tests.
* Integer division is guarded: dividing by zero yields 0, `x % -1` yields 0 and
  `INT_MIN / -1` wraps to `INT_MIN` instead of raising a hardware fault.

## Limits

* The subset above: no `match`, closures, structs, enums, `impl`, generics,
  packages, string interpolation or dynamic allocation in the language itself.
* A single address space and no memory protection; every pointer is just a
  number.
* Debugging is by reading the generated `.s` file and QEMU's output; there is no
  native debugger integration or symbol information.
* The backend targets x86 only, and the Linux executable is freestanding (no
  libc, so no `printf` — output goes through `__syscall3` or the kernel's
  serial port).
* The generated code favours clarity over speed: values are kept in memory
  rather than registers, and there is no optimisation pass yet.
