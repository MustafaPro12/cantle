//! Code generator: turns a parsed native Cantle program into GNU `as` text.
//!
//! Two targets share one emitter:
//!
//! * `x86_64-linux` — a freestanding 64-bit Linux executable (`_start` calls
//!   `main` and exits with `main`'s result through the `exit` syscall).
//! * `i686-unknown-none` — a 32-bit Multiboot 1 kernel image with a 32 KiB
//!   stack in `.bss`, meant to be booted by QEMU with `-kernel`.
//!
//! The emitter is a simple stack machine: every expression leaves its value in
//! `%rax` / `%eax`, binary operators spill the left side to the stack, and
//! every local variable lives in a slot at a fixed negative offset from the
//! frame pointer. Calls push arguments right to left, so the callee finds
//! argument 0 at `16(%rbp)` (64-bit) or `8(%ebp)` (32-bit).

use std::collections::HashMap;

use crate::parser::{AssignOp, BinOp, Block, ConstDecl, Expr, Func, Program, Stmt, UnOp};
use crate::{Error, Pos, Target};

/// Names the generated runtime uses itself.
const RESERVED_FNS: &[&str] = &["_start", "stack_top", "stack_bottom", "main_halt"];

/// Every intrinsic the native backend knows.
const INTRINSICS: &[&str] = &[
    "__strlen", "__write8", "__write16", "__write32", "__write64", "__read8", "__read16",
    "__read32", "__read64", "__outb", "__outw", "__outl", "__inb", "__inw", "__inl", "__halt",
    "__cli", "__sti", "__nop", "__syscall3", "__memcpy", "__memset", "__memcmp",
];

/// Intrinsics that touch hardware ports or privileged instructions.
const PRIVILEGED: &[&str] = &["__outb", "__outw", "__outl", "__inb", "__inw", "__inl", "__halt", "__cli", "__sti"];

#[derive(Debug, Clone)]
enum ConstVal {
    Int(i64),
    Str(Vec<u8>),
}

#[derive(Debug, Clone, Copy)]
struct VarInfo {
    slot: usize,
    mutable: bool,
}

/// A top-level `var`: a label in `.data` / `.bss` and its initial value.
#[derive(Debug, Clone)]
struct GlobalInfo {
    label: String,
    value: ConstVal,
}

/// Where a name lives: a stack slot or a global label.
#[derive(Debug, Clone)]
enum Place {
    Local(VarInfo),
    Global(String),
}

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

/// Compiles a parsed program into GNU `as` assembly for `target`.
pub fn compile(program: &Program, target: Target) -> Result<String, Error> {
    let mut funcs: HashMap<&str, &Func> = HashMap::new();
    for f in &program.funcs {
        if RESERVED_FNS.contains(&f.name.as_str()) {
            return Err(Error::new(
                format!("`{}` is reserved by the native runtime; rename the function", f.name),
                f.pos,
            ));
        }
        if funcs.insert(f.name.as_str(), f).is_some() {
            return Err(Error::new(format!("function `{}` is defined more than once", f.name), f.pos));
        }
    }
    if !funcs.contains_key("main") {
        return Err(Error::new(
            "missing `main` function: a native program starts at `fn main()`",
            Pos { line: 1, col: 1 },
        ));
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
        if funcs.contains_key(g.name.as_str()) || consts.contains_key(&g.name) || globals.contains_key(&g.name) {
            return Err(Error::new(format!("`{}` is defined more than once", g.name), g.pos));
        }
        let value = match &g.init {
            Some(e) => eval_const_expr(e, &consts).map_err(|mut err| {
                err.message = format!("global `{}`: {}", g.name, err.message);
                err
            })?,
            None => ConstVal::Int(0),
        };
        globals.insert(g.name.clone(), GlobalInfo { label: format!(".Lglob_{}", i), value });
    }
    let mut em = Emitter {
        target,
        funcs,
        consts,
        globals,
        strings: Vec::new(),
        out: String::new(),
        label: 0,
        scopes: Vec::new(),
        next_slot: 0,
        ret_label: String::new(),
        loops: Vec::new(),
    };
    let mut text = String::new();
    for f in &program.funcs {
        text.push_str(&em.function(f)?);
    }
    // Global variables: non-zero integers and string pointers go to `.data`,
    // zero-initialized words to `.bss`.
    let word = em.word();
    let dir = if em.w64() { "quad" } else { "long" };
    let mut data = String::new();
    let mut bss = String::new();
    for g in &program.globals {
        let info = &em.globals[&g.name];
        match &info.value {
            ConstVal::Int(0) => {
                bss.push_str(&format!(".align {}\n{}:\n  .skip {}\n", word, info.label, word));
            }
            ConstVal::Int(v) => {
                data.push_str(&format!(".align {}\n{}:\n  .{} {}\n", word, info.label, dir, v));
            }
            ConstVal::Str(bytes) => {
                let idx = intern(&mut em.strings, bytes);
                data.push_str(&format!(".align {}\n{}:\n  .{} .Lstr{}\n", word, info.label, dir, idx));
            }
        }
    }
    let mut asm = String::new();
    asm.push_str(&header(target));
    asm.push_str(&text);
    if !data.is_empty() {
        asm.push_str("\n.section .data\n");
        asm.push_str(&data);
    }
    if !bss.is_empty() {
        asm.push_str("\n.section .bss\n");
        asm.push_str(&bss);
    }
    if !em.strings.is_empty() {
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
    }
    asm.push_str(footer(target));
    Ok(asm)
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
        map.insert(c.name.clone(), v);
    }
    Ok(map)
}

fn eval_const_expr(e: &Expr, env: &HashMap<String, ConstVal>) -> Result<ConstVal, Error> {
    let pos = e.pos();
    let int_of = |e: &Expr| -> Result<i64, Error> {
        match eval_const_expr(e, env)? {
            ConstVal::Int(v) => Ok(v),
            ConstVal::Str(_) => Err(Error::new("a string constant cannot be used in integer arithmetic", e.pos())),
        }
    };
    match e {
        Expr::Int(v, _) => Ok(ConstVal::Int(*v)),
        Expr::Bool(b, _) => Ok(ConstVal::Int(if *b { 1 } else { 0 })),
        Expr::Str(s, _) => Ok(ConstVal::Str(s.clone())),
        Expr::Var(n, p) => match env.get(n) {
            Some(v) => Ok(v.clone()),
            None => Err(Error::new(format!("unknown constant `{}` in a constant expression", n), *p)),
        },
        Expr::Unary(op, inner, _) => {
            if *op == UnOp::Addr {
                return Err(Error::new("`&` cannot be used in a constant expression", pos));
            }
            let v = int_of(inner)?;
            Ok(ConstVal::Int(match op {
                UnOp::Neg => v.wrapping_neg(),
                UnOp::Not => i64::from(v == 0),
                UnOp::BitNot => !v,
                UnOp::Addr => 0,
            }))
        }
        Expr::Binary(op, l, r, _) => {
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

// ---------------------------------------------------------------------------
// emitter
// ---------------------------------------------------------------------------

struct Emitter<'a> {
    target: Target,
    funcs: HashMap<&'a str, &'a Func>,
    consts: HashMap<String, ConstVal>,
    globals: HashMap<String, GlobalInfo>,
    strings: Vec<Vec<u8>>,
    out: String,
    label: usize,
    scopes: Vec<HashMap<String, VarInfo>>,
    next_slot: usize,
    ret_label: String,
    /// (continue label, break label) of each enclosing loop.
    loops: Vec<(String, String)>,
}

impl<'a> Emitter<'a> {
    fn w64(&self) -> bool {
        self.target.is_64()
    }

    fn word(&self) -> usize {
        if self.w64() {
            8
        } else {
            4
        }
    }

    fn sfx(&self) -> &'static str {
        if self.w64() {
            "q"
        } else {
            "l"
        }
    }

    /// Register name for the current word size (`"ax"` → `%rax` / `%eax`).
    fn r(&self, short: &str) -> &'static str {
        let w64 = self.w64();
        match (short, w64) {
            ("ax", true) => "%rax",
            ("ax", false) => "%eax",
            ("cx", true) => "%rcx",
            ("cx", false) => "%ecx",
            ("dx", true) => "%rdx",
            ("dx", false) => "%edx",
            ("bx", true) => "%rbx",
            ("bx", false) => "%ebx",
            ("si", true) => "%rsi",
            ("si", false) => "%esi",
            ("di", true) => "%rdi",
            ("di", false) => "%edi",
            ("bp", true) => "%rbp",
            ("bp", false) => "%ebp",
            ("sp", true) => "%rsp",
            ("sp", false) => "%esp",
            _ => "%rax",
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

    fn push_ax(&mut self) {
        let ax = self.r("ax");
        self.emit(&format!("push {}", ax));
    }

    fn pop_ax(&mut self) {
        let ax = self.r("ax");
        self.emit(&format!("pop {}", ax));
    }

    fn pop_to(&mut self, short: &str) {
        let reg = self.r(short);
        self.emit(&format!("pop {}", reg));
    }

    fn mov_ax_cx(&mut self) {
        let (ax, cx) = (self.r("ax"), self.r("cx"));
        self.emit(&format!("mov {}, {}", ax, cx));
    }

    fn test_ax(&mut self) {
        let ax = self.r("ax");
        self.emit(&format!("test {}, {}", ax, ax));
    }

    fn slot_offset(&self, slot: usize) -> i64 {
        -(((slot + 1) * self.word()) as i64)
    }

    fn load_slot(&mut self, slot: usize) {
        let off = self.slot_offset(slot);
        let (bp, ax, sfx) = (self.r("bp"), self.r("ax"), self.sfx());
        self.emit(&format!("mov{} {}({}), {}", sfx, off, bp, ax));
    }

    fn store_slot(&mut self, slot: usize) {
        let off = self.slot_offset(slot);
        let (bp, ax, sfx) = (self.r("bp"), self.r("ax"), self.sfx());
        self.emit(&format!("mov{} {}, {}({})", sfx, ax, off, bp));
    }

    fn resolve(&self, name: &str) -> Option<Place> {
        if let Some(info) = self.lookup(name) {
            return Some(Place::Local(info));
        }
        self.globals.get(name).map(|g| Place::Global(g.label.clone()))
    }

    fn load_place(&mut self, place: &Place) {
        match place {
            Place::Local(info) => self.load_slot(info.slot),
            Place::Global(label) => {
                if self.w64() {
                    self.emit(&format!("movq {}(%rip), %rax", label));
                } else {
                    self.emit(&format!("movl {}, %eax", label));
                }
            }
        }
    }

    fn store_place(&mut self, place: &Place) {
        match place {
            Place::Local(info) => self.store_slot(info.slot),
            Place::Global(label) => {
                if self.w64() {
                    self.emit(&format!("movq %rax, {}(%rip)", label));
                } else {
                    self.emit(&format!("movl %eax, {}", label));
                }
            }
        }
    }

    fn lookup(&self, name: &str) -> Option<VarInfo> {
        for scope in self.scopes.iter().rev() {
            if let Some(v) = scope.get(name) {
                return Some(*v);
            }
        }
        None
    }

    fn function(&mut self, f: &Func) -> Result<String, Error> {
        self.scopes.clear();
        self.loops.clear();
        self.next_slot = 0;
        self.ret_label = format!(".Lret_{}", f.name);
        self.out = String::new();
        self.scopes.push(HashMap::new());
        let mut param_slots = Vec::new();
        for p in &f.params {
            if self.scopes[0].contains_key(p) || p.starts_with("__") {
                return Err(Error::new(
                    format!("parameter name `{}` is not usable in a native build", p),
                    f.pos,
                ));
            }
            let slot = self.next_slot;
            self.next_slot += 1;
            self.scopes[0].insert(p.clone(), VarInfo { slot, mutable: false });
            param_slots.push(slot);
        }
        self.block(&f.body, true)?;
        let body = std::mem::take(&mut self.out);
        let frame_bytes = self.next_slot * self.word();
        let frame = (frame_bytes + 15) / 16 * 16;
        let (bp, sp, ax, sfx) = (self.r("bp"), self.r("sp"), self.r("ax"), self.sfx());
        let mut asm = String::new();
        asm.push_str(&format!("\n// fn {}({})\n{}:\n", f.name, f.params.join(", "), f.name));
        asm.push_str(&format!("  push {}\n  mov {}, {}\n", bp, sp, bp));
        if frame > 0 {
            asm.push_str(&format!("  sub ${}, {}\n", frame, sp));
        }
        for (i, slot) in param_slots.iter().enumerate() {
            let src = if self.w64() { 16 + 8 * i } else { 8 + 4 * i };
            let off = self.slot_offset(*slot);
            asm.push_str(&format!("  mov{} {}({}), {}\n", sfx, src, bp, ax));
            asm.push_str(&format!("  mov{} {}, {}({})\n", sfx, ax, off, bp));
        }
        asm.push_str(&body);
        asm.push_str(&format!("{}:\n", self.ret_label));
        asm.push_str(&format!("  mov {}, {}\n  pop {}\n  ret\n", bp, sp, bp));
        Ok(asm)
    }

    fn block(&mut self, b: &Block, want_value: bool) -> Result<(), Error> {
        self.scopes.push(HashMap::new());
        for s in &b.stmts {
            self.stmt(s)?;
        }
        match &b.tail {
            Some(e) => self.expr(e)?,
            None => {
                if want_value {
                    self.mov_imm(0);
                }
            }
        }
        self.scopes.pop();
        Ok(())
    }

    fn stmt(&mut self, s: &Stmt) -> Result<(), Error> {
        match s {
            Stmt::Let { name, mutable, init, pos } => {
                if name.starts_with("__") {
                    return Err(Error::new(
                        format!("variable name `{}` is reserved: names starting with `__` are for intrinsics", name),
                        *pos,
                    ));
                }
                if self.scopes.last().map(|sc| sc.contains_key(name)).unwrap_or(false) {
                    return Err(Error::new(format!("`{}` is already declared in this scope", name), *pos));
                }
                match init {
                    Some(e) => self.expr(e)?,
                    None => self.mov_imm(0),
                }
                let slot = self.next_slot;
                self.next_slot += 1;
                self.store_slot(slot);
                if let Some(sc) = self.scopes.last_mut() {
                    sc.insert(name.clone(), VarInfo { slot, mutable: *mutable });
                }
            }
            Stmt::Assign { name, op, value, pos } => {
                let place = self
                    .resolve(name)
                    .ok_or_else(|| Error::new(format!("unknown variable `{}`", name), *pos))?;
                if let Place::Local(info) = place {
                    if !info.mutable {
                        return Err(Error::new(
                            format!("cannot assign to immutable binding `{}` (declare it with `var`)", name),
                            *pos,
                        ));
                    }
                }
                match op {
                    AssignOp::Set => {
                        self.expr(value)?;
                        self.store_place(&place);
                    }
                    _ => {
                        self.load_place(&place);
                        self.push_ax();
                        self.expr(value)?;
                        self.mov_ax_cx();
                        self.pop_ax();
                        let bop = match op {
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
                            AssignOp::Set => unreachable!(),
                        };
                        self.binop(bop);
                        self.store_place(&place);
                    }
                }
            }
            Stmt::While { cond, body, .. } => {
                let lcond = self.new_label("while");
                let lend = self.new_label("wend");
                self.label(&lcond);
                self.expr(cond)?;
                self.test_ax();
                self.emit(&format!("jz {}", lend));
                self.loops.push((lcond.clone(), lend.clone()));
                self.block(body, false)?;
                self.loops.pop();
                self.emit(&format!("jmp {}", lcond));
                self.label(&lend);
            }
            Stmt::Loop { body, .. } => {
                let ltop = self.new_label("loop");
                let lend = self.new_label("lend");
                self.label(&ltop);
                self.loops.push((ltop.clone(), lend.clone()));
                self.block(body, false)?;
                self.loops.pop();
                self.emit(&format!("jmp {}", ltop));
                self.label(&lend);
            }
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
            Stmt::Return(e, _) => {
                match e {
                    Some(e) => self.expr(e)?,
                    None => self.mov_imm(0),
                }
                let r = self.ret_label.clone();
                self.emit(&format!("jmp {}", r));
            }
            Stmt::Expr(e) => {
                self.expr(e)?;
            }
        }
        Ok(())
    }

    fn expr(&mut self, e: &Expr) -> Result<(), Error> {
        match e {
            Expr::Int(v, _) => self.mov_imm(*v),
            Expr::Bool(b, _) => self.mov_imm(i64::from(*b)),
            Expr::Str(bytes, _) => {
                let i = self.strings.len();
                self.strings.push(bytes.clone());
                self.load_sym(&format!(".Lstr{}", i));
            }
            Expr::Var(name, pos) => {
                if let Some(info) = self.lookup(name) {
                    self.load_slot(info.slot);
                } else if let Some(g) = self.globals.get(name) {
                    let label = g.label.clone();
                    if self.w64() {
                        self.emit(&format!("movq {}(%rip), %rax", label));
                    } else {
                        self.emit(&format!("movl {}, %eax", label));
                    }
                } else if let Some(v) = self.consts.get(name).cloned() {
                    match v {
                        ConstVal::Int(n) => self.mov_imm(n),
                        ConstVal::Str(_) => {
                            // String constants share the string pool by name so
                            // the same constant always yields the same pointer.
                            let idx = match self.strings.iter().position(|s| s == &const_bytes(&self.consts, name)) {
                                Some(i) => i,
                                None => {
                                    self.strings.push(const_bytes(&self.consts, name));
                                    self.strings.len() - 1
                                }
                            };
                            self.load_sym(&format!(".Lstr{}", idx));
                        }
                    }
                } else {
                    return Err(Error::new(format!("unknown variable `{}`", name), *pos));
                }
            }
            Expr::Unary(op, inner, _) => {
                if *op == UnOp::Addr {
                    let Expr::Var(name, pos) = inner.as_ref() else {
                        return Err(Error::new("`&` takes a variable name: write `&name`", e.pos()));
                    };
                    match self.resolve(name) {
                        Some(Place::Local(info)) => {
                            let off = self.slot_offset(info.slot);
                            let (bp, ax) = (self.r("bp"), self.r("ax"));
                            self.emit(&format!("lea {}({}), {}", off, bp, ax));
                        }
                        Some(Place::Global(label)) => {
                            if self.w64() {
                                self.emit(&format!("lea {}(%rip), %rax", label));
                            } else {
                                self.emit(&format!("mov ${}, %eax", label));
                            }
                        }
                        None => {
                            return Err(Error::new(
                                format!("unknown variable `{}`: `&` needs a variable", name),
                                *pos,
                            ))
                        }
                    }
                    return Ok(());
                }
                self.expr(inner)?;
                let ax = self.r("ax");
                match op {
                    UnOp::Neg => self.emit(&format!("neg {}", ax)),
                    UnOp::BitNot => self.emit(&format!("not {}", ax)),
                    UnOp::Not => {
                        self.test_ax();
                        self.emit("sete %al");
                        self.zero_extend_al();
                    }
                    UnOp::Addr => {}
                }
            }
            Expr::Binary(op, l, r, _) => match op {
                BinOp::And => {
                    let lend = self.new_label("and");
                    self.expr(l)?;
                    self.test_ax();
                    self.emit(&format!("jz {}", lend));
                    self.expr(r)?;
                    self.test_ax();
                    self.emit("setne %al");
                    self.zero_extend_al();
                    self.label(&lend);
                }
                BinOp::Or => {
                    let ltrue = self.new_label("ortrue");
                    let lend = self.new_label("orend");
                    self.expr(l)?;
                    self.test_ax();
                    self.emit(&format!("jnz {}", ltrue));
                    self.expr(r)?;
                    self.test_ax();
                    self.emit("setne %al");
                    self.zero_extend_al();
                    self.emit(&format!("jmp {}", lend));
                    self.label(&ltrue);
                    self.mov_imm(1);
                    self.label(&lend);
                }
                _ => {
                    self.expr(l)?;
                    self.push_ax();
                    self.expr(r)?;
                    self.mov_ax_cx();
                    self.pop_ax();
                    self.binop(*op);
                }
            },
            Expr::Call(name, args, pos) => {
                if name.starts_with("__") {
                    self.intrinsic(name, args, *pos)?;
                } else {
                    let f = match self.funcs.get(name.as_str()) {
                        Some(f) => *f,
                        None => {
                            return Err(Error::new(
                                format!(
                                    "unknown function `{}`: a native build can only call functions defined in this file (and `__` intrinsics)",
                                    name
                                ),
                                *pos,
                            ))
                        }
                    };
                    if f.params.len() != args.len() {
                        return Err(Error::new(
                            format!(
                                "`{}` expects {} argument(s), got {}",
                                name,
                                f.params.len(),
                                args.len()
                            ),
                            *pos,
                        ));
                    }
                    for a in args.iter().rev() {
                        self.expr(a)?;
                        self.push_ax();
                    }
                    self.emit(&format!("call {}", name));
                    if !args.is_empty() {
                        let sp = self.r("sp");
                        self.emit(&format!("add ${}, {}", args.len() * self.word(), sp));
                    }
                }
            }
            Expr::If { cond, then, else_, .. } => {
                let lelse = self.new_label("else");
                let lend = self.new_label("endif");
                self.expr(cond)?;
                self.test_ax();
                self.emit(&format!("jz {}", lelse));
                self.block(then, true)?;
                self.emit(&format!("jmp {}", lend));
                self.label(&lelse);
                match else_ {
                    Some(e) => self.expr(e)?,
                    None => self.mov_imm(0),
                }
                self.label(&lend);
            }
            Expr::Block(b, _) => self.block(b, true)?,
        }
        Ok(())
    }

    fn zero_extend_al(&mut self) {
        if self.w64() {
            self.emit("movzbq %al, %rax");
        } else {
            self.emit("movzbl %al, %eax");
        }
    }

    /// Emits the operator for `ax = ax <op> cx`.
    fn binop(&mut self, op: BinOp) {
        let (ax, cx) = (self.r("ax"), self.r("cx"));
        match op {
            BinOp::Add => self.emit(&format!("add {}, {}", cx, ax)),
            BinOp::Sub => self.emit(&format!("sub {}, {}", cx, ax)),
            BinOp::Mul => self.emit(&format!("imul {}, {}", cx, ax)),
            BinOp::BitAnd => self.emit(&format!("and {}, {}", cx, ax)),
            BinOp::BitOr => self.emit(&format!("or {}, {}", cx, ax)),
            BinOp::BitXor => self.emit(&format!("xor {}, {}", cx, ax)),
            BinOp::Shl => self.emit(&format!("shl %cl, {}", ax)),
            BinOp::Shr => self.emit(&format!("sar %cl, {}", ax)),
            BinOp::Div | BinOp::Rem => {
                // Division never traps: x / 0 and x % 0 give 0, and a divisor
                // of -1 is handled with `neg` / `xor` so INT_MIN / -1 is safe.
                let zero = self.new_label("divzero");
                let minus1 = self.new_label("divm1");
                let do_div = self.new_label("divdo");
                let done = self.new_label("divdone");
                self.emit(&format!("test {}, {}", cx, cx));
                self.emit(&format!("jz {}", zero));
                self.emit(&format!("cmp $-1, {}", cx));
                self.emit(&format!("je {}", minus1));
                self.label(&do_div);
                if self.w64() {
                    self.emit("cqo");
                } else {
                    self.emit("cdq");
                }
                self.emit(&format!("idiv {}", cx));
                if op == BinOp::Rem {
                    let dx = self.r("dx");
                    self.emit(&format!("mov {}, {}", dx, ax));
                }
                self.emit(&format!("jmp {}", done));
                self.label(&minus1);
                if op == BinOp::Div {
                    self.emit(&format!("neg {}", ax));
                } else {
                    self.emit(&format!("xor {}, {}", ax, ax));
                }
                self.emit(&format!("jmp {}", done));
                self.label(&zero);
                self.emit(&format!("xor {}, {}", ax, ax));
                self.label(&done);
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                self.emit(&format!("cmp {}, {}", cx, ax));
                let cc = match op {
                    BinOp::Eq => "e",
                    BinOp::Ne => "ne",
                    BinOp::Lt => "l",
                    BinOp::Le => "le",
                    BinOp::Gt => "g",
                    _ => "ge",
                };
                self.emit(&format!("set{} %al", cc));
                self.zero_extend_al();
            }
            BinOp::And | BinOp::Or => {}
        }
    }

    fn intrinsic(&mut self, name: &str, args: &[Expr], pos: Pos) -> Result<(), Error> {
        if !INTRINSICS.contains(&name) {
            return Err(Error::new(
                format!(
                    "unknown intrinsic `{}`; supported intrinsics: {}",
                    name,
                    INTRINSICS.join(", ")
                ),
                pos,
            ));
        }
        if PRIVILEGED.contains(&name) && !self.target.is_freestanding() {
            return Err(Error::new(
                format!(
                    "intrinsic `{}` is only available for bare-metal targets (build with `--target i686-unknown-none`)",
                    name
                ),
                pos,
            ));
        }
        if name == "__syscall3" && self.target != Target::X86_64Linux {
            return Err(Error::new(
                "intrinsic `__syscall3` is only available for `--target x86_64-linux`",
                pos,
            ));
        }
        if (name == "__read64" || name == "__write64") && !self.w64() {
            return Err(Error::new(
                format!("intrinsic `{}` needs 64-bit words; it is not available on {}", name, self.target.name()),
                pos,
            ));
        }
        let want = match name {
            "__halt" | "__cli" | "__sti" | "__nop" => 0,
            "__strlen" | "__inb" | "__inw" | "__inl" | "__read8" | "__read16" | "__read32" | "__read64" => 1,
            "__syscall3" => 4,
            "__memcpy" | "__memset" | "__memcmp" => 3,
            _ => 2,
        };
        if args.len() != want {
            return Err(Error::new(
                format!("intrinsic `{}` expects {} argument(s), got {}", name, want, args.len()),
                pos,
            ));
        }
        match name {
            "__halt" => {
                self.emit("cli");
                self.emit("hlt");
            }
            "__cli" => self.emit("cli"),
            "__sti" => self.emit("sti"),
            "__nop" => self.emit("nop"),
            "__strlen" => {
                let lp = self.new_label("slen");
                let done = self.new_label("slend");
                self.expr(&args[0])?;
                self.emit(&format!("xor {}, {}", self.r("dx"), self.r("dx")));
                self.label(&lp);
                self.emit(&format!("cmpb $0, ({})", self.r("ax")));
                self.emit(&format!("je {}", done));
                self.emit(&format!("inc {}", self.r("ax")));
                self.emit(&format!("inc {}", self.r("dx")));
                self.emit(&format!("jmp {}", lp));
                self.label(&done);
                let (dx, ax) = (self.r("dx"), self.r("ax"));
                self.emit(&format!("mov {}, {}", dx, ax));
            }
            "__syscall3" => {
                // Pushed right to left: c, b, a, nr -> top is nr.
                for a in args.iter().rev() {
                    self.expr(a)?;
                    self.push_ax();
                }
                self.pop_ax();
                self.pop_to("di");
                self.pop_to("si");
                self.pop_to("dx");
                self.emit("syscall");
            }
            "__memcpy" | "__memset" | "__memcmp" => {
                for a in args.iter().rev() {
                    self.expr(a)?;
                    self.push_ax();
                }
                self.pop_ax();
                self.pop_to("cx");
                self.pop_to("dx");
                let (ax, cx, dx) = (self.r("ax"), self.r("cx"), self.r("dx"));
                let lp = self.new_label("mem");
                let done = self.new_label("memend");
                match name {
                    "__memset" => {
                        self.label(&lp);
                        self.emit(&format!("test {}, {}", dx, dx));
                        self.emit(&format!("jz {}", done));
                        self.emit(&format!("movb %cl, ({})", ax));
                        self.emit(&format!("inc {}", ax));
                        self.emit(&format!("dec {}", dx));
                        self.emit(&format!("jmp {}", lp));
                        self.label(&done);
                        self.emit(&format!("xor {}, {}", ax, ax));
                    }
                    "__memcpy" => {
                        self.label(&lp);
                        self.emit(&format!("test {}, {}", dx, dx));
                        self.emit(&format!("jz {}", done));
                        self.emit(&format!("movb ({}), %bl", cx));
                        self.emit(&format!("movb %bl, ({})", ax));
                        self.emit(&format!("inc {}", ax));
                        self.emit(&format!("inc {}", cx));
                        self.emit(&format!("dec {}", dx));
                        self.emit(&format!("jmp {}", lp));
                        self.label(&done);
                        self.emit(&format!("xor {}, {}", ax, ax));
                    }
                    _ => {
                        let diff = self.new_label("memdiff");
                        self.label(&lp);
                        self.emit(&format!("test {}, {}", dx, dx));
                        self.emit(&format!("jz {}", done));
                        self.emit(&format!("movb ({}), %bl", ax));
                        self.emit(&format!("cmpb ({}), %bl", cx));
                        self.emit(&format!("jne {}", diff));
                        self.emit(&format!("inc {}", ax));
                        self.emit(&format!("inc {}", cx));
                        self.emit(&format!("dec {}", dx));
                        self.emit(&format!("jmp {}", lp));
                        self.label(&done);
                        self.emit(&format!("xor {}, {}", ax, ax));
                        let end = self.new_label("memcmpend");
                        self.emit(&format!("jmp {}", end));
                        self.label(&diff);
                        self.emit(&format!("movzbl ({}), {}", cx, cx));
                        self.emit("movzbl %bl, %eax");
                        self.emit(&format!("sub {}, {}", cx, ax));
                        self.label(&end);
                    }
                }
            }
            "__inb" | "__inw" | "__inl" => {
                // One argument: the port, in ax -> dx.
                self.expr(&args[0])?;
                let (ax, dx) = (self.r("ax"), self.r("dx"));
                self.emit(&format!("mov {}, {}", ax, dx));
                match name {
                    "__inb" => {
                        self.emit("inb %dx, %al");
                        self.zero_extend_al();
                    }
                    "__inw" => {
                        self.emit("inw %dx, %ax");
                        if self.w64() {
                            self.emit("movzwq %ax, %rax");
                        } else {
                            self.emit("movzwl %ax, %eax");
                        }
                    }
                    _ => self.emit("inl %dx, %eax"),
                }
            }
            "__read8" | "__read16" | "__read32" | "__read64" => {
                // One argument: the address to load from, in ax.
                self.expr(&args[0])?;
                let ax = self.r("ax");
                match name {
                    "__read8" => {
                        if self.w64() {
                            self.emit(&format!("movzbq ({}), %rax", ax));
                        } else {
                            self.emit(&format!("movzbl ({}), %eax", ax));
                        }
                    }
                    "__read16" => {
                        if self.w64() {
                            self.emit(&format!("movzwq ({}), %rax", ax));
                        } else {
                            self.emit(&format!("movzwl ({}), %eax", ax));
                        }
                    }
                    "__read32" => self.emit(&format!("movl ({}), %eax", ax)),
                    _ => self.emit(&format!("movq ({}), %rax", ax)),
                }
            }
            _ => {
                // Two-argument intrinsics: ax = arg0 (address / port), cx = arg1.
                self.expr(&args[0])?;
                self.push_ax();
                self.expr(&args[1])?;
                self.mov_ax_cx();
                self.pop_ax();
                let (ax, cx, dx) = (self.r("ax"), self.r("cx"), self.r("dx"));
                match name {
                    "__write8" => self.emit(&format!("movb %cl, ({})", ax)),
                    "__write16" => self.emit(&format!("movw %cx, ({})", ax)),
                    "__write32" => self.emit(&format!("movl %ecx, ({})", ax)),
                    "__write64" => self.emit(&format!("movq %rcx, ({})", ax)),
                    "__outb" | "__outw" | "__outl" => {
                        self.emit(&format!("mov {}, {}", ax, dx));
                        self.emit(&format!("mov {}, {}", cx, ax));
                        match name {
                            "__outb" => self.emit("outb %al, %dx"),
                            "__outw" => self.emit("outw %ax, %dx"),
                            _ => self.emit("outl %eax, %dx"),
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

fn const_bytes(consts: &HashMap<String, ConstVal>, name: &str) -> Vec<u8> {
    match consts.get(name) {
        Some(ConstVal::Str(s)) => s.clone(),
        _ => Vec::new(),
    }
}
