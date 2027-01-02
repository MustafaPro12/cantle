//! Integration tests for gradual compile-time tensor shape checking (`E0501`).
//!
//! The checker reports `E0501` only when the shapes of an operation are known
//! statically and cannot work together. The "silent" tests below pin down the
//! cases where the analysis must not guess: parameters, user functions,
//! branch joins, loop-carried values and non-tensor code.

mod common;

use cantle_diag::Diagnostic;
use common::check;

/// The `E0501` diagnostics of a whole program.
fn shape_errors(src: &str) -> Vec<Diagnostic> {
    common::parse_ok(src);
    check(src)
        .into_iter()
        .filter(|d| d.code == "E0501")
        .collect()
}

/// The `E0501` diagnostics of `body` inside a function of a module that
/// imports all of `std.tensor`.
fn errors_in(body: &str) -> Vec<Diagnostic> {
    shape_errors(&format!("use std.tensor.*\nfn f() {{\n{}\n}}\n", body))
}

/// The `E0501` diagnostics of `body` inside a module with extra items.
fn errors_with(items: &str, body: &str) -> Vec<Diagnostic> {
    shape_errors(&format!(
        "use std.tensor.*\n{}\nfn f() {{\n{}\n}}\n",
        items, body
    ))
}

fn describe(diags: &[Diagnostic]) -> Vec<String> {
    diags
        .iter()
        .map(|d| format!("{}: {}", d.code, d.message))
        .collect()
}

/// Asserts that the body produces no `E0501`.
#[track_caller]
fn ok(body: &str) {
    let diags = errors_in(body);
    assert!(
        diags.is_empty(),
        "unexpected E0501: {:?}\n---\n{}",
        describe(&diags),
        body
    );
}

/// Asserts that the body produces exactly one `E0501` whose message
/// contains `needle`, and that the diagnostic carries a label and a help.
#[track_caller]
fn err(body: &str, needle: &str) {
    let diags = errors_in(body);
    assert_eq!(
        diags.len(),
        1,
        "expected exactly one E0501, got {:?}\n---\n{}",
        describe(&diags),
        body
    );
    assert!(
        diags[0].message.contains(needle),
        "message {:?} does not contain {:?}\n---\n{}",
        diags[0].message,
        needle,
        body
    );
    assert!(diags[0].label.is_some(), "diagnostic has no label");
    assert!(diags[0].help.is_some(), "diagnostic has no help");
}

// ------------------------------------------------------- constructors --

#[test]
fn constructors_produce_known_shapes() {
    ok("let a = zeros([2, 3])\nlet b = ones([2, 3])\nlet c = full([2, 3], 1.0)\nlet d = rand([2, 3])\nlet e = randn([2, 3])\nlet g = randint(0, 10, [2, 3])\nmatmul(a + b + c + d + e + g, zeros([3, 4]))");
}

#[test]
fn constructor_shape_is_used_by_matmul() {
    err(
        "let a = zeros([2, 3])\nmatmul(a, zeros([4, 5]))",
        "inner dimensions do not match",
    );
}

#[test]
fn zeros_like_and_ones_like_keep_the_shape() {
    ok("let a = zeros([2, 3])\nmatmul(ones_like(a), zeros([3, 4]))\nmatmul(zeros_like(a), zeros([3, 4]))");
    err(
        "let a = zeros([2, 3])\nmatmul(ones_like(a), zeros([2, 4]))",
        "inner dimensions do not match",
    );
}

#[test]
fn from_list_infers_nested_shape() {
    ok("let t = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])\nmatmul(t, zeros([3, 2]))");
    err(
        "let t = from_list([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]])\nmatmul(t, zeros([2, 2]))",
        "inner dimensions do not match",
    );
}

#[test]
fn from_list_of_a_variable_is_unknown() {
    ok("let rows = rows_from_somewhere()\nlet t = from_list(rows)\nmatmul(t, zeros([4, 4]))");
}

#[test]
fn arange_counts_elements() {
    ok("let a = arange(5)\nmatmul(a, zeros([5, 2]))\nlet b = arange(2, 10, 2)\nmatmul(b, zeros([4, 2]))");
    err("matmul(arange(5), zeros([4, 2]))", "inner dimensions do not match");
    err("matmul(arange(2, 10, 2), zeros([5, 2]))", "inner dimensions do not match");
}

#[test]
fn arange_with_a_downward_range_is_empty() {
    // `arange(5, 0)` counts no elements at all.
    ok("let a = arange(5, 0)\nlet b = a + zeros([0])\nlet c = zeros([3, 3])");
}

#[test]
fn one_hot_has_a_column_per_class() {
    ok("let h = one_hot([0, 2, 1], 3)\nmatmul(h, zeros([3, 4]))");
    err("matmul(one_hot([0, 2, 1], 3), zeros([4, 4]))", "inner dimensions do not match");
}

#[test]
fn randperm_has_one_dimension() {
    ok("matmul(randperm(6), zeros([6, 2]))");
    err("matmul(randperm(6), zeros([5, 2]))", "inner dimensions do not match");
}

// --------------------------------------------------------- matmul --

#[test]
fn matmul_chain_is_accepted() {
    ok("let a = zeros([2, 3])\nlet b = zeros([3, 4])\nlet c = matmul(a, b)\nlet d = zeros([4, 5])\nmatmul(c, d)");
}

#[test]
fn matmul_one_dimensional_operands_follow_numpy_rules() {
    // [k] @ [k] -> 0-d, [k] @ [k, n] -> [n], [m, k] @ [k] -> [m].
    ok("let v = zeros([3])\nlet w = zeros([3])\nlet s = matmul(v, w)\nlet a = zeros([3, 4])\nlet r = matmul(v, a)\nlet b = zeros([2, 3])\nlet c = matmul(b, v)\nlet d = zeros([4, 2])\nmatmul(r, d)\nmatmul(c, zeros([2, 1]))");
}

#[test]
fn matmul_one_dimensional_mismatch_is_reported() {
    err("matmul(zeros([3]), zeros([4]))", "inner dimensions do not match");
    err("matmul(zeros([3]), zeros([4, 2]))", "inner dimensions do not match");
}

#[test]
fn matmul_batches_broadcast() {
    ok("let a = zeros([2, 3, 4])\nlet b = zeros([1, 4, 5])\nlet c = matmul(a, b)\nmatmul(c, zeros([5, 6]))");
}

#[test]
fn matmul_batch_mismatch_is_reported() {
    err("matmul(zeros([2, 3, 4]), zeros([3, 4, 5]))", "batch dimensions");
}

#[test]
fn matmul_of_a_zero_dimensional_tensor_is_reported() {
    err("matmul(zeros([2, 3]).sum(), zeros([3, 3]))", "0-d tensor");
}

#[test]
fn matmul_error_does_not_cascade() {
    // The bad result has an unknown shape, so the next call stays silent.
    err(
        "let bad = matmul(zeros([2, 3]), zeros([4, 5]))\nmatmul(bad, zeros([2, 2]))",
        "inner dimensions do not match",
    );
}

#[test]
fn mm_is_an_alias_of_matmul() {
    ok("matmul(zeros([2, 3]).mm(zeros([3, 2])), zeros([2, 2]))");
    err("zeros([2, 3]).mm(zeros([4, 5]))", "inner dimensions do not match");
}

// ---------------------------------------------------- elementwise --

#[test]
fn elementwise_operations_keep_matching_shapes() {
    ok("let a = zeros([2, 3])\nlet b = ones([2, 3])\nlet c = a + b - a * b / b\nmatmul(c, zeros([3, 4]))");
}

#[test]
fn broadcasting_aligns_from_the_right() {
    ok("let a = zeros([2, 3])\nlet b = ones([3])\nmatmul(a + b, zeros([3, 4]))\nlet c = zeros([2, 1, 4])\nlet d = ones([1, 3, 1])\nlet e = c + d\nmatmul(e, zeros([4, 2]))");
}

#[test]
fn a_scalar_keeps_the_tensor_shape() {
    ok("let a = zeros([2, 3])\nmatmul(a * 2.0, zeros([3, 4]))\nmatmul(a + 1.0, zeros([3, 4]))\nmatmul(2.0 * a, zeros([3, 4]))");
}

#[test]
fn broadcast_mismatch_is_reported() {
    err("let a = zeros([2, 3])\nlet b = ones([2, 4])\na + b", "cannot be broadcast together");
    err("let a = zeros([2, 3])\nlet b = ones([4])\na - b", "cannot be broadcast together");
}

#[test]
fn comparisons_return_tensors_of_the_broadcast_shape() {
    ok("let a = zeros([2, 3])\nlet b = ones([1, 3])\nlet m = a.gt(b)\nmatmul(m, zeros([3, 4]))\nmatmul(a == b, zeros([3, 4]))");
    err("let a = zeros([2, 3])\nlet b = ones([2, 4])\nlet m = a.gt(b)", "cannot be broadcast together");
}

#[test]
fn comparison_with_a_scalar_is_a_bool_not_a_tensor() {
    // `a == 1.0` yields a Bool; it must not be mistaken for a tensor shape.
    ok("let a = zeros([2, 3])\nlet same = a == 1.0\nif same { let b = zeros([4, 4]) }");
}

#[test]
fn unary_operations_keep_the_shape() {
    ok("let a = zeros([2, 3])\nlet b = a.relu().exp().sqrt().tanh().sigmoid().gelu().abs().neg().square()\nmatmul(b, zeros([3, 4]))\nmatmul(a.clamp(-1.0, 1.0), zeros([3, 4]))\nmatmul(a.softmax(), zeros([3, 4]))");
    err("let a = zeros([2, 3])\nmatmul(a.relu(), zeros([2, 4]))", "inner dimensions do not match");
}

// -------------------------------------------------- shape operations --

#[test]
fn transpose_reverses_all_axes() {
    // [2, 3, 4] transposed is [4, 3, 2].
    ok("let x = zeros([2, 3, 4])\nmatmul(x.transpose(), zeros([2, 5]))");
    err(
        "let x = zeros([2, 3, 4])\nmatmul(x.transpose(), zeros([4, 5]))",
        "inner dimensions do not match",
    );
}

#[test]
fn transpose_swaps_the_matrix_axes() {
    ok("let a = zeros([2, 3])\nlet b = zeros([4, 3])\nmatmul(a, b.t())");
    err("let a = zeros([2, 3])\nmatmul(a, a)", "inner dimensions do not match");
}

#[test]
fn transpose_with_two_axes_swaps_them() {
    // [2, 3, 4] with axes 0 and 2 swapped is [4, 3, 2].
    ok("let x = zeros([2, 3, 4])\nmatmul(x.transpose(0, 2), zeros([2, 5]))");
    err(
        "let x = zeros([2, 3, 4])\nmatmul(x.transpose(0, 2), zeros([4, 5]))",
        "inner dimensions do not match",
    );
    ok("let x = zeros([2, 3, 4])\nmatmul(swap_axes(x, 0, 2), zeros([2, 5]))");
    err(
        "let x = zeros([2, 3, 4])\nmatmul(swap_axes(x, 0, 2), zeros([4, 5]))",
        "inner dimensions do not match",
    );
}

#[test]
fn reshape_keeps_the_element_count() {
    ok("let a = zeros([2, 3])\nmatmul(reshape(a, [3, 2]), zeros([2, 4]))\nmatmul(a.reshape([6]), zeros([6, 1]))");
    err("let a = zeros([2, 3])\nreshape(a, [4, 2])", "cannot reshape");
    err("let a = zeros([2, 3])\na.reshape([4, 2])", "cannot reshape");
}

#[test]
fn reshape_infers_one_dimension() {
    ok("let a = zeros([2, 3])\nmatmul(a.reshape([-1]), zeros([6, 2]))\nmatmul(a.reshape([-1, 2]), zeros([2, 4]))");
    err("let a = zeros([2, 3])\na.reshape([-1, 4])", "cannot reshape");
    err("let a = zeros([2, 3])\na.reshape([-1, -1])", "cannot reshape");
}

#[test]
fn ravel_and_flatten_are_one_dimensional() {
    ok("let a = zeros([2, 3])\nmatmul(a.ravel(), zeros([6, 2]))\nmatmul(a.flatten(), zeros([6, 2]))");
    err("let a = zeros([2, 3])\nmatmul(a.flatten(), zeros([5, 2]))", "inner dimensions do not match");
}

#[test]
fn slice_without_an_axis_slices_the_first_axis() {
    // [4, 3] sliced to 0..2 along axis 0 is [2, 3].
    ok("let a = zeros([4, 3])\nmatmul(a.slice(0, 2), zeros([3, 5]))");
    err("let a = zeros([4, 3])\nmatmul(a.slice(0, 2), zeros([2, 5]))", "inner dimensions do not match");
}

#[test]
fn slice_with_an_axis_slices_that_axis() {
    // [4, 3] sliced to 1..3 along axis 1 is [4, 2].
    ok("let a = zeros([4, 3])\nmatmul(a.slice(1, 1, 3), zeros([2, 5]))");
    err("let a = zeros([4, 3])\nmatmul(a.slice(1, 1, 3), zeros([3, 5]))", "inner dimensions do not match");
}

#[test]
fn slice_counts_negative_bounds_from_the_end() {
    ok("let a = zeros([4, 3])\nmatmul(a.slice(1, 0, -1), zeros([2, 5]))");
    err("let a = zeros([4, 3])\nmatmul(a.slice(1, 0, -1), zeros([3, 5]))", "inner dimensions do not match");
}

#[test]
fn get_drops_the_first_axis() {
    ok("let a = zeros([2, 3])\nmatmul(a.get(0), zeros([3, 4]))\nmatmul(a.at(1), zeros([3, 4]))");
    err("let a = zeros([2, 3])\nmatmul(a.get(0), zeros([2, 4]))", "inner dimensions do not match");
}

#[test]
fn a_full_index_yields_a_zero_dimensional_tensor() {
    ok("let a = zeros([2, 3])\nlet x = a.get(0, 1)\nlet y = a.get([0, 1])\nlet z = x + y + a\nlet w = zeros([2, 3])");
    err("let a = zeros([2, 3])\nlet x = a.get(0, 1)\nmatmul(x, zeros([2, 2]))", "0-d tensor");
}

#[test]
fn index_select_replaces_the_axis() {
    // Selecting three rows of a [2, 3] tensor gives [3, 3].
    ok("let a = zeros([2, 3])\nmatmul(a.index_select(0, [0, 1, 0]), zeros([3, 2]))");
    err(
        "let a = zeros([2, 3])\nmatmul(a.index_select(0, [0, 1, 0]), zeros([2, 2]))",
        "inner dimensions do not match",
    );
}

#[test]
fn cat_concatenates_along_an_axis() {
    ok("let a = zeros([2, 3])\nlet b = ones([2, 3])\nmatmul(cat([a, b]), zeros([3, 5]))\nmatmul(cat([a, b], 1), zeros([6, 5]))");
    err("let a = zeros([2, 3])\nlet b = ones([2, 3])\nmatmul(cat([a, b]), zeros([5, 5]))", "inner dimensions do not match");
}

#[test]
fn cat_mismatch_is_reported() {
    // [2, 3] and [2, 4] match along axis 1 (the result is [2, 7]) but not along axis 0.
    ok("let a = zeros([2, 3])\nlet b = ones([2, 4])\nmatmul(cat([a, b], 1), zeros([7, 2]))");
    err("let a = zeros([2, 3])\nlet b = ones([2, 4])\ncat([a, b], 0)", "do not match along axis");
    err("let a = zeros([2, 3])\nlet b = ones([2, 4])\nmatmul(cat([a, b], 1), zeros([3, 2]))", "inner dimensions do not match");
}

#[test]
fn stack_adds_a_leading_axis() {
    ok("let a = zeros([2, 3])\nlet b = ones([2, 3])\nmatmul(stack([a, b]), zeros([3, 4]))");
    err("let a = zeros([2, 3])\nlet b = ones([2, 4])\nstack([a, b])", "same shape");
}

#[test]
fn cat_and_stack_of_a_variable_are_unknown() {
    ok("let list = tensors_from_somewhere()\nlet c = cat(list)\nmatmul(c, zeros([4, 4]))\nlet s = stack(list)\nmatmul(s, zeros([4, 4]))");
}

// ------------------------------------------------------ reductions --

#[test]
fn a_reduction_without_an_axis_is_zero_dimensional() {
    ok("let a = zeros([2, 3])\nlet s = a.sum()\nlet b = zeros([2, 3]) + s");
    err("let a = zeros([2, 3])\nmatmul(a.sum(), zeros([3, 3]))", "0-d tensor");
}

#[test]
fn a_reduction_with_an_axis_removes_it() {
    ok("let a = zeros([2, 3])\nmatmul(a.sum(1), zeros([2, 4]))\nmatmul(a.mean(0), zeros([3, 4]))\nmatmul(a.max(1), zeros([2, 4]))\nmatmul(a.min(0), zeros([3, 4]))");
    err("let a = zeros([2, 3])\nmatmul(a.sum(1), zeros([3, 4]))", "inner dimensions do not match");
}

#[test]
fn a_reduction_axis_can_be_negative() {
    // Axis -1 of [2, 3] is axis 1.
    ok("let a = zeros([2, 3])\nmatmul(a.mean(-1), zeros([2, 4]))");
    err("let a = zeros([2, 3])\nmatmul(a.mean(-1), zeros([3, 4]))", "inner dimensions do not match");
}

#[test]
fn keepdim_keeps_a_one() {
    ok("let a = zeros([2, 3])\nmatmul(a.sum(1, true), zeros([1, 5]))");
    err("let a = zeros([2, 3])\nmatmul(a.sum(1, true), zeros([3, 5]))", "inner dimensions do not match");
}

#[test]
fn reductions_of_an_unknown_shape_stay_silent() {
    let diags = errors_with("", "let s = 0");
    assert!(diags.is_empty());
    let src = "use std.tensor.*\nfn g(p: Any) {\n    let s = p.sum(1)\n    matmul(s, zeros([4, 4]))\n}\n";
    assert!(shape_errors(src).is_empty());
}

// ---------------------------------------------------------- losses --

#[test]
fn mse_loss_is_a_scalar_of_the_broadcast_shape() {
    ok("let a = zeros([2, 3])\nlet l = mse_loss(a, ones([2, 3]))\nlet l2 = mse_loss(a, 0.0)\nlet c = zeros([2, 3]) + l + l2");
    err("let a = zeros([2, 3])\nmse_loss(a, ones([2, 4]))", "cannot be broadcast together");
}

#[test]
fn cross_entropy_is_zero_dimensional() {
    ok("let logits = zeros([4, 3])\nlet loss = cross_entropy(logits, [0, 1, 2, 0])\nlet total = loss + zeros([1])");
    err("let logits = zeros([4, 3])\nlet loss = cross_entropy(logits, [0, 1, 2, 0])\nmatmul(loss, zeros([3, 3]))", "0-d tensor");
}

// ---------------------------------------------------------- methods --

#[test]
fn method_calls_use_the_receiver_as_the_first_operand() {
    ok("let a = zeros([2, 3])\nlet b = zeros([3, 4])\nlet c = a.matmul(b)\nmatmul(c.relu(), zeros([4, 2]))");
    err("let a = zeros([2, 3])\nlet b = zeros([4, 5])\nlet c = a.matmul(b)", "inner dimensions do not match");
}

#[test]
fn chained_method_calls_keep_the_shape() {
    ok("matmul(zeros([2, 3]).transpose(), zeros([2, 5]))");
    err("matmul(zeros([2, 3]).transpose(), zeros([3, 5]))", "inner dimensions do not match");
}

#[test]
fn method_aliases_are_recognised() {
    ok("let a = zeros([2, 3])\nlet b = a.copy().clip(-1.0, 1.0)\nmatmul(b.t(), zeros([2, 5]))\nlet v = a.at(0)\nmatmul(v, zeros([3, 1]))");
}

#[test]
fn operations_that_do_not_return_a_tensor_are_silent() {
    ok("let a = zeros([2, 3])\nlet n = a.numel()\nlet s = a.shape\nlet l = a.tolist()\nlet i = a.argmax()\nlet t = a.str()\nmatmul(l, zeros([4, 4]))\nmatmul(i, zeros([4, 4]))\nmatmul(n, zeros([4, 4]))\nmatmul(t, zeros([4, 4]))");
}

// -------------------------------------------------- constants and ops --

#[test]
fn const_items_fold_into_shapes() {
    let diags = errors_with(
        "const N: Int = 4\nconst M: Int = N * 2",
        "matmul(zeros([M, N]), zeros([N, 2]))",
    );
    assert!(diags.is_empty(), "{:?}", describe(&diags));
    let diags = errors_with(
        "const N: Int = 4\nconst M: Int = N * 2",
        "matmul(zeros([M, N]), zeros([M, 2]))",
    );
    assert_eq!(diags.len(), 1, "{:?}", describe(&diags));
}

#[test]
fn dimensions_can_be_computed_in_place() {
    ok("matmul(zeros([2 + 1, 3 * 2]), zeros([6, 1]))");
    err("matmul(zeros([2 + 1, 3 * 2]), zeros([5, 1]))", "inner dimensions do not match");
}

#[test]
fn a_shape_held_in_a_variable_is_unknown() {
    ok("let s = [2, 3]\nlet a = zeros(s)\nmatmul(a, zeros([4, 4]))");
}

// ----------------------------------------------- locals and scopes --

#[test]
fn assignment_updates_the_shape() {
    ok("var t = zeros([2, 3])\nt = zeros([3, 4])\nmatmul(t, zeros([4, 5]))");
    err(
        "var t = zeros([2, 3])\nt = zeros([3, 4])\nmatmul(t, zeros([2, 5]))",
        "inner dimensions do not match",
    );
}

#[test]
fn compound_assignment_keeps_the_shape() {
    ok("var t = zeros([2, 3])\nt += ones([2, 3])\nmatmul(t, zeros([3, 4]))");
    err(
        "var t = zeros([2, 3])\nt += ones([2, 4])\nmatmul(t, zeros([3, 4]))",
        "cannot be broadcast together",
    );
}

#[test]
fn a_block_assignment_is_visible_after_the_block() {
    // Regression: assignments inside nested blocks used to be ignored, so the
    // stale shape produced a false E0501 here.
    ok("var t = zeros([2, 3])\n{ t = t.transpose() }\nmatmul(t, zeros([2, 5]))");
    err("var t = zeros([2, 3])\n{ t = t.transpose() }\nmatmul(t, zeros([3, 5]))", "inner dimensions do not match");
}

#[test]
fn an_inner_let_shadows_without_leaking() {
    ok("let t = zeros([2, 3])\n{ let t = zeros([4, 4])\nmatmul(t, zeros([4, 1])) }\nmatmul(t, zeros([3, 5]))");
    err(
        "let t = zeros([2, 3])\n{ let t = zeros([4, 4])\nmatmul(t, zeros([2, 1])) }\nmatmul(t, zeros([3, 5]))",
        "inner dimensions do not match",
    );
}

#[test]
fn a_shadowing_scalar_replaces_the_tensor() {
    // `t` is a scalar after the second `let`, so `t * a` keeps the shape of `a`.
    ok("let t = zeros([2, 3])\nlet t = 2.0\nmatmul(t * zeros([4, 4]), zeros([4, 1]))");
}

#[test]
fn destructuring_binds_unknown_values() {
    ok("let (a, b) = pair_from_somewhere()\nmatmul(a, zeros([4, 4]))\nmatmul(b, zeros([4, 4]))");
}

// --------------------------------------------------- branches --

#[test]
fn branches_with_the_same_shape_keep_it() {
    ok("let c = true\nvar t = zeros([2, 3])\nif c { t = zeros([3, 4]) } else { t = zeros([3, 4]) }\nmatmul(t, zeros([4, 5]))");
}

#[test]
fn branches_with_different_shapes_make_the_shape_unknown() {
    ok("let c = true\nvar t = zeros([2, 3])\nif c { t = zeros([3, 4]) } else { t = zeros([5, 6]) }\nmatmul(t, zeros([4, 5]))");
}

#[test]
fn a_branch_without_else_makes_the_shape_unknown() {
    ok("let c = true\nvar t = zeros([2, 3])\nif c { t = zeros([3, 4]) }\nmatmul(t, zeros([4, 5]))");
}

#[test]
fn a_branch_that_does_not_assign_keeps_the_known_shape() {
    // `t` is only read inside the branch; its shape is still [2, 3].
    err(
        "let c = true\nlet t = zeros([2, 3])\nif c { matmul(t, zeros([4, 5])) }",
        "inner dimensions do not match",
    );
}

#[test]
fn an_else_if_chain_is_joined() {
    ok("let c = true\nvar t = zeros([2, 3])\nif c { t = zeros([3, 4]) } else if c { t = zeros([3, 4]) } else { t = zeros([3, 4]) }\nmatmul(t, zeros([4, 5]))");
}

#[test]
fn match_arms_are_joined() {
    ok("let c = 1\nlet t = zeros([2, 3])\nlet r = match c { 1 => { matmul(t, zeros([3, 4]))\n t }, _ => t }\nmatmul(r, zeros([3, 4]))");
    err(
        "let c = 1\nlet t = zeros([2, 3])\nlet r = match c { 1 => matmul(t, zeros([4, 4])), _ => t }",
        "inner dimensions do not match",
    );
}

// ------------------------------------------------------ loops --

#[test]
fn a_loop_that_does_not_assign_keeps_the_known_shape() {
    err(
        "var i = 0\nlet t = zeros([2, 3])\nwhile i < 3 { matmul(t, zeros([4, 4]))\ni = i + 1 }",
        "inner dimensions do not match",
    );
}

#[test]
fn a_loop_carried_transpose_is_not_a_false_positive() {
    // Regression: the loop body transposes `t`, so `t` is [3, 2] at the end.
    // Widening `t` to an unknown shape keeps the analysis sound and silent.
    ok("var t = zeros([2, 3])\nvar i = 0\nwhile i < 1 { t = t.transpose()\ni = i + 1 }\nmatmul(t, zeros([2, 5]))");
}

#[test]
fn a_loop_carried_value_is_unknown_after_the_loop() {
    ok("var t = zeros([2, 3])\nvar i = 0\nwhile i < 1 { t = zeros([3, 4])\ni = i + 1 }\nmatmul(t, zeros([2, 5]))");
}

#[test]
fn a_loop_body_is_still_checked() {
    err(
        "for i in 0..<3 { let x = zeros([2, 3])\nmatmul(x, zeros([4, 5])) }",
        "inner dimensions do not match",
    );
    err(
        "let c = true\nloop { matmul(zeros([2, 3]), zeros([4, 5]))\nbreak }",
        "inner dimensions do not match",
    );
}

#[test]
fn a_for_loop_variable_is_not_a_tensor() {
    ok("for t in items_from_somewhere() { matmul(t, zeros([4, 4])) }");
}

// --------------------------------------------------- closures --

#[test]
fn closure_parameters_are_unknown() {
    ok("let g = |x| matmul(x, zeros([4, 4]))\nlet h = || matmul(zeros([2, 3]), zeros([3, 4]))");
}

#[test]
fn closures_can_use_captured_tensors() {
    err(
        "let t = zeros([2, 3])\nlet g = || matmul(t, zeros([4, 5]))",
        "inner dimensions do not match",
    );
}

// -------------------------------------------------- functions --

#[test]
fn parameters_are_unknown() {
    let src = "use std.tensor.*\nfn g(p: Any, q: Any) {\n    let c = matmul(p, q)\n    matmul(c, zeros([4, 4]))\n}\n";
    assert!(shape_errors(src).is_empty());
}

#[test]
fn results_of_user_functions_are_unknown() {
    ok("let x = some_user_function(1, 2)\nmatmul(x, zeros([4, 4]))");
}

#[test]
fn user_functions_shadow_tensor_operations() {
    // `matmul` is a local function here, not `std.tensor.matmul`.
    let src = "use std.tensor.*\nfn matmul(a: Any, b: Any) -> Any { a }\nfn f() {\n    let r = matmul(zeros([2, 3]), zeros([4, 5]))\n}\n";
    assert!(shape_errors(src).is_empty());
}

#[test]
fn impl_methods_are_checked() {
    let src = "use std.tensor.*\nstruct Model { w: Any }\nimpl Model {\n    fn run(self) {\n        let h = matmul(zeros([2, 3]), zeros([4, 5]))\n    }\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

#[test]
fn test_blocks_are_checked() {
    let src = "use std.tensor.*\ntest \"shape\" {\n    let h = matmul(zeros([2, 3]), zeros([4, 5]))\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

// --------------------------------------------------- import forms --

#[test]
fn glob_import_enables_bare_calls() {
    let src = "use std.tensor.*\nfn f() {\n    let h = matmul(zeros([2, 3]), zeros([4, 5]))\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

#[test]
fn named_import_enables_a_bare_call() {
    let src = "use std.tensor.matmul\nuse std.tensor.zeros\nfn f() {\n    let h = matmul(zeros([2, 3]), zeros([4, 5]))\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

#[test]
fn module_import_enables_qualified_calls() {
    let src = "use std.tensor\nfn f() {\n    let h = tensor.matmul(tensor.zeros([2, 3]), tensor.zeros([4, 5]))\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

#[test]
fn fully_qualified_calls_need_no_import() {
    let src = "fn f() {\n    let h = std.tensor.matmul(std.tensor.zeros([2, 3]), std.tensor.zeros([4, 5]))\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

#[test]
fn a_bare_call_without_an_import_is_not_assumed_to_be_a_tensor_op() {
    let src = "fn f() {\n    let h = matmul(zeros([2, 3]), zeros([4, 5]))\n}\n";
    assert!(shape_errors(src).is_empty());
}

#[test]
fn a_local_variable_named_tensor_is_not_a_module() {
    // The local `tensor` shadows the module, so `tensor.matmul(tensor)` is a
    // method call on a [2, 3] tensor with itself as the argument.
    let src = "use std.tensor\nfn f() {\n    let tensor = tensor.zeros([2, 3])\n    let h = tensor.matmul(tensor)\n}\n";
    assert_eq!(shape_errors(src).len(), 1);
}

// --------------------------------------------------- non-tensor code --

#[test]
fn programs_without_tensors_are_silent() {
    let src = "fn add(a: Int, b: Int) -> Int { a + b }\nstruct Point { x: Float, y: Float }\nimpl Point {\n    fn norm(self) -> Float {\n        (self.x * self.x + self.y * self.y).sqrt()\n    }\n}\nfn f() {\n    let p = Point { x: 1.0, y: 2.0 }\n    let s = [1, 2, 3]\n    let total = add(1, 2) + s.len() + p.x.to_int()\n    let text = \"shape [2, 3]\"\n    for v in s { let w = v * 2 }\n}\n";
    assert!(shape_errors(src).is_empty());
}

#[test]
fn struct_fields_are_not_tracked_as_tensors() {
    // `model.weight` is a field: its shape is unknown, so nothing is reported.
    ok("let model = make_model()\nlet h = matmul(model.weight, zeros([4, 5]))\nlet g = matmul(model.reshape(1), zeros([4, 5]))");
}

#[test]
fn two_independent_errors_are_both_reported() {
    let diags = errors_in("matmul(zeros([2, 3]), zeros([4, 5]))\nlet a = zeros([2, 3])\nlet b = ones([2, 4])\na + b");
    assert_eq!(diags.len(), 2, "{:?}", describe(&diags));
}

#[test]
fn the_same_error_is_reported_once() {
    // `cat` re-analyses its element expressions; a diagnostic inside one of
    // them must still appear only once.
    err(
        "cat([matmul(zeros([2, 3]), zeros([4, 5])), zeros([2, 3])])",
        "inner dimensions do not match",
    );
}
