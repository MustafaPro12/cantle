# Cantle 0.4.0 — Interpreter performance results

This round made the tree-walking interpreter in `compiler/crates/cantle-interp`
measurably faster without changing the language: the same programs print the
same results, the same errors are reported, and the public API of the crate is
unchanged. No bytecode VM or JIT was added; every gain below comes from doing
less work per tree node and per call.

## Results at a glance

Wall-clock time of `cantle run <file>` (process start to exit, median of the
runs), seconds. Lower is better.

| Benchmark | What it exercises | Before | After | Speedup |
| --- | --- | ---: | ---: | ---: |
| `fib.cnt` | recursion, calls, `if` expressions, integer arithmetic | 0.233 | 0.097 | 2.4x |
| `loop.cnt` | 3,000,000-iteration `while` loop, local reads/writes | 3.600 | 1.241 | 2.9x |
| `calls.cnt` | 400,000 calls to a small leaf function | 1.252 | 0.458 | 2.7x |
| `methods.cnt` | 300,000 `inout self` method calls on a struct | 1.029 | 0.384 | 2.7x |
| `lists.cnt` | 20,000 `List.push` + 20,000 `StringBuilder.push_str` | 1.665 | 0.031 | 54x |

Every benchmark printed its expected value before and after (`46368`,
`4499998500000`, `80001000000`, `300000`, `399980000 40000`), and the example
programs (`fibonacci`, `matrix`, `shapes`, `word_count`) produce byte-identical
output to the pre-change build (`baseline-examples-0.4.0.txt` vs
`after-examples-0.4.0.txt`).

## How it was measured

- Machine: aarch64 Linux sandbox, 2 vCPU, 8 GB RAM; `rustc 1.97.1`;
  `[profile.release] opt-level = 3` from `compiler/Cargo.toml`.
- Build: `cargo build --release --offline -p cantle-cli`.
- Run: `benchmarks/run.sh compiler/target/release/cantle <runs> <label>`, which
  times the whole `cantle run` process (parsing and startup are about 3 ms and
  are included in both columns). Baseline is the median of 3 runs
  (`baseline-0.4.0.txt`), the result is the median of 5 runs
  (`after-0.4.0.txt`).
- The sandbox is shared, so load average drifted between 0.6 and 2.7 during the
  session. Individual runs of the same binary varied by up to ~25 % (for
  example `fib` ran in 121 ms and in 96 ms in the same batch). The medians are
  stable, but treat small differences (under ~10 %) as noise. The `lists`
  speedup is far outside any noise band.

## What changed

All changes are in `compiler/crates/cantle-interp/src`. The profiler
(`gprofng`) pointed at three costs: allocating on every node visit (strings for
operator and field names, `Vec`s for argument lists and binding plans),
cloning containers on every mutation, and a large `Signal`/`EvalResult` moved
through every call.

**Error path**

1. `error.rs`: `Signal::Throw` now carries `Box<RtError>`, with
   `From<RtError> for Signal` and a `Signal::throw` helper. `EvalResult` becomes
   much smaller, so returning it through the recursive evaluator is cheaper.
   `into_runtime_error` unboxes, so callers see the same errors as before.

**Node evaluation (`interp.rs`)**

2. `eval_expr` dispatches the hottest node kinds first (integer literals, plain
   variable reads, binary expressions, parentheses, `self`) before cloning the
   source `Rc` or building anything.
3. `eval_binary`: operator text comes from `TokenKind::name()` (a `&'static str`)
   instead of a freshly allocated `String`, and integer `+ - * < <= > >= == !=`
   run inline with the same checked arithmetic and the same panic messages.
4. `parse_int_token` has an allocation-free path for plain decimal literals of
   up to 18 digits.
5. `read_binding` reads a variable without cloning the `Binding` handle;
   `lookup_binding_named` lets `place_of` reuse the binding's name `Rc<str>`.
6. `eval_condition` no longer clones the source or allocates for the common
   boolean case.
7. Variable reads, `self` reads and field accesses on a local or on `self` skip
   `flatten_path`, which used to allocate one `String` per path segment on every
   visit (`self.value` allocated twice per read). Field names are borrowed from
   the token instead of copied, and `place_of` builds the `Rc<str>` for a field
   place straight from that slice.
8. `eval_stmt` only clones the source in the branches that need it, and the
   general assignment path no longer builds a `Vec` of child nodes or a `String`
   for the operator.

**Assignments (`interp.rs`)**

9. `eval_plain_assign`: fast path for `x = e` and `x op= e` on a plain mutable
   variable — no `Place`, no strings, no operator re-parsing. Anything unusual
   (immutable or moved bindings, fields, indices) falls back to the general path
   so diagnostics are unchanged.
10. `Place::write_in_place` has a fast path for the single-step case
    (`x.field = v`, `self.field = v`) that writes through the root slot without
    building a step list.

**Calls (`interp.rs`)**

11. Direct calls (`f(...)`) to module functions whose parameters are all plain
    read-only bindings and whose arguments are all positional take
    `call_user_fn_plain`: arguments are evaluated in the caller's scope, then
    the callee frame is installed directly, skipping the `ArgSpec` list, pattern
    matching and the binding plans.
12. Method calls (`c.m()`, `c.m(x)`) get the same treatment in
    `call_method_plain` for receivers passed by value or `inout self`, including
    the `inout` write-back. Method names are borrowed instead of copied, the
    dynamic type name is looked up without allocating, and the `Rc<str>` handed
    to `current_self_type` is cached per type name. `"self"` is a shared
    `Rc<str>` on the interpreter instead of a fresh allocation per call.
13. Calls with no arguments (`c.bump()`, `next()`) no longer allocate an
    argument vector at all.

**Container mutation (`interp.rs`, `methods.rs`)**

14. `builtin_method` takes the receiver by value instead of cloning it, and the
    mutating list/map/set methods use `Rc::unwrap_or_clone` instead of
    `(*items).clone()`. Before this, `xs.push(v)` copied the whole list on every
    call (quadratic), which is why `lists.cnt` is 54x faster.
15. `call_method` moves the receiver out of a mutable variable before calling a
    method that mutates its receiver in place (`push`, `append_item`, `pop`,
    `insert`, `remove`, `clear`, `sort`, `sort_by`, `reverse`, `extend`, `swap`,
    `push_str`, `append`, `push_char` on `List`/`Map`/`Set`/`StringBuilder`).
    The builtin then holds the only reference, so the update happens in place,
    and the returned receiver is written back to the variable as before. A
    `debug_assert!` checks that every method on that list really returns an
    updated receiver.

**Runtime budget (`web.rs`)**

16. `check_budget` is `#[inline(always)]` and returns immediately on a single
    atomic load when no time budget is active (always the case on native
    builds); it is still called on every expression as before.

## Correctness checks

- `cargo test --workspace --offline --no-fail-fast` in `compiler/`:
  **541 passed, 1 failed**. The failure is
  `cantle-cli` `fmt::tests::braces_inside_strings_and_comments_do_not_change_depth`,
  which panics in `crates/cantle-cli/src/fmt.rs:579` because `format_source`
  reports lexer diagnostics (`E0011`/`E0003`) for a `}` inside a string. That
  code path only uses `cantle-lexer` and `cantle-cli`'s formatter, neither of
  which was touched in this round, and the test does not call the interpreter.
  It is an existing failure in the formatter, left as is.
- `cantle-interp` unit and integration tests all pass, including the
  `inout`/`sink`/pattern/diagnostic suites.
- `cargo test --workspace --release --offline` in `ui/`: **257 passed, 0 failed**.
- `cargo check --offline --target wasm32-unknown-unknown -p cantle-interp`
  succeeds; the only warnings are the pre-existing dead-code warnings in
  `http.rs`/`net.rs` that are compiled out on wasm.
- Example programs produce identical output to the pre-change binary.

## Honest notes and risks

- The `lists.cnt` number is not a general "54x faster interpreter"; it removes a
  quadratic copy that was specific to container mutation. The representative
  numbers are the 2.4x–2.9x on `fib`, `loop`, `calls` and `methods`.
- This is still a tree-walking interpreter over the CST. Each node visit still
  does a `match` on the node kind, and every call still creates a scope frame.
  A bytecode VM (or at least a resolved-variable representation in the AST)
  would be the next big step and would change more of the code base; that was
  out of scope for this round.
- The in-place mutation list in `call_method` relies on those methods always
  returning `updated_recv`; `debug_assert!` catches a mistake in debug builds,
  and the existing method tests cover the listed methods. If the call fails, the
  variable is left holding `Value::Moved`, but Cantle has no `catch`, so the
  error unwinds and ends the program; the state cannot be observed.
- `TokenKind::name()` is used for operator text in `eval_binary` and for
  compound-assignment operators. It returns the exact lexeme for every operator
  token, and the fast paths only run after the node kind confirms which
  operator slot the token is in; a non-operator token falls through to the
  existing general path.
- The fast call paths only trigger for functions and methods whose parameters
  are plain read-only bindings and whose arguments are all positional. Named
  arguments, `sink` parameters, pattern parameters, closures, variadics and
  trailing blocks all keep using the general path, so their behaviour is
  unchanged.
- Timings come from a shared 2-vCPU sandbox and include process startup and
  parsing (~3 ms). The absolute numbers will differ on other machines; the
  speedup ratios are the meaningful part.
- The benchmark programs live in `benchmarks/` (`fib.cnt`, `loop.cnt`,
  `calls.cnt`, `methods.cnt`, `lists.cnt`) with `run.sh` as the runner, so the
  comparison can be repeated: build the release binary and run
  `benchmarks/run.sh compiler/target/release/cantle 5 after`.
