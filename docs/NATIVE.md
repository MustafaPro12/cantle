# Native builds with `cantle build`

`cantle run` executes a program with the interpreter. `cantle build` compiles a
Cantle program ahead of time to x86 machine code instead: no interpreter, no
libc and no runtime. The assembler text is handed to GNU `as` and the object
file to GNU `ld`; the result is either a freestanding Linux executable or a
32-bit kernel image that boots directly under QEMU.

The native backend is a separate, smaller front end (`compiler/crates/cantle-codegen`).
It reads the same Cantle syntax and accepts a statically typed subset that is
large enough to write real programs and an operating-system kernel: strings,
fixed-size arrays, structs, enums with `match`, floats, globals, casts, loops
and a set of bare-metal intrinsics. Anything it cannot compile is reported
with an explicit diagnostic instead of being mis-compiled.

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

Five example programs live in [`examples/native/`](../examples/native/):
`hello.cnt`, `strings.cnt`, `structs.cnt`, `arrays.cnt` and `match.cnt`; the
README there lists what each one prints.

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
| `x86_64-linux` (default) | static ELF64 executable | `_start`: calls `main`, then exits with `main`'s return value through the `exit` system call | Runs on Linux with no libc. `__syscall3` and `__syscall6` are available for raw system calls. |
| `i686-unknown-none` | 32-bit ELF kernel image with a Multiboot 1 header | Multiboot entry: sets up a 32 KiB stack in `.bss`, passes the Multiboot magic and info pointer to `main(magic, info)`, then halts in a loop | Loaded at 1 MiB. All privileged intrinsics (port I/O, descriptor tables, control registers, interrupt stubs) are available. |

The toolchain is found through the environment variables `CANTLE_AS` and
`CANTLE_LD` when they are set; otherwise the backend uses
`x86_64-linux-gnu-as` / `x86_64-linux-gnu-ld` (or `as` / `ld`) and, for the
32-bit kernel, passes `-m elf_i386` to the linker and a small linker script that
places the image at 1 MiB and appends the `.bss`, the 32 KiB kernel stack and
its `stack_bottom`/`stack_top` symbols.

## The language

A native program is a single file built from top-level items:

```cantle
const MAX = 100                     // compile-time constant, folded where it is used
var counter = 0                     // global variable, in .data or .bss

struct Point { x: Int, y: Int }     // plain data, no methods

enum Shape {                        // tagged union: tag word + payload
    Circle(Int),
    Rect(Int, Int),
    Empty,
}

fn main() -> Int { 0 }              // the entry point must exist
```

Functions, `let` / `var` bindings, assignment (`=`, `+=`, `-=`, `*=`, `/=`, `%=`,
and the bitwise forms `&=`, `|=`, `^=`, `<<=`, `>>=`), `if` / `else if` / `else`
(as a statement or an expression), `while`, `loop`, `for i in a..=b` /
`a..<b`, `match`, `break`, `continue` and `return` all work. `let` bindings and
their fields and elements are read-only; `var` locals and `mut` parameters can
be assigned. `const` declarations are evaluated at compile time; `var` and
`static` at the top level are globals visible to every function.

### Types

| Type | Spelling | Size / representation |
|---|---|---|
| unit | `()` or `Unit` | no value |
| boolean | `Bool` | one word, 0 or 1 |
| signed integer | `Int` (word: 64 bits on x86_64, 32 bits on i686), `i8`, `i16`, `i32`, `i64` | two's complement |
| unsigned integer | `u8`, `u16`, `u32`, `u64`, `usize` | two's complement |
| pointer-sized | `isize` | same size as `Int` |
| character | `Char` / `char` | 32-bit code point |
| float | `Float` / `f64` | IEEE 754 double, computed with SSE2 |
| string | `String` | pointer to NUL-terminated bytes |
| pointer | `*T` | machine address |
| array | `[T; N]` or `Array<T, N>` | `N` elements laid out inline, in order |
| function pointer | `fn` | machine address of a function |
| struct | `struct Name { ... }` | fields in declaration order, aligned to their natural alignment |
| enum | `enum Name { Variant(T, ...), ... }` | one tag word followed by the payload of the active variant |

Integer literals can be decimal, `0x`, `0b` or `0o` with `_` separators; float
literals need a decimal point (`1.5`). String literals support the usual escapes
(`\n`, `\t`, `\r`, `\0`, `\\`, `\"`, `\'`, `\xNN`). `true` and `false` are the
boolean literals, `'a'` is a character literal.

### Operators

Unary `-`, `!`, `~` and `*` (pointer dereference). Binary arithmetic `+`, `-`,
`*`, `/`, `%`; comparison `==`, `!=`, `<`, `<=`, `>`, `>=`; logical `&&` and `||`
(short-circuit, both operands must be `Bool`); bitwise `&`, `|`, `^`, `<<`, `>>`.

`==` and `!=` also work on `String` (byte-wise comparison through the runtime
helper `.Lrt_strcmp`), and `+` on two `String`s concatenates them into a
runtime arena (see [Memory layout](#memory-layout)). Indexing an array with
`a[i]` or a string with `s[i]` yields the element or the byte value as `Int`;
both check the bounds and abort with `panic: index out of bounds` (exit code 134
on x86_64; a port `0xE9` write followed by `cli; hlt` on the kernel target).

Integer division is guarded: dividing by zero yields 0, `x % -1` yields 0 and
`INT_MIN / -1` wraps to `INT_MIN` instead of raising a hardware fault.

### Structs, enums and `match`

Structs are constructed with `Point { x: 1, y: 2 }`, have value semantics, and
can be nested, passed to and returned from functions, stored in arrays and
accessed through a pointer (`p.x` works on both `Point` and `*Point`).
Assignment to a field of a `var` local or through a pointer mutates it in place.

An enum value is built as `Shape::Circle(2)`; a variant without payload is just
`Shape::Empty`. `match` consumes a value and must be exhaustive: every variant
must be covered, or a `_` arm must be present.

```cantle
match shape {
    Shape::Circle(r) => 3 * r * r,
    Shape::Rect(w, h) => w * h,
    Shape::Empty => 0,
}
```

Enum patterns bind their payload by position (`Shape::Rect(w, h)` copies the two
fields into locals). `match` also accepts integer, boolean, character and string
literal patterns plus `_`, so it doubles as a classification expression:

```cantle
match n {
    0 => "zero",
    1 => "one",
    _ => "many",
}
```

Every arm must have the same type; the whole `match` is an expression.

### Arrays and strings

Arrays are fixed-size values: `[1, 2, 3]` with the length inferred from a `[T; N]`
annotation, `[0; 24]` to fill a buffer with one value, and `arr.len()` for the
length. They are copied by value on assignment and when passed to a function;
`Int(&arr)` gives the address of the first element for `__memcpy`/`__syscall3`.

Strings are immutable, NUL-terminated byte arrays in `.rodata`; `s.len()` and
`s[i]` work on them, `+` concatenates into a bump-allocated arena that is never
freed, and `==`/`!=` compare contents. A `String` value can be passed directly
to intrinsics that take an address (`__strlen(s)`, `__syscall3(1, 1, s, n)`),
and `Int(&s)` gives its raw address for `__memcpy`; there is no implicit
conversion from `String` to `*u8`.

### Pointers and function pointers

`&x` takes the address of a local or global; `*p` reads through a pointer; a
`*T` parameter can be used with `.` as if it were `T` (`p.x = 1`). `&add` takes
the address of a function as a value of type `fn` (a bare `add` is a call
target, not a value: the compiler says "function `add` must be called with
`(...)`; write `&add` to use its address"). A `fn` value can be stored in a local, a struct field or
an array, copied around, and called through that variable:
`let f: fn = &add; f(1, 2)`. Function pointers are untyped (no signature
checking) and all parameters are passed as words.

### Casts and methods

A cast is a call with a type name: `Int(x)`, `Float(x)`, `Bool(x)`, `Char(x)`,
`u8(x)`, `u32(x)`, `usize(x)`, `i64(x)`, ... It converts between integers,
floats (int to float uses `cvtsi2sd`, float to int truncates toward zero),
booleans (`0` is `false`, anything else `true`) and characters.

Every value also has conversion methods with the same meaning: `.to_int()`,
`.to_int8()` ... `.to_int64()`, `.to_uint8()` ... `.to_uint64()`, `.to_usize()`,
`.to_isize()`, `.to_float()` (alias `.to_f64()`), `.to_bool()`, `.to_char()`.
`String` and arrays additionally have `.len()`. An unknown method is a compile
error that lists the available ones.

## Intrinsics

Intrinsics are ordinary-looking function calls whose names start with `__`. They
are the only way a native program touches the outside world. Each has a fixed
arity and is checked at compile time; calling one on a target that does not
provide it is an error. The "bare metal" column marks intrinsics that emit
privileged instructions or port I/O: they are only accepted for
`i686-unknown-none`, and on `x86_64-linux` they fail with
`intrinsic ... is only available for bare-metal targets`.

### Memory and strings

| Intrinsic | Arguments | Result | Targets | Meaning |
|---|---|---|---|---|
| `__strlen(p)` | pointer | bytes | both | Length of a NUL-terminated byte string |
| `__strcmp(a, b)` | two pointers | Int | both | 0 when equal, otherwise the first differing byte from `a` minus that from `b` |
| `__memcpy(dst, src, n)` | addresses, count | unit | both | Copy `n` bytes |
| `__memset(dst, byte, n)` | address, byte, count | unit | both | Fill `n` bytes |
| `__memcmp(a, b, n)` | addresses, count | Int | both | 0 when equal, otherwise the first differing byte from `a` minus that from `b` |
| `__read8/16/32/64(p)` | address | value | both (`64` x86_64 only) | Read 1, 2, 4 or 8 bytes |
| `__write8/16/32/64(p, v)` | address, value | unit | both (`64` x86_64 only) | Write 1, 2, 4 or 8 bytes |
| `__read_volatile8/16/32/64(p)` | address | value | both (`64` x86_64 only) | Same, but the compiler never reorders or elides it (MMIO) |
| `__write_volatile8/16/32/64(p, v)` | address, value | unit | both (`64` x86_64 only) | Same, for writes |

### System calls (x86_64 Linux)

| Intrinsic | Arguments | Result | Meaning |
|---|---|---|---|
| `__syscall3(nr, a, b, c)` | number, three arguments | Int | Raw `syscall` with `rax = nr`, `rdi = a`, `rsi = b`, `rdx = c` |
| `__syscall6(nr, a1, a2, a3, a4, a5, a6)` | number, six arguments | Int | Raw `syscall`, the last three arguments in `r10`, `r8`, `r9` |

Both return the kernel's result in `rax` (a negative value is `-errno`).

### Interrupts and the CPU (bare metal)

| Intrinsic | Arguments | Result | Meaning |
|---|---|---|---|
| `__cli()` `__sti()` | - | unit | `cli` / `sti` |
| `__irq_enable()` `__irq_disable()` | - | unit | Aliases of `sti` / `cli` |
| `__irq_save()` | - | Int | Saves `eflags` and disables interrupts; returns the saved flags |
| `__irq_restore(flags)` | saved flags | unit | Restores `eflags` (re-enables interrupts if they were on) |
| `__halt()` `__hlt()` | - | unit | `hlt`: stop the CPU until the next interrupt |
| `__nop()` | - | unit | `nop` |
| `__ud2()` | - | unit | `ud2`: raises an invalid-opcode exception |
| `__int(vector)` | vector | unit | `int`: software interrupt |
| `__iret()` | - | unit | `iret`: return from an interrupt frame on the stack |
| `__pusha()` `__popa()` | - | unit | Save / restore the general-purpose registers |
| `__isr_return()` | - | unit | `popa` followed by `iret` (end of an interrupt stub) |
| `__rdtsc()` | - | Int (64-bit) | Time-stamp counter |
| `__esp()` | - | Int | Current stack pointer (address of the saved registers after `__pusha`) |

### Ports, descriptor tables and control registers (bare metal)

| Intrinsic | Arguments | Result | Meaning |
|---|---|---|---|
| `__inb(port)` `__inw(port)` `__inl(port)` | port | value | Read 1, 2 or 4 bytes from an I/O port |
| `__outb(port, v)` `__outw(port, v)` `__outl(port, v)` | port, value | unit | Write 1, 2 or 4 bytes to an I/O port |
| `__port_in8/16/32(port)` `__port_out8/16/32(port, v)` | port, value | value / unit | Aliases with explicit widths |
| `__lgdt(desc)` `__lidt(desc)` | address of a 6-byte descriptor | unit | Load the GDT / IDT register |
| `__sgdt(buf)` `__sidt(buf)` | address of a 6-byte buffer | unit | Store the GDT / IDT register (limit first, then base) |
| `__ltr(selector)` | selector | unit | Load the task register with a TSS selector |
| `__load_data_segments(selector)` | selector | unit | Reload `ds`, `es`, `fs`, `gs`, `ss` |
| `__read_cr0()` `__read_cr2()` `__read_cr3()` `__read_cr4()` | - | Int | Read a control register |
| `__write_cr0(v)` `__write_cr2(v)` `__write_cr3(v)` `__write_cr4(v)` | value | unit | Write a control register |
| `__invlpg(addr)` | address | unit | Invalidate one TLB entry |
| `__cpuid(leaf, subleaf, out)` | two numbers, address of a 4-word array | unit | Execute `cpuid` and store `eax`, `ebx`, `ecx`, `edx` at `out[0..4]` |

Intrinsics are unsafe by construction: the compiler does not know what a pointer
points to, so reading or writing a bad address faults, exactly as it would in C
or assembly. Programs that need memory beyond globals and the stack lay out a
region themselves; the CantleOS kernel in `os/` does this with a bitmap frame
allocator on top of the memory map Multiboot hands it.

## Calling convention and value model

The generated code is deliberately simple; knowing these rules helps when
reading a `.s` file.

* Every expression of a **word type** (integers, `Bool`, `Char`, `String`,
  pointers, `fn` addresses) leaves a normalized machine word in `%rax`
  (`%eax` on i686).
* Every expression of a **by-reference type** (`Float`, structs, enums,
  fixed-size arrays) leaves the **address** of its storage in `%rax`. The
  storage lives in the function's stack frame, in a global, or in `.rodata`
  (string literals and float literals).
* Arguments are pushed on the stack right to left, each padded to a multiple of
  the word size; the callee reads them at positive offsets from `%rbp`
  (`16(%rbp)` for the first argument on x86_64, `8(%ebp)` on i686).
* A function that returns a by-reference type receives a hidden **sret** pointer
  as its first (lowest-address) argument, copies its result there and returns
  that pointer in `%rax`.
* Parameters are copied into the callee's own frame at entry, so structs and
  arrays have value semantics.
* The caller removes the argument area after the call (`add $N, %rsp`).
* `%rax`, `%rcx`, `%rdx`, `%rsi`, `%rdi`, `%r8`-`%r11` are caller-saved scratch
  registers; `%rbp` and `%rsp` are preserved.

## Memory layout

* `const` declarations are evaluated at compile time and folded into the code
  that uses them; they occupy no storage.
* `var` globals go to `.data` when they have an initial value and `.bss`
  otherwise. They are visible to every function. Struct, array and enum globals
  are laid out with the same rules as locals.
* String literals are emitted to `.rodata` as NUL-terminated bytes, so `&` on a
  string, `__strlen` and the write intrinsics work on them directly. Float
  literals are emitted to `.rodata` as 8-byte constants.
* String concatenation (`a + b`) copies both operands into a 1 MiB `.bss` arena
  (`.Lstr_arena`) with a bump pointer; nothing is ever freed. When the arena is
  full the runtime helper wraps to the start, so a long-running loop that keeps
  concatenating will eventually overwrite earlier results.
* Locals and arguments live on the machine stack. The kernel target's stack is
  32 KiB in `.bss`, which is enough for the kernel and its self tests; the
  Linux target uses the stack the kernel hands to `_start`.
* Array indexing is bounds-checked against the static length; the check calls a
  shared runtime helper (`.Lpanic_bounds`) and never returns.
* There is no dynamic allocation in the language itself. On Linux, `__syscall3`
  with `mmap`/`brk` is the escape hatch; on bare metal the kernel implements its
  own allocator over physical frames.

## Not in the native subset

Everything below is rejected with a message that says what to do instead:

| Not in the native subset | Diagnostic |
|---|---|
| `use`, packages, modules | `use` is not supported in native builds: the native backend compiles a single file, without packages |
| `impl`, `interface`, `trait`, `type`, `mod`, `extern`, `test` | only `fn`, `const`, `var`, `struct` and `enum` declarations are supported at the top level of a native build |
| top-level `let` | top-level `let` is not supported in native builds; use `const` for a constant or `var` for a global variable |
| nested `fn`, closures | nested functions are not supported in native builds |
| destructuring `let (a, b) = ...` | declare one variable per `let` |
| string interpolation `"{x}"` | build the text from separate strings |
| `loop` used as an expression | `` `loop` is only supported as a statement in native builds `` |
| `as` casts (`p.x as u8`) | `as` is not a keyword: the compiler reports an unknown variable named `as`; use a cast call `u8(p.x)` or a method `p.x.to_uint8()` |
| methods on structs or enums | "type Point has no method `len`" followed by the list of available methods; write a free function that takes the struct or a pointer to it |
| calling a computed expression (`table[i](x)`) | `only named functions, struct literals and enum variants can be called in native builds`; store the pointer in a local `let f: fn = table[i]` and call `f(x)` |
| interpreter types such as `List<Int>`, `Map<...>` | `` `List` is an interpreter type and is not available in native builds; use a fixed-size array `[T; N]` or a struct `` |
| assigning to a `let` binding, field or element | "cannot assign to this expression: it is read-only (bind it with `var`, or write through a pointer)" |

Two structural limits keep pathological input from exhausting the compiler's
stack: an expression or block may nest at most **256 levels**, and an expression
tree may be at most **256 levels deep**. Going past either limit is a normal
compile error (`expression is too complex: it nests more than 256 levels deep;
split it up with let bindings or a loop`), never a crash. A 200-term sum or a
200-branch `else if` ladder still compiles.

## Limits

* No generics, closures, traits, packages, string interpolation, dynamic
  allocation or a standard library; the language subset above is the whole
  surface.
* A single address space and no memory protection; every pointer is just a
  number. Bounds checks cover array and string indexing, nothing else.
* The string arena is fixed at 1 MiB and never freed.
* `fn` pointers are untyped: a call through a `fn` value does not check the
  signature, and the callee receives its arguments as words.
* Structs and arrays are copied on every assignment and call; large values are
  slow and use stack space proportional to their size.
* Debugging is by reading the generated `.s` file and QEMU's output; there is no
  native debugger integration, symbol information or optimisation pass.
* The backend targets x86 only, and the Linux executable is freestanding (no
  libc, so no `printf`; output goes through `__syscall3` or the kernel's serial
  port).
* The generated code favours clarity over speed: values are kept in memory
  rather than registers, and there is no optimisation pass yet.
