# Native examples

Five complete programs for `cantle build` (see
[docs/NATIVE.md](../../docs/NATIVE.md)). Each uses only the native subset and
prints to standard output through raw Linux `write` system calls, with no libc.
Build and run any of them the same way:

```sh
./compiler/target/release/cantle build examples/native/hello.cnt -o /tmp/hello
/tmp/hello                      # or: qemu-x86_64 /tmp/hello  on a non-x86-64 host
```

The code generator's test suite builds all five and compares their output
byte for byte (`example_programs_run_correctly_under_qemu` in
`compiler/crates/cantle-codegen/tests/codegen.rs`).

## hello.cnt - functions, loops and recursion

`const`, `var`, functions, `if`, `while`, recursion and the `__syscall3`
intrinsic. Shows the pieces a native program is built from: a `puts`/`putc`
wrapper, integer-to-decimal printing (`put_uint`, `put_int`), a recursive `fib`
and a loop.

```
hello from native Cantle
fib(20) = 6765
squares: 1 4 9 16 25 36 49 64 81 100 
```

(The square list ends with a space after each number, including the last.)

## strings.cnt - `String` values

String literals, `.len()`, indexing `s[i]`, concatenation with `+`, `==` and
`!=`, escape sequences, and passing strings to `__strlen` and `__syscall3`.

```
hello, cantle!
length: 14
greeting == "hello, cantle!": true
greeting != hello: true
first char: h (104)
last char: !
repeat: abababab
count of 'l' in hello: 2
escaped: "quoted"	backslash: \
```

## structs.cnt - structs by value and by pointer

Struct values, nested structs, a `*Point` parameter that mutates the caller's
struct through `&p`, functions that take and return structs by value, and field
access.

```
p = (3, 4)
after translate(&p, 10, -2): (13, 2)
p + (1, 1) = (14, 3)
rect origin.y = 2, area = 60
rect contains (11, 6): true
rect contains (12, 6): false
```

## arrays.cnt - fixed-size arrays

Array literals, `[0; N]` buffers, `.len()`, bounds-checked indexing, in-place
sorting, reversal and accumulation over a `[Int; 8]`.

```
before: 42 7 19 3 25 11 8 30
sorted: 3 7 8 11 19 25 30 42
sum: 145
reversed: 42 30 25 19 11 8 7 3
min: 3, len: 8
```

## match.cnt - enums and `match`

Enums with and without payloads, a `[Shape; 4]` array of enum values, `match`
as an expression with variant patterns that bind their payload
(`Shape::Rect(w, h)`), literal patterns on integers and a `_` wildcard, and
`for i in 0..<n` / `for i in 0..=n`.

```
circle area=12
rect area=12
triangle area=15
empty area=0
total area: 39
turn left: -90, turn right: 90, wait: 0
grade(0) = zero
grade(1) = one
grade(2) = two
grade(3) = many
```

The kernel example that boots under QEMU lives in [os/](../../os/).
