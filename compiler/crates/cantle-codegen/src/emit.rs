//! Code generator: turns a parsed, typed native Cantle program into GNU `as`
//! text.
//!
//! Two targets share one emitter:
//!
//! * `x86_64-linux` — a freestanding 64-bit Linux executable (`_start` calls
//!   `main` and exits with `main`'s result through the `exit` syscall).
//! * `i686-unknown-none` — a 32-bit Multiboot 1 kernel image with a 32 KiB
//!   stack in `.bss`, meant to be booted by QEMU with `-kernel`.
//!
//! # Value model
//!
//! Every expression of a *word type* (integers, `Bool`, `Char`, `String`,
//! pointers, `fn` addresses) leaves a normalized machine word in `%rax`
//! (`%eax` on i686). Every expression of a *by-reference type* (`Float`,
//! structs, enums, fixed-size arrays) leaves the **address** of its storage in
//! `%rax`; the storage lives in the function's stack frame, in a global, or in
//! `.rodata` (string literals and float literals).
//!
//! # Calling convention
//!
//! * Arguments are placed on the stack right to left, each padded to a multiple
//!   of the word size; the callee reads them at positive offsets from `%rbp`
//!   (`16(%rbp)` for the first argument on x86_64, `8(%ebp)` on i686).
//! * A function that returns a by-reference type receives a hidden *sret*
//!   pointer as the first (lowest-address) argument, copies its result there
//!   and returns that pointer in `%rax`.
//! * Parameters are copied into the callee's own frame at entry, so structs
//!   and arrays have value semantics.
//! * The caller removes the argument area after the call (`add $N, %rsp`).
//! * `%rax`, `%rcx`, `%rdx`, `%rsi`, `%rdi`, `%r8`-`%r11` are caller-saved
//!   scratch registers; `%rbp` and `%rsp` are preserved.

use std::collections::HashMap;

use crate::parser::{
    Arg, Arm, AssignOp, BinOp, Block, ConstDecl, Expr, ForIter, Func, Pattern, Program, Stmt, UnOp,
};
use crate::types::{align_up, FieldInfo, StructInfo, Type, TypeTable, VariantInfo};
use crate::{Error, Pos, Target};

/// Names the generated runtime uses itself.
const RESERVED_FNS: &[&str] = &["_start", "stack_top", "stack_bottom", "main_halt"];

/// Every intrinsic the native backend knows, in the order shown in diagnostics.
const INTRINSICS: &[&str] = &[
    "__strlen", "__strcmp", "__memcpy", "__memset", "__memcmp", "__read8", "__read16",
    "__read32", "__read64", "__write8", "__write16", "__write32", "__write64",
    "__read_volatile8", "__read_volatile16", "__read_volatile32", "__read_volatile64",
    "__write_volatile8", "__write_volatile16", "__write_volatile32", "__write_volatile64", "__inb",
    "__inw", "__inl", "__outb", "__outw", "__outl", "__port_in8", "__port_in16", "__port_in32",
    "__port_out8", "__port_out16", "__port_out32", "__cli", "__sti", "__irq_enable",
    "__irq_disable", "__irq_save", "__irq_restore", "__nop", "__hlt", "__halt", "__syscall3",
    "__syscall6", "__lgdt", "__lidt", "__sgdt", "__sidt", "__ltr", "__load_data_segments",
    "__read_cr0", "__read_cr2", "__read_cr3", "__read_cr4", "__write_cr0", "__write_cr2",
    "__write_cr3", "__write_cr4", "__invlpg", "__cpuid", "__int", "__iret", "__isr_return",
    "__pusha", "__popa", "__rdtsc", "__esp", "__ud2",
];

/// Intrinsics that touch hardware ports or privileged instructions: bare metal
/// only.
const PRIVILEGED: &[&str] = &[
    "__inb", "__inw", "__inl", "__outb", "__outw", "__outl", "__port_in8", "__port_in16",
    "__port_in32", "__port_out8", "__port_out16", "__port_out32", "__cli", "__sti",
    "__irq_enable", "__irq_disable", "__irq_save", "__irq_restore", "__nop", "__hlt", "__halt",
    "__lgdt", "__lidt", "__sgdt", "__sidt", "__ltr", "__load_data_segments", "__read_cr0",
    "__read_cr2", "__read_cr3", "__read_cr4", "__write_cr0", "__write_cr2", "__write_cr3",
    "__write_cr4", "__invlpg", "__cpuid", "__int", "__iret", "__isr_return", "__pusha", "__popa",
    "__rdtsc", "__esp", "__ud2",
];

/// A compile-time constant value.
#[derive(Debug, Clone)]
enum ConstVal {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Vec<u8>),
}

/// A top-level `var` / `static`: a label in `.data` / `.bss`, its type and its
/// initial value (if any).
#[derive(Debug, Clone)]
struct GlobalInfo {
    label: String,
    ty: Type,
    value: Option<ConstVal>,
}

/// A local variable or parameter slot.
#[derive(Debug, Clone)]
struct Var {
    ty: Type,
    /// Offset from `%rbp` of the storage (negative for frame slots).
    off: i64,
    mutable: bool,
    /// True for loop variables that alias an element: `off` is a word slot
    /// holding the address of the value instead of the value itself.
    indirect: bool,
}

/// The signature of a function.
#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<Type>,
    ret: Type,
    /// Whether each parameter was declared with `mut` (assignable).
    param_mut: Vec<bool>,
}

/// Where a value lives.
#[derive(Debug, Clone)]
enum Place {
    /// Storage at `off(%rbp)` (local or parameter copy).
    Local { off: i64, ty: Type, mutable: bool, name: String },
    /// Storage of a global.
    Global { label: String, ty: Type, mutable: bool },
    /// Storage at the address stored in the word slot `off(%rbp)` (fields,
    /// array elements, `*pointer`, indirect loop variables).
    Dyn { off: i64, ty: Type, mutable: bool },
}

/// Size in bytes of the static arena `a + b` allocates its result in. When a
/// concatenation would not fit, the bump pointer restarts at the beginning.
const STRING_ARENA: u64 = 1024 * 1024;
/// Returns the pool index of `bytes`, adding it to the string pool if needed.
fn intern(strings: &mut Vec<Vec<u8>>, bytes: &[u8]) -> usize {
    match strings.iter().position(|s| s == bytes) {
        Some(i) => i,
        None => {
            strings.push(bytes.to_vec());
            strings.len() - 1
        }
    }
}

/// Position of the declaration a type-table error mentions.
fn decl_pos(program: &Program, msg: &str) -> Pos {
    for s in &program.structs {
        if msg.contains(&format!("`{}`", s.name)) {
            return s.pos;
        }
    }
    for e in &program.enums {
        if msg.contains(&format!("`{}`", e.name)) {
            return e.pos;
        }
    }
    Pos { line: 1, col: 1 }
}

/// Compiles a parsed program into GNU `as` assembly for `target`.
pub fn compile(program: &Program, target: Target) -> Result<String, Error> {
    let word = if target.is_64() { 8 } else { 4 };
    let table = TypeTable::build(word, &program.structs, &program.enums)
        .map_err(|m| Error::new(m.clone(), decl_pos(program, &m)))?;
    let mut funcs: HashMap<String, FnSig> = HashMap::new();
    let mut fn_order: Vec<&Func> = Vec::new();
    for f in &program.funcs {
        if RESERVED_FNS.contains(&f.name.as_str()) {
            return Err(Error::new(
                format!("`{}` is reserved by the native runtime; rename the function", f.name),
                f.pos,
            ));
        }
        if funcs.contains_key(&f.name) {
            return Err(Error::new(format!("function `{}` is defined more than once", f.name), f.pos));
        }
        let mut params = Vec::new();
        for (i, t) in f.param_types.iter().enumerate() {
            params.push(resolve_ty(&table, t, f.pos)?);
            let _ = i;
        }
        let ret = match &f.ret {
            Some(t) => resolve_ty(&table, t, f.pos)?,
            // `main` without a return type yields the process exit code; every
            // other function without one returns nothing.
            None if f.name == "main" => Type::Int,
            None => Type::Unit,
        };
        funcs.insert(f.name.clone(), FnSig { params, ret, param_mut: f.param_mut.clone() });
        fn_order.push(f);
    }
    if !funcs.contains_key("main") {
        return Err(Error::new(
            "missing `main` function: a native program starts at `fn main()`",
            Pos { line: 1, col: 1 },
        ));
    }
    // The entry code calls `main` with fixed arguments.
    let main_fn = fn_order.iter().find(|f| f.name == "main").unwrap();
    let main_sig = &funcs["main"];
    if main_sig.ret != Type::Int {
        return Err(Error::new("`main` must return `Int` (the process exit status)", main_fn.pos));
    }
    if target.is_64() && !main_sig.params.is_empty() {
        return Err(Error::new(
            "`main` takes no parameters on x86_64-linux: the kernel passes none",
            main_fn.pos,
        ));
    }
    if target == Target::I686None {
        let ok = main_sig.params.is_empty()
            || (main_sig.params.len() == 2 && main_sig.params.iter().all(|t| *t == Type::Int));
        if !ok {
            return Err(Error::new(
                "`main` on i686-unknown-none takes no parameters, or `(magic: Int, info: Int)` for the Multiboot hand-off",
                main_fn.pos,
            ));
        }
    }
    let consts = eval_consts(&program.consts)?;
    let mut globals: HashMap<String, GlobalInfo> = HashMap::new();
    for (i, g) in program.globals.iter().enumerate() {
        if g.name.starts_with("__") {
            return Err(Error::new(
                format!("global name `{}` is reserved: names starting with `__` are for intrinsics", g.name),
                g.pos,
            ));
        }
        if funcs.contains_key(&g.name) || consts.contains_key(&g.name) || globals.contains_key(&g.name) {
            return Err(Error::new(format!("`{}` is defined more than once", g.name), g.pos));
        }
        let ty = match &g.ty {
            Some(t) => resolve_ty(&table, t, g.pos)?,
            None => Type::Int,
        };
        let value = match &g.init {
            Some(e) => {
                if ty.is_by_ref() && !matches!(ty, Type::Float) {
                    return Err(Error::new(
                        format!(
                            "global `{}` of type {} must be zero-initialized: declare it without an initializer and fill it in `main`",
                            g.name,
                            ty.display()
                        ),
                        g.pos,
                    ));
                }
                let v = eval_const_expr(e, &consts).map_err(|mut err| {
                    err.message = format!("global `{}`: {}", g.name, err.message);
                    err
                })?;
                if !const_matches(&v, &ty) {
                    return Err(Error::new(
                        format!(
                            "global `{}` is declared {} but its initializer is {}",
                            g.name,
                            ty.display(),
                            const_name(&v)
                        ),
                        g.pos,
                    ));
                }
                Some(v)
            }
            None => None,
        };
        globals.insert(g.name.clone(), GlobalInfo { label: format!(".Lglob_{}", i), ty, value });
    }
    let mut em = Emitter {
        target,
        word,
        table,
        funcs,
        consts,
        globals,
        strings: Vec::new(),
        floats: Vec::new(),
        text: String::new(),
        out: String::new(),
        label: 0,
        scopes: Vec::new(),
        frame: 0,
        ret_label: String::new(),
        ret_ty: Type::Int,
        sret_slot: None,
        loops: Vec::new(),
        uses_concat: false,
        uses_strcmp: false,
        uses_bounds: false,
    };
    for f in &program.funcs {
        em.function(f)?;
    }
    let mut data = String::new();
    let mut bss = String::new();
    for g in &program.globals {
        let info = em.globals[&g.name].clone();
        em.emit_global(&info, &mut data, &mut bss)?;
    }
    // Runtime helpers are appended to `.text` after the user's functions.
    let helpers = em.runtime_helpers();
    let mut asm = String::new();
    asm.push_str(&header(target));
    asm.push_str(&em.text);
    asm.push_str(&helpers);
    if !data.is_empty() {
        asm.push_str("\n.section .data\n");
        asm.push_str(&data);
    }
    if !bss.is_empty() {
        asm.push_str("\n.section .bss\n");
        asm.push_str(&bss);
    }
    if em.uses_concat {
        let w = em.word;
        asm.push_str("\n.section .bss\n.align 8\n.Lstr_arena_next:\n  .skip ");
        asm.push_str(&w.to_string());
        asm.push_str(&format!("\n.Lstr_arena:\n  .skip {}\n", STRING_ARENA));
    }
    if !em.strings.is_empty() || !em.floats.is_empty() {
        asm.push_str("\n.section .rodata\n");
        for (i, bytes) in em.strings.iter().enumerate() {
            asm.push_str(&format!(".Lstr{}:\n", i));
            asm.push_str("  .byte ");
            let mut first = true;
            for b in bytes.iter().chain(std::iter::once(&0u8)) {
                if !first {
                    asm.push_str(", ");
                }
                first = false;
                asm.push_str(&b.to_string());
            }
            asm.push('\n');
        }
        for (i, bits) in em.floats.iter().enumerate() {
            asm.push_str(&format!(".align 8\n.Lflt{}:\n  .quad {}\n", i, bits));
        }
    }
    asm.push_str(footer(target));
    if !target.is_64() {
        asm = fold_registers(&asm);
    }
    Ok(asm)
}

/// Folds the 64-bit register names that generic code paths emit into their
/// 32-bit counterparts. Code that is target-aware already picks the right
/// names; this pass covers the remaining shared snippets for i686.
fn fold_registers(asm: &str) -> String {
    let mut out = asm.to_string();
    for (from, to) in [
        ("%rax", "%eax"),
        ("%rbx", "%ebx"),
        ("%rcx", "%ecx"),
        ("%rdx", "%edx"),
        ("%rsi", "%esi"),
        ("%rdi", "%edi"),
        ("%rbp", "%ebp"),
        ("%rsp", "%esp"),
        ("%r8", "%r8d"),
        ("%r9", "%r9d"),
        ("%r10", "%r10d"),
        ("%r11", "%r11d"),
    ] {
        out = out.replace(from, to);
    }
    out
}

fn const_matches(v: &ConstVal, ty: &Type) -> bool {
    match (v, ty) {
        (ConstVal::Int(_), t) if t.is_int() => true,
        (ConstVal::Bool(_), Type::Bool) => true,
        (ConstVal::Float(_), Type::Float) => true,
        (ConstVal::Str(_), Type::String) => true,
        _ => false,
    }
}

fn const_name(v: &ConstVal) -> &'static str {
    match v {
        ConstVal::Int(_) => "an integer",
        ConstVal::Float(_) => "a Float",
        ConstVal::Bool(_) => "a Bool",
        ConstVal::Str(_) => "a String",
    }
}

/// Resolves a syntactic type against the declared structs and enums.
fn resolve_ty(table: &TypeTable, t: &crate::parser::Type, pos: Pos) -> Result<Type, Error> {
    let sem = crate::parser::to_semantic(t);
    table.resolve(&sem).map_err(|m| Error::new(m, pos))
}

fn header(target: Target) -> String {
    match target {
        Target::X86_64Linux => "\
# Generated by the Cantle native backend (target x86_64-linux).
# GNU as syntax (AT&T). Assemble with `as --64`, link with `ld -m elf_x86_64`.
# The program is freestanding: it starts at `_start`, calls `main`, and exits
# with the value `main` returns as the process exit status.

.section .text
.globl _start
_start:
  call main
  mov %rax, %rdi
  mov $60, %eax
  syscall
"
        .to_string(),
        Target::I686None => "\
# Generated by the Cantle native backend (target i686-unknown-none).
# GNU as syntax (AT&T). Assemble with `as --32`, link with `ld -m elf_i386`
# and the kernel linker script. The result is a Multiboot 1 kernel image that
# QEMU boots with `-kernel`.

.section .multiboot, \"a\"
.align 4
.long 0x1BADB002
.long 0x00000003
.long -(0x1BADB002 + 0x00000003)

.section .text
.globl _start
.code32
_start:
  cli
  mov $stack_top, %esp
  # Multiboot leaves the magic value in eax and the info pointer in ebx;
  # push them as main's first two arguments (magic at 8(%ebp), info at 12(%ebp)).
  push %ebx
  push %eax
  call main
.Lcantle_halt:
  cli
  hlt
  jmp .Lcantle_halt
"
        .to_string(),
    }
}

fn footer(target: Target) -> &'static str {
    match target {
        Target::X86_64Linux => "\n.section .note.GNU-stack,\"\",@progbits\n",
        Target::I686None => "\n.section .bss\n.align 16\nstack_bottom:\n  .skip 32768\nstack_top:\n",
    }
}

// ---------------------------------------------------------------------------
// constant evaluation
// ---------------------------------------------------------------------------

fn eval_consts(consts: &[ConstDecl]) -> Result<HashMap<String, ConstVal>, Error> {
    let mut map: HashMap<String, ConstVal> = HashMap::new();
    for c in consts {
        if map.contains_key(&c.name) {
            return Err(Error::new(format!("constant `{}` is defined more than once", c.name), c.pos));
        }
        let v = eval_const_expr(&c.expr, &map)?;
        if let Some(t) = &c.ty {
            let named = crate::parser::to_semantic(t);
            let ok = match (&v, &named) {
                (ConstVal::Int(_), crate::types::Type::Int)
                | (ConstVal::Int(_), crate::types::Type::I8)
                | (ConstVal::Int(_), crate::types::Type::I16)
                | (ConstVal::Int(_), crate::types::Type::I32)
                | (ConstVal::Int(_), crate::types::Type::I64)
                | (ConstVal::Int(_), crate::types::Type::U8)
                | (ConstVal::Int(_), crate::types::Type::U16)
                | (ConstVal::Int(_), crate::types::Type::U32)
                | (ConstVal::Int(_), crate::types::Type::U64)
                | (ConstVal::Int(_), crate::types::Type::Usize)
                | (ConstVal::Int(_), crate::types::Type::Isize)
                | (ConstVal::Int(_), crate::types::Type::Char) => true,
                (ConstVal::Bool(_), crate::types::Type::Bool) => true,
                (ConstVal::Float(_), crate::types::Type::Float) => true,
                (ConstVal::Str(_), crate::types::Type::String) => true,
                _ => false,
            };
            if !ok {
                return Err(Error::new(
                    format!("constant `{}` is declared {} but its value is {}", c.name, t.display(), const_name(&v)),
                    c.pos,
                ));
            }
        }
        map.insert(c.name.clone(), v);
    }
    Ok(map)
}

fn eval_const_expr(e: &Expr, env: &HashMap<String, ConstVal>) -> Result<ConstVal, Error> {
    let pos = e.pos();
    let int_of = |e: &Expr| -> Result<i64, Error> {
        match eval_const_expr(e, env)? {
            ConstVal::Int(v) => Ok(v),
            ConstVal::Bool(b) => Ok(i64::from(b)),
            ConstVal::Float(_) => Err(Error::new("a Float constant cannot be used in integer arithmetic", e.pos())),
            ConstVal::Str(_) => Err(Error::new("a string constant cannot be used in integer arithmetic", e.pos())),
        }
    };
    let float_of = |e: &Expr| -> Result<f64, Error> {
        match eval_const_expr(e, env)? {
            ConstVal::Float(v) => Ok(v),
            ConstVal::Int(v) => Ok(v as f64),
            _ => Err(Error::new("expected a numeric constant", e.pos())),
        }
    };
    match e {
        Expr::Int(v, _) => Ok(ConstVal::Int(*v)),
        Expr::Float(v, _) => Ok(ConstVal::Float(*v)),
        Expr::Bool(b, _) => Ok(ConstVal::Bool(*b)),
        Expr::Str(s, _) => Ok(ConstVal::Str(s.clone())),
        Expr::Var(n, p) => match env.get(n) {
            Some(v) => Ok(v.clone()),
            None => Err(Error::new(format!("unknown constant `{}` in a constant expression", n), *p)),
        },
        Expr::Unary(op, inner, _) => match op {
            UnOp::Addr | UnOp::Deref => {
                Err(Error::new("`&` and `*` cannot be used in a constant expression", pos))
            }
            UnOp::Neg => match eval_const_expr(inner, env)? {
                ConstVal::Float(v) => Ok(ConstVal::Float(-v)),
                ConstVal::Int(v) => Ok(ConstVal::Int(v.wrapping_neg())),
                ConstVal::Bool(b) => Ok(ConstVal::Int(-i64::from(b))),
                ConstVal::Str(_) => Err(Error::new("a string constant cannot be used in integer arithmetic", inner.pos())),
            },
            UnOp::Not => match eval_const_expr(inner, env)? {
                ConstVal::Bool(b) => Ok(ConstVal::Bool(!b)),
                ConstVal::Int(v) => Ok(ConstVal::Bool(v == 0)),
                _ => Err(Error::new("`!` cannot be applied to this constant", inner.pos())),
            },
            UnOp::BitNot => Ok(ConstVal::Int(!int_of(inner)?)),
        },
        Expr::Binary(op, l, r, _) => {
            // String concatenation and equality of constants.
            if let (Ok(ConstVal::Str(a)), Ok(ConstVal::Str(b))) = (eval_const_expr(l, env), eval_const_expr(r, env)) {
                match op {
                    BinOp::Add => {
                        let mut out = a;
                        out.extend_from_slice(&b);
                        return Ok(ConstVal::Str(out));
                    }
                    BinOp::Eq => return Ok(ConstVal::Bool(a == b)),
                    BinOp::Ne => return Ok(ConstVal::Bool(a != b)),
                    BinOp::Lt => return Ok(ConstVal::Bool(a < b)),
                    BinOp::Le => return Ok(ConstVal::Bool(a <= b)),
                    BinOp::Gt => return Ok(ConstVal::Bool(a > b)),
                    BinOp::Ge => return Ok(ConstVal::Bool(a >= b)),
                    _ => {}
                }
            }
            // Float arithmetic when either side is a Float.
            let lf = eval_const_expr(l, env)?;
            let rf = eval_const_expr(r, env)?;
            if matches!(lf, ConstVal::Float(_)) || matches!(rf, ConstVal::Float(_)) {
                let (a, b) = (float_of(l)?, float_of(r)?);
                return match op {
                    BinOp::Add => Ok(ConstVal::Float(a + b)),
                    BinOp::Sub => Ok(ConstVal::Float(a - b)),
                    BinOp::Mul => Ok(ConstVal::Float(a * b)),
                    BinOp::Div => {
                        if b == 0.0 {
                            Err(Error::new("division by zero in a constant expression", pos))
                        } else {
                            Ok(ConstVal::Float(a / b))
                        }
                    }
                    BinOp::Lt => Ok(ConstVal::Bool(a < b)),
                    BinOp::Le => Ok(ConstVal::Bool(a <= b)),
                    BinOp::Gt => Ok(ConstVal::Bool(a > b)),
                    BinOp::Ge => Ok(ConstVal::Bool(a >= b)),
                    BinOp::Eq => Ok(ConstVal::Bool(a == b)),
                    BinOp::Ne => Ok(ConstVal::Bool(a != b)),
                    _ => Err(Error::new("this operator is not supported on Float constants", pos)),
                };
            }
            if let (ConstVal::Bool(a), ConstVal::Bool(b)) = (&lf, &rf) {
                if matches!(op, BinOp::And | BinOp::Or | BinOp::Eq | BinOp::Ne) {
                    let v = match op {
                        BinOp::And => *a && *b,
                        BinOp::Or => *a || *b,
                        BinOp::Eq => a == b,
                        _ => a != b,
                    };
                    return Ok(ConstVal::Bool(v));
                }
            }
            let a = int_of(l)?;
            let b = int_of(r)?;
            let v = match op {
                BinOp::Add => a.wrapping_add(b),
                BinOp::Sub => a.wrapping_sub(b),
                BinOp::Mul => a.wrapping_mul(b),
                BinOp::Div => {
                    if b == 0 {
                        return Err(Error::new("division by zero in a constant expression", pos));
                    }
                    a.wrapping_div(b)
                }
                BinOp::Rem => {
                    if b == 0 {
                        return Err(Error::new("remainder by zero in a constant expression", pos));
                    }
                    a.wrapping_rem(b)
                }
                BinOp::BitAnd => a & b,
                BinOp::BitOr => a | b,
                BinOp::BitXor => a ^ b,
                BinOp::Shl => a.wrapping_shl((b & 63) as u32),
                BinOp::Shr => a.wrapping_shr((b & 63) as u32),
                BinOp::Eq => i64::from(a == b),
                BinOp::Ne => i64::from(a != b),
                BinOp::Lt => i64::from(a < b),
                BinOp::Le => i64::from(a <= b),
                BinOp::Gt => i64::from(a > b),
                BinOp::Ge => i64::from(a >= b),
                BinOp::And => i64::from(a != 0 && b != 0),
                BinOp::Or => i64::from(a != 0 || b != 0),
            };
            Ok(ConstVal::Int(v))
        }
        other => Err(Error::new(
            "this expression is not allowed in a constant; use literals, arithmetic and other constants",
            other.pos(),
        )),
    }
}

// @@SECTION2@@
// ---------------------------------------------------------------------------
// emitter: registers, slots and loads/stores
// ---------------------------------------------------------------------------

/// Per-function emission state plus program-wide tables.
struct Emitter {
    target: Target,
    /// Size of a machine word in bytes (8 on x86_64, 4 on i686).
    word: usize,
    table: TypeTable,
    funcs: HashMap<String, FnSig>,
    consts: HashMap<String, ConstVal>,
    globals: HashMap<String, GlobalInfo>,
    /// String literal pool, emitted in `.rodata` as `.LstrN`.
    strings: Vec<Vec<u8>>,
    /// Float literal pool (raw bit patterns), emitted in `.rodata` as `.LfltN`.
    floats: Vec<u64>,
    /// Finished functions.
    text: String,
    /// Assembly of the function currently being emitted.
    out: String,
    label: usize,
    scopes: Vec<HashMap<String, Var>>,
    frame: usize,
    ret_label: String,
    ret_ty: Type,
    sret_slot: Option<i64>,
    loops: Vec<(String, String)>,
    uses_concat: bool,
    uses_strcmp: bool,
    uses_bounds: bool,
}

impl Emitter {
    fn w64(&self) -> bool {
        self.target.is_64()
    }

    fn sfx(&self) -> &'static str {
        if self.w64() {
            "q"
        } else {
            "l"
        }
    }

    fn ax(&self) -> &'static str {
        if self.w64() {
            "%rax"
        } else {
            "%eax"
        }
    }
    fn cx(&self) -> &'static str {
        if self.w64() {
            "%rcx"
        } else {
            "%ecx"
        }
    }
    fn dx(&self) -> &'static str {
        if self.w64() {
            "%rdx"
        } else {
            "%edx"
        }
    }
    fn di(&self) -> &'static str {
        if self.w64() {
            "%rdi"
        } else {
            "%edi"
        }
    }
    fn si(&self) -> &'static str {
        if self.w64() {
            "%rsi"
        } else {
            "%esi"
        }
    }
    fn bx(&self) -> &'static str {
        if self.w64() {
            "%rbx"
        } else {
            "%ebx"
        }
    }
    /// Scratch register for indirect call targets.
    fn tmp(&self) -> &'static str {
        if self.w64() {
            "%r11"
        } else {
            "%ecx"
        }
    }
    fn bp(&self) -> &'static str {
        if self.w64() {
            "%rbp"
        } else {
            "%ebp"
        }
    }

    fn emit(&mut self, line: &str) {
        self.out.push_str("  ");
        self.out.push_str(line);
        self.out.push('\n');
    }

    fn label(&mut self, name: &str) {
        self.out.push_str(name);
        self.out.push_str(":\n");
    }

    fn new_label(&mut self, tag: &str) -> String {
        self.label += 1;
        format!(".L{}_{}", tag, self.label)
    }

    fn mov_imm(&mut self, v: i64) {
        if self.w64() {
            if v >= i32::MIN as i64 && v <= i32::MAX as i64 {
                self.emit(&format!("mov ${}, %rax", v));
            } else {
                self.emit(&format!("movabs ${}, %rax", v));
            }
        } else {
            self.emit(&format!("mov ${}, %eax", v as i32));
        }
    }

    fn load_sym(&mut self, label: &str) {
        if self.w64() {
            self.emit(&format!("lea {}(%rip), %rax", label));
        } else {
            self.emit(&format!("mov ${}, %eax", label));
        }
    }

    /// Allocates `n` bytes in the current frame and returns the offset of the
    /// first byte from `%rbp` (negative).
    fn alloc_temp(&mut self, n: usize) -> i64 {
        let size = align_up(n.max(1), self.word);
        self.frame += size;
        -(self.frame as i64)
    }

    /// Frame bytes reserved for a value of `ty`.
    fn slot_size(&self, ty: &Type) -> usize {
        if ty.is_by_ref() {
            align_up(self.table.size_of(ty).unwrap_or(1).max(1), self.word)
        } else {
            self.word
        }
    }

    /// Loads a value of `ty` from the address in `%rax` into `%rax`
    /// (by-reference types keep the address: it already is the value).
    fn load_from_addr(&mut self, ty: &Type) {
        let w64 = self.w64();
        let ax = self.ax();
        let line = match ty {
            Type::Bool | Type::U8 => {
                if w64 {
                    format!("movzbq (%rax), %rax")
                } else {
                    format!("movzbl (%eax), %eax")
                }
            }
            Type::I8 => {
                if w64 {
                    format!("movsbq (%rax), %rax")
                } else {
                    format!("movsbl (%eax), %eax")
                }
            }
            Type::U16 => {
                if w64 {
                    format!("movzwq (%rax), %rax")
                } else {
                    format!("movzwl (%eax), %eax")
                }
            }
            Type::I16 => {
                if w64 {
                    format!("movswq (%rax), %rax")
                } else {
                    format!("movswl (%eax), %eax")
                }
            }
            Type::U32 | Type::Char => format!("movl (%{}), %eax", if w64 { "rax" } else { "eax" }),
            Type::I32 => {
                if w64 {
                    format!("movslq (%rax), %rax")
                } else {
                    format!("movl (%eax), %eax")
                }
            }
            Type::Int | Type::I64 | Type::U64 | Type::Usize | Type::Isize | Type::String | Type::Ptr(_, _) | Type::Fn => {
                if w64 {
                    format!("movq (%rax), %rax")
                } else {
                    format!("movl (%eax), %eax")
                }
            }
            _ => return,
        };
        let _ = ax;
        self.emit(&line);
    }

    /// Stores `%rax` to the address in `%rcx` with the width of `ty`.
    fn store_to_addr(&mut self, ty: &Type) {
        let cx = self.cx();
        match ty {
            Type::Bool | Type::U8 | Type::I8 => self.emit(&format!("movb %al, ({})", cx)),
            Type::U16 | Type::I16 => self.emit(&format!("movw %ax, ({})", cx)),
            Type::U32 | Type::I32 | Type::Char => self.emit(&format!("movl %eax, ({})", cx)),
            _ => {
                if self.w64() {
                    self.emit("movq %rax, (%rcx)");
                } else {
                    self.emit("movl %eax, (%ecx)");
                }
            }
        }
    }

    /// Normalizes `%rax` so that a value of integer type `ty` is correctly
    /// sign- or zero-extended to a full word.
    fn norm(&mut self, ty: &Type) {
        let w64 = self.w64();
        match ty {
            Type::I8 => self.emit(if w64 { "movsbq %al, %rax" } else { "movsbl %al, %eax" }),
            Type::U8 => self.emit(if w64 { "movzbq %al, %rax" } else { "movzbl %al, %eax" }),
            Type::I16 => self.emit(if w64 { "movswq %ax, %rax" } else { "movswl %ax, %eax" }),
            Type::U16 => self.emit(if w64 { "movzwq %ax, %rax" } else { "movzwl %ax, %eax" }),
            Type::I32 => {
                if w64 {
                    self.emit("movslq %eax, %rax");
                }
            }
            Type::U32 | Type::Char => {
                if w64 {
                    self.emit("movl %eax, %eax");
                }
            }
            _ => {}
        }
    }

    /// Loads a scalar from the frame slot at `off(%rbp)` into `%rax`.
    fn load_slot(&mut self, off: i64, ty: &Type) {
        let (bp, w64) = (self.bp(), self.w64());
        match ty {
            Type::Bool | Type::U8 => {
                self.emit(&format!("{} {}({}), {}", if w64 { "movzbq" } else { "movzbl" }, off, bp, self.ax()))
            }
            Type::I8 => self.emit(&format!("{} {}({}), {}", if w64 { "movsbq" } else { "movsbl" }, off, bp, self.ax())),
            Type::U16 => self.emit(&format!("{} {}({}), {}", if w64 { "movzwq" } else { "movzwl" }, off, bp, self.ax())),
            Type::I16 => self.emit(&format!("{} {}({}), {}", if w64 { "movswq" } else { "movswl" }, off, bp, self.ax())),
            Type::U32 | Type::Char => self.emit(&format!("movl {}({}), %eax", off, bp)),
            Type::I32 => {
                if w64 {
                    self.emit(&format!("movslq {}({}), %rax", off, bp));
                } else {
                    self.emit(&format!("movl {}({}), %eax", off, bp));
                }
            }
            _ => self.emit(&format!("mov{} {}({}), {}", self.sfx(), off, bp, self.ax())),
        }
    }

    /// Stores `%rax` into the scalar frame slot at `off(%rbp)`.
    fn store_slot(&mut self, off: i64, ty: &Type) {
        let (bp, w64) = (self.bp(), self.w64());
        match ty {
            Type::Bool | Type::U8 | Type::I8 => self.emit(&format!("movb %al, {}({})", off, bp)),
            Type::U16 | Type::I16 => self.emit(&format!("movw %ax, {}({})", off, bp)),
            Type::U32 | Type::I32 | Type::Char => self.emit(&format!("movl %eax, {}({})", off, bp)),
            _ => {
                if w64 {
                    self.emit(&format!("movq %rax, {}({})", off, bp));
                } else {
                    self.emit(&format!("movl %eax, {}({})", off, bp));
                }
            }
        }
    }

    /// Copies `n` bytes from the address in `%rax` into `dst_off(%rbp)`.
    fn copy_from_rax(&mut self, dst_off: i64, n: usize) {
        if n == 0 {
            return;
        }
        self.emit(&format!("mov {}, {}", self.ax(), self.si()));
        self.emit(&format!("lea {}({}), {}", dst_off, self.bp(), self.di()));
        self.emit(&format!("mov ${}, %ecx", n));
        self.emit("rep movsb");
    }

    /// Zeroes `n` bytes at `off(%rbp)`.
    fn zero_slot(&mut self, off: i64, n: usize) {
        if n == 0 {
            return;
        }
        self.emit("xor %eax, %eax");
        self.emit(&format!("lea {}({}), {}", off, self.bp(), self.di()));
        self.emit(&format!("mov ${}, %ecx", n));
        self.emit("rep stosb");
    }

    fn resolve(&self, t: &crate::parser::Type, pos: Pos) -> Result<Type, Error> {
        resolve_ty(&self.table, t, pos)
    }

    /// Emits the static storage of one global.
    fn emit_global(&mut self, info: &GlobalInfo, data: &mut String, bss: &mut String) -> Result<(), Error> {
        let align = self.table.align_of(&info.ty).unwrap_or(self.word).max(1);
        let size = self.table.size_of(&info.ty).unwrap_or(self.word).max(1);
        let label = &info.label;
        match (&info.value, &info.ty) {
            (None, _) => {
                bss.push_str(&format!(".align {}\n{}:\n  .skip {}\n", align, label, size));
            }
            (Some(ConstVal::Int(0)), ty) if ty.is_int() || *ty == Type::Bool => {
                bss.push_str(&format!(".align {}\n{}:\n  .skip {}\n", align, label, size));
            }
            (Some(ConstVal::Int(v)), ty) => {
                let dir = match ty {
                    Type::I8 | Type::U8 | Type::Bool => "byte",
                    Type::I16 | Type::U16 => "word",
                    Type::I32 | Type::U32 | Type::Char => "long",
                    _ => {
                        if self.w64() {
                            "quad"
                        } else {
                            "long"
                        }
                    }
                };
                data.push_str(&format!(".align {}\n{}:\n  .{} {}\n", align, label, dir, v));
            }
            (Some(ConstVal::Bool(b)), _) => {
                data.push_str(&format!(".align {}\n{}:\n  .byte {}\n", align, label, i64::from(*b)));
            }
            (Some(ConstVal::Float(f)), _) => {
                data.push_str(&format!(".align 8\n{}:\n  .quad {}\n", label, f.to_bits()));
            }
            (Some(ConstVal::Str(bytes)), _) => {
                let idx = intern(&mut self.strings, bytes);
                if self.w64() {
                    data.push_str(&format!(".align {}\n{}:\n  .quad .Lstr{}\n", align, label, idx));
                } else {
                    data.push_str(&format!(".align {}\n{}:\n  .long .Lstr{}\n", align, label, idx));
                }
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // functions and statements
    // -----------------------------------------------------------------------

    fn function(&mut self, f: &Func) -> Result<(), Error> {
        let sig = self.funcs[&f.name].clone();
        self.scopes.clear();
        self.loops.clear();
        self.frame = 0;
        self.ret_label = format!(".Lret_{}", f.name);
        self.ret_ty = sig.ret.clone();
        self.sret_slot = None;
        self.out = String::new();
        self.scopes.push(HashMap::new());
        let mut param_slots: Vec<(i64, Type)> = Vec::new();
        for (i, p) in f.params.iter().enumerate() {
            if p.starts_with("__") || self.scopes[0].contains_key(p) {
                return Err(Error::new(
                    format!("parameter name `{}` is not usable in a native build", p),
                    f.pos,
                ));
            }
            let ty = sig.params[i].clone();
            let off = self.alloc_temp(self.slot_size(&ty));
            let pm = sig.param_mut.get(i).copied().unwrap_or(false);
            self.scopes[0].insert(p.clone(), Var { ty: ty.clone(), off, mutable: pm, indirect: false });
            param_slots.push((off, ty));
        }
        let has_sret = self.ret_ty.is_by_ref();
        if has_sret {
            let off = self.alloc_temp(self.word);
            self.sret_slot = Some(off);
        }
        let body_ty = self.block(&f.body, Some(self.ret_ty.clone()))?;
        let rty = self.ret_ty.clone();
        if body_ty != Type::Never {
            if rty == Type::Unit {
                // A function without a return type ignores a trailing value:
                // the expression is evaluated for its effects and discarded.
            } else if rty.is_by_ref() {
                check_assign(&rty, &body_ty, f.pos)?;
                let n = self.table.size_of(&rty).unwrap_or(1);
                let sret = self.sret_slot.unwrap();
                self.emit(&format!("mov {}, {}", self.ax(), self.si()));
                self.emit(&format!("mov{} {}(%rbp), {}", self.sfx(), sret, self.di()));
                self.emit(&format!("mov ${}, %ecx", n));
                self.emit("rep movsb");
                self.emit(&format!("mov{} {}(%rbp), {}", self.sfx(), sret, self.ax()));
            } else if body_ty == Type::Unit {
                self.mov_imm(0);
            } else {
                check_assign(&rty, &body_ty, f.pos)?;
            }
        }
        let frame = align_up(self.frame, 16);
        let body = std::mem::take(&mut self.out);
        let mut asm = String::new();
        asm.push_str(&format!("\n// fn {}({})\n{}:\n", f.name, f.params.join(", "), f.name));
        asm.push_str("  push %rbp\n  mov %rsp, %rbp\n");
        if frame > 0 {
            asm.push_str(&format!("  sub ${}, %rsp\n", frame));
        }
        // A function returning a struct or enum by value receives a hidden
        // pointer to the caller's result slot as its first stack argument.
        if has_sret {
            let sret = self.sret_slot.unwrap();
            let (ax, sfx) = (self.ax(), self.sfx());
            asm.push_str(&format!("  mov{} {}(%rbp), {}\n", sfx, self.word * 2, ax));
            asm.push_str(&format!("  mov{} {}, {}(%rbp)\n", sfx, ax, sret));
        }
        // Copy parameters from the caller's argument area into the frame.
        let mut src = self.word * 2 + if has_sret { self.word } else { 0 };
        for (off, ty) in &param_slots {
            if ty.is_by_ref() {
                let n = self.table.size_of(ty).unwrap_or(1);
                let (si, di) = (self.si(), self.di());
                asm.push_str(&format!(
                    "  lea {}(%rbp), {}\n  lea {}(%rbp), {}\n  mov ${}, %ecx\n  rep movsb\n",
                    src, si, off, di, n
                ));
            } else {
                asm.push_str(&format!("  mov{} {}(%rbp), {}\n", self.sfx(), src, self.ax()));
                asm.push_str(&format!("  mov{} {}, {}(%rbp)\n", self.sfx(), self.ax(), off));
            }
            src += align_up(self.slot_size(ty), self.word);
        }
        asm.push_str(&body);
        asm.push_str(&format!("{}:\n  mov %rbp, %rsp\n  pop %rbp\n  ret\n", self.ret_label));
        self.text.push_str(&asm);
        Ok(())
    }

    fn block(&mut self, b: &Block, want: Option<Type>) -> Result<Type, Error> {
        self.scopes.push(HashMap::new());
        for s in &b.stmts {
            self.stmt(s)?;
        }
        let ty = match &b.tail {
            Some(e) => self.expr(e, want.as_ref())?,
            None => {
                if block_diverges(b) {
                    Type::Never
                } else {
                    Type::Unit
                }
            }
        };
        self.scopes.pop();
        Ok(ty)
    }

    fn lookup(&self, name: &str) -> Option<Var> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(v.clone());
            }
        }
        None
    }

    fn stmt(&mut self, s: &Stmt) -> Result<(), Error> {
        match s {
            Stmt::Let { name, mutable, ty, init, pos } => {
                if name.starts_with("__") {
                    return Err(Error::new(
                        format!("variable name `{}` is reserved: names starting with `__` are for intrinsics", name),
                        *pos,
                    ));
                }
                if self.scopes.last().map(|sc| sc.contains_key(name)).unwrap_or(false) {
                    return Err(Error::new(format!("`{}` is already declared in this scope", name), *pos));
                }
                let declared = match ty {
                    Some(t) => Some(self.resolve(t, *pos)?),
                    None => None,
                };
                let (vty, has_value) = match (init, &declared) {
                    (Some(e), Some(d)) => {
                        let t = self.expr(e, Some(d))?;
                        check_assign(d, &t, e.pos())?;
                        (d.clone(), true)
                    }
                    (Some(e), None) => {
                        let t = self.expr(e, None)?;
                        if t == Type::Unit || t == Type::Never {
                            return Err(Error::new(
                                "this expression has no value to bind; give the variable an explicit type and initializer",
                                e.pos(),
                            ));
                        }
                        (t, true)
                    }
                    (None, Some(d)) => (d.clone(), false),
                    (None, None) => (Type::Int, false),
                };
                let off = self.alloc_temp(self.slot_size(&vty));
                if has_value {
                    if vty.is_by_ref() {
                        let n = self.table.size_of(&vty).unwrap_or(1);
                        self.copy_from_rax(off, n);
                    } else {
                        self.store_slot(off, &vty);
                    }
                } else if vty.is_by_ref() {
                    let n = self.table.size_of(&vty).unwrap_or(1);
                    self.zero_slot(off, n);
                } else {
                    self.emit("xor %eax, %eax");
                    self.store_slot(off, &vty);
                }
                if let Some(sc) = self.scopes.last_mut() {
                    sc.insert(name.clone(), Var { ty: vty, off, mutable: *mutable, indirect: false });
                }
            }
            Stmt::Assign { target, op, value, .. } => {
                let place = self.addr_of(target)?;
                let (ty, mutable, name) = place_info(&place);
                if !mutable {
                    let msg = if name.is_empty() {
                        "cannot assign to this expression: it is read-only (bind it with `var`, or write through a pointer)".to_string()
                    } else {
                        format!("cannot assign to immutable binding `{}` (declare it with `var`)", name)
                    };
                    return Err(Error::new(msg, target.pos()));
                }
                if *op == AssignOp::Set {
                    let vt = self.expr(value, Some(&ty))?;
                    check_assign(&ty, &vt, value.pos())?;
                    self.store_to_place(&place, &ty)?;
                } else {
                    let bop = assign_binop(*op);
                    self.load_from_place(&place)?;
                    let lhs_t = self.alloc_temp(self.slot_size(&ty));
                    if ty.is_by_ref() {
                        let n = self.table.size_of(&ty).unwrap_or(1);
                        self.copy_from_rax(lhs_t, n);
                    } else {
                        self.store_slot(lhs_t, &ty);
                    }
                    let rt = self.expr(value, Some(&ty))?;
                    check_assign(&ty, &rt, value.pos())?;
                    self.binop_with_lhs(bop, &ty, lhs_t, value.pos())?;
                    self.store_to_place(&place, &ty)?;
                }
            }
            Stmt::While { cond, body, .. } => {
                let lcond = self.new_label("while");
                let lend = self.new_label("wend");
                self.label(&lcond);
                let ct = self.expr(cond, Some(&Type::Bool))?;
                if ct != Type::Bool {
                    return Err(Error::new(
                        format!("`while` needs a Bool condition, found {}", ct.display()),
                        cond.pos(),
                    ));
                }
                self.emit("test %rax, %rax");
                self.emit(&format!("jz {}", lend));
                self.loops.push((lcond.clone(), lend.clone()));
                self.block(body, None)?;
                self.loops.pop();
                self.emit(&format!("jmp {}", lcond));
                self.label(&lend);
            }
            Stmt::Loop { body, .. } => {
                let ltop = self.new_label("loop");
                let lend = self.new_label("lend");
                self.label(&ltop);
                self.loops.push((ltop.clone(), lend.clone()));
                self.block(body, None)?;
                self.loops.pop();
                self.emit(&format!("jmp {}", ltop));
                self.label(&lend);
            }
            Stmt::For { name, iter, body, pos } => self.for_stmt(name, iter, body, *pos)?,
            Stmt::Break(pos) => match self.loops.last() {
                Some((_, b)) => {
                    let b = b.clone();
                    self.emit(&format!("jmp {}", b));
                }
                None => return Err(Error::new("`break` outside of a loop", *pos)),
            },
            Stmt::Continue(pos) => match self.loops.last() {
                Some((c, _)) => {
                    let c = c.clone();
                    self.emit(&format!("jmp {}", c));
                }
                None => return Err(Error::new("`continue` outside of a loop", *pos)),
            },
            Stmt::Return(value, pos) => self.return_stmt(value.as_ref(), *pos)?,
            Stmt::Expr(e) => {
                self.expr(e, None)?;
            }
        }
        Ok(())
    }

    fn return_stmt(&mut self, value: Option<&Expr>, pos: Pos) -> Result<(), Error> {
        let rty = self.ret_ty.clone();
        if rty == Type::Unit {
            if let Some(v) = value {
                let vt = self.expr(v, None)?;
                if vt != Type::Unit && vt != Type::Never {
                    return Err(Error::new(
                        format!("this function returns () and cannot return a value of type {}", vt.display()),
                        pos,
                    ));
                }
            }
        } else if rty.is_by_ref() {
            let v = match value {
                Some(v) => v,
                None => {
                    return Err(Error::new(format!("`return` needs a value of type {}", rty.display()), pos))
                }
            };
            let vt = self.expr(v, Some(&rty))?;
            check_assign(&rty, &vt, v.pos())?;
            let n = self.table.size_of(&rty).unwrap_or(1);
            let sret = self.sret_slot.unwrap();
            self.emit(&format!("mov {}, {}", self.ax(), self.si()));
            self.emit(&format!("mov{} {}(%rbp), {}", self.sfx(), sret, self.di()));
            self.emit(&format!("mov ${}, %ecx", n));
            self.emit("rep movsb");
            self.emit(&format!("mov{} {}(%rbp), {}", self.sfx(), sret, self.ax()));
        } else {
            match value {
                Some(v) => {
                    let vt = self.expr(v, Some(&rty))?;
                    check_assign(&rty, &vt, v.pos())?;
                }
                None => {
                    if rty != Type::Int {
                        return Err(Error::new(format!("`return` needs a value of type {}", rty.display()), pos));
                    }
                    self.mov_imm(0);
                }
            }
        }
        let r = self.ret_label.clone();
        self.emit(&format!("jmp {}", r));
        Ok(())
    }

    fn for_stmt(&mut self, name: &str, iter: &ForIter, body: &Block, pos: Pos) -> Result<(), Error> {
        if name.starts_with("__") {
            return Err(Error::new(
                format!("variable name `{}` is reserved: names starting with `__` are for intrinsics", name),
                pos,
            ));
        }
        match iter {
            ForIter::Range { start, end, inclusive } => {
                let st = self.expr(start, Some(&Type::Int))?;
                if !st.is_int() {
                    return Err(Error::new(
                        format!("a range needs integer bounds, found {}", st.display()),
                        start.pos(),
                    ));
                }
                let i_t = self.alloc_temp(self.word);
                self.store_slot(i_t, &Type::Int);
                let et = self.expr(end, Some(&Type::Int))?;
                if !et.is_int() {
                    return Err(Error::new(
                        format!("a range needs integer bounds, found {}", et.display()),
                        end.pos(),
                    ));
                }
                let end_t = self.alloc_temp(self.word);
                self.store_slot(end_t, &Type::Int);
                let lcond = self.new_label("for");
                let lcont = self.new_label("fcont");
                let lend = self.new_label("fend");
                self.label(&lcond);
                self.load_slot(i_t, &Type::Int);
                self.emit(&format!("cmp {}({}), {}", end_t, self.bp(), self.ax()));
                self.emit(&format!("{} {}", if *inclusive { "jg" } else { "jge" }, lend));
                self.scopes.push(HashMap::new());
                self.scopes.last_mut().unwrap().insert(
                    name.to_string(),
                    Var { ty: Type::Int, off: i_t, mutable: false, indirect: false },
                );
                self.loops.push((lcont.clone(), lend.clone()));
                self.block(body, None)?;
                self.loops.pop();
                self.scopes.pop();
                self.label(&lcont);
                self.emit(&format!("inc{} {}({})", self.sfx(), i_t, self.bp()));
                self.emit(&format!("jmp {}", lcond));
                self.label(&lend);
                Ok(())
            }
            ForIter::Value(e) => {
                let ty = self.expr(e, None)?;
                let (elem, count): (Type, Option<usize>) = match &ty {
                    Type::Array(elem, n) => ((**elem).clone(), Some(*n)),
                    Type::String => (Type::U8, None),
                    other => {
                        return Err(Error::new(
                            format!(
                                "`for` can iterate over a range (`0..<n`), an array or a String, not {}",
                                other.display()
                            ),
                            e.pos(),
                        ))
                    }
                };
                // Copy the sequence into a frame slot so the loop is stable.
                let seq_t = if ty.is_by_ref() {
                    let n = self.table.size_of(&ty).unwrap_or(1);
                    let t = self.alloc_temp(n);
                    self.copy_from_rax(t, n);
                    t
                } else {
                    let t = self.alloc_temp(self.word);
                    self.store_slot(t, &Type::String);
                    t
                };
                let esz = self.table.size_of(&elem).unwrap_or(1).max(1);
                let i_t = self.alloc_temp(self.word);
                self.emit(&format!("mov{} $0, {}({})", self.sfx(), i_t, self.bp()));
                let len_t = self.alloc_temp(self.word);
                match count {
                    Some(n) => self.emit(&format!("mov{} ${}, {}({})", self.sfx(), n, len_t, self.bp())),
                    None => {
                        // strlen of the String stored in seq_t
                        self.emit(&format!("mov{} {}({}), {}", self.sfx(), seq_t, self.bp(), self.ax()));
                        self.emit("xor %ecx, %ecx");
                        let lp = self.new_label("slen");
                        let done = self.new_label("slend");
                        self.label(&lp);
                        self.emit("cmpb $0, (%rax)");
                        self.emit(&format!("je {}", done));
                        self.emit("inc %rax");
                        self.emit("inc %ecx");
                        self.emit(&format!("jmp {}", lp));
                        self.label(&done);
                        self.emit(&format!("mov{} %rcx, {}({})", self.sfx(), len_t, self.bp()));
                    }
                }
                let lcond = self.new_label("for");
                let lcont = self.new_label("fcont");
                let lend = self.new_label("fend");
                self.label(&lcond);
                self.load_slot(i_t, &Type::Usize);
                self.emit(&format!("cmp {}({}), {}", len_t, self.bp(), self.ax()));
                self.emit(&format!("jae {}", lend));
                // Element address -> %rax, saved in addr_t for the loop variable.
                self.load_slot(i_t, &Type::Usize);
                if esz != 1 {
                    self.emit(&format!("imul ${}, %rax, %rax", esz));
                }
                self.emit(&format!("lea {}({}), %rcx", seq_t, self.bp()));
                self.emit("add %rcx, %rax");
                let addr_t = self.alloc_temp(self.word);
                self.emit(&format!("mov{} %rax, {}({})", self.sfx(), addr_t, self.bp()));
                self.scopes.push(HashMap::new());
                self.scopes.last_mut().unwrap().insert(
                    name.to_string(),
                    Var { ty: elem.clone(), off: addr_t, mutable: false, indirect: true },
                );
                self.loops.push((lcont.clone(), lend.clone()));
                self.block(body, None)?;
                self.loops.pop();
                self.scopes.pop();
                self.label(&lcont);
                self.emit(&format!("inc{} {}({})", self.sfx(), i_t, self.bp()));
                self.emit(&format!("jmp {}", lcond));
                self.label(&lend);
                Ok(())
            }
        }
    }
}

/// True when the last statement of a block never falls through.
fn block_diverges(b: &Block) -> bool {
    if b.tail.is_some() {
        return false;
    }
    matches!(b.stmts.last(), Some(Stmt::Return(..)) | Some(Stmt::Break(_)) | Some(Stmt::Continue(_)))
}

fn assign_binop(op: AssignOp) -> BinOp {
    match op {
        AssignOp::Add => BinOp::Add,
        AssignOp::Sub => BinOp::Sub,
        AssignOp::Mul => BinOp::Mul,
        AssignOp::Div => BinOp::Div,
        AssignOp::Rem => BinOp::Rem,
        AssignOp::BitAnd => BinOp::BitAnd,
        AssignOp::BitOr => BinOp::BitOr,
        AssignOp::BitXor => BinOp::BitXor,
        AssignOp::Shl => BinOp::Shl,
        AssignOp::Shr => BinOp::Shr,
        AssignOp::Set => BinOp::Add,
    }
}

/// Type-checks that a value of type `got` can initialize / be assigned to a
/// place of type `expected`.
fn check_assign(expected: &Type, got: &Type, pos: Pos) -> Result<(), Error> {
    if expected == got || *got == Type::Never {
        return Ok(());
    }
    if matches!(expected, Type::Int | Type::Isize | Type::Usize) && got.is_int() {
        return Ok(());
    }
    if matches!(got, Type::Int | Type::Isize) && expected.is_int() {
        // `Int` and `isize` are the same word.
        return Ok(());
    }
    Err(Error::new(format!("expected {}, found {}", expected.display(), got.display()), pos))
}

fn place_info(p: &Place) -> (Type, bool, String) {
    match p {
        Place::Local { ty, mutable, name, .. } => (ty.clone(), *mutable, name.clone()),
        Place::Global { ty, mutable, .. } => (ty.clone(), *mutable, String::new()),
        Place::Dyn { ty, mutable, .. } => (ty.clone(), *mutable, String::new()),
    }
}

// ---------------------------------------------------------------------------
// places: assignable storage
// ---------------------------------------------------------------------------

impl Emitter {
    /// Loads the word at `off(%rbp)` into `%rax`.
    fn load_word(&mut self, off: i64) {
        self.emit(&format!("mov{} {}({}), {}", self.sfx(), off, self.bp(), self.ax()));
    }

    /// Stores `%rax` into the word at `off(%rbp)`.
    fn store_word(&mut self, off: i64) {
        self.emit(&format!("mov{} {}, {}({})", self.sfx(), self.ax(), off, self.bp()));
    }

    /// Stores the value in `%rax` (or the bytes it points at, for by-reference
    /// types) into the frame slot at `off(%rbp)`.
    fn store_value(&mut self, off: i64, ty: &Type) {
        if ty.is_by_ref() {
            let n = self.table.size_of(ty).unwrap_or(1);
            self.copy_from_rax(off, n);
        } else {
            self.store_slot(off, ty);
        }
    }

    /// Loads the value stored at `off(%rbp)` (a slot of type `ty`) into `%rax`.
    fn load_value(&mut self, off: i64, ty: &Type) {
        if ty.is_by_ref() {
            self.emit(&format!("lea {}({}), {}", off, self.bp(), self.ax()));
        } else {
            self.load_slot(off, ty);
        }
    }

    /// Emits `cmp $v, %rax` (or the 32-bit form).
    fn cmp_imm(&mut self, v: i64) {
        if self.w64() {
            if v >= i32::MIN as i64 && v <= i32::MAX as i64 {
                self.emit(&format!("cmp ${}, %rax", v));
            } else {
                self.emit(&format!("movabs ${}, %rcx", v));
                self.emit("cmp %rcx, %rax");
            }
        } else {
            self.emit(&format!("cmp ${}, %eax", v as i32));
        }
    }

    /// True for the integer types that occupy one full machine word.
    fn is_full_word(&self, ty: &Type) -> bool {
        match ty {
            Type::Int | Type::I64 | Type::U64 | Type::Usize | Type::Isize | Type::String | Type::Ptr(_, _) | Type::Fn => {
                self.w64() || !matches!(ty, Type::I64 | Type::U64)
            }
            _ => false,
        }
    }

    /// True when the storage a variable, field or element expression refers
    /// to may be written: a `var` binding, a global, or anything reached
    /// through a pointer. `let` bindings and their fields and elements are
    /// read-only.
    fn root_mutable(&self, e: &Expr) -> bool {
        match e {
            Expr::Var(name, _) => match self.lookup(name) {
                Some(v) => v.indirect || v.mutable,
                None => true,
            },
            Expr::Field { base, .. } | Expr::Index { base, .. } => self.root_mutable(base),
            _ => true,
        }
    }
    /// Computes the address of an assignable expression into `%rax` and
    /// describes the storage.
    fn addr_of(&mut self, e: &Expr) -> Result<Place, Error> {
        match e {
            Expr::Var(name, pos) => {
                if let Some(v) = self.lookup(name) {
                    if v.indirect {
                        return Ok(Place::Dyn { off: v.off, ty: v.ty, mutable: true });
                    }
                    return Ok(Place::Local { off: v.off, ty: v.ty, mutable: v.mutable, name: name.clone() });
                }
                if let Some(g) = self.globals.get(name) {
                    return Ok(Place::Global { label: g.label.clone(), ty: g.ty.clone(), mutable: true });
                }
                if self.consts.contains_key(name) {
                    return Err(Error::new(format!("cannot assign to constant `{}`", name), *pos));
                }
                Err(Error::new(format!("unknown variable `{}`", name), *pos))
            }
            Expr::Field { base, name, pos } => {
                let bt = self.expr(base, None)?;
                let sname = match &bt {
                    Type::Struct(n) => n.clone(),
                    Type::Enum(_) => {
                        return Err(Error::new(
                            "an enum value has no fields: read its payload with `match`",
                            *pos,
                        ))
                    }
                    Type::Ptr(inner, _) => match &**inner {
                        Type::Struct(n) => n.clone(),
                        other => {
                            return Err(Error::new(format!("type {} has no fields", other.display()), *pos))
                        }
                    },
                    other => return Err(Error::new(format!("type {} has no fields", other.display()), *pos)),
                };
                let info = &self.table.structs[&sname];
                let f = match info.fields.iter().find(|f| f.name == *name) {
                    Some(f) => f.clone(),
                    None => {
                        return Err(Error::new(format!("struct `{}` has no field `{}`", sname, name), *pos))
                    }
                };
                if f.offset != 0 {
                    self.emit(&format!("add ${}, {}", f.offset, self.ax()));
                }
                let slot = self.alloc_temp(self.word);
                self.store_word(slot);
                // Writing through a pointer is always allowed; a field of a
                // plain value is writable only when the binding is `var`.
                let mutable = matches!(bt, Type::Ptr(_, _)) || self.root_mutable(base);
                Ok(Place::Dyn { off: slot, ty: f.ty, mutable })
            }
            Expr::Index { base, index, pos } => {
                let bt = self.expr(base, None)?;
                let base_slot = self.alloc_temp(self.word);
                self.store_word(base_slot);
                let it = self.expr(index, None)?;
                if !it.is_int() {
                    return Err(Error::new(
                        format!("an index must be an integer, found {}", it.display()),
                        index.pos(),
                    ));
                }
                let addr = self.alloc_temp(self.word);
                match &bt {
                    Type::Array(elem, n) => {
                        let elem = (**elem).clone();
                        let esz = self.table.size_of(&elem).unwrap_or(1).max(1);
                        match eval_const_expr(index, &self.consts) {
                            Ok(ConstVal::Int(k)) => {
                                if k < 0 || (k as usize) >= *n {
                                    return Err(Error::new(
                                        format!(
                                            "index {} is out of bounds for an array of length {}",
                                            k, n
                                        ),
                                        *pos,
                                    ));
                                }
                                self.mov_imm((k as usize * esz) as i64);
                                self.emit(&format!("add {}({}), {}", base_slot, self.bp(), self.ax()));
                            }
                            _ => {
                                self.uses_bounds = true;
                                self.emit(&format!("cmp ${}, {}", n, self.ax()));
                                self.emit("jae .Lpanic_bounds");
                                if esz != 1 {
                                    self.emit(&format!("imul ${}, {}, {}", esz, self.ax(), self.ax()));
                                }
                                self.emit(&format!("add {}({}), {}", base_slot, self.bp(), self.ax()));
                            }
                        }
                        self.store_word(addr);
                        let mutable = self.root_mutable(base);
                        Ok(Place::Dyn { off: addr, ty: elem, mutable })
                    }
                    Type::String => {
                        self.uses_bounds = true;
                        let idx_slot = self.alloc_temp(self.word);
                        self.store_word(idx_slot);
                        self.emit(&format!("mov{} {}({}), {}", self.sfx(), base_slot, self.bp(), self.ax()));
                        self.emit("xor %ecx, %ecx");
                        let lp = self.new_label("slen");
                        let done = self.new_label("slend");
                        self.label(&lp);
                        self.emit(&format!("cmpb $0, ({})", self.ax()));
                        self.emit(&format!("je {}", done));
                        self.emit(&format!("inc {}", self.ax()));
                        self.emit("inc %ecx");
                        self.emit(&format!("jmp {}", lp));
                        self.label(&done);
                        self.load_word(idx_slot);
                        self.emit(&format!("cmp {}, {}", self.cx(), self.ax()));
                        self.emit("jae .Lpanic_bounds");
                        self.emit(&format!("add {}({}), {}", base_slot, self.bp(), self.ax()));
                        self.store_word(addr);
                        Ok(Place::Dyn { off: addr, ty: Type::U8, mutable: false })
                    }
                    Type::Ptr(inner, _) => {
                        // `*[T; N]` is indexed like the array it points to, with
                        // the same bounds check; `*T` is unchecked pointer
                        // arithmetic on `T`.
                        let (elem, bound) = match &**inner {
                            Type::Array(e, n) => ((**e).clone(), Some(*n)),
                            other => (other.clone(), None),
                        };
                        let esz = self.table.size_of(&elem).unwrap_or(1).max(1);
                        if let Some(n) = bound {
                            match eval_const_expr(index, &self.consts) {
                                Ok(ConstVal::Int(k)) if k >= 0 && (k as usize) < n => {
                                    self.mov_imm((k as usize * esz) as i64);
                                }
                                Ok(ConstVal::Int(k)) => {
                                    return Err(Error::new(
                                        format!(
                                            "index {} is out of bounds for an array of length {}",
                                            k, n
                                        ),
                                        *pos,
                                    ));
                                }
                                _ => {
                                    self.uses_bounds = true;
                                    self.emit(&format!("cmp ${}, {}", n, self.ax()));
                                    self.emit("jae .Lpanic_bounds");
                                    if esz != 1 {
                                        self.emit(&format!("imul ${}, {}, {}", esz, self.ax(), self.ax()));
                                    }
                                }
                            }
                        } else if esz != 1 {
                            self.emit(&format!("imul ${}, {}, {}", esz, self.ax(), self.ax()));
                        }
                        self.emit(&format!("add {}({}), {}", base_slot, self.bp(), self.ax()));
                        self.store_word(addr);
                        Ok(Place::Dyn { off: addr, ty: elem, mutable: true })
                    }
                    other => Err(Error::new(
                        format!("values of type {} cannot be indexed", other.display()),
                        *pos,
                    )),
                }
            }
            Expr::Unary(UnOp::Deref, inner, pos) => {
                let t = self.expr(inner, None)?;
                match t {
                    Type::Ptr(inner_ty, _) => {
                        let slot = self.alloc_temp(self.word);
                        self.store_word(slot);
                        Ok(Place::Dyn { off: slot, ty: *inner_ty, mutable: true })
                    }
                    other => Err(Error::new(
                        format!("cannot dereference a value of type {}: it is not a pointer", other.display()),
                        *pos,
                    )),
                }
            }
            other => Err(Error::new(
                "cannot assign to this expression: expected a variable, field, array element or `*pointer`",
                other.pos(),
            )),
        }
    }

    /// Puts the address described by `p` into `%rax`.
    fn addr_to_rax(&mut self, p: &Place) {
        match p {
            Place::Local { off, .. } => {
                self.emit(&format!("lea {}({}), {}", off, self.bp(), self.ax()));
            }
            Place::Global { label, .. } => {
                if self.w64() {
                    self.emit(&format!("lea {}(%rip), %rax", label));
                } else {
                    self.emit(&format!("mov ${}, %eax", label));
                }
            }
            Place::Dyn { off, .. } => {
                self.load_word(*off);
            }
        }
    }

    /// Loads the value described by `p` into `%rax`.
    fn load_from_place(&mut self, p: &Place) -> Result<(), Error> {
        match p {
            Place::Local { off, ty, .. } => {
                self.load_value(*off, ty);
            }
            Place::Global { label, ty, .. } => {
                if ty.is_by_ref() {
                    if self.w64() {
                        self.emit(&format!("lea {}(%rip), %rax", label));
                    } else {
                        self.emit(&format!("mov ${}, %eax", label));
                    }
                } else if self.is_full_word(ty) {
                    if self.w64() {
                        self.emit(&format!("movq {}(%rip), %rax", label));
                    } else {
                        self.emit(&format!("movl {}, %eax", label));
                    }
                } else {
                    self.load_sym(label);
                    self.load_from_addr(ty);
                }
            }
            Place::Dyn { off, ty, .. } => {
                self.load_word(*off);
                if !ty.is_by_ref() {
                    self.load_from_addr(ty);
                }
            }
        }
        Ok(())
    }

    /// Stores `%rax` into the storage described by `p`.
    fn store_to_place(&mut self, p: &Place, ty: &Type) -> Result<(), Error> {
        match p {
            Place::Local { off, .. } => {
                self.store_value(*off, ty);
            }
            Place::Global { label, .. } => {
                if ty.is_by_ref() {
                    let n = self.table.size_of(ty).unwrap_or(1);
                    self.emit(&format!("mov {}, {}", self.ax(), self.si()));
                    if self.w64() {
                        self.emit(&format!("lea {}(%rip), %rdi", label));
                    } else {
                        self.emit(&format!("mov ${}, %edi", label));
                    }
                    self.emit(&format!("mov ${}, %ecx", n));
                    self.emit("rep movsb");
                } else if self.is_full_word(ty) {
                    if self.w64() {
                        self.emit(&format!("movq %rax, {}(%rip)", label));
                    } else {
                        self.emit(&format!("movl %eax, {}", label));
                    }
                } else {
                    if self.w64() {
                        self.emit(&format!("lea {}(%rip), %rcx", label));
                    } else {
                        self.emit(&format!("mov ${}, %ecx", label));
                    }
                    self.store_to_addr(ty);
                }
            }
            Place::Dyn { off, ty: pty, .. } => {
                if pty.is_by_ref() {
                    let n = self.table.size_of(pty).unwrap_or(1);
                    self.emit(&format!("mov {}, {}", self.ax(), self.si()));
                    self.emit(&format!("mov{} {}({}), {}", self.sfx(), off, self.bp(), self.di()));
                    self.emit(&format!("mov ${}, %ecx", n));
                    self.emit("rep movsb");
                } else {
                    self.emit(&format!("mov{} {}({}), {}", self.sfx(), off, self.bp(), self.cx()));
                    self.store_to_addr(pty);
                }
            }
        }
        Ok(())
    }

    /// Stores the value in `%rax` as the array element at `off(%rbp)`.
    fn store_elem(&mut self, off: i64, ty: &Type) {
        if ty.is_by_ref() {
            let n = self.table.size_of(ty).unwrap_or(1);
            self.copy_from_rax(off, n);
        } else {
            self.emit(&format!("lea {}({}), {}", off, self.bp(), self.cx()));
            self.store_to_addr(ty);
        }
    }
}

/// Unifies the result types of two branches of `if` or two arms of `match`.
fn unify(a: &Type, b: &Type, pos: Pos, what: &str) -> Result<Type, Error> {
    if a == b {
        Ok(a.clone())
    } else if *a == Type::Never {
        Ok(b.clone())
    } else if *b == Type::Never {
        Ok(a.clone())
    } else if (*a == Type::Int && b.is_int()) || (*b == Type::Int && a.is_int()) {
        Ok(Type::Int)
    } else {
        Err(Error::new(
            format!("{} have different types: {} and {}", what, a.display(), b.display()),
            pos,
        ))
    }
}

// ---------------------------------------------------------------------------
// expressions
// ---------------------------------------------------------------------------

impl Emitter {
    /// Evaluates `e`, leaving its value in `%rax` (a word for scalar types, the
    /// address of its storage for by-reference types) and returns its type.
    /// `want` is the type the surrounding context expects, used to give
    /// literals and `if`/`match` branches a concrete type.
    fn expr(&mut self, e: &Expr, want: Option<&Type>) -> Result<Type, Error> {
        match e {
            Expr::Int(v, pos) => self.int_lit(*v, want, *pos),
            Expr::Float(f, _) => {
                self.float_const(*f);
                Ok(Type::Float)
            }
            Expr::Bool(b, _) => {
                self.mov_imm(i64::from(*b));
                Ok(Type::Bool)
            }
            Expr::Str(bytes, _) => {
                self.string_const(bytes);
                Ok(Type::String)
            }
            Expr::Var(name, pos) => self.var_expr(name, *pos),
            Expr::Unary(op, inner, pos) => self.unary(*op, inner, *pos),
            Expr::Binary(op, l, r, pos) => self.binary(*op, l, r, *pos, want),
            Expr::Call { name, path, args, pos } => self.call_expr(name, path.as_deref(), args, *pos, want),
            Expr::Path { enum_name, variant, pos } => self.enum_ctor(enum_name, variant, &[], *pos),
            Expr::Method { recv, name, args, pos } => self.method(recv, name, args, *pos),
            Expr::Field { .. } | Expr::Index { .. } => {
                let p = self.addr_of(e)?;
                self.load_from_place(&p)?;
                Ok(place_info(&p).0)
            }
            Expr::ArrayLit(items, pos) => self.array_lit(items, want, *pos),
            Expr::ArrayRepeat { value, len, pos } => self.array_repeat(value, len, want, *pos),
            Expr::If { cond, then, else_, pos } => self.if_expr(cond, then, else_.as_deref(), *pos, want),
            Expr::Block(b, _) => self.block(b, want.cloned()),
            Expr::Range { pos, .. } => Err(Error::new(
                "a range such as `0..<10` can only be used as the iterator of a `for` loop",
                *pos,
            )),
            Expr::Match { scrutinee, arms, pos } => self.match_expr(scrutinee, arms, *pos, want),
        }
    }

    fn int_lit(&mut self, v: i64, want: Option<&Type>, pos: Pos) -> Result<Type, Error> {
        match want {
            Some(Type::Float) => {
                self.float_const(v as f64);
                Ok(Type::Float)
            }
            Some(t) if t.is_int() => {
                let fits = match t {
                    Type::I8 => v >= i8::MIN as i64 && v <= i8::MAX as i64,
                    Type::U8 => v >= 0 && v <= u8::MAX as i64,
                    Type::I16 => v >= i16::MIN as i64 && v <= i16::MAX as i64,
                    Type::U16 => v >= 0 && v <= u16::MAX as i64,
                    Type::I32 => v >= i32::MIN as i64 && v <= i32::MAX as i64,
                    Type::U32 => v >= 0 && v <= u32::MAX as i64,
                    Type::Char => v >= 0 && v <= 0x10FFFF,
                    Type::U64 | Type::Usize => v >= 0,
                    _ => true,
                };
                if !fits || (!self.w64() && (v < i32::MIN as i64 || v > u32::MAX as i64)) {
                    return Err(Error::new(format!("the literal {} does not fit in {}", v, t.display()), pos));
                }
                self.mov_imm(v);
                Ok(t.clone())
            }
            _ => {
                if !self.w64() && (v < i32::MIN as i64 || v > u32::MAX as i64) {
                    return Err(Error::new(
                        format!("the literal {} does not fit in a 32-bit Int (target i686-unknown-none)", v),
                        pos,
                    ));
                }
                self.mov_imm(v);
                Ok(Type::Int)
            }
        }
    }

    /// Emits the address of a float literal (stored in the frame).
    fn float_const(&mut self, f: f64) {
        let bits = f.to_bits();
        let idx = match self.floats.iter().position(|b| *b == bits) {
            Some(i) => i,
            None => {
                self.floats.push(bits);
                self.floats.len() - 1
            }
        };
        if self.w64() {
            self.emit(&format!("movsd .Lflt{}(%rip), %xmm0", idx));
        } else {
            self.emit(&format!("movsd .Lflt{}, %xmm0", idx));
        }
        let t = self.alloc_temp(8);
        self.emit(&format!("movsd %xmm0, {}({})", t, self.bp()));
        self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
    }

    /// Emits the address of a string literal (NUL-terminated, in `.rodata`).
    fn string_const(&mut self, bytes: &[u8]) {
        let idx = intern(&mut self.strings, bytes);
        if self.w64() {
            self.emit(&format!("lea .Lstr{}(%rip), %rax", idx));
        } else {
            self.emit(&format!("mov $.Lstr{}, %eax", idx));
        }
    }

    fn var_expr(&mut self, name: &str, pos: Pos) -> Result<Type, Error> {
        if let Some(v) = self.lookup(name) {
            if v.indirect {
                self.load_word(v.off);
                if !v.ty.is_by_ref() {
                    self.load_from_addr(&v.ty);
                }
                return Ok(v.ty);
            }
            self.load_value(v.off, &v.ty);
            return Ok(v.ty);
        }
        if let Some(c) = self.consts.get(name).cloned() {
            match c {
                ConstVal::Int(v) => {
                    self.mov_imm(v);
                    return Ok(Type::Int);
                }
                ConstVal::Bool(b) => {
                    self.mov_imm(i64::from(b));
                    return Ok(Type::Bool);
                }
                ConstVal::Float(f) => {
                    self.float_const(f);
                    return Ok(Type::Float);
                }
                ConstVal::Str(bytes) => {
                    self.string_const(&bytes);
                    return Ok(Type::String);
                }
            }
        }
        if let Some(g) = self.globals.get(name).cloned() {
            let p = Place::Global { label: g.label, ty: g.ty.clone(), mutable: true };
            self.load_from_place(&p)?;
            return Ok(g.ty);
        }
        if self.funcs.contains_key(name) {
            return Err(Error::new(
                format!(
                    "function `{}` must be called with `(...)`; write `&{}` to use its address",
                    name, name
                ),
                pos,
            ));
        }
        if let Some((en, vi)) = self.unit_variant(name, pos)? {
            return self.emit_enum_value(&en, &vi, &[]);
        }
        Err(Error::new(format!("unknown variable `{}`", name), pos))
    }

    fn unary(&mut self, op: UnOp, inner: &Expr, pos: Pos) -> Result<Type, Error> {
        match op {
            UnOp::Neg => {
                if let Expr::Int(v, p) = inner {
                    return self.int_lit(v.wrapping_neg(), None, *p);
                }
                let t = self.expr(inner, None)?;
                match &t {
                    Type::Float => {
                        // Flip the sign bit of a copy of the double.
                        let tmp = self.alloc_temp(8);
                        self.copy_from_rax(tmp, 8);
                        if self.w64() {
                            self.emit(&format!("movq {}({}), %rcx", tmp, self.bp()));
                            self.emit("movabs $0x8000000000000000, %rdx");
                            self.emit("xor %rdx, %rcx");
                            self.emit(&format!("movq %rcx, {}({})", tmp, self.bp()));
                        } else {
                            self.emit(&format!("xorl $0x80000000, {}({})", tmp + 4, self.bp()));
                        }
                        self.emit(&format!("lea {}({}), {}", tmp, self.bp(), self.ax()));
                        Ok(Type::Float)
                    }
                    t if t.is_int() => {
                        self.emit(&format!("neg {}", self.ax()));
                        self.norm(t);
                        Ok(t.clone())
                    }
                    other => Err(Error::new(
                        format!("cannot negate a value of type {} with `-`", other.display()),
                        pos,
                    )),
                }
            }
            UnOp::Not => {
                let t = self.expr(inner, Some(&Type::Bool))?;
                if t != Type::Bool && !t.is_int() {
                    return Err(Error::new(
                        format!("`!` needs a Bool or integer operand, found {}", t.display()),
                        pos,
                    ));
                }
                self.emit(&format!("test {}, {}", self.ax(), self.ax()));
                self.emit("sete %al");
                if self.w64() {
                    self.emit("movzbq %al, %rax");
                } else {
                    self.emit("movzbl %al, %eax");
                }
                Ok(Type::Bool)
            }
            UnOp::BitNot => {
                let t = self.expr(inner, None)?;
                if !t.is_int() {
                    return Err(Error::new(
                        format!("`~` needs an integer operand, found {}", t.display()),
                        pos,
                    ));
                }
                self.emit(&format!("not {}", self.ax()));
                self.norm(&t);
                Ok(t)
            }
            UnOp::Addr => {
                if let Expr::Var(name, _) = inner {
                    if self.funcs.contains_key(name) {
                        self.load_sym(name);
                        return Ok(Type::Fn);
                    }
                }
                let p = self.addr_of(inner)?;
                let (ty, _, _) = place_info(&p);
                self.addr_to_rax(&p);
                Ok(Type::Ptr(Box::new(ty), false))
            }
            UnOp::Deref => {
                let t = self.expr(inner, None)?;
                match t {
                    Type::Ptr(inner_ty, _) => {
                        if !inner_ty.is_by_ref() {
                            self.load_from_addr(&inner_ty);
                        }
                        Ok(*inner_ty)
                    }
                    other => Err(Error::new(
                        format!("cannot dereference a value of type {}: it is not a pointer", other.display()),
                        pos,
                    )),
                }
            }
        }
    }

    fn if_expr(
        &mut self,
        cond: &Expr,
        then: &Block,
        else_: Option<&Expr>,
        pos: Pos,
        want: Option<&Type>,
    ) -> Result<Type, Error> {
        let ct = self.expr(cond, Some(&Type::Bool))?;
        if ct != Type::Bool {
            return Err(Error::new(format!("`if` needs a Bool condition, found {}", ct.display()), cond.pos()));
        }
        self.emit(&format!("test {}, {}", self.ax(), self.ax()));
        let lelse = self.new_label("else");
        let lend = self.new_label("endif");
        self.emit(&format!("jz {}", lelse));
        let tt = self.block(then, want.cloned())?;
        let mut res: Option<(i64, Type)> = None;
        let mut all_never = tt == Type::Never;
        if else_.is_some() && tt != Type::Unit && tt != Type::Never {
            let off = self.alloc_temp(self.slot_size(&tt));
            self.store_value(off, &tt);
            res = Some((off, tt.clone()));
        }
        self.emit(&format!("jmp {}", lend));
        self.label(&lelse);
        let ty = match else_ {
            Some(e) => {
                let ew = match &res {
                    Some((_, t)) => Some(t.clone()),
                    None => want.cloned(),
                };
                let et = self.expr(e, ew.as_ref())?;
                all_never = all_never && et == Type::Never;
                if et != Type::Unit && et != Type::Never {
                    match &res {
                        None => {
                            let off = self.alloc_temp(self.slot_size(&et));
                            self.store_value(off, &et);
                            res = Some((off, et.clone()));
                        }
                        Some((off, rt)) => {
                            unify(rt, &et, pos, "`if` branches")?;
                            self.store_value(*off, rt);
                        }
                    }
                }
                unify(&tt, &et, pos, "`if` branches")?
            }
            None => {
                // Without an `else` branch the `if` is a statement: whatever
                // the branch produced is discarded.
                if tt == Type::Never { Type::Never } else { Type::Unit }
            }
        };
        self.label(&lend);
        let ty = if let Some((off, t)) = &res {
            self.load_value(*off, t);
            t.clone()
        } else if all_never {
            Type::Never
        } else {
            ty
        };
        Ok(ty)
    }

    fn array_lit(&mut self, items: &[Expr], want: Option<&Type>, pos: Pos) -> Result<Type, Error> {
        let want_arr = match want {
            Some(Type::Array(e, n)) => Some(((**e).clone(), *n)),
            _ => None,
        };
        match want_arr {
            Some((e, nw)) => {
                if nw != items.len() {
                    return Err(Error::new(
                        format!(
                            "this array literal has {} item(s) but its type is [{}; {}]",
                            items.len(),
                            e.display(),
                            nw
                        ),
                        pos,
                    ));
                }
                let esz = self.table.size_of(&e).unwrap_or(1).max(1);
                let t = self.alloc_temp((nw * esz).max(1));
                for (i, it) in items.iter().enumerate() {
                    let it_t = self.expr(it, Some(&e))?;
                    check_assign(&e, &it_t, it.pos())?;
                    self.store_elem(t + (i * esz) as i64, &e);
                }
                self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
                Ok(Type::Array(Box::new(e), nw))
            }
            None => {
                let first = match items.first() {
                    Some(f) => f,
                    None => {
                        return Err(Error::new(
                            "cannot infer the element type of an empty array literal: annotate it, e.g. `let a: [Int; 0] = []`",
                            pos,
                        ))
                    }
                };
                let e = self.expr(first, None)?;
                if e == Type::Unit || e == Type::Never {
                    return Err(Error::new("an array element needs a value", first.pos()));
                }
                let n = items.len();
                let esz = self.table.size_of(&e).unwrap_or(1).max(1);
                let t = self.alloc_temp((n * esz).max(1));
                self.store_elem(t, &e);
                for (i, it) in items.iter().enumerate().skip(1) {
                    let it_t = self.expr(it, Some(&e))?;
                    check_assign(&e, &it_t, it.pos())?;
                    self.store_elem(t + (i * esz) as i64, &e);
                }
                self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
                Ok(Type::Array(Box::new(e), n))
            }
        }
    }

    fn array_repeat(&mut self, value: &Expr, len: &Expr, want: Option<&Type>, pos: Pos) -> Result<Type, Error> {
        let n = match eval_const_expr(len, &self.consts) {
            Ok(ConstVal::Int(v)) if v >= 0 => v as usize,
            _ => {
                return Err(Error::new(
                    "the repeat count of `[value; n]` must be a constant non-negative integer",
                    len.pos(),
                ))
            }
        };
        let want_elem = match want {
            Some(Type::Array(e, nw)) => {
                if *nw != n {
                    return Err(Error::new(
                        format!("this array has {} element(s) but its type is [{}; {}]", n, e.display(), nw),
                        pos,
                    ));
                }
                Some((**e).clone())
            }
            _ => None,
        };
        let e = self.expr(value, want_elem.as_ref())?;
        if e == Type::Unit || e == Type::Never {
            return Err(Error::new("an array element needs a value", value.pos()));
        }
        if let Some(w) = &want_elem {
            check_assign(w, &e, value.pos())?;
        }
        let esz = self.table.size_of(&e).unwrap_or(1).max(1);
        let t = self.alloc_temp((n * esz).max(1));
        let val_t = self.alloc_temp(self.slot_size(&e));
        self.store_value(val_t, &e);
        if n > 0 {
            let i_t = self.alloc_temp(self.word);
            let dst_t = self.alloc_temp(self.word);
            let ltop = self.new_label("repeat");
            let lend = self.new_label("rend");
            self.emit(&format!("mov{} $0, {}({})", self.sfx(), i_t, self.bp()));
            self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
            self.store_word(dst_t);
            self.label(&ltop);
            self.load_word(i_t);
            self.cmp_imm(n as i64);
            self.emit(&format!("jae {}", lend));
            if e.is_by_ref() {
                let sz = self.table.size_of(&e).unwrap_or(1);
                self.emit(&format!("lea {}({}), {}", val_t, self.bp(), self.si()));
                self.load_word(dst_t);
                self.emit(&format!("mov {}, {}", self.ax(), self.di()));
                self.emit(&format!("mov ${}, %ecx", sz));
                self.emit("rep movsb");
            } else {
                self.load_value(val_t, &e);
                self.load_word(dst_t);
                self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                self.load_value(val_t, &e);
                self.store_to_addr(&e);
            }
            self.emit(&format!("add{} ${}, {}({})", self.sfx(), esz, dst_t, self.bp()));
            self.emit(&format!("inc{} {}({})", self.sfx(), i_t, self.bp()));
            self.emit(&format!("jmp {}", ltop));
            self.label(&lend);
        }
        self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
        Ok(Type::Array(Box::new(e), n))
    }

    // -----------------------------------------------------------------------
    // binary operators
    // -----------------------------------------------------------------------

    fn binary(&mut self, op: BinOp, l: &Expr, r: &Expr, pos: Pos, want: Option<&Type>) -> Result<Type, Error> {
        use BinOp::*;
        if matches!(op, And | Or) {
            let lt = self.expr(l, Some(&Type::Bool))?;
            if lt != Type::Bool {
                return Err(Error::new(
                    format!("`{}` needs Bool operands, found {}", op_sym(op), lt.display()),
                    l.pos(),
                ));
            }
            self.emit(&format!("test {}, {}", self.ax(), self.ax()));
            if op == And {
                let end = self.new_label("and");
                self.emit(&format!("jz {}", end));
                let rt = self.expr(r, Some(&Type::Bool))?;
                if rt != Type::Bool {
                    return Err(Error::new(
                        format!("`&&` needs Bool operands, found {}", rt.display()),
                        r.pos(),
                    ));
                }
                self.emit(&format!("test {}, {}", self.ax(), self.ax()));
                self.emit("setne %al");
                if self.w64() {
                    self.emit("movzbq %al, %rax");
                } else {
                    self.emit("movzbl %al, %eax");
                }
                self.label(&end);
            } else {
                let t = self.new_label("ortrue");
                let end = self.new_label("orend");
                self.emit(&format!("jnz {}", t));
                let rt = self.expr(r, Some(&Type::Bool))?;
                if rt != Type::Bool {
                    return Err(Error::new(
                        format!("`||` needs Bool operands, found {}", rt.display()),
                        r.pos(),
                    ));
                }
                self.emit(&format!("test {}, {}", self.ax(), self.ax()));
                self.emit("setne %al");
                if self.w64() {
                    self.emit("movzbq %al, %rax");
                } else {
                    self.emit("movzbl %al, %eax");
                }
                self.emit(&format!("jmp {}", end));
                self.label(&t);
                self.mov_imm(1);
                self.label(&end);
            }
            return Ok(Type::Bool);
        }
        let is_cmp = matches!(op, Eq | Ne | Lt | Le | Gt | Ge);
        let arith_want = if is_cmp {
            None
        } else {
            want.filter(|w| w.is_int() || **w == Type::Float).cloned()
        };
        let lt = self.expr(l, arith_want.as_ref())?;
        match &lt {
            Type::Float => self.float_binary(op, l, r, pos, is_cmp),
            Type::String => self.string_binary(op, l, r, pos),
            Type::Ptr(_, _) => self.ptr_binary(op, &lt, l, r, pos),
            t if t.is_int() || *t == Type::Bool => self.int_binary(op, &lt, l, r, pos, is_cmp),
            Type::Never => Ok(Type::Never),
            other => Err(Error::new(
                format!("cannot apply `{}` to a value of type {}", op_sym(op), other.display()),
                pos,
            )),
        }
    }

    /// Integer (and Bool/Char) binary operations. The left operand has already
    /// been evaluated with type `lt` and is in `%rax`.
    fn int_binary(
        &mut self,
        op: BinOp,
        lt: &Type,
        _l: &Expr,
        r: &Expr,
        pos: Pos,
        is_cmp: bool,
    ) -> Result<Type, Error> {
        use BinOp::*;
        let a_t = self.alloc_temp(self.word);
        self.store_word(a_t);
        if is_cmp {
            let rt = self.expr(r, None)?;
            match &rt {
                t if t.is_int() || *t == Type::Bool => {
                    self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                    self.load_word(a_t);
                    self.emit(&format!("cmp {}, {}", self.cx(), self.ax()));
                    let signed = lt.is_signed_int();
                    let set = match op {
                        Eq => "sete",
                        Ne => "setne",
                        Lt => {
                            if signed {
                                "setl"
                            } else {
                                "setb"
                            }
                        }
                        Le => {
                            if signed {
                                "setle"
                            } else {
                                "setbe"
                            }
                        }
                        Gt => {
                            if signed {
                                "setg"
                            } else {
                                "seta"
                            }
                        }
                        _ => {
                            if signed {
                                "setge"
                            } else {
                                "setae"
                            }
                        }
                    };
                    self.emit(&format!("{} %al", set));
                    if self.w64() {
                        self.emit("movzbq %al, %rax");
                    } else {
                        self.emit("movzbl %al, %eax");
                    }
                    Ok(Type::Bool)
                }
                Type::Float => {
                    // Compare the integer with a Float: convert the integer.
                    let rf = self.alloc_temp(8);
                    self.copy_from_rax(rf, 8);
                    let lf = self.alloc_temp(8);
                    self.int_to_float_slot(a_t, lf, lt);
                    self.float_compare(op, lf, rf, pos)?;
                    Ok(Type::Bool)
                }
                other => Err(Error::new(
                    format!(
                        "cannot compare {} with {} using `{}`",
                        lt.display(),
                        other.display(),
                        op_sym(op)
                    ),
                    pos,
                )),
            }
        } else {
            if *lt == Type::Bool {
                return Err(Error::new(format!("cannot apply `{}` to Bool values", op_sym(op)), pos));
            }
            let rt = self.expr(r, Some(lt))?;
            if rt == Type::Float {
                // int op Float -> Float
                let fl = self.alloc_temp(8);
                self.copy_from_rax(fl, 8);
                let lf = self.alloc_temp(8);
                self.int_to_float_slot(a_t, lf, lt);
                self.float_arith_slots(op, lf, fl, pos)
            } else if rt.is_int() {
                let res_ty = arith_result(lt, &rt, &self.table);
                self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                self.load_word(a_t);
                self.binop(op, &res_ty, pos)?;
                self.norm(&res_ty);
                Ok(res_ty)
            } else {
                Err(Error::new(
                    format!(
                        "cannot apply `{}` to {} and {}",
                        op_sym(op),
                        lt.display(),
                        rt.display()
                    ),
                    pos,
                ))
            }
        }
    }

    /// Applies a compound-assignment operator: the left operand lives in the
    /// frame slot `lhs_t` (type `ty`) and the right operand's value is already
    /// in `%rax` (or is the address of its storage for by-reference types).
    /// Leaves the result in `%rax`.
    fn binop_with_lhs(&mut self, op: BinOp, ty: &Type, lhs_t: i64, pos: Pos) -> Result<(), Error> {
        if *ty == Type::Float {
            let rhs_t = self.alloc_temp(8);
            self.copy_from_rax(rhs_t, 8);
            self.float_arith_slots(op, lhs_t, rhs_t, pos)?;
            return Ok(());
        }
        if *ty == Type::String {
            if op != BinOp::Add {
                return Err(Error::new(format!("cannot apply `{}` to String", op_sym(op)), pos));
            }
            self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
            self.load_word(lhs_t);
            self.uses_concat = true;
            self.emit("call .Lrt_concat");
            return Ok(());
        }
        if *ty == Type::Bool || !ty.is_int() {
            return Err(Error::new(format!("cannot apply `{}` to {}", op_sym(op), ty.display()), pos));
        }
        self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
        self.load_word(lhs_t);
        self.binop(op, ty, pos)?;
        self.norm(ty);
        Ok(())
    }

    /// Converts the integer stored in the word slot `src` to a double stored in
    /// the 8-byte slot `dst`.
    fn int_to_float_slot(&mut self, src: i64, dst: i64, ty: &Type) {
        if self.w64() {
            self.emit(&format!("movq {}({}), %rax", src, self.bp()));
            self.emit("cvtsi2sdq %rax, %xmm0");
        } else {
            self.emit(&format!("movl {}({}), %eax", src, self.bp()));
            self.emit("cvtsi2sdl %eax, %xmm0");
        }
        let _ = ty;
        self.emit(&format!("movsd %xmm0, {}({})", dst, self.bp()));
    }

    /// Float arithmetic on two 8-byte slots; leaves the address of the result
    /// in `%rax`.
    fn float_arith_slots(&mut self, op: BinOp, a: i64, b: i64, pos: Pos) -> Result<Type, Error> {
        use BinOp::*;
        let ins = match op {
            Add => "addsd",
            Sub => "subsd",
            Mul => "mulsd",
            Div => "divsd",
            Rem => {
                return Err(Error::new(
                    "the remainder operator `%` is not defined for Float values; use `__fmod` style arithmetic with ints",
                    pos,
                ))
            }
            other => {
                return Err(Error::new(
                    format!("cannot apply `{}` to Float values", op_sym(other)),
                    pos,
                ))
            }
        };
        self.emit(&format!("movsd {}({}), %xmm0", a, self.bp()));
        self.emit(&format!("movsd {}({}), %xmm1", b, self.bp()));
        self.emit(&format!("{} %xmm1, %xmm0", ins));
        let res = self.alloc_temp(8);
        self.emit(&format!("movsd %xmm0, {}({})", res, self.bp()));
        self.emit(&format!("lea {}({}), {}", res, self.bp(), self.ax()));
        Ok(Type::Float)
    }

    /// Float comparison of the doubles stored in the 8-byte slots `a` (left)
    /// and `b` (right); leaves 0 or 1 in `%rax`.
    fn float_compare(&mut self, op: BinOp, a: i64, b: i64, pos: Pos) -> Result<(), Error> {
        use BinOp::*;
        self.emit(&format!("movsd {}({}), %xmm0", a, self.bp()));
        self.emit(&format!("movsd {}({}), %xmm1", b, self.bp()));
        let lines: Vec<&str> = match op {
            Lt => vec!["ucomisd %xmm0, %xmm1", "seta %al"],
            Le => vec!["ucomisd %xmm0, %xmm1", "setae %al"],
            Gt => vec!["ucomisd %xmm1, %xmm0", "seta %al"],
            Ge => vec!["ucomisd %xmm1, %xmm0", "setae %al"],
            Eq => vec!["ucomisd %xmm0, %xmm1", "sete %al", "setnp %cl", "and %cl, %al"],
            Ne => vec!["ucomisd %xmm0, %xmm1", "setne %al", "setp %cl", "or %cl, %al"],
            other => {
                return Err(Error::new(
                    format!("`{}` is not a comparison operator", op_sym(other)),
                    pos,
                ))
            }
        };
        for l in lines {
            self.emit(l);
        }
        if self.w64() {
            self.emit("movzbq %al, %rax");
        } else {
            self.emit("movzbl %al, %eax");
        }
        Ok(())
    }

    /// Left operand of type `lt == Float` is in `%rax` (its address).
    fn float_binary(&mut self, op: BinOp, l: &Expr, r: &Expr, pos: Pos, is_cmp: bool) -> Result<Type, Error> {
        let _ = l;
        let a_t = self.alloc_temp(8);
        self.copy_from_rax(a_t, 8);
        let rt = self.expr(r, Some(&Type::Float))?;
        let b_t = self.alloc_temp(8);
        if rt == Type::Float {
            self.copy_from_rax(b_t, 8);
        } else if rt.is_int() || rt == Type::Bool {
            // int operand on the right: convert it
            if self.w64() {
                self.emit("cvtsi2sdq %rax, %xmm0");
            } else {
                self.emit("cvtsi2sdl %eax, %xmm0");
            }
            self.emit(&format!("movsd %xmm0, {}({})", b_t, self.bp()));
        } else {
            return Err(Error::new(
                format!("cannot apply `{}` to Float and {}", op_sym(op), rt.display()),
                pos,
            ));
        }
        if is_cmp {
            self.float_compare(op, a_t, b_t, pos)?;
            Ok(Type::Bool)
        } else {
            self.float_arith_slots(op, a_t, b_t, pos)
        }
    }

    /// Left operand of type `String` is in `%rax`.
    fn string_binary(&mut self, op: BinOp, l: &Expr, r: &Expr, pos: Pos) -> Result<Type, Error> {
        use BinOp::*;
        let _ = l;
        let a_t = self.alloc_temp(self.word);
        self.store_word(a_t);
        match op {
            Add => {
                let rt = self.expr(r, Some(&Type::String))?;
                if rt == Type::String {
                    self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                    self.load_word(a_t);
                    self.uses_concat = true;
                    self.emit("call .Lrt_concat");
                    Ok(Type::String)
                } else if rt.is_int() {
                    // pointer arithmetic on the bytes of a string
                    self.emit(&format!("add {}({}), {}", a_t, self.bp(), self.ax()));
                    Ok(Type::String)
                } else {
                    Err(Error::new(
                        format!("cannot apply `+` to String and {}", rt.display()),
                        pos,
                    ))
                }
            }
            Sub => {
                let rt = self.expr(r, None)?;
                if rt.is_int() {
                    self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                    self.load_word(a_t);
                    self.emit(&format!("sub {}, {}", self.cx(), self.ax()));
                    Ok(Type::String)
                } else {
                    Err(Error::new(
                        format!("cannot apply `-` to String and {}", rt.display()),
                        pos,
                    ))
                }
            }
            Eq | Ne | Lt | Le | Gt | Ge => {
                let rt = self.expr(r, Some(&Type::String))?;
                if rt != Type::String {
                    return Err(Error::new(
                        format!("cannot compare String with {} using `{}`", rt.display(), op_sym(op)),
                        pos,
                    ));
                }
                self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                self.load_word(a_t);
                self.uses_strcmp = true;
                self.emit("call .Lrt_strcmp");
                self.emit(&format!("test {}, {}", self.ax(), self.ax()));
                let set = match op {
                    Eq => "sete",
                    Ne => "setne",
                    Lt => "setl",
                    Le => "setle",
                    Gt => "setg",
                    _ => "setge",
                };
                self.emit(&format!("{} %al", set));
                if self.w64() {
                    self.emit("movzbq %al, %rax");
                } else {
                    self.emit("movzbl %al, %eax");
                }
                Ok(Type::Bool)
            }
            other => Err(Error::new(
                format!("cannot apply `{}` to String values", op_sym(other)),
                pos,
            )),
        }
    }

    /// Left operand of pointer type `lt` is in `%rax`.
    fn ptr_binary(&mut self, op: BinOp, lt: &Type, l: &Expr, r: &Expr, pos: Pos) -> Result<Type, Error> {
        use BinOp::*;
        let _ = l;
        let (inner, _) = match lt {
            Type::Ptr(i, m) => ((**i).clone(), *m),
            _ => unreachable!(),
        };
        let esz = self.table.size_of(&inner).unwrap_or(1).max(1);
        let a_t = self.alloc_temp(self.word);
        self.store_word(a_t);
        match op {
            Add | Sub => {
                let rt = self.expr(r, None)?;
                if rt.is_int() {
                    if esz != 1 {
                        self.emit(&format!("imul ${}, {}, {}", esz, self.ax(), self.ax()));
                    }
                    if op == Add {
                        self.emit(&format!("add {}({}), {}", a_t, self.bp(), self.ax()));
                    } else {
                        self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                        self.load_word(a_t);
                        self.emit(&format!("sub {}, {}", self.cx(), self.ax()));
                    }
                    Ok(lt.clone())
                } else if op == Sub && rt == *lt {
                    // pointer difference, in elements
                    self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                    self.load_word(a_t);
                    self.emit(&format!("sub {}, {}", self.cx(), self.ax()));
                    if esz != 1 {
                        self.emit(&format!("mov ${}, %ecx", esz));
                        if self.w64() {
                            self.emit("cqo");
                            self.emit("idiv %rcx");
                        } else {
                            self.emit("cdq");
                            self.emit("idiv %ecx");
                        }
                    }
                    Ok(Type::Int)
                } else {
                    Err(Error::new(
                        format!("cannot apply `{}` to {} and {}", op_sym(op), lt.display(), rt.display()),
                        pos,
                    ))
                }
            }
            Eq | Ne | Lt | Le | Gt | Ge => {
                let rt = self.expr(r, None)?;
                if rt != *lt && !rt.is_int() && rt != Type::String && !matches!(rt, Type::Ptr(_, _)) {
                    return Err(Error::new(
                        format!("cannot compare {} with {} using `{}`", lt.display(), rt.display(), op_sym(op)),
                        pos,
                    ));
                }
                self.emit(&format!("mov {}, {}", self.ax(), self.cx()));
                self.load_word(a_t);
                self.emit(&format!("cmp {}, {}", self.cx(), self.ax()));
                let set = match op {
                    Eq => "sete",
                    Ne => "setne",
                    Lt => "setb",
                    Le => "setbe",
                    Gt => "seta",
                    _ => "setae",
                };
                self.emit(&format!("{} %al", set));
                if self.w64() {
                    self.emit("movzbq %al, %rax");
                } else {
                    self.emit("movzbl %al, %eax");
                }
                Ok(Type::Bool)
            }
            other => Err(Error::new(
                format!("cannot apply `{}` to pointer values", op_sym(other)),
                pos,
            )),
        }
    }

    /// Applies `op` to `%rax` (left) and `%rcx` (right), leaving the result in
    /// `%rax`. Division and remainder by zero yield 0; `MIN / -1` wraps.
    fn binop(&mut self, op: BinOp, ty: &Type, pos: Pos) -> Result<(), Error> {
        use BinOp::*;
        let _ = pos;
        let signed = ty.is_signed_int();
        match op {
            Add => self.emit("add %rcx, %rax"),
            Sub => self.emit("sub %rcx, %rax"),
            Mul => self.emit("imul %rcx, %rax"),
            BitAnd => self.emit("and %rcx, %rax"),
            BitOr => self.emit("or %rcx, %rax"),
            BitXor => self.emit("xor %rcx, %rax"),
            Shl => self.emit("shl %cl, %rax"),
            Shr => {
                if signed {
                    self.emit("sar %cl, %rax");
                } else {
                    self.emit("shr %cl, %rax");
                }
            }
            Div | Rem => {
                let lzero = self.new_label("divzero");
                let lm1 = self.new_label("divm1");
                let ldone = self.new_label("divdone");
                if signed {
                    self.emit("test %rcx, %rcx");
                    self.emit(&format!("jz {}", lzero));
                    self.emit("cmp $-1, %rcx");
                    self.emit(&format!("je {}", lm1));
                    if self.w64() {
                        self.emit("cqo");
                        self.emit("idiv %rcx");
                    } else {
                        self.emit("cdq");
                        self.emit("idiv %ecx");
                    }
                    if op == Rem {
                        self.emit("mov %rdx, %rax");
                    }
                    self.emit(&format!("jmp {}", ldone));
                    self.label(&lm1);
                    if op == Div {
                        self.emit("neg %rax");
                    } else {
                        self.emit("xor %eax, %eax");
                    }
                    self.emit(&format!("jmp {}", ldone));
                    self.label(&lzero);
                    self.emit("xor %eax, %eax");
                    self.label(&ldone);
                } else {
                    self.emit("test %rcx, %rcx");
                    self.emit(&format!("jz {}", lzero));
                    self.emit("xor %edx, %edx");
                    if self.w64() {
                        self.emit("div %rcx");
                    } else {
                        self.emit("div %ecx");
                    }
                    if op == Rem {
                        self.emit("mov %rdx, %rax");
                    }
                    self.emit(&format!("jmp {}", ldone));
                    self.label(&lzero);
                    self.emit("xor %eax, %eax");
                    self.label(&ldone);
                }
            }
            _ => unreachable!("comparison operators are not arithmetic"),
        }
        Ok(())
    }
}

/// The type of an arithmetic result combining two integer types.
fn arith_result(a: &Type, b: &Type, table: &TypeTable) -> Type {
    if a == b {
        return a.clone();
    }
    if matches!(a, Type::Int | Type::Isize | Type::Usize) {
        return a.clone();
    }
    if matches!(b, Type::Int | Type::Isize | Type::Usize) {
        return b.clone();
    }
    let sa = table.size_of(a).unwrap_or(table.word);
    let sb = table.size_of(b).unwrap_or(table.word);
    if sa > sb {
        a.clone()
    } else if sb > sa {
        b.clone()
    } else if a.is_unsigned() {
        a.clone()
    } else {
        b.clone()
    }
}

fn op_sym(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::BitAnd => "&",
        BinOp::BitOr => "|",
        BinOp::BitXor => "^",
        BinOp::Shl => "<<",
        BinOp::Shr => ">>",
        BinOp::Eq => "==",
        BinOp::Ne => "!=",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::And => "&&",
        BinOp::Or => "||",
    }
}

// ---------------------------------------------------------------------------
// calls, struct literals, enum constructors, casts, methods
// ---------------------------------------------------------------------------

impl Emitter {
    /// Loads the word at `off(%rbp)` into the given scratch register.
    fn load_cx(&mut self, off: i64) {
        let (s, b, r) = (self.sfx(), self.bp(), self.cx());
        self.emit(&format!("mov{} {}({}), {}", s, off, b, r));
    }
    fn load_dx(&mut self, off: i64) {
        let (s, b, r) = (self.sfx(), self.bp(), self.dx());
        self.emit(&format!("mov{} {}({}), {}", s, off, b, r));
    }
    fn load_si(&mut self, off: i64) {
        let (s, b, r) = (self.sfx(), self.bp(), self.si());
        self.emit(&format!("mov{} {}({}), {}", s, off, b, r));
    }
    fn load_di(&mut self, off: i64) {
        let (s, b, r) = (self.sfx(), self.bp(), self.di());
        self.emit(&format!("mov{} {}({}), {}", s, off, b, r));
    }

    fn call_expr(
        &mut self,
        name: &str,
        path: Option<&str>,
        args: &[Arg],
        pos: Pos,
        want: Option<&Type>,
    ) -> Result<Type, Error> {
        if let Some(en) = path {
            if !self.table.enums.contains_key(en) {
                return Err(Error::new(format!("unknown enum `{}`", en), pos));
            }
            return self.enum_ctor(en, name, args, pos);
        }
        if name.starts_with("__") {
            return self.intrinsic(name, args, pos);
        }
        if let Some(info) = self.table.structs.get(name).cloned() {
            return self.struct_lit(&info, args, pos);
        }
        if let Some(sig) = self.funcs.get(name).cloned() {
            return self.fn_call(name, &sig, args, pos, want);
        }
        if let Some(t) = cast_type(name) {
            if args.len() != 1 {
                return Err(Error::new(
                    format!("a cast to {} takes 1 argument, got {}", t.display(), args.len()),
                    pos,
                ));
            }
            if args[0].name.is_some() {
                return Err(Error::new("a cast takes no named arguments", args[0].value.pos()));
            }
            let from = self.expr(&args[0].value, None)?;
            self.cast_value(&from, &t, pos)?;
            return Ok(t);
        }
        if let Some((en, vi)) = self.find_variant(name, pos)? {
            return self.enum_ctor_info(&en, &vi, args, pos);
        }
        if let Some(v) = self.lookup(name) {
            if v.ty == Type::Fn {
                let mut total = 0usize;
                for _ in args {
                    total += self.word;
                }
                let total = total.max(self.word);
                self.emit(&format!("sub ${}, %rsp", total));
                for (i, a) in args.iter().enumerate() {
                    if a.name.is_some() {
                        return Err(Error::new("an indirect call takes no named arguments", a.value.pos()));
                    }
                    let t = self.expr(&a.value, None)?;
                    if t.is_by_ref() || t == Type::Unit || t == Type::Never {
                        return Err(Error::new(
                            format!(
                                "an indirect call through `{}` only takes word-sized arguments, found {}",
                                name,
                                t.display()
                            ),
                            a.value.pos(),
                        ));
                    }
                    self.emit(&format!("mov{} {}, {}(%rsp)", self.sfx(), self.ax(), i * self.word));
                }
                let (s, b, tmp) = (self.sfx(), self.bp(), self.tmp());
                self.emit(&format!("mov{} {}({}), {}", s, v.off, b, tmp));
                self.emit(&format!("call *{}", tmp));
                self.emit(&format!("add ${}, %rsp", total));
                return Ok(Type::Int);
            }
        }
        Err(Error::new(
            format!(
                "unknown function `{}`: a native build can only call functions defined in this file (and `__` intrinsics)",
                name
            ),
            pos,
        ))
    }

    fn fn_call(&mut self, name: &str, sig: &FnSig, args: &[Arg], pos: Pos, _want: Option<&Type>) -> Result<Type, Error> {
        if args.len() != sig.params.len() {
            return Err(Error::new(
                format!("`{}` expects {} argument(s), got {}", name, sig.params.len(), args.len()),
                pos,
            ));
        }
        if let Some(a) = args.iter().find(|a| a.name.is_some()) {
            return Err(Error::new(format!("`{}` does not take named arguments", name), a.value.pos()));
        }
        let has_sret = sig.ret.is_by_ref();
        let mut total = if has_sret { self.word } else { 0 };
        let mut offs = Vec::new();
        for p in &sig.params {
            offs.push(total);
            total += align_up(self.slot_size(p), self.word);
        }
        if total > 0 {
            self.emit(&format!("sub ${}, %rsp", total));
        }
        let mut sret_t = 0i64;
        if has_sret {
            let n = self.table.size_of(&sig.ret).unwrap_or(1).max(1);
            sret_t = self.alloc_temp(n);
            self.emit(&format!("lea {}({}), {}", sret_t, self.bp(), self.ax()));
            if self.w64() {
                self.emit("mov %rax, (%rsp)");
            } else {
                self.emit("mov %eax, (%esp)");
            }
        }
        for (i, a) in args.iter().enumerate() {
            let pty = &sig.params[i];
            let at = self.expr(&a.value, Some(pty))?;
            check_assign(pty, &at, a.value.pos())?;
            let off = offs[i];
            if pty.is_by_ref() {
                let n = self.table.size_of(pty).unwrap_or(1);
                self.emit(&format!("mov {}, {}", self.ax(), self.si()));
                self.emit(&format!("lea {}(%rsp), {}", off, self.di()));
                self.emit(&format!("mov ${}, %ecx", n));
                self.emit("rep movsb");
            } else {
                self.emit(&format!("mov{} {}, {}(%rsp)", self.sfx(), self.ax(), off));
            }
        }
        self.emit(&format!("call {}", name));
        if total > 0 {
            self.emit(&format!("add ${}, %rsp", total));
        }
        if has_sret {
            self.emit(&format!("lea {}({}), {}", sret_t, self.bp(), self.ax()));
        }
        Ok(sig.ret.clone())
    }

    fn struct_lit(&mut self, info: &StructInfo, args: &[Arg], pos: Pos) -> Result<Type, Error> {
        let t = self.alloc_temp(info.size.max(1));
        self.zero_slot(t, info.size);
        let what = format!("struct `{}`", info.name);
        self.emit_fields(t, &info.fields, args, &what, pos)?;
        self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
        Ok(Type::Struct(info.name.clone()))
    }

    /// Stores field values into the frame area starting at `base` (either by
    /// name or by position).
    fn emit_fields(
        &mut self,
        base: i64,
        fields: &[FieldInfo],
        args: &[Arg],
        what: &str,
        pos: Pos,
    ) -> Result<(), Error> {
        if args.is_empty() {
            if fields.is_empty() {
                return Ok(());
            }
            return Err(Error::new(
                format!("{} needs {} field value(s); write them as `{}(...)`", what, fields.len(), what),
                pos,
            ));
        }
        if args.iter().any(|a| a.name.is_some()) {
            if args.iter().any(|a| a.name.is_none()) {
                return Err(Error::new(
                    format!("{}: give the fields either all by name or all by position", what),
                    pos,
                ));
            }
            let mut seen = vec![false; fields.len()];
            for a in args {
                let fname = a.name.as_ref().unwrap();
                let idx = match fields.iter().position(|f| f.name == *fname) {
                    Some(i) => i,
                    None => return Err(Error::new(format!("{} has no field `{}`", what, fname), a.value.pos())),
                };
                if seen[idx] {
                    return Err(Error::new(format!("field `{}` is given more than once", fname), a.value.pos()));
                }
                seen[idx] = true;
                self.store_field_value(base + fields[idx].offset as i64, &fields[idx].ty, &a.value)?;
            }
            if let Some(i) = seen.iter().position(|s| !s) {
                return Err(Error::new(format!("missing field `{}` in {}", fields[i].name, what), pos));
            }
            Ok(())
        } else {
            if args.len() != fields.len() {
                return Err(Error::new(
                    format!("{} has {} field(s), but {} were given", what, fields.len(), args.len()),
                    pos,
                ));
            }
            for (i, a) in args.iter().enumerate() {
                self.store_field_value(base + fields[i].offset as i64, &fields[i].ty, &a.value)?;
            }
            Ok(())
        }
    }

    fn store_field_value(&mut self, dst: i64, fty: &Type, v: &Expr) -> Result<(), Error> {
        let vt = self.expr(v, Some(fty))?;
        check_assign(fty, &vt, v.pos())?;
        self.store_elem(dst, fty);
        Ok(())
    }

    /// Looks up a variant by bare name across all enums.
    fn find_variant(&self, name: &str, pos: Pos) -> Result<Option<(String, VariantInfo)>, Error> {
        let mut hits: Vec<(String, VariantInfo)> = Vec::new();
        for (en, info) in &self.table.enums {
            if let Some(v) = info.variants.iter().find(|v| v.name == name) {
                hits.push((en.clone(), v.clone()));
            }
        }
        match hits.len() {
            0 => Ok(None),
            1 => Ok(hits.pop()),
            _ => Err(Error::new(
                format!("variant `{}` is defined in more than one enum; write `Enum::{}`", name, name),
                pos,
            )),
        }
    }

    /// Looks up a variant that takes no payload (used for bare `Variant` values).
    fn unit_variant(&self, name: &str, pos: Pos) -> Result<Option<(String, VariantInfo)>, Error> {
        match self.find_variant(name, pos)? {
            None => Ok(None),
            Some((en, vi)) => {
                if !vi.fields.is_empty() {
                    return Err(Error::new(
                        format!(
                            "variant `{}` needs {} field(s): write `{}(...)`",
                            name,
                            vi.fields.len(),
                            name
                        ),
                        pos,
                    ));
                }
                Ok(Some((en, vi)))
            }
        }
    }

    fn enum_ctor(&mut self, en: &str, variant: &str, args: &[Arg], pos: Pos) -> Result<Type, Error> {
        let info = match self.table.enums.get(en) {
            Some(i) => i.clone(),
            None => return Err(Error::new(format!("unknown enum `{}`", en), pos)),
        };
        let vi = match info.variants.iter().find(|v| v.name == variant) {
            Some(v) => v.clone(),
            None => return Err(Error::new(format!("enum `{}` has no variant `{}`", en, variant), pos)),
        };
        self.enum_ctor_info(&info.name, &vi, args, pos)
    }

    fn enum_ctor_info(&mut self, en: &str, vi: &VariantInfo, args: &[Arg], pos: Pos) -> Result<Type, Error> {
        let info = match self.table.enums.get(en) {
            Some(i) => i.clone(),
            None => return Err(Error::new(format!("unknown enum `{}`", en), pos)),
        };
        if args.len() != vi.fields.len() {
            return Err(Error::new(
                format!(
                    "variant `{}::{}` has {} field(s), but the constructor gives {}",
                    en,
                    vi.name,
                    vi.fields.len(),
                    args.len()
                ),
                pos,
            ));
        }
        let t = self.alloc_temp(info.size.max(1));
        self.zero_slot(t, info.size);
        self.mov_imm(vi.tag as i64);
        self.emit(&format!("lea {}({}), {}", t, self.bp(), self.cx()));
        self.store_to_addr(&Type::Int);
        let what = format!("variant `{}::{}`", en, vi.name);
        self.emit_fields(t + info.payload_start as i64, &vi.fields, args, &what, pos)?;
        self.emit(&format!("lea {}({}), {}", t, self.bp(), self.ax()));
        Ok(Type::Enum(en.to_string()))
    }

    /// Emits a payload-less enum value (`vi` must have no fields).
    fn emit_enum_value(&mut self, en: &str, vi: &VariantInfo, _args: &[Arg]) -> Result<Type, Error> {
        self.enum_ctor_info(en, vi, &[], Pos { line: 1, col: 1 })
    }

    fn method(&mut self, recv: &Expr, name: &str, args: &[Arg], pos: Pos) -> Result<Type, Error> {
        let rt = self.expr(recv, None)?;
        if !args.is_empty() {
            return Err(Error::new(format!("method `{}` takes no arguments", name), pos));
        }
        if name == "len" {
            match &rt {
                Type::Array(_, n) => {
                    self.mov_imm(*n as i64);
                    return Ok(Type::Usize);
                }
                Type::String => {
                    self.emit("xor %ecx, %ecx");
                    let lp = self.new_label("strlen");
                    let done = self.new_label("strlend");
                    self.label(&lp);
                    self.emit(&format!("cmpb $0, ({})", self.ax()));
                    self.emit(&format!("je {}", done));
                    self.emit(&format!("inc {}", self.ax()));
                    self.emit("inc %ecx");
                    self.emit(&format!("jmp {}", lp));
                    self.label(&done);
                    self.emit(&format!("mov {}, {}", self.cx(), self.ax()));
                    return Ok(Type::Usize);
                }
                other => {
                    return Err(Error::new(format!("type {} has no method `len`", other.display()), pos))
                }
            }
        }
        if let Some(to) = cast_method(name) {
            self.cast_value(&rt, &to, pos)?;
            return Ok(to);
        }
        Err(Error::new(
            format!(
                "type {} has no method `{}`; available methods: len, to_int, to_float, to_bool, to_char, to_int8..to_int64, to_uint8..to_uint64, to_usize, to_isize",
                rt.display(),
                name
            ),
            pos,
        ))
    }

    /// Casts the value in `%rax` from `from` to `to`.
    fn cast_value(&mut self, from: &Type, to: &Type, pos: Pos) -> Result<(), Error> {
        if from == to {
            return Ok(());
        }
        match to {
            Type::Float => match from {
                Type::Float => Ok(()),
                t if t.is_int() || *t == Type::Bool => {
                    let slot = self.alloc_temp(8);
                    if self.w64() {
                        self.emit("cvtsi2sd %rax, %xmm0");
                    } else {
                        self.emit("cvtsi2sd %eax, %xmm0");
                    }
                    self.emit(&format!("movsd %xmm0, {}({})", slot, self.bp()));
                    self.emit(&format!("lea {}({}), {}", slot, self.bp(), self.ax()));
                    Ok(())
                }
                _ => Err(cast_err(from, to, pos)),
            },
            Type::Bool => match from {
                Type::Bool => Ok(()),
                Type::Float => {
                    self.emit(&format!("movsd ({}), %xmm0", self.ax()));
                    self.emit("xorpd %xmm1, %xmm1");
                    self.emit("ucomisd %xmm1, %xmm0");
                    self.emit("setne %al");
                    self.emit("setp %cl");
                    self.emit("or %cl, %al");
                    if self.w64() {
                        self.emit("movzbq %al, %rax");
                    } else {
                        self.emit("movzbl %al, %eax");
                    }
                    Ok(())
                }
                t if t.is_int() || matches!(t, Type::Ptr(_, _) | Type::String | Type::Fn) => {
                    self.emit(&format!("test {}, {}", self.ax(), self.ax()));
                    self.emit("setne %al");
                    if self.w64() {
                        self.emit("movzbq %al, %rax");
                    } else {
                        self.emit("movzbl %al, %eax");
                    }
                    Ok(())
                }
                _ => Err(cast_err(from, to, pos)),
            },
            Type::Ptr(_, _) | Type::String => match from {
                Type::Ptr(_, _) | Type::String | Type::Fn => Ok(()),
                t if t.is_int() || *t == Type::Bool => Ok(()),
                _ => Err(cast_err(from, to, pos)),
            },
            t if t.is_int() => match from {
                Type::Float => {
                    self.emit(&format!("movsd ({}), %xmm0", self.ax()));
                    if self.w64() {
                        self.emit("cvttsd2si %xmm0, %rax");
                    } else {
                        self.emit("cvttsd2si %xmm0, %eax");
                    }
                    self.norm(t);
                    Ok(())
                }
                Type::Bool => {
                    self.norm(t);
                    Ok(())
                }
                f if f.is_int() || matches!(f, Type::Ptr(_, _) | Type::String | Type::Fn) => {
                    self.norm(t);
                    Ok(())
                }
                _ => Err(cast_err(from, to, pos)),
            },
            _ => Err(cast_err(from, to, pos)),
        }
    }

    // -----------------------------------------------------------------------
    // match
    // -----------------------------------------------------------------------

    fn match_expr(&mut self, scrutinee: &Expr, arms: &[Arm], pos: Pos, want: Option<&Type>) -> Result<Type, Error> {
        if arms.is_empty() {
            return Err(Error::new("`match` needs at least one arm", pos));
        }
        let st = self.expr(scrutinee, None)?;
        if st == Type::Unit || st == Type::Never {
            return Err(Error::new("`match` needs a value to match on", scrutinee.pos()));
        }
        let sz = self.slot_size(&st);
        let scrut = self.alloc_temp(sz);
        self.store_value(scrut, &st);
        let cur = self.alloc_temp(self.word);
        self.emit(&format!("lea {}({}), {}", scrut, self.bp(), self.ax()));
        self.store_word(cur);
        let end = self.new_label("mend");
        let mut res: Option<(i64, Type)> = None;
        let mut all_never = true;
        for arm in arms {
            let next = self.new_label("arm");
            self.scopes.push(HashMap::new());
            self.bind_pattern(&arm.pattern, &st, cur, &next, arm.pos)?;
            let arm_want = want.cloned().or_else(|| res.as_ref().map(|(_, t)| t.clone()));
            let bt = self.expr(&arm.body, arm_want.as_ref())?;
            if bt != Type::Never {
                all_never = false;
            }
            if bt != Type::Unit && bt != Type::Never {
                match &res {
                    None => {
                        let off = self.alloc_temp(self.slot_size(&bt));
                        self.store_value(off, &bt);
                        res = Some((off, bt));
                    }
                    Some((off, rt)) => {
                        unify(rt, &bt, arm.pos, "`match` arms")?;
                        let rt = rt.clone();
                        self.store_value(*off, &rt);
                    }
                }
            } else if res.is_none() && bt == Type::Unit {
                // arm produces nothing
            }
            self.scopes.pop();
            self.emit(&format!("jmp {}", end));
            self.label(&next);
        }
        self.check_exhaustive(&st, arms, pos)?;
        self.label(&end);
        match &res {
            Some((off, t)) => {
                let t = t.clone();
                self.load_value(*off, &t);
                Ok(t)
            }
            None => Ok(if all_never { Type::Never } else { Type::Unit }),
        }
    }

    fn check_exhaustive(&self, ty: &Type, arms: &[Arm], pos: Pos) -> Result<(), Error> {
        for a in arms {
            if matches!(a.pattern, Pattern::Wildcard | Pattern::Binding(_)) {
                return Ok(());
            }
        }
        match ty {
            Type::Enum(en) => {
                let info = &self.table.enums[en];
                let mut covered = vec![false; info.variants.len()];
                for a in arms {
                    if let Pattern::Variant { enum_name, name, .. } = &a.pattern {
                        if enum_name.as_deref().map(|g| g == en).unwrap_or(true) {
                            if let Some(i) = info.variants.iter().position(|v| v.name == *name) {
                                covered[i] = true;
                            }
                        }
                    }
                }
                if covered.iter().all(|c| *c) {
                    return Ok(());
                }
            }
            Type::Bool => {
                let (mut t, mut f) = (false, false);
                for a in arms {
                    match a.pattern {
                        Pattern::Bool(true) => t = true,
                        Pattern::Bool(false) => f = true,
                        _ => {}
                    }
                }
                if t && f {
                    return Ok(());
                }
            }
            _ => {}
        }
        Err(Error::new(
            "non-exhaustive `match`: cover every case or add a `_ =>` arm",
            pos,
        ))
    }

    /// Tests the pattern against the value at the address stored in the word
    /// slot `addr` (of type `ty`), jumping to `fail` when it does not match,
    /// and binds its variables in the current scope.
    fn bind_pattern(&mut self, pat: &Pattern, ty: &Type, addr: i64, fail: &str, arm_pos: Pos) -> Result<(), Error> {
        match pat {
            Pattern::Wildcard => Ok(()),
            Pattern::Binding(name) => {
                if name.starts_with("__") {
                    return Err(Error::new(
                        format!("variable name `{}` is reserved: names starting with `__` are for intrinsics", name),
                        arm_pos,
                    ));
                }
                let off = self.alloc_temp(self.slot_size(ty));
                self.load_word(addr);
                if ty.is_by_ref() {
                    let n = self.table.size_of(ty).unwrap_or(1);
                    self.copy_from_rax(off, n);
                } else {
                    self.load_from_addr(ty);
                    self.store_slot(off, ty);
                }
                self.scopes
                    .last_mut()
                    .unwrap()
                    .insert(name.clone(), Var { ty: ty.clone(), off, mutable: false, indirect: false });
                Ok(())
            }
            Pattern::Int(v) => self.pattern_int(*v, ty, addr, fail, arm_pos),
            Pattern::Bool(b) => self.pattern_int(i64::from(*b), ty, addr, fail, arm_pos),
            Pattern::Str(bytes) => {
                if *ty != Type::String {
                    return Err(Error::new(
                        format!("a string pattern cannot match a value of type {}", ty.display()),
                        arm_pos,
                    ));
                }
                let idx = intern(&mut self.strings, bytes);
                self.load_word(addr);
                self.load_from_addr(ty);
                if self.w64() {
                    self.emit(&format!("lea .Lstr{}(%rip), %rcx", idx));
                } else {
                    self.emit(&format!("mov $.Lstr{}, %ecx", idx));
                }
                self.uses_strcmp = true;
                self.emit("call .Lrt_strcmp");
                self.emit(&format!("test {}, {}", self.ax(), self.ax()));
                self.emit(&format!("jne {}", fail));
                Ok(())
            }
            Pattern::Variant { enum_name, name, fields, pos } => {
                let en = match ty {
                    Type::Enum(e) => e.clone(),
                    other => {
                        return Err(Error::new(
                            format!("a variant pattern cannot match a value of type {}", other.display()),
                            *pos,
                        ))
                    }
                };
                if let Some(given) = enum_name {
                    if *given != en {
                        return Err(Error::new(
                            format!("the pattern names enum `{}` but the value has type {}", given, en),
                            *pos,
                        ));
                    }
                }
                let info = self.table.enums[&en].clone();
                let vi = match info.variants.iter().find(|v| v.name == *name) {
                    Some(v) => v.clone(),
                    None => return Err(Error::new(format!("enum `{}` has no variant `{}`", en, name), *pos)),
                };
                if fields.len() != vi.fields.len() {
                    if fields.is_empty() && !vi.fields.is_empty() {
                        return Err(Error::new(
                            format!(
                                "variant `{}` has {} field(s); match them with `{}(...)`",
                                name,
                                vi.fields.len(),
                                name
                            ),
                            *pos,
                        ));
                    }
                    return Err(Error::new(
                        format!(
                            "variant `{}` has {} field(s) but the pattern gives {}",
                            name,
                            vi.fields.len(),
                            fields.len()
                        ),
                        *pos,
                    ));
                }
                self.load_word(addr);
                self.load_from_addr(&Type::Int);
                self.cmp_imm(vi.tag as i64);
                self.emit(&format!("jne {}", fail));
                for (i, sub) in fields.iter().enumerate() {
                    let f = &vi.fields[i];
                    let sub_addr = self.alloc_temp(self.word);
                    self.load_word(addr);
                    let off = info.payload_start + f.offset;
                    if off != 0 {
                        self.emit(&format!("add ${}, {}", off, self.ax()));
                    }
                    self.store_word(sub_addr);
                    self.bind_pattern(sub, &f.ty, sub_addr, fail, *pos)?;
                }
                Ok(())
            }
        }
    }

    fn pattern_int(&mut self, v: i64, ty: &Type, addr: i64, fail: &str, arm_pos: Pos) -> Result<(), Error> {
        if !(ty.is_int() || *ty == Type::Bool) {
            return Err(Error::new(
                format!("an integer pattern cannot match a value of type {}", ty.display()),
                arm_pos,
            ));
        }
        self.load_word(addr);
        self.load_from_addr(ty);
        self.cmp_imm(v);
        self.emit(&format!("jne {}", fail));
        Ok(())
    }

    // -----------------------------------------------------------------------
    // intrinsics
    // -----------------------------------------------------------------------

    /// Evaluates intrinsic arguments into frame slots (all must be word-sized).
    fn arg_slots(&mut self, name: &str, args: &[Arg], pos: Pos) -> Result<Vec<(i64, Type)>, Error> {
        let want = intrinsic_arity(name).unwrap_or(0);
        if args.len() != want {
            return Err(Error::new(
                format!("intrinsic `{}` expects {} argument(s), got {}", name, want, args.len()),
                pos,
            ));
        }
        let mut slots = Vec::new();
        for a in args {
            if a.name.is_some() {
                return Err(Error::new(
                    format!("intrinsic `{}` does not take named arguments", name),
                    a.value.pos(),
                ));
            }
            let t = self.expr(&a.value, None)?;
            if t.is_by_ref() || t == Type::Unit || t == Type::Never {
                return Err(Error::new(
                    format!("intrinsic `{}` needs word-sized arguments, found {}", name, t.display()),
                    a.value.pos(),
                ));
            }
            let off = self.alloc_temp(self.word);
            self.store_word(off);
            slots.push((off, t));
        }
        Ok(slots)
    }

    fn intrinsic(&mut self, name: &str, args: &[Arg], pos: Pos) -> Result<Type, Error> {
        if !INTRINSICS.contains(&name) {
            return Err(Error::new(
                format!(
                    "unknown intrinsic `{}`; the native runtime provides: {}",
                    name,
                    INTRINSICS.join(", ")
                ),
                pos,
            ));
        }
        if PRIVILEGED.contains(&name) && self.target != Target::I686None {
            return Err(Error::new(
                format!(
                    "intrinsic `{}` is only available for bare-metal targets (build with `--target i686-unknown-none`)",
                    name
                ),
                pos,
            ));
        }
        if matches!(name, "__syscall3" | "__syscall6") && self.target != Target::X86_64Linux {
            return Err(Error::new(
                format!("intrinsic `{}` is only available for `--target x86_64-linux`", name),
                pos,
            ));
        }
        if !self.w64()
            && matches!(name, "__read64" | "__write64" | "__read_volatile64" | "__write_volatile64")
        {
            return Err(Error::new(
                format!("intrinsic `{}` needs 64-bit words; it is not available on i686-unknown-none", name),
                pos,
            ));
        }
        if name == "__int" {
            let n = match eval_const_expr(&args[0].value, &self.consts) {
                Ok(ConstVal::Int(v)) if (0..=255).contains(&v) => v,
                _ => {
                    return Err(Error::new(
                        "`__int` needs a constant interrupt number between 0 and 255",
                        args[0].value.pos(),
                    ))
                }
            };
            self.emit(&format!("int ${}", n));
            return Ok(Type::Unit);
        }
        let slots = self.arg_slots(name, args, pos)?;
        let ax = self.ax();
        let w64 = self.w64();
        let zx = |me: &mut Self, r: &str| {
            if w64 {
                me.emit(&format!("movzbq {}, %rax", r));
            } else {
                me.emit(&format!("movzbl {}, %eax", r));
            }
        };
        match name {
            "__halt" => {
                self.emit("cli");
                self.emit("hlt");
                Ok(Type::Unit)
            }
            "__hlt" => {
                self.emit("hlt");
                Ok(Type::Unit)
            }
            "__nop" => {
                self.emit("nop");
                Ok(Type::Unit)
            }
            "__cli" | "__irq_disable" => {
                self.emit("cli");
                Ok(Type::Unit)
            }
            "__sti" | "__irq_enable" => {
                self.emit("sti");
                Ok(Type::Unit)
            }
            "__irq_save" => {
                if w64 {
                    self.emit("pushfq");
                    self.emit("pop %rax");
                } else {
                    self.emit("pushfl");
                    self.emit("pop %eax");
                }
                self.emit("cli");
                Ok(Type::Int)
            }
            "__irq_restore" => {
                self.load_word(slots[0].0);
                if w64 {
                    self.emit("push %rax");
                    self.emit("popfq");
                } else {
                    self.emit("push %eax");
                    self.emit("popfl");
                }
                Ok(Type::Unit)
            }
            "__iret" => {
                self.emit(if w64 { "iretq" } else { "iret" });
                Ok(Type::Never)
            }
            "__isr_return" => {
                if w64 {
                    self.emit("mov %rbp, %rsp");
                    self.emit("pop %rbp");
                    self.emit("iretq");
                } else {
                    self.emit("mov %ebp, %esp");
                    self.emit("pop %ebp");
                    self.emit("iret");
                }
                Ok(Type::Never)
            }
            "__pusha" => {
                if w64 {
                    for r in ["%rax", "%rcx", "%rdx", "%rbx", "%rbp", "%rsi", "%rdi"] {
                        self.emit(&format!("push {}", r));
                    }
                } else {
                    self.emit("pusha");
                }
                Ok(Type::Unit)
            }
            "__popa" => {
                if w64 {
                    for r in ["%rdi", "%rsi", "%rbp", "%rbx", "%rdx", "%rcx", "%rax"] {
                        self.emit(&format!("pop {}", r));
                    }
                } else {
                    self.emit("popa");
                }
                Ok(Type::Unit)
            }
            "__rdtsc" => {
                self.emit("rdtsc");
                if w64 {
                    self.emit("shl $32, %rdx");
                    self.emit("or %rdx, %rax");
                }
                Ok(Type::Int)
            }
            "__esp" => {
                if w64 {
                    self.emit("mov %rsp, %rax");
                } else {
                    self.emit("mov %esp, %eax");
                }
                Ok(Type::Int)
            }
            "__ud2" => {
                self.emit("ud2");
                Ok(Type::Unit)
            }
            "__strlen" => {
                self.load_word(slots[0].0);
                self.emit("xor %ecx, %ecx");
                let lp = self.new_label("strlen");
                let done = self.new_label("strlend");
                self.label(&lp);
                self.emit(&format!("cmpb $0, ({})", ax));
                self.emit(&format!("je {}", done));
                self.emit(&format!("inc {}", ax));
                self.emit("inc %ecx");
                self.emit(&format!("jmp {}", lp));
                self.label(&done);
                self.emit(&format!("mov {}, {}", self.cx(), ax));
                Ok(Type::Int)
            }
            "__read8" | "__read_volatile8" => {
                self.load_word(slots[0].0);
                self.load_from_addr(&Type::U8);
                Ok(Type::Int)
            }
            "__read16" | "__read_volatile16" => {
                self.load_word(slots[0].0);
                self.load_from_addr(&Type::U16);
                Ok(Type::Int)
            }
            "__read32" | "__read_volatile32" => {
                self.load_word(slots[0].0);
                self.load_from_addr(&Type::U32);
                Ok(Type::Int)
            }
            "__read64" | "__read_volatile64" => {
                self.load_word(slots[0].0);
                self.load_from_addr(&Type::I64);
                Ok(Type::Int)
            }
            "__write8" | "__write_volatile8" => {
                self.load_word(slots[0].0);
                self.load_cx(slots[1].0);
                self.emit(&format!("movb %cl, ({})", ax));
                Ok(Type::Unit)
            }
            "__write16" | "__write_volatile16" => {
                self.load_word(slots[0].0);
                self.load_cx(slots[1].0);
                self.emit(&format!("movw %cx, ({})", ax));
                Ok(Type::Unit)
            }
            "__write32" | "__write_volatile32" => {
                self.load_word(slots[0].0);
                self.load_cx(slots[1].0);
                self.emit(&format!("movl %ecx, ({})", ax));
                Ok(Type::Unit)
            }
            "__write64" | "__write_volatile64" => {
                self.load_word(slots[0].0);
                self.load_cx(slots[1].0);
                self.emit(&format!("movq %rcx, ({})", ax));
                Ok(Type::Unit)
            }
            "__inb" | "__port_in8" => {
                self.load_word(slots[0].0);
                let (a, d) = (self.ax(), self.dx());
                self.emit(&format!("mov {}, {}", a, d));
                self.emit("inb %dx, %al");
                zx(self, "%al");
                Ok(Type::Int)
            }
            "__inw" | "__port_in16" => {
                self.load_word(slots[0].0);
                let (a, d) = (self.ax(), self.dx());
                self.emit(&format!("mov {}, {}", a, d));
                self.emit("inw %dx, %ax");
                if w64 {
                    self.emit("movzwq %ax, %rax");
                } else {
                    self.emit("movzwl %ax, %eax");
                }
                Ok(Type::Int)
            }
            "__inl" | "__port_in32" => {
                self.load_word(slots[0].0);
                let (a, d) = (self.ax(), self.dx());
                self.emit(&format!("mov {}, {}", a, d));
                self.emit("inl %dx, %eax");
                if w64 {
                    self.emit("movl %eax, %eax");
                }
                Ok(Type::Int)
            }
            "__outb" | "__port_out8" => {
                self.load_word(slots[0].0);
                let (a, d) = (self.ax(), self.dx());
                self.emit(&format!("mov {}, {}", a, d));
                self.load_word(slots[1].0);
                self.emit("outb %al, %dx");
                Ok(Type::Unit)
            }
            "__outw" | "__port_out16" => {
                self.load_word(slots[0].0);
                let (a, d) = (self.ax(), self.dx());
                self.emit(&format!("mov {}, {}", a, d));
                self.load_word(slots[1].0);
                self.emit("outw %ax, %dx");
                Ok(Type::Unit)
            }
            "__outl" | "__port_out32" => {
                self.load_word(slots[0].0);
                let (a, d) = (self.ax(), self.dx());
                self.emit(&format!("mov {}, {}", a, d));
                self.load_word(slots[1].0);
                self.emit("outl %eax, %dx");
                Ok(Type::Unit)
            }
            "__memcpy" => {
                self.load_di(slots[0].0);
                self.load_si(slots[1].0);
                self.load_cx(slots[2].0);
                self.emit("rep movsb");
                self.load_word(slots[0].0);
                Ok(Type::Int)
            }
            "__memset" => {
                self.load_di(slots[0].0);
                self.load_word(slots[1].0);
                self.load_cx(slots[2].0);
                self.emit("rep stosb");
                self.load_word(slots[0].0);
                Ok(Type::Int)
            }
            "__memcmp" => {
                self.load_si(slots[0].0);
                self.load_di(slots[1].0);
                self.load_cx(slots[2].0);
                let lp = self.new_label("memcmp");
                let eq = self.new_label("memcmpeq");
                let done = self.new_label("memcmpend");
                self.label(&lp);
                let cx = self.cx();
                self.emit(&format!("test {}, {}", cx, cx));
                self.emit(&format!("jz {}", eq));
                let (si, di) = (self.si(), self.di());
                self.emit(&format!("movzbl ({}), %eax", si));
                self.emit(&format!("movzbl ({}), %edx", di));
                self.emit("sub %edx, %eax");
                self.emit(&format!("jnz {}", done));
                self.emit(&format!("inc {}", si));
                self.emit(&format!("inc {}", di));
                self.emit(&format!("dec {}", cx));
                self.emit(&format!("jmp {}", lp));
                self.label(&eq);
                self.emit("xor %eax, %eax");
                self.label(&done);
                if w64 {
                    self.emit("movslq %eax, %rax");
                }
                Ok(Type::Int)
            }
            "__cpuid" => {
                self.load_word(slots[0].0);
                self.load_cx(slots[1].0);
                self.emit("cpuid");
                self.load_di(slots[2].0);
                let (d, b) = (self.di(), self.bx());
                self.emit(&format!("movl %eax, ({})", d));
                self.emit(&format!("movl {}, 4({})", b, d));
                self.emit(&format!("movl %ecx, 8({})", d));
                self.emit(&format!("movl %edx, 12({})", d));
                self.emit("xor %eax, %eax");
                Ok(Type::Int)
            }
            "__syscall3" => {
                self.load_word(slots[0].0);
                self.load_di(slots[1].0);
                self.load_si(slots[2].0);
                self.load_dx(slots[3].0);
                self.emit("syscall");
                Ok(Type::Int)
            }
            "__syscall6" => {
                self.load_word(slots[0].0);
                self.load_di(slots[1].0);
                self.load_si(slots[2].0);
                self.load_dx(slots[3].0);
                let bp = self.bp();
                self.emit(&format!("movq {}({}), %r10", slots[4].0, bp));
                self.emit(&format!("movq {}({}), %r8", slots[5].0, bp));
                self.emit(&format!("movq {}({}), %r9", slots[6].0, bp));
                self.emit("syscall");
                Ok(Type::Int)
            }
            "__strcmp" => {
                self.load_word(slots[0].0);
                self.load_cx(slots[1].0);
                self.uses_strcmp = true;
                self.emit("call .Lrt_strcmp");
                Ok(Type::Int)
            }
            "__lgdt" | "__lidt" | "__sgdt" | "__sidt" | "__ltr"
            | "__load_data_segments" | "__read_cr0" | "__read_cr2" | "__read_cr3" | "__read_cr4"
            | "__write_cr0" | "__write_cr2" | "__write_cr3" | "__write_cr4" | "__invlpg" => {
                self.privileged_one(name, &slots, pos)
            }
            _ => Err(Error::new(format!("unknown intrinsic `{}`", name), pos)),
        }
    }

    fn privileged_one(&mut self, name: &str, slots: &[(i64, Type)], pos: Pos) -> Result<Type, Error> {
        let w64 = self.w64();
        let ax = self.ax();
        let load0 = slots.first().map(|s| s.0).unwrap_or(0);
        match name {
            "__lgdt" => {
                self.load_word(load0);
                self.emit(&format!("lgdt ({})", ax));
                Ok(Type::Unit)
            }
            "__lidt" => {
                self.load_word(load0);
                self.emit(&format!("lidt ({})", ax));
                Ok(Type::Unit)
            }
            "__sgdt" => {
                self.load_word(load0);
                self.emit(&format!("sgdt ({})", ax));
                Ok(Type::Unit)
            }
            "__sidt" => {
                self.load_word(load0);
                self.emit(&format!("sidt ({})", ax));
                Ok(Type::Unit)
            }
            "__ltr" => {
                self.load_word(load0);
                self.emit("ltr %ax");
                Ok(Type::Unit)
            }
            "__load_data_segments" => {
                self.load_word(load0);
                for seg in ["%ds", "%es", "%fs", "%gs", "%ss"] {
                    self.emit(&format!("mov %ax, {}", seg));
                }
                Ok(Type::Unit)
            }
            "__read_cr0" | "__read_cr2" | "__read_cr3" | "__read_cr4" => {
                let cr = &name["__read_".len()..];
                if w64 {
                    self.emit(&format!("mov %{}, %rax", cr));
                } else {
                    self.emit(&format!("mov %{}, %eax", cr));
                }
                Ok(Type::Int)
            }
            "__write_cr0" | "__write_cr2" | "__write_cr3" | "__write_cr4" => {
                let cr = &name["__write_".len()..];
                self.load_word(load0);
                if w64 {
                    self.emit(&format!("mov %rax, %{}", cr));
                } else {
                    self.emit(&format!("mov %eax, %{}", cr));
                }
                Ok(Type::Unit)
            }
            "__invlpg" => {
                self.load_word(load0);
                self.emit(&format!("invlpg ({})", ax));
                Ok(Type::Unit)
            }
            other => Err(Error::new(format!("unknown intrinsic `{}`", other), pos)),
        }
    }

    // -----------------------------------------------------------------------
    // runtime helpers
    // -----------------------------------------------------------------------

    /// Assembly for the failure path that prints `msg` to stderr and exits
    /// with `code` (x86_64), or reports through the debug port and halts (i686).
    fn trap_code(&mut self, code: i64, msg: &[u8]) -> String {
        let mut s = String::new();
        if self.w64() {
            let idx = intern(&mut self.strings, msg);
            s.push_str(&format!("  lea .Lstr{}(%rip), %rsi\n", idx));
            s.push_str(&format!("  mov ${}, %edx\n", msg.len() + 1));
            s.push_str("  mov $2, %edi\n  mov $1, %eax\n  syscall\n");
            s.push_str(&format!("  mov ${}, %edi\n  mov $60, %eax\n  syscall\n", code));
        } else {
            self.label += 1;
            let l = format!(".Ltrap_{}", self.label);
            s.push_str(&format!(
                "  mov $0xE9, %dx\n  mov $0x42, %al\n  outb %al, %dx\n{}:\n  cli\n  hlt\n  jmp {}\n",
                l, l
            ));
        }
        s
    }

    fn runtime_helpers(&mut self) -> String {
        let mut out = String::new();
        let w64 = self.w64();
        let w = self.word;
        if self.uses_strcmp {
            out.push_str("\n// runtime: compare two NUL-terminated strings (rax = a, rcx = b -> rax = *a - *b)\n");
            out.push_str(".Lrt_strcmp:\n");
            out.push_str("  mov %rax, %rsi\n  mov %rcx, %rdi\n");
            out.push_str(".Lrt_strcmp_loop:\n");
            out.push_str("  movzbl (%rsi), %eax\n  movzbl (%rdi), %edx\n");
            out.push_str("  cmp %edx, %eax\n  jne .Lrt_strcmp_done\n  test %eax, %eax\n  jz .Lrt_strcmp_done\n");
            out.push_str("  inc %rsi\n  inc %rdi\n  jmp .Lrt_strcmp_loop\n");
            out.push_str(".Lrt_strcmp_done:\n  sub %edx, %eax\n");
            if w64 {
                out.push_str("  movslq %eax, %rax\n");
            }
            out.push_str("  ret\n");
        }
        if self.uses_concat {
            // Concatenates two strings into the static string arena. The
            // arena is a flat byte buffer in `.bss` with a bump pointer; when
            // it would overflow, the bump pointer restarts at zero.
            out.push_str("\n// runtime: concatenate two strings into the string arena (rax = a, rcx = b -> rax = a + b)\n");
            out.push_str(".Lrt_concat:\n");
            out.push_str("  push %rax\n  push %rcx\n");
            out.push_str("  mov %rax, %rsi\n  xor %edx, %edx\n");
            out.push_str(".Lrt_concat_la:\n");
            out.push_str("  cmpb $0, (%rsi)\n  je .Lrt_concat_la_end\n  inc %rsi\n  inc %rdx\n  jmp .Lrt_concat_la\n");
            out.push_str(".Lrt_concat_la_end:\n");
            out.push_str("  mov (%rsp), %rdi\n  xor %ecx, %ecx\n");
            out.push_str(".Lrt_concat_lb:\n");
            out.push_str("  cmpb $0, (%rdi)\n  je .Lrt_concat_lb_end\n  inc %rdi\n  inc %rcx\n  jmp .Lrt_concat_lb\n");
            out.push_str(".Lrt_concat_lb_end:\n");
            out.push_str("  add %rcx, %rdx\n  inc %rdx\n");
            if w64 {
                out.push_str("  movq .Lstr_arena_next(%rip), %rax\n");
            } else {
                out.push_str("  movl .Lstr_arena_next, %eax\n");
            }
            out.push_str(&format!("  mov %rax, %rsi\n  add %rdx, %rsi\n  cmp ${}, %rsi\n  jbe .Lrt_concat_room\n", STRING_ARENA));
            out.push_str("  xor %eax, %eax\n  mov %rdx, %rsi\n");
            out.push_str(".Lrt_concat_room:\n");
            if w64 {
                out.push_str("  movq %rsi, .Lstr_arena_next(%rip)\n");
                out.push_str("  lea .Lstr_arena(%rip), %rcx\n");
            } else {
                out.push_str("  movl %esi, .Lstr_arena_next\n");
                out.push_str("  mov $.Lstr_arena, %ecx\n");
            }
            out.push_str("  add %rax, %rcx\n  mov %rcx, %rax\n  mov %rcx, %rdi\n");
            out.push_str(&format!("  mov {}(%rsp), %rsi\n", w));
            out.push_str(".Lrt_concat_ca:\n");
            out.push_str("  movb (%rsi), %dl\n  test %dl, %dl\n  jz .Lrt_concat_ca_end\n  movb %dl, (%rdi)\n  inc %rsi\n  inc %rdi\n  jmp .Lrt_concat_ca\n");
            out.push_str(".Lrt_concat_ca_end:\n");
            out.push_str("  mov (%rsp), %rsi\n");
            out.push_str(".Lrt_concat_cb:\n");
            out.push_str("  movb (%rsi), %dl\n  test %dl, %dl\n  jz .Lrt_concat_cb_end\n  movb %dl, (%rdi)\n  inc %rsi\n  inc %rdi\n  jmp .Lrt_concat_cb\n");
            out.push_str(".Lrt_concat_cb_end:\n");
            out.push_str(&format!("  movb $0, (%rdi)\n  add ${}, %rsp\n  ret\n", 2 * w));
        }
        if self.uses_bounds {
            out.push_str("\n// runtime: index out of bounds\n.Lpanic_bounds:\n");
            let trap = self.trap_code(134, b"panic: index out of bounds\n");
            out.push_str(&trap);
        }
        out
    }
}

fn cast_err(from: &Type, to: &Type, pos: Pos) -> Error {
    Error::new(format!("cannot cast {} to {}", from.display(), to.display()), pos)
}

/// Type names that can be used in a cast or conversion call such as `Int(x)`.
fn cast_type(name: &str) -> Option<Type> {
    Some(match name {
        "Int" => Type::Int,
        "i8" | "Int8" | "int8" => Type::I8,
        "i16" | "Int16" | "int16" => Type::I16,
        "i32" | "Int32" | "int32" => Type::I32,
        "i64" | "Int64" | "int64" => Type::I64,
        "u8" | "UInt8" | "uint8" => Type::U8,
        "u16" | "UInt16" | "uint16" => Type::U16,
        "u32" | "UInt32" | "uint32" => Type::U32,
        "u64" | "UInt64" | "uint64" => Type::U64,
        "usize" | "Usize" => Type::Usize,
        "isize" | "Isize" => Type::Isize,
        "Char" | "char" => Type::Char,
        "Float" | "f64" | "Float64" => Type::Float,
        "Bool" | "bool" => Type::Bool,
        _ => return None,
    })
}

/// Method names that convert a value to another type.
fn cast_method(name: &str) -> Option<Type> {
    Some(match name {
        "to_int" => Type::Int,
        "to_int8" => Type::I8,
        "to_int16" => Type::I16,
        "to_int32" => Type::I32,
        "to_int64" => Type::I64,
        "to_uint8" => Type::U8,
        "to_uint16" => Type::U16,
        "to_uint32" => Type::U32,
        "to_uint64" => Type::U64,
        "to_usize" => Type::Usize,
        "to_isize" => Type::Isize,
        "to_float" | "to_f64" => Type::Float,
        "to_bool" => Type::Bool,
        "to_char" => Type::Char,
        _ => return None,
    })
}

/// Number of arguments each intrinsic takes.
fn intrinsic_arity(name: &str) -> Option<usize> {
    Some(match name {
        "__halt" | "__hlt" | "__cli" | "__sti" | "__irq_enable" | "__irq_disable" | "__irq_save"
        | "__iret" | "__isr_return" | "__pusha" | "__popa" | "__rdtsc" | "__esp" | "__ud2" | "__nop"
        | "__read_cr0" | "__read_cr2" | "__read_cr3" | "__read_cr4" => 0,
        "__strlen" | "__inb" | "__inw" | "__inl" | "__port_in8" | "__port_in16" | "__port_in32" | "__read8"
        | "__read16" | "__read32" | "__read64" | "__read_volatile8" | "__read_volatile16"
        | "__read_volatile32" | "__read_volatile64" | "__irq_restore" | "__lgdt" | "__lidt" | "__sgdt"
        | "__sidt" | "__ltr" | "__load_data_segments" | "__write_cr0" | "__write_cr2" | "__write_cr3"
        | "__write_cr4" | "__invlpg" | "__int" => 1,
        "__outb" | "__outw" | "__outl" | "__port_out8" | "__port_out16" | "__port_out32" | "__write8"
        | "__write16" | "__write32" | "__write64" | "__write_volatile8" | "__write_volatile16"
        | "__write_volatile32" | "__write_volatile64" | "__strcmp" => 2,
        "__memcpy" | "__memset" | "__memcmp" | "__cpuid" => 3,
        "__syscall3" => 4,
        "__syscall6" => 7,
        _ => return None,
    })
}
