//! Integration tests for the two effect contracts: `@noalloc` (E0421) and
//! `with grad` (E0503).

mod common;
use common::*;

/// The labels of all diagnostics reported for `src`, in source order.
fn labels(src: &str) -> Vec<String> {
    check(src)
        .iter()
        .filter_map(|d| d.label.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// @noalloc: accepted programs
// ---------------------------------------------------------------------------

#[test]
fn pure_noalloc_function_is_accepted() {
    assert_ok("@noalloc\nfn square(x: Int) -> Int {\n    x * x\n}\n");
}

#[test]
fn noalloc_can_call_another_noalloc_function() {
    assert_ok(
        "@noalloc\nfn square(x: Int) -> Int {\n    x * x\n}\n@noalloc\nfn fourth(x: Int) -> Int {\n    square(square(x))\n}\n",
    );
}

#[test]
fn noalloc_allows_fixed_size_array_literal() {
    // `[value; n]` is a fixed-size `Array<T, N>`, not a heap `List<T>`.
    assert_ok("@noalloc\nfn zeroed() -> Int {\n    let buf = [0; 4]\n    buf.len()\n}\n");
}

#[test]
fn noalloc_allows_math_and_assertions() {
    assert_ok(
        "use std.math.sqrt\n@noalloc\nfn hyp(a: Float, b: Float) -> Float {\n    assert(a >= 0.0)\n    let r = sqrt(a * a + b * b)\n    std.math.abs(r)\n}\n",
    );
}

#[test]
fn noalloc_allows_option_and_result_constructors() {
    assert_ok(
        "@noalloc\nfn find(x: Int) -> Option<Int> {\n    if x > 0 {\n        Some(x)\n    } else {\n        None\n    }\n}\n",
    );
}

#[test]
fn noalloc_allows_reading_collections() {
    assert_ok(
        "@noalloc\nfn total(xs: List<Int>, m: Map<String, Int>) -> Int {\n    let n = xs.len()\n    let first = xs.get(0).unwrap_or(0)\n    let seen = m.contains_key(\"a\")\n    let sum = xs.iter().sum()\n    if seen {\n        n + first + sum\n    } else {\n        n\n    }\n}\n",
    );
}

#[test]
fn noalloc_impl_method_is_accepted() {
    assert_ok(
        "struct P {\n    x: Int\n}\nimpl P {\n    @noalloc\n    fn get(self) -> Int {\n        self.x\n    }\n}\n",
    );
}

#[test]
fn noalloc_and_grad_may_be_combined() {
    assert_ok("@noalloc\nfn scale(x: Float) -> Float with grad {\n    x * 2.0\n}\n");
}

// ---------------------------------------------------------------------------
// @noalloc: E0421 violations
// ---------------------------------------------------------------------------

#[test]
fn noalloc_calling_plain_function_is_rejected() {
    let src = "@noalloc\nfn f(x: Int) -> Int {\n    helper(x)\n}\nfn helper(x: Int) -> Int {\n    x\n}\n";
    assert_codes(src, &["E0421"]);
    assert_code_msg(src, "E0421", "cannot perform heap allocation");
    assert_eq!(
        labels(src),
        vec!["`helper` is not marked `@noalloc`, so it may allocate".to_string()]
    );
}

#[test]
fn noalloc_rejects_list_literal() {
    let src = "@noalloc\nfn f() -> Int {\n    let xs = [1, 2, 3]\n    xs.len()\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(
        labels(src),
        vec!["a list literal builds a `List<T>` on the heap".to_string()]
    );
}

#[test]
fn noalloc_rejects_string_interpolation() {
    let src = "@noalloc\nfn f(x: Int) -> String {\n    \"value={x}\"\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(
        labels(src),
        vec!["string interpolation formats its parts into a new `String` on the heap".to_string()]
    );
}

#[test]
fn noalloc_rejects_string_concatenation() {
    // A single E0421, not also a `T0206` operator error.
    assert_codes(
        "@noalloc\nfn f(s: String) -> String {\n    s + \"!\"\n}\n",
        &["E0421"],
    );
}

#[test]
fn noalloc_rejects_println() {
    let src = "@noalloc\nfn f() {\n    println(1)\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(
        labels(src),
        vec!["`std.io.println` writes to the console".to_string()]
    );
    // The qualified form is caught the same way.
    assert_codes("@noalloc\nfn f() {\n    std.io.print(1)\n}\n", &["E0421"]);
}

#[test]
fn noalloc_rejects_clock_and_test_helpers() {
    assert_codes(
        "use std.time.now_ms\n@noalloc\nfn f() -> Int {\n    now_ms()\n}\n",
        &["E0421"],
    );
    // `assert_eq` formats its operands into a message on failure.
    assert_codes(
        "use std.test.assert_eq\n@noalloc\nfn f() {\n    assert_eq(1, 2)\n}\n",
        &["E0421"],
    );
    // `drop` may run a user `Drop` method that allocates.
    assert_codes(
        "@noalloc\nfn f(xs: List<Int>) {\n    drop(xs)\n}\n",
        &["E0421"],
    );
}

#[test]
fn noalloc_rejects_heap_constructors() {
    let src = "@noalloc\nfn f() -> Int {\n    let b = Box::new(1)\n    0\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(labels(src), vec!["`Box::new` allocates on the heap".to_string()]);
    assert_codes("@noalloc\nfn f() -> String {\n    String::new()\n}\n", &["E0421"]);
    assert_codes("@noalloc\nfn f() -> List<Int> {\n    List::new()\n}\n", &["E0421"]);
    assert_codes(
        "@noalloc\nfn f() -> Shared<Int> {\n    Shared::new(1)\n}\n",
        &["E0421"],
    );
}

#[test]
fn noalloc_rejects_allocating_methods() {
    // `push` grows the list.
    let src = "@noalloc\nfn f(xs: List<Int>) {\n    xs.push(1)\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(
        labels(src),
        vec!["`push` on `List<Int>` allocates on the heap".to_string()]
    );
    // `to_string` formats into a new `String` on any receiver.
    assert_codes("@noalloc\nfn f(x: Int) -> String {\n    x.to_string()\n}\n", &["E0421"]);
    assert_codes("@noalloc\nfn f(s: String) -> String {\n    s.to_upper()\n}\n", &["E0421"]);
    assert_codes(
        "@noalloc\nfn f(m: Map<String, Int>) -> List<String> {\n    m.keys()\n}\n",
        &["E0421"],
    );
    assert_codes("@noalloc\nfn f(s: String) -> List<String> {\n    s.split(\",\")\n}\n", &["E0421"]);
}

#[test]
fn noalloc_rejects_method_on_unknown_receiver() {
    let src = "@noalloc\nfn f(x: Any) -> Any {\n    x.compute()\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(
        labels(src),
        vec![
            "`compute` on `Any` has no `@noalloc` guarantee: the receiver type is not statically known"
                .to_string()
        ]
    );
}

#[test]
fn noalloc_rejects_closure_and_function_values() {
    let src = "@noalloc\nfn f() -> Int {\n    let g = |x: Int| x + 1\n    g(2)\n}\n";
    // One E0421 for the closure literal and one for calling the function value.
    assert_codes(src, &["E0421", "E0421"]);
}

#[test]
fn noalloc_rejects_map_index_assignment() {
    let src = "@noalloc\nfn f(m: Map<String, Int>) -> Int {\n    m[\"k\"] = 1\n    0\n}\n";
    assert_codes(src, &["E0421"]);
    assert_code_msg(src, "E0421", "cannot perform heap allocation");
}

#[test]
fn noalloc_rejects_unsafe_region_and_par_for() {
    assert_codes("@noalloc\nfn f() -> Int {\n    unsafe {\n        0\n    }\n}\n", &["E0421"]);
    assert_codes(
        "@noalloc\nfn f(x: Int) -> Int {\n    region r {\n        x\n    }\n}\n",
        &["E0421"],
    );
    assert_codes(
        "@noalloc\nfn f(n: Int) -> Int {\n    let total = 0\n    par for i in 0..<n reduce total += i\n}\n",
        &["E0421"],
    );
}

#[test]
fn noalloc_impl_method_violation_is_reported() {
    let src = "struct P {\n    x: Int\n}\nimpl P {\n    @noalloc\n    fn bad(self) -> Int {\n        let xs = [1]\n        self.x\n    }\n}\n";
    assert_codes(src, &["E0421"]);
    assert_code_msg(src, "E0421", "`@noalloc` function `bad`");
}

#[test]
fn noalloc_rejects_rc_and_arc_new_by_name() {
    // `Rc`/`Arc` come from a dynamic module; the checker still rejects the
    // reference-counted allocation by name inside `@noalloc`.
    let src = "use extpkg\n@noalloc\nfn f() -> Any {\n    Rc::new(1)\n}\n";
    assert_codes(src, &["E0421"]);
    assert_eq!(
        labels(src),
        vec!["`Rc::new` allocates a reference-counted heap cell".to_string()]
    );
    let src = "use extpkg\n@noalloc\nfn f() -> Any {\n    Arc::new(1)\n}\n";
    assert_codes(src, &["E0421"]);
}

// ---------------------------------------------------------------------------
// with grad: accepted programs
// ---------------------------------------------------------------------------

#[test]
fn grad_arithmetic_and_math_are_accepted() {
    assert_ok(
        "use std.math.exp\nfn loss(x: Float, w: Float) -> Float with grad {\n    let y = w * x + 1.0\n    exp(y) + std.math.sqrt(y)\n}\n",
    );
}

#[test]
fn grad_can_call_another_grad_function() {
    assert_ok(
        "fn inner(x: Float) -> Float with grad {\n    x * 2.0\n}\nfn outer(x: Float) -> Float with grad {\n    inner(x) + 1.0\n}\n",
    );
}

#[test]
fn grad_allows_tensor_operations() {
    assert_ok(
        "fn step() -> Any with grad {\n    let a = std.tensor.ones([2, 2])\n    let b = std.tensor.matmul(a, a)\n    std.tensor.relu(b)\n}\n",
    );
}

#[test]
fn grad_allows_tensor_glob_import() {
    assert_ok(
        "use std.tensor.*\nfn step() -> Any with grad {\n    let a = ones([2, 2])\n    matmul(a, a)\n}\n",
    );
}

#[test]
fn grad_allows_user_method_marked_with_grad() {
    assert_ok(
        "struct P {\n    x: Float\n}\nimpl P {\n    fn get(self) -> Float with grad {\n        self.x\n    }\n}\nfn f(p: P) -> Float with grad {\n    p.get()\n}\n",
    );
}

#[test]
fn grad_allows_collection_reads_and_formatting_free_methods() {
    assert_ok(
        "fn f(xs: List<Float>) -> Float with grad {\n    xs.len().to_float() + xs.get(0).unwrap_or(0.0)\n}\n",
    );
}

// ---------------------------------------------------------------------------
// with grad: E0503 violations
// ---------------------------------------------------------------------------

#[test]
fn grad_rejects_println() {
    let src = "fn f() with grad {\n    println(1)\n}\n";
    assert_codes(src, &["E0503"]);
    assert_code_msg(src, "E0503", "cannot contain a non-differentiable operation");
    assert_eq!(
        labels(src),
        vec!["`std.io.println` writes to the console".to_string()]
    );
}

#[test]
fn grad_rejects_clock_and_randomness() {
    assert_codes(
        "use std.time.now_ns\nfn f() -> Int with grad {\n    now_ns()\n}\n",
        &["E0503"],
    );
    // `std.tensor.rand` is a dynamic tensor operation the checker knows is not
    // differentiable.
    let src = "fn f() -> Any with grad {\n    std.tensor.rand(2)\n}\n";
    assert_codes(src, &["E0503"]);
    assert_eq!(
        labels(src),
        vec!["`std.tensor.rand` is not a differentiable operation (its target is not statically known)"
            .to_string()]
    );
    // Converting a tensor back to host data detaches it from the graph.
    assert_codes(
        "fn f() -> Any with grad {\n    std.tensor.to_list(std.tensor.ones([2]))\n}\n",
        &["E0503"],
    );
}

#[test]
fn grad_calling_plain_function_is_rejected() {
    let src = "fn plain(x: Float) -> Float {\n    x\n}\nfn f(x: Float) -> Float with grad {\n    plain(x)\n}\n";
    assert_codes(src, &["E0503"]);
    assert_eq!(labels(src), vec!["`plain` is not marked `with grad`".to_string()]);
}

#[test]
fn grad_rejects_user_method_without_grad() {
    let src = "struct P {\n    x: Float\n}\nimpl P {\n    fn get(self) -> Float {\n        self.x\n    }\n}\nfn f(p: P) -> Float with grad {\n    p.get()\n}\n";
    assert_codes(src, &["E0503"]);
    assert_eq!(labels(src), vec!["`P.get` is not marked `with grad`".to_string()]);
}

#[test]
fn grad_rejects_unsafe_and_region_is_allowed() {
    assert_codes(
        "fn f() -> Int with grad {\n    unsafe {\n        0\n    }\n}\n",
        &["E0503"],
    );
    // A `region` block is ordinary value code; only `@noalloc` rejects it.
    assert_ok("fn f(x: Int) -> Int with grad {\n    region r {\n        x\n    }\n}\n");
}

#[test]
fn grad_rejects_to_string_on_a_number() {
    let src = "fn f(x: Int) -> String with grad {\n    x.to_string()\n}\n";
    assert_codes(src, &["E0503"]);
    assert_code_msg(src, "E0503", "cannot contain a non-differentiable operation");
}

#[test]
fn grad_rejects_method_on_unknown_receiver() {
    assert_codes(
        "fn f(x: Any) -> Any with grad {\n    x.step()\n}\n",
        &["E0503"],
    );
}

#[test]
fn grad_rejects_function_values() {
    assert_codes(
        "fn f(g: fn(Int) -> Int) -> Int with grad {\n    g(1)\n}\n",
        &["E0503"],
    );
}

#[test]
fn grad_with_io_effect_is_contradictory() {
    let src = "fn f() -> Int with io + grad {\n    1\n}\n";
    assert_codes(src, &["E0503"]);
    assert_code_msg(src, "E0503", "cannot be combined with the `io` effect");
    // The same body without the conflicting effect is fine.
    assert_ok("fn f() -> Int with grad {\n    1\n}\n");
}

#[test]
fn grad_impl_method_body_is_checked() {
    let src = "struct P {\n    x: Float\n}\nimpl P {\n    fn noisy(self) -> Float with grad {\n        println(1)\n        self.x\n    }\n}\n";
    assert_codes(src, &["E0503"]);
    assert_code_msg(src, "E0503", "`with grad` function `noisy`");
}

// ---------------------------------------------------------------------------
// Scope: functions without a contract are unaffected, and one report per site
// ---------------------------------------------------------------------------

#[test]
fn plain_functions_are_unaffected() {
    assert_ok(
        "fn f() {\n    println(1)\n    let xs = [1, 2, 3]\n    let s = \"n={xs.len()}\"\n    println(s)\n}\n",
    );
    assert_ok("fn f(x: Any) -> Any {\n    x.whatever()\n}\n");
    assert_ok("fn f(g: fn(Int) -> Int) -> Int {\n    g(1)\n}\n");
    assert_ok("fn f() -> Int with io {\n    let xs = [1]\n    println(xs.len())\n    0\n}\n");
}

#[test]
fn each_offending_operation_is_reported_once() {
    let src = "@noalloc\nfn f() {\n    println(\"a\")\n    println(\"b\")\n}\n";
    assert_codes(src, &["E0421", "E0421"]);
    // A single operation reached through several hooks still yields one report.
    assert_codes(
        "@noalloc\nfn f() -> Any {\n    let b = Box::new([1, 2])\n    b\n}\n",
        &["E0421", "E0421"],
    );
}

#[test]
fn report_counts_declared_contracts() {
    let src = "@noalloc\nfn a() -> Int {\n    1\n}\nfn b() -> Int with grad {\n    2\n}\nstruct P {\n    x: Int\n}\nimpl P {\n    @noalloc\n    fn get(self) -> Int {\n        self.x\n    }\n}\n";
    let tree = parse_ok(src);
    let (diags, report) = cantle_typeck::check_with_report(&tree, src, "<test>");
    assert!(diags.is_empty(), "{:?}", diags);
    assert_eq!(report.noalloc_functions, 2);
    assert_eq!(report.grad_functions, 1);
}
