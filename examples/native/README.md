# Native examples

`hello.cnt` is a complete program for `cantle build` (see
[docs/NATIVE.md](../../docs/NATIVE.md)). It uses only the native subset —
`const`, `var`, functions, `if`, `while`, recursion and the `__` intrinsics — and
prints to standard output through raw Linux `write` system calls, with no libc:

```sh
./compiler/target/release/cantle build examples/native/hello.cnt -o /tmp/hello
/tmp/hello                      # or: qemu-x86_64 /tmp/hello  on a non-x86-64 host
```

Output:

```
hello from native Cantle
fib(20) = 6765
squares: 1 4 9 16 25 36 49 64 81 100
```

It shows the pieces a native program is built from: a `__syscall3` wrapper
(`puts`, `putc`), integer-to-decimal printing (`put_uint`, `put_int`), a
recursive function (`fib`) and a loop. The kernel example that boots under QEMU
lives in [os/](../../os/).
