//! Static (gradual) type checker for the Cantle language.
//!
//! The checker runs on the concrete syntax tree produced by `cantle-parser`
//! and is completely independent from the interpreter: it never executes
//! code and never modifies the tree. It is *gradual* — annotations are
//! enforced, obvious types are inferred, and anything it cannot know has
//! type `Any` (`Ty::Dyn`) and is accepted without complaint.
//!
//! The main entry points are [`check_module`] and [`check_with_report`].

pub mod builtins;
pub mod check;
pub mod codes;
pub mod collect;
pub mod effects;
pub mod shapes;
pub mod syntax;
pub mod types;

pub use collect::ModuleIndex;
pub use types::Ty;

use cantle_diag::{sort_diagnostics, Diagnostic};
use cantle_parser::Tree;

/// Summary of a type-checking run, used by `cantle check --json`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeReport {
    /// Number of type errors (always `> 0` when the run reported diagnostics).
    pub errors: usize,
    /// Number of type warnings (the checker currently reports none).
    pub warnings: usize,
    /// Free functions in the module.
    pub functions: usize,
    /// `impl` methods (with and without `self`).
    pub methods: usize,
    /// Struct definitions.
    pub structs: usize,
    /// Enum definitions (including the built-in `Option` and `Result`).
    pub enums: usize,
    /// Interface definitions.
    pub interfaces: usize,
    /// Type aliases.
    pub aliases: usize,
    /// Constants.
    pub consts: usize,
    /// `impl` blocks.
    pub impls: usize,
    /// `test` and `bench` items.
    pub tests: usize,
    /// Expressions whose types were checked.
    pub checked_expressions: usize,
    /// Functions and methods marked `@noalloc` (`E0421` contracts).
    pub noalloc_functions: usize,
    /// Functions and methods whose `with` clause lists `grad` (`E0503`
    /// contracts).
    pub grad_functions: usize,
}

/// Type-checks a parsed module and returns its diagnostics (sorted by
/// source position).
pub fn check_module(tree: &Tree, src: &str, file: &str) -> Vec<Diagnostic> {
    check_with_report(tree, src, file).0
}

/// Type-checks a parsed module and also returns a [`TypeReport`].
///
/// `file` is the path shown in rendered diagnostics; it does not need to
/// exist on disk.
pub fn check_with_report(tree: &Tree, src: &str, _file: &str) -> (Vec<Diagnostic>, TypeReport) {
    let mut diags: Vec<Diagnostic> = Vec::new();
    let index = collect::build_index(tree, src, &mut diags);
    let (body_diags, checked_exprs) = check::check_program(tree, src, &index);
    diags.extend(body_diags);
    diags.extend(shapes::check_shapes(tree, src, &index));
    sort_diagnostics(&mut diags);
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let warnings = diags.len().saturating_sub(errors);
    let mut noalloc_functions = 0usize;
    let mut grad_functions = 0usize;
    for sig in index
        .fns
        .values()
        .chain(index.methods.values().flat_map(|m| m.values()))
        .chain(index.assoc.values().flat_map(|m| m.values()))
    {
        if sig.noalloc {
            noalloc_functions += 1;
        }
        if sig.has_effect("grad") {
            grad_functions += 1;
        }
    }
    let report = TypeReport {
        errors,
        warnings,
        functions: index.fn_count,
        methods: index.method_count,
        structs: index.struct_count,
        enums: index.enum_count,
        interfaces: index.interface_count,
        aliases: index.alias_count,
        consts: index.const_count,
        impls: index.impl_count,
        tests: index.test_count,
        checked_expressions: checked_exprs,
        noalloc_functions,
        grad_functions,
    };
    (diags, report)
}
