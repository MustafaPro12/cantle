# Python in Cantle: the `std.py` bridge

`std.py` lets a Cantle program use Python — the standard library, installed packages such as NumPy or pandas, or a project's own Python code — from inside `.cnt` files. It is the first slice of the Python bridge planned for 0.4: values cross the boundary as ordinary data, and the Python side keeps its objects, its interpreter and its packages.

```cantle
use std.io.println
use std.py

fn main() {
    py.import("math")
    let root = py.call("math.sqrt", [16.0])
    println("sqrt(16) = {root}")          // sqrt(16) = 4.0

    py.exec("def fib(n):\n    a, b = 0, 1\n    for _ in range(n):\n        a, b = b, a + b\n    return a")
    println("fib(10) = {py.call("fib", [10])}")   // fib(10) = 55

    py.close()
}
```

## Requirements

- **A Python 3 interpreter** on `PATH` as `python3` (then `python` is tried). Set `CANTLE_PYTHON` to a full path to pick a specific interpreter (a virtual environment, for example).
- **Native targets only.** The bridge starts a child process, so it is unavailable in the browser runtime (`cantle build --target web`); there every call reports that `std.py` needs a Python interpreter process.

Nothing needs to be installed for the bridge itself: it uses only Python's standard library (`sys`, `json`, `importlib`). Third-party packages such as NumPy are used as they are in Python — `py.import("numpy")` works whenever `python3 -c "import numpy"` works.

## The API

| Function | Arguments | Returns | What it does |
|---|---|---|---|
| `py.eval(code)` | `String` | `Any` | Evaluates a Python **expression** and converts its value to Cantle |
| `py.exec(code)` | `String` | `()` | Runs Python **statements** in the session (several lines allowed, separated by `\n`) |
| `py.import(module)` | `String` | `()` | Imports a module into the session and binds its top-level name (`py.import("numpy")` → `numpy` is callable by name, `py.import("os.path")` binds `os`) |
| `py.call(name, args)` | `String`, `List` | `Any` | Evaluates `name` as a Python expression (a function, a method, a dotted path such as `math.sqrt`) and calls it with the elements of `args` |
| `py.close()` | — | `()` | Ends the Python session; the next call starts a fresh one |

`use std.py` binds the namespace value `py`. `use std.py.*` also works and binds the five functions by their short names (`eval`, `exec`, `import`, `call`, `close`).

Two syntax notes for Cantle source:

- **Braces in Python code must be doubled.** Cantle strings interpolate `{expression}`, so a Python dictionary literal or set is written `{{'a': 1}}` in a Cantle string; it reaches Python as `{'a': 1}`.
- **`\n`, `\t`, `\"`, `\\` work as usual** in Cantle strings, so multi-line `py.exec` snippets need no raw strings.

## One session per program

The first `py.*` call starts one `python3` process. Every later call in the same program talks to the same process:

```cantle
py.exec("items = []")
py.exec("items.append(1)")
py.exec("items.append(2)")
println("{py.eval("items")}")     // [1, 2]
```

So `import`, variables, functions and objects defined once are visible to every later call, and the cost of starting Python is paid once. The session ends when the program ends, or when `py.close()` is called. Python code that prints writes to standard error, so `print` inside Python never mixes with the program's output or corrupts the bridge.

## Values that cross the bridge

| Cantle → Python | Python → Cantle |
|---|---|
| `Int` → `int` | `None` → `null` |
| `Float` → `float` (finite values; NaN and infinity are refused with an error) | `bool` → `Bool` |
| `Bool` → `bool` | `int` → `Int` (integers outside the 64-bit range become `Float`) |
| `String`, `Char` → `str` | `float` → `Float` (including `nan` and `inf`) |
| `List`, tuple → `list` | `str` → `String` |
| `Map` with `String` keys → `dict` | `list`, `tuple` → `List` |
| `null`, `()` → `None` | `dict` → `Map` (keys converted with `str`) |
| tensor → nested `list` (its elements) | an object with a `tolist()` method → its `tolist()` result, converted (NumPy arrays and scalars) |

Anything else that Python returns is an error that names the Python type: `Python error: TypeError: cannot convert Python object to a Cantle value`. Keep such an object in Python (in a variable of the session) and reach it by name, or convert it to a list, a number or a string first:

```cantle
py.import("numpy")
py.exec("a = numpy.arange(6).reshape(2, 3)")
let rows = py.eval("a")                            // [[0, 1, 2], [3, 4, 5]] — NumPy array via tolist()
let total = py.eval("a.sum()")                     // 15 — NumPy scalar via tolist()
println("{rows[1][2]} {total}")                    // 5 15
```

Tensors pass in both directions as nested lists: a Cantle `Tensor` reaches Python as a list (or list of lists), and a nested Python list can be turned into a tensor with `from_list`. This is a copy, not a shared buffer.

## Examples

### Calling a Python function

```cantle
use std.io.println
use std.py

fn main() {
    py.import("math")
    println("{py.call("math.factorial", [20])}")    // 2432902008176640000
    println("{py.call("math.gcd", [84, 36])}")       // 12
    py.import("json")
    py.exec("doc = json.loads('{{\"name\": \"cantle\", \"sizes\": [1, 2, 3]}}')")
    let sizes = py.eval("doc['sizes']")
    println("sizes: {sizes}")                        // sizes: [1, 2, 3]
    println("{py.call("json.dumps", [sizes])}")      // [1, 2, 3]
}
```

### NumPy for the heavy lifting, Cantle for the logic

```cantle
use std.io.println
use std.tensor.*
use std.py

fn main() {
    py.import("numpy")
    py.exec("rng = numpy.random.default_rng(7)")
    py.exec("x = rng.normal(size=(1000, 8))")
    let mean = py.call("float", [py.eval("x.mean()")])
    println("numpy mean = {mean}")

    // A Cantle tensor goes in as nested lists and comes back the same way.
    py.exec("def total(values):\n    return float(numpy.asarray(values).sum())")
    let t = ones([2, 2])
    println("tensor sum in numpy = {py.call("total", [t])}")     // 4.0

    py.exec("result = numpy.linalg.inv(numpy.eye(3) * 4.0)")
    let inv = from_list(py.eval("result"))
    println("inverse shape = {inv.shape()}")                     // [3, 3]
    py.close()
}
```

`py.exec` runs in the session's namespace, which does not contain the Cantle variables — pass data through `py.call` arguments or `py.eval` code.

### Passing arguments

`py.call` takes the arguments as a `List`; its elements are converted one by one:

```cantle
py.call("pow", [2, 10])                 // 1024
py.call("max", [[1, 5, 3]])             // 5 — one argument, a list
py.call("sum", [[1, 2, 3, 4]])          // 10
py.call("sorted", [[3, 1, 2]])          // [1, 2, 3]
```

For keyword arguments or repeated calls with different shapes, define a helper in Python with `py.exec` and call it by name:

```cantle
py.exec("def scale(values, k=2):\n    return [v * k for v in values]")
println("{py.call("scale", [[1, 2, 3]])}")        // [2, 4, 6]
```

## Errors

A Python exception is reported as a normal Cantle run-time error at the call site, with the Python exception type and message:

```
error: Python error: ZeroDivisionError: division by zero
  --> demo.cnt:3:13
  |
3 |     let x = py.eval("1 / 0")
  |             ^^^^^^^^^^^^^^^^
```

The session stays alive after a Python exception, so a program can recover if it handles the error. A process that dies mid-call (`os._exit`, a crash, `sys.exit`) is reported as `python bridge: the Python process exited before answering`; the next `py.*` call starts a new session.

Other messages from the bridge:

| Message | Cause |
|---|---|
| `std.py could not start a Python interpreter (...)` | No `python3`/`python` on `PATH` and `CANTLE_PYTHON` is unset or wrong |
| `std.py needs a Python interpreter process, which the browser runtime cannot start` | The program runs as WebAssembly in a browser |
| `cannot pass a non-finite Float (NaN or infinity) to Python` | JSON numbers are finite; convert such a value in Python instead |
| `cannot pass a Map with a <type> key to Python` | Python dictionaries from Cantle need `String` keys |
| `cannot pass a <type> value to Python` | The value is not one of the convertible types listed above |
| `py.call expects a List of arguments, found <type>` | The second argument of `py.call` must be a list |

## How it works

The bridge is deliberately small and self-contained:

- The interpreter starts `python3 -u -c <loop>` with piped standard input and output. Python's `print` is redirected to standard error; the real standard output carries the protocol.
- Requests and replies are **one JSON object per line**. A request is `{"op": "eval", "code": "..."}` (or `exec`, `import`, `call` with `name` and `args`, `close`); a reply is `{"ok": true, "value": ...}` or `{"ok": false, "error": "Type: message"}`.
- The Python side converts results with a small recursive function: `None`, `bool`, `int`, `float`, `str`, `list`, `tuple` and `dict` are converted; anything else raises a `TypeError` that becomes the error message.
- The Rust side (`compiler/crates/cantle-interp/src/python.rs`) owns the child process, the JSON encoder/decoder (including `NaN`/`Infinity` and `\uXXXX` surrogate pairs that Python's `json` module emits) and the value conversions. It has no dependencies outside the standard library and does not compile any C code, so the bridge builds on every platform the compiler supports.
- The type checker knows the signatures of the five functions (`String` arguments, `Any` results), so `cantle check` catches a wrong argument type or count at compile time.

## Limits and what comes next

- **Copies, not shared memory.** Every value is serialised to JSON in both directions. A 10 MB tensor costs a few hundred milliseconds to cross; keep big data in Python and send summaries or small batches.
- **No zero-copy tensors yet.** DLPack sharing, so that a NumPy array and a Cantle `Tensor` can view the same buffer, is not implemented.
- **No Python object handles.** `Py<Module>` / opaque handles from the reference's §16.6 design (calling methods on a Python object from Cantle) are not there yet: objects stay in the session and are reached by name through `py.eval`/`py.call`.
- **No embedded CPython.** The bridge runs the interpreter you already have (`python3` on `PATH`), not a linked `libpython`; this keeps the build free of C toolchains and works on every platform, at the cost of a subprocess start (~30 ms) per program.
- **No `with py` effect enforcement.** `py` is an accepted effect name in a `with` clause, but the checker does not yet require `with py` on functions that call `std.py`, and there is no `@export(py)` to expose Cantle functions to Python.
- **One session, one thread.** Calls are synchronous; there is no concurrency across the boundary, and the GIL applies inside Python as usual.
- **`CANTLE_PYTHON` is read once per session start**, when the first `py.*` call runs.

The next steps on the roadmap are embedded CPython with DLPack for zero-copy tensors, typed handles for Python objects (`Py<T>`) and a `with py` effect checked by the compiler.
