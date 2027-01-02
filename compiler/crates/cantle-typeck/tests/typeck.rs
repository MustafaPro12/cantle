//! Per-rule tests for the Cantle type checker.
//!
//! Every rule has at least one negative test (the error is reported with the
//! documented `T0xxx` code) and one positive test (valid code stays silent).

mod common;

use common::*;

// ---------------------------------------------------------------- T01xx --
// Names: variables, functions, types, fields, methods, variants.

#[test]
fn undefined_variable_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = y\n}\n",
        "T0101",
        "undefined variable `y`",
    );
    assert_code("fn main() {\n    let x = x + 1\n}\n", "T0101");
}

#[test]
fn declared_variables_are_visible() {
    assert_ok("fn main() {\n    let x = 1\n    let y = x + 2\n}\n");
    assert_ok("fn main() {\n    var n = 0\n    n = n + 1\n}\n");
    assert_ok("fn f(a: Int) -> Int {\n    let b = a\n    b\n}\n");
}

#[test]
fn out_of_scope_variable_is_reported() {
    assert_code(
        "fn main() {\n    if true {\n        let inner = 1\n    }\n    let y = inner\n}\n",
        "T0101",
    );
}

#[test]
fn undefined_function_is_reported() {
    assert_code_msg(
        "fn main() {\n    missing(1)\n}\n",
        "T0102",
        "undefined function `missing`",
    );
}

#[test]
fn unknown_std_functions_are_dynamic() {
    // The standard library grows across releases; an unknown `std.*` function
    // is treated as dynamic instead of being rejected.
    assert_ok("fn main() {\n    let x = std.future.thing(1, \"two\")\n    let y = x + 1\n}\n");
}

#[test]
fn defined_functions_can_be_called_before_their_declaration() {
    assert_ok("fn main() {\n    let x = helper(2)\n}\nfn helper(n: Int) -> Int {\n    n + 1\n}\n");
}

#[test]
fn unknown_type_in_annotation_is_reported() {
    assert_code_msg(
        "fn f(x: Missing) {\n}\n",
        "T0103",
        "unknown type `Missing`",
    );
    assert_code("fn f() -> Missing {\n    1\n}\n", "T0103");
    assert_code("struct P {\n    field: Missing\n}\n", "T0103");
}

#[test]
fn known_types_are_accepted() {
    assert_ok(
        "struct Point {\n    x: Float,\n    y: Float\n}\nenum Color {\n    Red,\n    Green\n}\nfn f(p: Point, c: Color, xs: List<Int>) -> Option<Int> {\n    None\n}\n",
    );
}

#[test]
fn unknown_struct_field_is_reported() {
    assert_code_msg(
        "struct P {\n    x: Int\n}\nfn main() {\n    let p = P { x: 1 }\n    let y = p.z\n}\n",
        "T0104",
        "has no field `z`",
    );
    assert_ok("struct P {\n    x: Int\n}\nfn main() {\n    let p = P { x: 1 }\n    let y = p.x\n}\n");
}

#[test]
fn unknown_method_on_known_type_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = 1\n    x.nope()\n}\n",
        "T0105",
        "no method `nope`",
    );
    assert_code(
        "fn main() {\n    let s = \"abc\"\n    let n = s.shout()\n}\n",
        "T0105",
    );
    assert_ok("fn main() {\n    let n = \"abc\".len()\n}\n");
    assert_ok("fn main() {\n    let xs = [3, 1, 2]\n    let ys = xs.first()\n}\n");
}

#[test]
fn unknown_variant_is_reported() {
    let src = "enum Shape {\n    Circle(r: Float),\n    Empty\n}\nfn f(s: Shape) -> Float {\n    match s {\n        Shape::Circle(r) => r\n        Shape::Triangle => 0.0\n        Shape::Empty => 0.0\n    }\n}\n";
    assert_code_msg(src, "T0106", "no variant `Triangle`");
}

#[test]
fn variants_are_accepted_in_match_and_expressions() {
    assert_ok(
        "enum Shape {\n    Circle(r: Float),\n    Empty\n}\nfn f(s: Shape) -> Float {\n    match s {\n        Shape::Circle(r) => r\n        Shape::Empty => 0.0\n    }\n}\nfn g() -> Shape {\n    Shape::Empty\n}\n",
    );
}

// ---------------------------------------------------------------- T02xx --
// Calls, arguments, returns, assignments, operators.

#[test]
fn too_many_arguments_are_reported() {
    assert_code_msg(
        "fn f(a: Int) {\n}\nfn main() {\n    f(1, 2)\n}\n",
        "T0201",
        "expects 1 argument",
    );
}

#[test]
fn too_few_arguments_are_reported() {
    assert_code_msg(
        "fn f(a: Int, b: Int) {\n}\nfn main() {\n    f(1)\n}\n",
        "T0201",
        "expects 2 argument",
    );
}

#[test]
fn correct_argument_count_is_accepted() {
    assert_ok("fn f(a: Int, b: Int) -> Int {\n    a + b\n}\nfn main() {\n    let x = f(1, 2)\n}\n");
}

#[test]
fn argument_type_mismatch_is_reported() {
    assert_code_msg(
        "fn f(a: Int) {\n}\nfn main() {\n    f(\"x\")\n}\n",
        "T0202",
        "argument `a` of `f` has type `String`, expected `Int`",
    );
    assert_code(
        "fn f(a: String) {\n}\nfn main() {\n    f(1)\n}\n",
        "T0202",
    );
    assert_code(
        "fn f(a: List<Int>) {\n}\nfn main() {\n    f([\"a\"])\n}\n",
        "T0202",
    );
}

#[test]
fn compatible_arguments_are_accepted() {
    assert_ok(
        "fn f(n: Int, s: String, xs: List<Int>) -> Int {\n    n\n}\nfn main() {\n    let x = f(1 + 2, \"ok\", [1, 2, 3])\n}\n",
    );
    // A `String` is accepted where a `StringView` is expected.
    assert_ok("fn f(s: StringView) {\n}\nfn main() {\n    f(\"hello\")\n}\n");
    // `Any` is the dynamic top type and is accepted anywhere.
    assert_ok("fn f(x: Int) {\n}\nfn main() {\n    let v: Any = \"s\"\n    f(v)\n}\n");
}

#[test]
fn return_type_mismatch_is_reported() {
    assert_code_msg(
        "fn f() -> Int {\n    \"x\"\n}\n",
        "T0203",
        "returns `Int`",
    );
    assert_code("fn f(b: Bool) -> Int {\n    if b {\n        return \"s\"\n    }\n    0\n}\n", "T0203");
    assert_code("fn f() {\n    1\n}\n", "T0203");
}

#[test]
fn matching_return_values_are_accepted() {
    assert_ok("fn f() -> Int {\n    1\n}\n");
    assert_ok("fn f() -> Float {\n    1.5\n}\n");
    assert_ok("fn f() -> String {\n    \"hi\"\n}\n");
    assert_ok("fn f(b: Bool) -> Int {\n    if b {\n        1\n    } else {\n        2\n    }\n}\n");
    assert_ok("fn f() -> Int {\n    let x = 1\n    return x + 1\n}\n");
    assert_ok("fn f() {\n    let x = 1\n}\n");
    // `Never` converts to any type.
    assert_ok("fn f(b: Bool) -> Int {\n    if b {\n        1\n    } else {\n        panic(\"no\")\n    }\n}\n");
    assert_ok("fn f() -> Int {\n    loop {\n        return 1\n    }\n}\n");
}

#[test]
fn main_may_end_with_a_value_because_run_discards_it() {
    // `cantle run` ignores the value of `main`, so an unannotated `main` is
    // not held to `()`: its body may end with any type and `return` a value.
    assert_ok("fn main() {\n    helper()\n}\nfn helper() -> Int {\n    1\n}\n");
    assert_ok("fn main() {\n    let xs = [1, 2]\n    xs[0]\n}\n");
    assert_ok("fn main() {\n    if true {\n        return 7\n    }\n}\n");
    assert_ok("fn main() {\n    \"text\"\n}\n");
    // A written return type on `main` is enforced like on any other function.
    assert_code("fn main() -> Int {\n    \"s\"\n}\n", "T0203");
    assert_code("fn main() -> Int {\n    return \"s\"\n}\n", "T0203");
    // Other functions keep the rule: no return type means `()`.
    assert_code("fn f() {\n    1\n}\n", "T0203");
}

#[test]
fn assignment_type_mismatch_is_reported() {
    assert_code_msg(
        "fn main() {\n    var x = 1\n    x = \"s\"\n}\n",
        "T0204",
        "cannot assign",
    );
    assert_code(
        "fn main() {\n    var xs = [1, 2]\n    xs = [\"a\"]\n}\n",
        "T0204",
    );
}

#[test]
fn valid_assignments_are_accepted() {
    assert_ok("fn main() {\n    var x = 1\n    x = 2\n    x = x + 1\n}\n");
    assert_ok("fn main() {\n    var xs = [1, 2]\n    xs[0] = 5\n}\n");
    assert_ok("struct P {\n    x: Int\n}\nfn main() {\n    var p = P { x: 1 }\n    p.x = 2\n}\n");
    assert_ok("fn main() {\n    var m = Map::new()\n    let _ = m.insert(\"a\", 1)\n}\n");
}

#[test]
fn binding_annotation_mismatch_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x: Int = \"s\"\n}\n",
        "T0205",
        "annotation says `Int`",
    );
    assert_code("fn main() {\n    let xs: List<Int> = [\"a\"]\n}\n", "T0205");
    assert_code("fn main() {\n    let o: Option<Int> = Some(\"s\")\n}\n", "T0205");
}

#[test]
fn binding_annotation_compatible_with_value_is_accepted() {
    assert_ok("fn main() {\n    let x: Int = 1\n    let y: Float = 1.5\n    let s: String = \"hi\"\n    let b: Bool = true\n}\n");
    assert_ok("fn main() {\n    let o: Option<Int> = None\n    let p: Option<Int> = Some(3)\n}\n");
    assert_ok("fn main() {\n    let xs: List<Int> = [1, 2, 3]\n}\n");
    assert_ok("fn main() {\n    let x: Any = 1\n    let y: Any = \"s\"\n}\n");
}

#[test]
fn operator_on_wrong_operands_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = \"a\" + 1\n}\n",
        "T0206",
        "operator `+`",
    );
    assert_code("fn main() {\n    let x = true * 2\n}\n", "T0206");
    assert_code("fn main() {\n    let x = -\"s\"\n}\n", "T0206");
    assert_code("fn main() {\n    let x = 1 < \"a\"\n}\n", "T0206");
    assert_code("fn main() {\n    let x = !1\n}\n", "T0206");
    assert_code("fn main() {\n    let x = 1 % \"a\"\n}\n", "T0206");
    // `+` on two strings is a runtime error in Cantle; the checker reports it.
    assert_code_msg("fn main() {\n    let s = \"a\" + \"b\"\n}\n", "T0206", "`String` and `String`");
}

#[test]
fn operators_on_matching_operands_are_accepted() {
    assert_ok("fn main() {\n    let a = 1 + 2 * 3 - 4 / 2 % 3\n    let b = a < 10 && a >= 0\n    let c = -a\n    let d = !true || false\n}\n");
    assert_ok("fn main() {\n    let f = 1.5 + 2.0 * 3.0 / 4.0\n    let g = f > 1.0\n    let h = -f\n}\n");
    assert_ok("fn main() {\n    let t = \"ab\" == \"ab\"\n    let u = \"ab\" != \"cd\"\n}\n");
    assert_ok("fn main() {\n    let x: Int = 1\n    let y = x + 2.5\n}\n");
}

#[test]
fn non_bool_condition_is_reported() {
    assert_code_msg(
        "fn main() {\n    if 1 {\n    }\n}\n",
        "T0207",
        "condition",
    );
    assert_code("fn main() {\n    while \"s\" {\n    }\n}\n", "T0207");
    assert_code("fn main() {\n    let x = 1\n    let y = x && true\n}\n", "T0206");
}

#[test]
fn bool_conditions_are_accepted() {
    assert_ok("fn main() {\n    if 1 < 2 {\n    }\n    while false {\n    }\n}\n");
    assert_ok("fn main() {\n    if let Some(x) = Some(1) {\n        let y = x\n    }\n}\n");
}

#[test]
fn calling_a_non_function_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = 1\n    x(2)\n}\n",
        "T0208",
        "cannot call a value of type `Int`",
    );
    assert_code("fn main() {\n    \"s\"()\n}\n", "T0208");
    assert_code("enum Shape {\n    Empty\n}\nfn main() {\n    Shape()\n}\n", "T0208");
    assert_ok("struct P {\n    x: Int\n}\nfn main() {\n    let p = P(1)\n    let y = p.x\n}\n");
}

#[test]
fn calling_a_closure_or_function_value_is_accepted() {
    assert_ok("fn main() {\n    let f = |x: Int| x + 1\n    let y = f(2)\n}\n");
    assert_ok("fn inc(n: Int) -> Int {\n    n + 1\n}\nfn main() {\n    let g = inc\n    let y = g(2)\n}\n");
}

#[test]
fn indexing_a_non_indexable_value_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = 1\n    x[0]\n}\n",
        "T0209",
        "cannot index",
    );
    assert_code("fn main() {\n    let s = \"abc\"\n    let c = s[0]\n}\n", "T0209");
}

#[test]
fn indexing_lists_maps_and_arrays_is_accepted() {
    assert_ok("fn main() {\n    let xs = [1, 2, 3]\n    let a = xs[0]\n}\n");
    assert_ok("fn main() {\n    let xs: List<Int> = [1, 2]\n    let a = xs[1]\n}\n");
    assert_ok("fn main() {\n    var counts = Map::new()\n    counts.insert(\"a\", 1)\n    let n = counts[\"a\"]\n}\n");
}

#[test]
fn struct_literal_missing_field_is_reported() {
    assert_code_msg(
        "struct P {\n    x: Int,\n    y: Int\n}\nfn main() {\n    let p = P { x: 1 }\n}\n",
        "T0210",
        "missing field `y`",
    );
}

#[test]
fn struct_literal_bad_field_is_reported() {
    assert_code_msg(
        "struct P {\n    x: Int\n}\nfn main() {\n    let p = P { x: 1, z: 2 }\n}\n",
        "T0211",
        "no field `z`",
    );
    assert_code("struct P {\n    x: Int\n}\nfn main() {\n    let p = P { x: 1, x: 2 }\n}\n", "T0211");
}

#[test]
fn struct_literal_field_type_mismatch_is_reported() {
    assert_code_msg(
        "struct P {\n    x: Int\n}\nfn main() {\n    let p = P { x: \"s\" }\n}\n",
        "T0212",
        "field `x` of struct `P` has type `Int`, found `String`",
    );
}

#[test]
fn struct_literals_with_all_fields_are_accepted() {
    assert_ok("struct P {\n    x: Int,\n    y: Int\n}\nfn main() {\n    let a = P { x: 1, y: 2 }\n    let x = 3\n    let b = P { x, y: 4 }\n}\n");
    // A field with a default may be omitted.
    assert_ok("struct Opt {\n    name: String = \"default\"\n}\nfn main() {\n    let o = Opt { }\n}\n");
}

// ---------------------------------------------------------------- T03xx --
// Control flow: matches, `?`, loops, branches.

#[test]
fn exhaustive_enum_match_is_accepted() {
    assert_ok(
        "enum E {\n    A,\n    B(Int)\n}\nfn f(e: E) -> Int {\n    match e {\n        E::A => 0\n        E::B(n) => n\n    }\n}\n",
    );
    assert_ok(
        "enum E {\n    A,\n    B\n}\nfn f(e: E) -> Int {\n    match e {\n        E::A => 1\n        _ => 0\n    }\n}\n",
    );
}

#[test]
fn non_exhaustive_enum_match_is_reported() {
    assert_code_msg(
        "enum E {\n    A,\n    B\n}\nfn f(e: E) -> Int {\n    match e {\n        E::A => 1\n    }\n}\n",
        "T0301",
        "missing `B`",
    );
}

#[test]
fn bool_match_must_cover_both_values() {
    assert_code_msg(
        "fn f(b: Bool) -> Int {\n    match b {\n        true => 1\n    }\n}\n",
        "T0301",
        "`Bool`",
    );
    assert_ok("fn f(b: Bool) -> Int {\n    match b {\n        true => 1\n        false => 0\n    }\n}\n");
}

#[test]
fn int_match_needs_a_wildcard() {
    assert_code_msg(
        "fn f(n: Int) -> Int {\n    match n {\n        1 => 1\n    }\n}\n",
        "T0301",
        "`Int`",
    );
    assert_ok("fn f(n: Int) -> Int {\n    match n {\n        1 => 1\n        _ => 0\n    }\n}\n");
}

#[test]
fn option_and_result_matches_are_accepted() {
    assert_ok(
        "fn f(o: Option<Int>) -> Int {\n    match o {\n        Some(v) => v\n        None => 0\n    }\n}\n",
    );
    assert_ok(
        "fn f(r: Result<Int, String>) -> Int {\n    match r {\n        Ok(v) => v\n        Err(e) => 0\n    }\n}\n",
    );
    assert_code(
        "fn f(o: Option<Int>) -> Int {\n    match o {\n        Some(v) => v\n    }\n}\n",
        "T0301",
    );
}

#[test]
fn try_operator_in_result_and_option_functions_is_accepted() {
    assert_ok(
        "fn f(r: Result<Int, String>) -> Result<Int, String> {\n    let n = r?\n    Ok(n * 2)\n}\n",
    );
    assert_ok("fn f(o: Option<Int>) -> Option<Int> {\n    let v = o?\n    Some(v + 1)\n}\n");
    // `?` on a dynamic value is left alone when the function returns a Result.
    assert_ok("fn f() -> Result<Int, String> {\n    let v = std.future.thing()?\n    Ok(1)\n}\n");
}

#[test]
fn try_outside_result_function_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = Some(1)?\n}\n",
        "T0303",
        "`?` can only be used in a function that returns `Result` or `Option`",
    );
}

#[test]
fn try_on_non_result_is_reported() {
    assert_code_msg(
        "fn f() -> Option<Int> {\n    let x = 1?\n    Some(x)\n}\n",
        "T0306",
        "found `Int`",
    );
}

#[test]
fn break_and_continue_inside_loops_are_accepted() {
    assert_ok("fn main() {\n    for i in 0..<10 {\n        if i == 3 {\n            break\n        }\n        continue\n    }\n}\n");
    assert_ok("fn main() {\n    var n = 0\n    while n < 10 {\n        n += 1\n        if n == 5 {\n            break\n        }\n    }\n}\n");
    assert_ok("fn main() {\n    loop {\n        break\n    }\n}\n");
}

#[test]
fn break_and_continue_outside_loops_are_reported() {
    assert_code_msg("fn main() {\n    break\n}\n", "T0304", "`break` outside of a loop");
    assert_code_msg(
        "fn other() {\n    continue\n}\n",
        "T0304",
        "`continue` outside of a loop",
    );
}

#[test]
fn return_outside_function_is_reported() {
    assert_code_msg("const X: Int = return 1\n", "T0305", "`return` outside of a function");
}

#[test]
fn incompatible_if_branches_are_reported() {
    assert_code_msg(
        "fn f(b: Bool) -> Int {\n    let x = if b { 1 } else { \"s\" }\n    x\n}\n",
        "T0307",
        "`if` and `else` branches have incompatible types `Int` and `String`",
    );
}

#[test]
fn incompatible_match_arms_are_reported() {
    assert_code_msg(
        "fn f(n: Int) -> Int {\n    let y = match n {\n        1 => 1\n        _ => \"s\"\n    }\n    y\n}\n",
        "T0307",
        "match arm has type `String`, but an earlier arm has type `Int`",
    );
}

#[test]
fn discarded_branch_values_are_not_joined() {
    // The `if` is a non-final statement, so its value is discarded and the
    // branches do not need to agree.
    assert_ok("fn g(b: Bool) {\n    if b { 1 } else { \"s\" }\n    let y = 2\n}\n");
    assert_ok("fn g(b: Bool) {\n    match 1 {\n        1 => \"one\"\n        _ => 2\n    }\n    let y = 2\n}\n");
}

#[test]
fn iterating_over_non_iterable_is_reported() {
    assert_code_msg(
        "fn main() {\n    for x in 5 {\n        let y = x\n    }\n}\n",
        "T0206",
        "cannot iterate over a value of type `Int`",
    );
}

#[test]
fn for_loops_over_ranges_lists_and_iterators_are_accepted() {
    assert_ok("fn main() {\n    for i in 0..<10 {\n        let y = i * 2\n    }\n    for j in 0..=5 {\n        let z = j\n    }\n}\n");
    assert_ok("fn main() {\n    let xs = [1, 2, 3]\n    var total = 0\n    for x in xs {\n        total += x\n    }\n}\n");
    assert_ok("fn main() {\n    let xs = [1, 2, 3]\n    for (i, x) in xs.iter().enumerate() {\n        let y = i + x\n    }\n}\n");
    assert_ok("fn main() {\n    let s = \"abc\"\n    for c in s {\n        let x = c\n    }\n}\n");
}

// ---------------------------------------------------------------- T04xx --
// Declarations: duplicates, effects, type arity, assignment targets.

#[test]
fn duplicate_function_is_reported() {
    assert_code_msg(
        "fn dup() {\n}\nfn dup() {\n}\n",
        "T0401",
        "function `dup` is defined more than once",
    );
}

#[test]
fn duplicate_struct_field_is_reported() {
    assert_code_msg(
        "struct P {\n    x: Int,\n    x: Int\n}\n",
        "T0401",
        "field `x` is declared more than once in struct `P`",
    );
}

#[test]
fn duplicate_enum_variant_is_reported() {
    assert_code_msg(
        "enum E {\n    A,\n    A\n}\n",
        "T0401",
        "variant `A` is declared more than once in enum `E`",
    );
}

#[test]
fn duplicate_parameter_is_reported() {
    assert_code_msg(
        "fn f(x: Int, x: Int) {\n}\n",
        "T0401",
        "parameter `x` is declared more than once",
    );
}

#[test]
fn duplicate_type_name_is_reported() {
    assert_code(
        "struct P {\n    x: Int\n}\nenum P {\n    A\n}\n",
        "T0401",
    );
    assert_code("struct P {\n    x: Int\n}\nstruct P {\n    y: Int\n}\n", "T0401");
}

#[test]
fn unknown_effect_is_reported() {
    assert_code_msg(
        "fn f() -> Int with bogus {\n    1\n}\n",
        "T0402",
        "unknown effect `bogus`",
    );
}

#[test]
fn known_effects_are_accepted() {
    assert_ok("fn f() -> Int with io {\n    1\n}\n");
    // Two known effects may be combined with `+`. `with io + grad` is a
    // contradiction and reported as E0503 (see tests/effects.rs).
    assert_ok("fn g() -> Int with io + net {\n    1\n}\n");
    assert_ok("fn g2() -> Int with grad {\n    1\n}\n");
    // The body of a function with an effect clause is still checked.
    assert_code("fn h() -> Int with io {\n    \"s\"\n}\n", "T0203");
}

#[test]
fn wrong_type_argument_count_is_reported() {
    assert_code_msg(
        "fn main() {\n    let xs: List<Int, String> = [1]\n}\n",
        "T0403",
        "type `List` expects",
    );
}

#[test]
fn invalid_assignment_target_is_reported() {
    assert_code_msg(
        "fn main() {\n    let x = 1\n    x + 1 = 2\n}\n",
        "T0406",
        "invalid assignment target",
    );
}

#[test]
fn impl_method_return_type_mismatch_is_reported() {
    assert_code_msg(
        "struct C {\n    n: Int\n}\nimpl C {\n    fn inc(self) -> Int {\n        \"nope\"\n    }\n}\n",
        "T0203",
        "function `inc` returns `Int`, but its body has type `String`",
    );
}

#[test]
fn method_argument_count_is_reported() {
    assert_code_msg(
        "struct C {\n    n: Int\n}\nimpl C {\n    fn inc(self) -> Int {\n        self.n + 1\n    }\n}\nfn main() {\n    let c = C { n: 1 }\n    let r = c.inc(1)\n}\n",
        "T0201",
        "`C.inc` expects 0 argument(s), found 1",
    );
}

// ----------------------------------------------------------- Gradual --
// Inference, generics, closures, interfaces, imports and `Any`.

#[test]
fn generic_functions_unify_their_arguments() {
    let base = "fn id<T>(x: T) -> T {\n    x\n}\nfn first<T>(xs: List<T>) -> Option<T> {\n    None\n}\n";
    assert_ok(&format!("{}fn main() {{\n    let k: Int = id(5)\n    let f: Float = id(2.5)\n    let s: String = id(\"x\")\n    let o: Option<Int> = first([1, 2])\n}}\n", base));
    assert_code(
        &format!("{}fn main() {{\n    let s: String = id(5)\n}}\n", base),
        "T0205",
    );
    assert_code(
        &format!("{}fn main() {{\n    let o: Option<Int> = first([\"a\"])\n}}\n", base),
        "T0205",
    );
}

#[test]
fn generic_structs_and_impl_methods_are_checked() {
    let base = "struct Box<T> {\n    value: T\n}\nimpl<T> Box<T> {\n    fn get(self) -> T {\n        self.value\n    }\n}\n";
    assert_ok(&format!(
        "{}fn main() {{\n    let b = Box {{ value: 42 }}\n    let n: Int = b.get()\n    let s = Box {{ value: \"hi\" }}\n    let t: String = s.get()\n}}\n",
        base
    ));
    assert_code(
        &format!("{}fn main() {{\n    let b: Box<Int> = Box {{ value: \"s\" }}\n}}\n", base),
        "T0205",
    );
    assert_code(
        &format!(
            "{}fn main() {{\n    let b = Box {{ value: 42 }}\n    let s: String = b.get()\n}}\n",
            base
        ),
        "T0205",
    );
}

#[test]
fn closures_infer_parameter_types_from_context() {
    assert_ok("fn main() {\n    let xs = [1, 2, 3]\n    let doubled = xs.map(|v| v * 2)\n    let d: List<Int> = doubled\n}\n");
    assert_code(
        "fn main() {\n    let xs = [1, 2, 3]\n    let doubled = xs.map(|v| v * 2)\n    let d: List<String> = doubled\n}\n",
        "T0205",
    );
}

#[test]
fn closure_argument_types_are_checked() {
    assert_code_msg(
        "fn main() {\n    let g = |a: Int| a + 1\n    let r = g(\"s\")\n}\n",
        "T0202",
        "argument 1 has type `String`, expected `Int`",
    );
    assert_ok("fn main() {\n    let g = |a: Int, b: Int| a + b\n    let r: Int = g(1, 2)\n}\n");
}

#[test]
fn interface_parameters_accept_any_value() {
    assert_ok(
        "interface Show {\n    fn show(self) -> String\n}\nfn describe(s: Show) -> String {\n    s.show()\n}\nfn main() {\n    let d = describe(1)\n}\n",
    );
}

#[test]
fn type_aliases_resolve_to_their_target() {
    assert_ok("type Num = Int\nfn double(x: Num) -> Int {\n    x * 2\n}\nfn main() {\n    let n: Int = double(3)\n}\n");
    assert_code(
        "type Num = Int\nfn double(x: Num) -> Int {\n    x * 2\n}\nfn main() {\n    double(\"s\")\n}\n",
        "T0202",
    );
}

#[test]
fn tuples_and_destructuring_are_accepted() {
    assert_ok("fn main() {\n    let t = (1, \"a\")\n    let n: Int = t.0\n    let s: String = t.1\n    let (p, q) = t\n    let m: Int = p + 1\n}\n");
}

#[test]
fn string_interpolation_and_methods_are_accepted() {
    assert_ok(
        "fn main() {\n    let n = 1\n    let s = \"n = {n}\"\n    let up = s.to_upper()\n    let len: Int = up.len()\n    let words = s.split(\", \")\n    let c: Bool = s.contains(\"n\")\n}\n",
    );
    assert_code("fn main() {\n    let s = \"abc\"\n    let n: Int = s.to_upper()\n}\n", "T0205");
}

#[test]
fn numeric_conversions_and_compound_assignment_are_accepted() {
    assert_ok("fn main() {\n    let n = 1\n    let f: Float = n.to_float()\n    let k: Int = f.to_int()\n    let p: Option<Int> = \"42\".parse_int()\n    var c = 0\n    c += 1\n    c -= 1\n    c *= 2\n}\n");
    assert_code("fn main() {\n    let n = 1\n    let s: String = n.to_float()\n}\n", "T0205");
}

#[test]
fn test_blocks_are_checked() {
    assert_ok("test \"math\" {\n    assert(1 + 1 == 2)\n    assert(2 > 1, \"math works\")\n}\n");
    assert_code_msg("test \"t\" {\n    assert()\n}\n", "T0201", "`assert` expects");
}

#[test]
fn std_imports_resolve_to_builtin_signatures() {
    assert_ok(
        "use std.math.PI\nuse std.io.read_to_string\nuse std.test.assert_eq\nfn main() {\n    let r: Float = PI * 2.0\n    let s: Result<String, String> = read_to_string()\n    assert_eq(1 + 1, 2)\n}\n",
    );
    assert_code(
        "use std.io.read_to_string\nfn main() {\n    let s: String = read_to_string()\n}\n",
        "T0205",
    );
}

#[test]
fn unknown_modules_are_dynamic() {
    assert_ok(
        "use mymod\nuse other as o\nfn main() {\n    let v = mymod.anything(1, \"x\")\n    let w = o.thing()\n    let u = v + w\n    let n: Int = v\n}\n",
    );
}

#[test]
fn any_annotation_suppresses_checks() {
    assert_ok(
        "fn f(n: Int) -> Int {\n    n\n}\nfn main() {\n    let v: Any = 1\n    v.nope()\n    let s: String = v\n    let n: Int = f(v)\n    let w = v + \"s\"\n    let z = v(1, 2)\n}\n",
    );
}

#[test]
fn errors_do_not_cascade() {
    let diags = check("fn main() {\n    let x = missing + 1\n    let y = x.nope()\n    let z: Int = \"s\"\n    let q = y + 1\n}\n");
    let codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, vec!["T0101", "T0205"]);
}

// ------------------------------------------------------------ API --

#[test]
fn report_counts_declarations_and_expressions() {
    let src = "struct P {\n    x: Int\n}\nenum E {\n    A\n}\ninterface I {\n    fn go(self)\n}\ntype N = Int\nconst K: Int = 1\nimpl P {\n    fn get(self) -> Int {\n        self.x\n    }\n}\nfn main() {\n    let p = P { x: 1 }\n    let n = p.get()\n}\ntest \"t\" {\n    assert(true)\n}\n";
    let tree = parse_ok(src);
    let (diags, report) = cantle_typeck::check_with_report(&tree, src, "report.cnt");
    assert!(diags.is_empty(), "{:?}", diags);
    assert_eq!(report.errors, 0);
    assert_eq!(report.warnings, 0);
    assert_eq!(report.functions, 1); // `main`; `get` is an impl method
    assert_eq!(report.methods, 1);
    assert_eq!(report.structs, 1);
    assert_eq!(report.enums, 1);
    assert_eq!(report.interfaces, 1);
    assert_eq!(report.aliases, 1);
    assert_eq!(report.consts, 1);
    assert_eq!(report.impls, 1);
    assert_eq!(report.tests, 1);
    assert!(report.checked_expressions >= 4, "{:?}", report);
    // `check_module` returns the same diagnostics as `check_with_report`.
    let plain = cantle_typeck::check_module(&tree, src, "report.cnt");
    assert_eq!(plain.len(), diags.len());
    assert!(plain.iter().zip(diags.iter()).all(|(a, b)| a.code == b.code && a.message == b.message && a.span == b.span));
}

#[test]
fn report_counts_errors_and_warnings() {
    let src = "fn main() {\n    let x: Int = \"s\"\n    let y = unknown_name\n}\n";
    let tree = parse_ok(src);
    let (diags, report) = cantle_typeck::check_with_report(&tree, src, "errors.cnt");
    assert_eq!(report.errors, 2);
    assert_eq!(report.warnings, 0);
    assert_eq!(diags.iter().filter(|d| d.is_error()).count(), 2);
}

#[test]
fn diagnostics_are_sorted_by_position() {
    let src = "fn main() {\n    let a: Int = \"s\"\n    let b = missing\n    let c: String = 1\n}\n";
    let diags = check(src);
    assert_eq!(diags.len(), 3);
    let starts: Vec<usize> = diags.iter().map(|d| d.span.start).collect();
    let mut sorted = starts.clone();
    sorted.sort();
    assert_eq!(starts, sorted);
}

#[test]
fn empty_source_is_ok() {
    let diags = check("");
    assert!(diags.is_empty(), "{:?}", diags);
    let diags = check("// only a comment\n");
    assert!(diags.is_empty(), "{:?}", diags);
}

#[test]
fn diagnostics_have_english_messages_and_valid_spans() {
    let src = "fn main() {\n    let x: Int = \"s\"\n    let y = nope(1)\n}\n";
    let diags = check(src);
    assert!(!diags.is_empty());
    for d in &diags {
        assert!(d.code.starts_with('T'), "{}", d.code);
        assert!(!d.message.is_empty());
        assert!(d.span.start <= d.span.end);
        assert!(d.span.end <= src.len(), "span {:?} out of range", d.span);
        assert!(src.is_char_boundary(d.span.start));
        assert!(src.is_char_boundary(d.span.end));
    }
}
