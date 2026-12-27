//! Tests of the native backend: lexer, parser, code generator, and (when the
//! toolchain is installed) assembling, linking and running the result under
//! QEMU.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use cantle_codegen::{assemble, compile, lex, parse_program, Target};

const HOST: Target = Target::X86_64Linux;
const BARE: Target = Target::I686None;

fn asm(src: &str) -> String {
    match compile(src, HOST) {
        Ok(a) => a,
        Err(e) => panic!("expected `{}` to compile, got: {}", src, e),
    }
}

fn asm32(src: &str) -> String {
    match compile(src, BARE) {
        Ok(a) => a,
        Err(e) => panic!("expected `{}` to compile for i686, got: {}", src, e),
    }
}

fn err(src: &str, target: Target) -> String {
    match compile(src, target) {
        Ok(_) => panic!("expected `{}` to fail", src),
        Err(e) => e.message,
    }
}

fn has(haystack: &str, needle: &str) -> bool {
    haystack.contains(needle)
}

// ---------------------------------------------------------------------------
// assembly shape
// ---------------------------------------------------------------------------

#[test]
fn x86_64_program_has_a_freestanding_entry_point() {
    let a = asm("fn main() -> Int { 7 }");
    assert!(has(&a, ".globl _start"));
    assert!(has(&a, "_start:\n  call main\n  mov %rax, %rdi\n  mov $60, %eax\n  syscall"));
    assert!(has(&a, "main:\n  push %rbp\n  mov %rsp, %rbp"));
    assert!(has(&a, "mov $7, %rax"));
    assert!(has(&a, ".Lret_main:\n  mov %rbp, %rsp\n  pop %rbp\n  ret"));
    assert!(has(&a, ".section .note.GNU-stack"));
    assert!(!has(&a, "int $0x80"));
}

#[test]
fn i686_target_emits_a_multiboot_kernel() {
    let a = asm32("fn main() -> Int { 0 }");
    assert!(has(&a, ".section .multiboot, \"a\""));
    assert!(has(&a, ".long 0x1BADB002"));
    assert!(has(&a, ".long 0x00000003"));
    assert!(has(&a, ".long -(0x1BADB002 + 0x00000003)"));
    assert!(has(&a, ".code32"));
    assert!(has(&a, "mov $stack_top, %esp"));
    // Multiboot magic and info pointer are passed to main as arguments.
    assert!(has(&a, "push %ebx\n  push %eax\n  call main"));
    assert!(has(&a, "hlt"));
    assert!(has(&a, ".section .bss\n.align 16\nstack_bottom:\n  .skip 32768\nstack_top:"));
    // 32-bit registers, not 64-bit ones.
    assert!(has(&a, "%eax"));
    assert!(!has(&a, "%rax"));
    assert!(!has(&a, "%rbp"));
}

#[test]
fn arithmetic_and_bitwise_operators_emit_their_instructions() {
    let a = asm("fn main() -> Int { (6 * 7) + (20 / 4) - (9 % 4) + (1 << 3) + (16 >> 2) + (5 & 3) + (5 | 2) + (5 ^ 1) }");
    for op in ["imul %rcx, %rax", "idiv %rcx", "shl %cl, %rax", "sar %cl, %rax", "and %rcx, %rax", "or %rcx, %rax", "xor %rcx, %rax", "add %rcx, %rax", "sub %rcx, %rax"] {
        assert!(has(&a, op), "missing `{}` in:\n{}", op, a);
    }
}

#[test]
fn comparisons_and_logic_short_circuit() {
    let a = asm("fn main() -> Int { if (1 < 2) && (3 >= 3) || (4 != 5) { return 1 } return 0 }");
    assert!(has(&a, "cmp %rcx, %rax"));
    assert!(has(&a, "setl %al"));
    assert!(has(&a, "setge %al"));
    assert!(has(&a, "setne %al"));
    assert!(has(&a, "movzbq %al, %rax"));
    assert!(has(&a, ".Land_"));
    assert!(has(&a, ".Lortrue_"));
}

#[test]
fn division_checks_for_zero_and_minus_one() {
    let a = asm("fn main() -> Int { return 10 / 3 + 10 % 3 }");
    assert!(has(&a, ".Ldivzero_"));
    assert!(has(&a, ".Ldivm1_"));
    assert!(has(&a, "cqo"));
    assert!(has(&a, "idiv %rcx"));
    assert!(has(&a, "neg %rax"));
    // The 32-bit target uses cdq / 32-bit registers.
    let b = asm32("fn main() -> Int { return 10 / 3 }");
    assert!(has(&b, "cdq"));
    assert!(has(&b, "idiv %ecx"));
}

#[test]
fn calls_push_arguments_right_to_left_and_clean_up() {
    let a = asm("fn add(a: Int, b: Int) -> Int { return a + b }\nfn main() -> Int { return add(2, 3) }");
    assert!(has(&a, "call add"));
    assert!(has(&a, "add $16, %rsp"));
    // arguments are copied from 16(%rbp), 24(%rbp) into slots -8, -16
    assert!(has(&a, "movq 16(%rbp), %rax\n  movq %rax, -8(%rbp)"));
    assert!(has(&a, "movq 24(%rbp), %rax\n  movq %rax, -16(%rbp)"));
    // recursion is just a call to the same symbol
    let f = asm("fn fact(n: Int) -> Int { if n < 2 { return 1 } return n * fact(n - 1) }\nfn main() -> Int { return fact(5) }");
    assert!(has(&f, "fact:"));
    assert!(has(&f, "call fact"));
}

#[test]
fn loops_emit_labels_and_handle_break_and_continue() {
    let a = asm("fn main() -> Int {\n  var i = 0\n  while i < 10 {\n    i += 1\n    if i == 3 { continue }\n    if i == 7 { break }\n  }\n  return i\n}");
    assert!(has(&a, ".Lwhile_"));
    assert!(has(&a, ".Lwend_"));
    assert!(has(&a, "jz .Lwend_"));
    assert!(has(&a, "jmp .Lwhile_"));
    let b = asm("fn main() -> Int { loop { break } return 1 }");
    assert!(has(&b, ".Lloop_"));
    assert!(has(&b, ".Llend_"));
}

#[test]
fn globals_live_in_data_or_bss() {
    let a = asm("var zero: Int = 0\nvar counter: Int = 41\nvar name: String = \"hi\"\nfn main() -> Int { counter += 1 return counter + zero }");
    assert!(has(&a, ".section .bss"));
    assert!(has(&a, ".Lglob_0:\n  .skip 8"));
    assert!(has(&a, ".section .data"));
    assert!(has(&a, ".Lglob_1:\n  .quad 41"));
    assert!(has(&a, ".Lglob_2:\n  .quad .Lstr0"));
    assert!(has(&a, "movq .Lglob_1(%rip), %rax"));
    assert!(has(&a, "movq %rax, .Lglob_1(%rip)"));
    let b = asm32("var counter: Int = 5\nfn main() -> Int { counter = 2 return counter }");
    assert!(has(&b, ".Lglob_0:\n  .long 5"));
    assert!(has(&b, "movl .Lglob_0, %eax"));
    assert!(has(&b, "movl %eax, .Lglob_0"));
}

#[test]
fn constants_are_folded_at_compile_time() {
    let a = asm("const A: Int = 6\nconst B: Int = A * 7\nconst GREETING: String = \"hello\"\nfn main() -> Int { __syscall3(1, 1, GREETING, __strlen(GREETING)) return B }");
    assert!(has(&a, "mov $42, %rax"));
    assert!(has(&a, ".Lstr0:\n  .byte 104, 101, 108, 108, 111, 0"));
    assert!(has(&a, "lea .Lstr0(%rip), %rax"));
}

#[test]
fn string_literals_are_nul_terminated_and_escapes_are_decoded() {
    let a = asm("fn main() { __syscall3(1, 1, \"a\\n\\t\\x41\\{x\\}\\u{1F600}\", 1) }");
    assert!(has(&a, ".Lstr0:\n  .byte 97, 10, 9, 65, 123, 120, 125, 240, 159, 152, 128, 0"), "{}", a);
}

#[test]
fn address_of_takes_a_variable_address() {
    let a = asm("var buf: Int = 0\nfn main() -> Int { __write8(&buf, 65) return 0 }");
    assert!(has(&a, "lea .Lglob_0(%rip), %rax"));
    let b = asm("fn main() -> Int { var local = 0 __write8(&local, 1) return local }");
    assert!(has(&b, "lea -8(%rbp), %rax"));
    let c = asm32("fn main() -> Int { var local = 0 __write8(&local, 1) return local }");
    assert!(has(&c, "lea -4(%ebp), %eax"));
}

#[test]
fn intrinsics_emit_their_instructions() {
    let a = asm(
        "fn main() -> Int {\n  __write8(0x1000, 1)\n  __write16(0x1000, 2)\n  __write32(0x1000, 3)\n  __write64(0x1000, 4)\n  let x = __read8(0x1000) + __read16(0x1000) + __read32(0x1000) + __read64(0x1000)\n  __memcpy(0x1000, 0x2000, 8)\n  __memset(0x1000, 0, 8)\n  let c = __memcmp(0x1000, 0x2000, 8)\n  let n = __syscall3(1, 1, \"x\", 1)\n  return x + c + n + __strlen(\"abc\")\n}",
    );
    for op in ["movb %cl, (%rax)", "movw %cx, (%rax)", "movl %ecx, (%rax)", "movq %rcx, (%rax)", "movzbq (%rax), %rax", "movzwq (%rax), %rax", "movl (%rax), %eax", "movq (%rax), %rax", "syscall", "cmpb $0, (%rax)"] {
        assert!(has(&a, op), "missing `{}` in:\n{}", op, a);
    }
    let b = asm32("fn main() -> Int { __write32(0x1000, 3) return __read16(0x1000) }");
    assert!(has(&b, "movl %ecx, (%eax)"));
    assert!(has(&b, "movzwl (%eax), %eax"));
}

#[test]
fn bare_metal_intrinsics_emit_port_io_and_halt() {
    let a = asm32("fn main() -> Int { __outb(0x3F8, 65) __outw(0x604, 0x2000) __outl(0x80, 1) let x = __inb(0x3F8) + __inw(0x3F8) + __inl(0x3F8) __cli() __sti() __nop() __halt() return x }");
    for op in ["outb %al, %dx", "outw %ax, %dx", "outl %eax, %dx", "inb %dx, %al", "inw %dx, %ax", "inl %dx, %eax", "cli", "sti", "nop", "hlt"] {
        assert!(has(&a, op), "missing `{}` in:\n{}", op, a);
    }
}

#[test]
fn if_else_is_an_expression() {
    let a = asm("fn main() -> Int { let x = if 1 < 2 { 10 } else if 3 < 4 { 20 } else { 30 } return x }");
    assert!(has(&a, ".Lelse_"));
    assert!(has(&a, ".Lendif_"));
    assert!(has(&a, "mov $10, %rax"));
    assert!(has(&a, "mov $20, %rax"));
    assert!(has(&a, "mov $30, %rax"));
}

// ---------------------------------------------------------------------------
// lexer and parser
// ---------------------------------------------------------------------------

#[test]
fn lexer_reads_integer_bases_and_separators() {
    let toks = lex("42 0x1F 0b1010 0o17 1_000").unwrap();
    let ints: Vec<i64> = toks
        .iter()
        .filter_map(|t| match t.tok {
            cantle_codegen::lexer::Tok::Int(v) => Some(v),
            _ => None,
        })
        .collect();
    assert_eq!(ints, vec![42, 31, 10, 15, 1000]);
}

#[test]
fn lexer_decodes_characters_and_string_escapes() {
    let toks = lex("'a' '\\n' '\\x41' '\\u{41}' \"a\\tb\\x00\\\"\\\\\\{\\}\" \"{{x}}\"").unwrap();
    let mut ints = Vec::new();
    let mut strs = Vec::new();
    for t in toks {
        match t.tok {
            cantle_codegen::lexer::Tok::Int(v) => ints.push(v),
            cantle_codegen::lexer::Tok::Str(s) => strs.push(s),
            _ => {}
        }
    }
    assert_eq!(ints, vec![97, 10, 65, 65]);
    assert_eq!(strs[0], b"a\tb\x00\"\\{}".to_vec());
    assert_eq!(strs[1], b"{x}".to_vec());
}

#[test]
fn comments_are_skipped() {
    let toks = lex("// line\n/* block\n comment */ 1 /* another */ + 2 // tail").unwrap();
    let count = toks.iter().filter(|t| !matches!(t.tok, cantle_codegen::lexer::Tok::Eof)).count();
    assert_eq!(count, 3);
}

#[test]
fn parser_accepts_optional_semicolons_and_modifiers() {
    let src = "pub const N: Int = 3;\nconst M: Int = 4\npub fn add(a: Int, b: Int) -> Int { let s = a + b; return s; }\nfn main() { let x = add(N, M); }\n";
    let p = parse_program(src).unwrap();
    assert_eq!(p.funcs.len(), 2);
    assert_eq!(p.consts.len(), 2);
    assert_eq!(p.funcs[0].params, vec!["a", "b"]);
    let src2 = "fn f(inout sb: Int, mut x: List<Int>, m: Map<String, Any>) { } fn main() { }";
    let p2 = parse_program(src2).unwrap();
    assert_eq!(p2.funcs[0].params, vec!["sb", "x", "m"]);
}

#[test]
fn lexer_reports_positions() {
    let e = lex("fn main() {\n  let x = \"unterminated\n}").unwrap_err();
    assert!(e.message.contains("unterminated string"), "{}", e.message);
    assert_eq!(e.line, 2);
    assert_eq!(e.col, 11);
    let rendered = e.render("demo.cnt");
    assert_eq!(rendered, "error: unterminated string literal\n --> demo.cnt:2:11");
}

// ---------------------------------------------------------------------------
// diagnostics
// ---------------------------------------------------------------------------

#[test]
fn error_missing_main() {
    assert!(err("fn helper() -> Int { 1 }", HOST).contains("missing `main` function"));
}

#[test]
fn error_unknown_function() {
    let m = err("fn main() { foo() }", HOST);
    assert!(m.contains("unknown function `foo`"), "{}", m);
    assert!(m.contains("__"), "{}", m);
}

#[test]
fn error_wrong_argument_count() {
    let m = err("fn add(a: Int, b: Int) -> Int { a + b }\nfn main() -> Int { add(1) }", HOST);
    assert!(m.contains("`add` expects 2 argument(s), got 1"), "{}", m);
}

#[test]
fn error_assign_to_immutable_binding() {
    let m = err("fn main() { let x = 1\n x = 2 }", HOST);
    assert!(m.contains("cannot assign to immutable binding `x`"), "{}", m);
}

#[test]
fn error_unknown_variable() {
    let m = err("fn main() -> Int { return missing }", HOST);
    assert!(m.contains("unknown variable `missing`"), "{}", m);
}

#[test]
fn error_break_outside_loop() {
    assert!(err("fn main() { break }", HOST).contains("`break` outside of a loop"));
    assert!(err("fn main() { continue }", HOST).contains("`continue` outside of a loop"));
}

#[test]
fn error_duplicate_and_reserved_names() {
    assert!(err("fn main() { }\nfn main() { }", HOST).contains("defined more than once"));
    assert!(err("fn _start() { }\nfn main() { }", HOST).contains("reserved by the native runtime"));
    assert!(err("const A: Int = 1\nconst A: Int = 2\nfn main() { }", HOST).contains("defined more than once"));
    assert!(err("var a: Int = 1\nconst a: Int = 2\nfn main() { }", HOST).contains("defined more than once"));
    assert!(err("fn main() { let __x = 1 }", HOST).contains("reserved"));
}

#[test]
fn error_unsupported_language_features_have_clear_messages() {
    assert!(err("fn main() { let x = match 1 { _ => 2 } }", HOST).contains("`match` is not supported"));
    assert!(err("fn main() { let s = \"a{1}b\" }", HOST).contains("string interpolation is not supported"));
    assert!(err("use std.io\nfn main() { }", HOST).contains("`use` is not supported"));
    assert!(err("struct P { x: Int }\nfn main() { }", HOST).contains("only `fn`, `const` and `var`"));
    assert!(err("let x = 1\nfn main() { }", HOST).contains("top-level `let`"));
    assert!(err("fn main() { let (a, b) = 1 }", HOST).contains("destructuring"));
    assert!(err("fn main() { fn inner() { } }", HOST).contains("nested functions"));
}

#[test]
fn error_intrinsics_are_target_gated() {
    let m = err("fn main() { __outb(0x3F8, 65) }", HOST);
    assert!(m.contains("only available for bare-metal targets"), "{}", m);
    assert!(m.contains("i686-unknown-none"), "{}", m);
    assert!(err("fn main() { __halt() }", HOST).contains("bare-metal"));
    let m2 = err("fn main() { __syscall3(60, 0, 0, 0) }", BARE);
    assert!(m2.contains("only available for `--target x86_64-linux`"), "{}", m2);
    let m3 = err("fn main() -> Int { return __read64(0x1000) }", BARE);
    assert!(m3.contains("64-bit words"), "{}", m3);
    assert!(err("fn main() { __unknown(1) }", HOST).contains("unknown intrinsic `__unknown`"));
    assert!(err("fn main() { __write8(1) }", HOST).contains("expects 2 argument(s), got 1"));
    assert!(err("fn main() { __halt(1) }", BARE).contains("expects 0 argument(s), got 1"));
}

#[test]
fn error_constant_expressions() {
    assert!(err("const A: Int = 1 / 0\nfn main() { }", HOST).contains("division by zero in a constant expression"));
    assert!(err("const A: Int = B\nconst B: Int = 1\nfn main() { }", HOST).contains("unknown constant `B`"));
    assert!(err("var g: Int = 1 + g\nfn main() { }", HOST).contains("unknown constant `g`"));
    assert!(err("const S: String = \"a\"\nconst N: Int = S + 1\nfn main() { }", HOST).contains("string constant"));
}

#[test]
fn malformed_input_never_panics() {
    // Every one of these must produce a clean error, not a panic.
    let bad = [
        "",
        "fn",
        "fn main(",
        "fn main() {",
        "fn main() { } }",
        "fn main() -> { }",
        "fn main() { let }",
        "fn main() { let x = }",
        "fn main() { let x = (1 + 2 }",
        "fn main() { if { } }",
        "fn main() { while { } }",
        "fn main() { 1 + }",
        "fn main() { * 2 }",
        "fn main() { \"abc }",
        "fn main() { 'ab' }",
        "fn main() { 'a }",
        "fn main() { 0x }",
        "fn main() { 0b2 }",
        "fn main() { 1 @ 2 }",
        "fn main() { /* open",
        "fn main() { \"\\q\" }",
        "fn main() { \"\\x4\" }",
        "fn main() { \"\\u{110000}\" }",
        "fn main() { \"\\u{zz}\" }",
        "fn main() { let x: = 1 }",
        "fn main() { let x: List<Int = 1 }",
        "fn f(a: Map<String, List<Int>>) { }",
        "fn main() { return return }",
        "fn main() { = 5 }",
        "fn main() { x += }",
        "fn main() { &5 }",
        "fn main() { __syscall3() }",
        "fn main() { __memcpy(1, 2) }",
        "const",
        "const X",
        "const X: Int =",
        "var",
        "var g =",
        "fn main() -> Int { 99999999999999999999999 }",
        "fn main() { let s = \"a\\u{1F600}\" }",
        "fn main() { 1 < 2 < 3 }",
        "fn main() { a.b.c() }",
        "fn main() { f(1,) }",
    ];
    for src in bad {
        for target in [HOST, BARE] {
            let _ = compile(src, target); // must not panic
        }
    }
}

#[test]
fn deeply_nested_input_is_rejected_without_crashing() {
    let n = 5000;
    let parens = format!("fn main() -> Int {{ return {}1{} }}", "(".repeat(n), ")".repeat(n));
    assert!(err(&parens, HOST).contains("nested too deeply"), "{}", err(&parens, HOST));
    let negs = format!("fn main() -> Int {{ return {}1 }}", "-".repeat(n));
    assert!(err(&negs, HOST).contains("nested too deeply"));
    let blocks = format!("fn main() {{ {}{} }}", "if 1 == 1 { ".repeat(1000), "}".repeat(1000));
    assert!(err(&blocks, HOST).contains("nested too deeply"));
    // Long flat chains stay within the limit: a 200-branch else-if ladder and
    // a 1000-term sum both compile.
    let mut ladder = String::from("fn main() -> Int {\n  let x = 7\n  if x == 0 { return 0 }");
    for i in 1..200 {
        ladder.push_str(&format!(" else if x == {} {{ return {} }}", i, i));
    }
    ladder.push_str("\n  return 99\n}\n");
    assert!(has(&asm(&ladder), "mov $199, %rax"));
    let mut sum = String::from("fn main() -> Int { return 0");
    for _ in 0..200 {
        sum.push_str(" + 1");
    }
    sum.push('}');
    assert!(has(&asm(&sum), "add %rcx, %rax"));
    // A flat chain beyond the tree-depth limit is rejected cleanly instead of
    // exhausting the compiler's stack.
    let mut huge = String::from("fn main() -> Int { return 0");
    for _ in 0..20000 {
        huge.push_str(" + 1");
    }
    huge.push('}');
    let m = err(&huge, HOST);
    assert!(m.contains("expression is too complex"), "{}", m);
    // Calls are depth-limited too.
    let calls = format!("fn f(x: Int) -> Int {{ x }}\nfn main() -> Int {{ f({}) }}", format!("{}{}", "f(".repeat(600), "1".repeat(1) + &")".repeat(600)));
    assert!(err(&calls, HOST).contains("nested too deeply"));
}

#[test]
fn error_positions_point_at_the_offending_line() {
    let e = compile("fn main() {\n  let x = 1\n  return unknown\n}", HOST).unwrap_err();
    assert_eq!(e.line, 3);
    assert_eq!(e.col, 10);
    assert!(e.render("x.cnt").starts_with("error: unknown variable `unknown`\n --> x.cnt:3:10"));
}

#[test]
fn compile_is_deterministic() {
    let src = "var g: Int = 0\nfn main() -> Int { g += 2 while g < 10 { g += 1 } return g }";
    assert_eq!(asm(src), asm(src));
    assert_eq!(asm32(src), asm32(src));
}

// ---------------------------------------------------------------------------
// toolchain: assemble, link, run (skipped when the tools are missing)
// ---------------------------------------------------------------------------

fn have(prog: &str) -> bool {
    Command::new(prog).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("cantle-codegen-test-{}-{}-{}", tag, std::process::id(), nanos));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Runs `cmd` with a timeout; returns (exit code, stdout+stderr).
fn run_with_timeout(cmd: &mut Command, input: Option<&str>, timeout: Duration) -> Option<(i32, String)> {
    cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    if let Some(text) = input {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let out = child.wait_with_output().ok()?;
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                return Some((status.code().unwrap_or(-1), text));
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let out = child.wait_with_output().ok();
                    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
                    return Some((-999, text));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return None,
        }
    }
}

fn build_host(src: &str, dir: &Path, name: &str) -> PathBuf {
    let out = dir.join(name);
    let asm_text = compile(src, HOST).expect("compiles");
    assemble(&asm_text, HOST, &out).expect("assembles and links");
    out
}

fn host_runner() -> Option<&'static str> {
    if cfg!(target_arch = "x86_64") && cfg!(target_os = "linux") {
        return Some(""); // run natively
    }
    if have("qemu-x86_64") {
        Some("qemu-x86_64")
    } else {
        None
    }
}

#[test]
fn built_program_runs_and_returns_its_exit_code() {
    let Some(runner) = host_runner() else {
        eprintln!("skipping: no x86_64 runner (install qemu-user for qemu-x86_64)");
        return;
    };
    let dir = temp_dir("run");
    let src = "fn puts(s: String) { __syscall3(1, 1, s, __strlen(s)) }\nfn main() -> Int {\n  puts(\"native ok\\n\")\n  return 7\n}";
    let exe = build_host(src, &dir, "prog");
    let mut cmd = if runner.is_empty() { Command::new(&exe) } else { let mut c = Command::new(runner); c.arg(&exe); c };
    let (code, out) = run_with_timeout(&mut cmd, None, Duration::from_secs(10)).expect("program runs");
    assert_eq!(code, 7, "output: {}", out);
    assert_eq!(out, "native ok\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn built_program_computes_correctly_under_qemu() {
    let Some(runner) = host_runner() else {
        eprintln!("skipping: no x86_64 runner");
        return;
    };
    let dir = temp_dir("compute");
    let src = r#"
var out: Int = 0
fn putc(c: Int) {
    __write8(&out, c)
    __syscall3(1, 1, &out, 1)
}
fn put_uint(x: Int) {
    if x >= 10 { put_uint(x / 10) }
    __write8(&out, 48 + x % 10)
    __syscall3(1, 1, &out, 1)
}
fn fib(n: Int) -> Int {
    if n < 2 { return n }
    return fib(n - 1) + fib(n - 2)
}
fn sum_to(n: Int) -> Int {
    var total = 0
    var i = 1
    loop {
        if i > n { break }
        if i % 2 == 0 { total += i } else { total += 1 }
        i += 1
    }
    return total
}
fn main() -> Int {
    put_uint(fib(20))
    putc(32)
    put_uint(sum_to(10))
    putc(32)
    put_uint(100 / 7)
    putc(32)
    put_uint(100 % 7)
    putc(32)
    put_uint(-5 + 2)
    putc(32)
    put_uint(1 << 16)
    putc(32)
    put_uint(5 / 0)
    putc(32)
    put_uint(255 >> 4)
    putc(10)
    if fib(20) == 6765 && sum_to(10) == 35 { return 0 }
    return 3
}
"#;
    let exe = build_host(src, &dir, "compute");
    let mut cmd = if runner.is_empty() { Command::new(&exe) } else { let mut c = Command::new(runner); c.arg(&exe); c };
    let (code, out) = run_with_timeout(&mut cmd, None, Duration::from_secs(10)).expect("program runs");
    assert_eq!(code, 0, "output: {}", out);
    // -5 + 2 printed as an unsigned word shows the two's complement value;
    // the last field is 5 / 0, which must be 0 instead of trapping.
    assert!(out.starts_with("6765 35 14 2 "), "output: {}", out);
    assert!(out.trim_end().ends_with(" 0 15"), "output: {}", out);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bare_metal_kernel_boots_in_qemu_and_powers_off() {
    if !have("qemu-system-x86_64") {
        eprintln!("skipping: qemu-system-x86_64 not installed");
        return;
    }
    let dir = temp_dir("kernel");
    let src = r#"
const COM1: Int = 0x3F8
fn serial_putc(c: Int) {
    while (__inb(COM1 + 5) & 0x20) == 0 { __nop() }
    __outb(COM1, c)
}
fn serial_puts(s: String) {
    let n = __strlen(s)
    var i = 0
    while i < n {
        serial_putc(__read8(s + i))
        i += 1
    }
}
var checks: Int = 0
fn main(magic: Int, info: Int) -> Int {
    __outb(COM1 + 1, 0x00)
    __outb(COM1 + 3, 0x80)
    __outb(COM1 + 0, 0x03)
    __outb(COM1 + 1, 0x00)
    __outb(COM1 + 3, 0x03)
    __outb(COM1 + 2, 0x01)
    serial_puts("kernel-up")
    if magic == 0x2BADB002 { checks += 1 }
    if __read32(info + 8) > 0 { checks += 1 }
    __write32(0x500, 0xCAFE)
    if __read32(0x500) == 0xCAFE { checks += 1 }
    if checks == 3 { serial_puts(" checks-ok") }
    serial_puts("\n")
    __outw(0x604, 0x2000)
    __outw(0xB004, 0x2000)
    while 1 == 1 { __halt() }
}
"#;
    let asm_text = compile(src, BARE).expect("kernel compiles");
    let image = dir.join("kernel.bin");
    assemble(&asm_text, BARE, &image).expect("kernel links");
    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.args(["-M", "pc", "-m", "32", "-kernel"]).arg(&image).args(["-display", "none", "-serial", "stdio", "-no-reboot", "-monitor", "none"]);
    let (code, out) = run_with_timeout(&mut cmd, None, Duration::from_secs(20)).expect("qemu runs");
    assert_ne!(code, -999, "qemu did not exit: the kernel did not power the machine off; output: {}", out);
    assert!(out.contains("kernel-up checks-ok"), "output: {}", out);
    let _ = std::fs::remove_dir_all(&dir);
}
