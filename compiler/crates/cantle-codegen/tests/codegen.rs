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
    assert!(err("impl P { fn f() {} }\nfn main() { }", HOST).contains("only `fn`, `const`, `var`, `struct` and `enum`"));
    assert!(err("interface I { }\nfn main() { }", HOST).contains("only `fn`, `const`, `var`, `struct` and `enum`"));
    assert!(err("fn main() { let s = \"a{1}b\" }", HOST).contains("string interpolation is not supported"));
    assert!(err("use std.io\nfn main() { }", HOST).contains("`use` is not supported"));
    assert!(err("trait T { }\nfn main() { }", HOST).contains("only `fn`, `const`, `var`, `struct` and `enum`"));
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

// ---------------------------------------------------------------------------
// extended language features: compile and run under qemu-x86_64
// ---------------------------------------------------------------------------

/// Small output helpers shared by the runtime tests below: `puts`, `putc`,
/// `put_uint` and `put_int` on top of raw Linux `write` syscalls.
const IO: &str = r##"
var out_buf: Int = 0
fn putc(c: Int) {
    __write8(&out_buf, c)
    __syscall3(1, 1, &out_buf, 1)
}
fn puts(s: String) {
    __syscall3(1, 1, s, __strlen(s))
}
fn put_uint(mut x: Int) {
    var buf: [u8; 24] = [0; 24]
    var i = 24
    if x == 0 {
        i -= 1
        buf[i] = 48
    }
    while x > 0 {
        i -= 1
        buf[i] = 48 + (x % 10).to_uint8()
        x = x / 10
    }
    __syscall3(1, 1, &buf[i], 24 - i)
}
fn put_int(x: Int) {
    if x < 0 {
        putc(45)
        put_uint(-x)
        return
    }
    put_uint(x)
}
"##;

fn skip_no_runner() -> bool {
    if host_runner().is_none() {
        eprintln!("skipping: no x86_64 runner (install qemu-user for qemu-x86_64)");
        true
    } else {
        false
    }
}

/// Compiles `src` for x86_64-linux, links a static executable and runs it
/// under qemu-x86_64; returns (exit code, stdout followed by stderr).
fn run_host(src: &str, tag: &str) -> (i32, String) {
    let runner = host_runner().expect("an x86_64 runner is needed");
    let dir = temp_dir(tag);
    let exe = build_host(src, &dir, "prog");
    let mut cmd = if runner.is_empty() {
        Command::new(&exe)
    } else {
        let mut c = Command::new(runner);
        c.arg(&exe);
        c
    };
    let (code, out) = run_with_timeout(&mut cmd, None, Duration::from_secs(10)).expect("program runs");
    let _ = std::fs::remove_dir_all(&dir);
    (code, out)
}

#[test]
fn strings_support_concat_equality_length_and_indexing() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
fn repeat(s: String, n: Int) -> String {
    var out = ""
    for i in 0..<n {
        out = out + s
    }
    return out
}
fn main() -> Int {
    let a = "native"
    let b = "cantle"
    let joined = a + " " + b
    puts(joined)
    puts("\n")
    puts("len=")
    put_uint(__strlen(joined))
    puts("\n")
    puts("joined.len=")
    put_uint(joined.len().to_int())
    puts("\n")
    puts("eq=")
    if joined == "native cantle" {
        puts("yes")
    } else {
        puts("no")
    }
    puts("\n")
    puts("ne=")
    if joined != a {
        puts("yes")
    } else {
        puts("no")
    }
    puts("\n")
    puts("first=")
    putc(joined[0])
    puts("\n")
    puts("last=")
    putc(joined[__strlen(joined) - 1])
    puts("\n")
    puts("rep=")
    puts(repeat("ab", 3))
    puts("\n")
    puts("esc=\"q\"\\\n")
    if joined == "native cantle" && joined.len() == 13 && joined[7] == 99 && repeat("x", 4) == "xxxx" {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "strings");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(
        out,
        "native cantle\nlen=13\njoined.len=13\neq=yes\nne=yes\nfirst=n\nlast=e\nrep=ababab\nesc=\"q\"\\\n"
    );
}

#[test]
fn string_concatenation_reuses_the_arena_after_it_fills() {
    if skip_no_runner() {
        return;
    }
    // 7000 * 10 = 70000 bytes of concatenated strings: the 1 MiB arena is
    // reused several times along the way and the final string must be intact.
    let src = format!(
        "{}{}",
        IO,
        r##"
fn main() -> Int {
    var s = ""
    for i in 0..<7000 {
        s = s + "0123456789"
    }
    puts("len=")
    put_uint(__strlen(s))
    puts("\n")
    puts("head=")
    putc(s[0])
    putc(s[1])
    puts("\n")
    if __strlen(s) == 70000 && s[0] == 48 && s[69999] == 57 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "arena");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(out, "len=70000\nhead=01\n");
}

#[test]
fn arrays_are_bounds_checked_and_panic_on_out_of_range() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
fn main() -> Int {
    let a: [Int; 3] = [10, 20, 30]
    var i = 2
    puts("a[2]=")
    put_uint(a[i])
    puts("\n")
    i = 3
    return a[i]
}
"##
    );
    let (code, out) = run_host(&src, "bounds");
    assert_eq!(code, 134, "output: {}", out);
    assert!(out.starts_with("a[2]=30\n"), "output: {}", out);
    assert!(out.contains("panic: index out of bounds"), "output: {}", out);
}

#[test]
fn constant_out_of_range_index_is_rejected_at_compile_time() {
    let e = err("fn main() -> Int { let a: [Int; 3] = [1, 2, 3]\n a[3] }", HOST);
    assert!(e.contains("index 3 is out of bounds for an array of length 3"), "{}", e);
    let e = err("fn main() -> Int { let a: [Int; 3] = [1, 2, 3]\n a[-1] }", HOST);
    assert!(e.contains("out of bounds"), "{}", e);
    let e = err("fn main() -> Int { let a: [Int; 2] = [1, 2]\n let p = &a\n return p[2] }", HOST);
    assert!(e.contains("out of bounds"), "{}", e);
}

#[test]
fn arrays_support_repeat_initialisers_nested_arrays_and_pointer_indexing() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
fn fill(a: *[Int; 5], base: Int) {
    for i in 0..<5 {
        a[i] = base + i
    }
}
fn main() -> Int {
    var a: [Int; 5] = [1, 2, 3, 4, 5]
    a[1] = 20
    fill(&a, 7)
    for i in 0..<5 {
        if i > 0 {
            putc(32)
        }
        put_uint(a[i])
    }
    puts("\n")
    var z: [Int; 4] = [0; 4]
    puts("len=")
    put_uint(z.len().to_int())
    puts(" z=")
    for i in 0..<4 {
        put_uint(z[i])
    }
    puts("\n")
    var grid: [[Int; 2]; 2] = [[1, 2], [3, 4]]
    grid[1][0] = 9
    puts("grid=")
    put_uint(grid[0][0] + grid[0][1] + grid[1][0] + grid[1][1])
    puts("\n")
    if a[0] == 7 && a[4] == 11 && z[3] == 0 && grid[1][0] == 9 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "arrays");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(out, "7 8 9 10 11\nlen=4 z=0000\ngrid=16\n");
}

#[test]
fn structs_work_by_value_by_pointer_and_nested() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
struct Point {
    x: Int,
    y: Int,
}
struct Rect {
    origin: Point,
    width: Int,
    height: Int,
}
fn make(x: Int, y: Int) -> Point {
    return Point { x: x, y: y }
}
fn add(a: Point, b: Point) -> Point {
    return Point { x: a.x + b.x, y: a.y + b.y }
}
fn translate(p: *Point, dx: Int, dy: Int) {
    p.x = p.x + dx
    p.y = p.y + dy
}
fn area(r: Rect) -> Int {
    return r.width * r.height
}
fn main() -> Int {
    var p = make(1, 2)
    translate(&p, 3, 4)
    let q = add(p, Point { x: 10, y: 20 })
    puts("p=")
    put_uint(p.x)
    putc(44)
    put_uint(p.y)
    puts("\n")
    puts("q=")
    put_uint(q.x)
    putc(44)
    put_uint(q.y)
    puts("\n")
    var r = Rect { origin: Point { x: 1, y: 2 }, width: 6, height: 7 }
    r.origin.x = 5
    puts("r=")
    put_uint(r.origin.x)
    putc(44)
    put_uint(area(r))
    puts("\n")
    let rp = &r
    rp.width = 10
    puts("w=")
    put_uint(r.width)
    puts("\n")
    if p.x == 4 && p.y == 6 && q.x == 14 && q.y == 26 && r.origin.x == 5 && area(r) == 70 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "structs");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(out, "p=4,6\nq=14,26\nr=5,42\nw=10\n");
}

#[test]
fn enums_and_match_dispatch_on_tags_and_bind_payloads() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
enum Shape {
    Circle(Int),
    Rect(Int, Int),
    Empty,
}
enum Color {
    Red,
    Green,
    Blue,
}
fn area(s: Shape) -> Int {
    match s {
        Shape::Circle(r) => 3 * r * r,
        Shape::Rect(w, h) => w * h,
        Shape::Empty => 0,
    }
}
fn code(c: Color) -> Int {
    match c {
        Color::Red => 1,
        Color::Green => 2,
        Color::Blue => 3,
    }
}
fn kind(n: Int) -> String {
    match n {
        0 => "zero",
        1 => "one",
        _ => "many",
    }
}
fn main() -> Int {
    let shapes: [Shape; 3] = [Shape::Circle(2), Shape::Rect(3, 5), Shape::Empty]
    var total = 0
    for i in 0..<3 {
        total += area(shapes[i])
    }
    puts("total=")
    put_uint(total)
    puts("\n")
    let c = Color::Blue
    puts("code=")
    put_uint(code(c) + code(Color::Red))
    puts("\n")
    puts(kind(0))
    putc(32)
    puts(kind(1))
    putc(32)
    puts(kind(7))
    puts("\n")
    if total == 27 && code(c) == 3 && kind(7) == "many" {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "enums");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(out, "total=27\ncode=4\nzero one many\n");
}

#[test]
fn floats_compute_compare_and_cast() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
fn avg(a: Float, b: Float) -> Float {
    return (a + b) / 2.0
}
fn main() -> Int {
    let a: Float = 7.0
    let b: Float = 2.0
    puts("sum=")
    put_uint((a + b).to_int())
    puts("\n")
    puts("diff=")
    put_int((a - b).to_int())
    puts("\n")
    puts("prod=")
    put_uint((a * b).to_int())
    puts("\n")
    puts("div=")
    put_uint((a / b).to_int())
    puts("\n")
    puts("avg=")
    put_uint(avg(3.0, 4.5).to_int())
    puts("\n")
    let f: Float = 2.75
    puts("trunc=")
    put_int(f.to_int())
    puts("\n")
    puts("neg=")
    put_int((-f).to_int())
    puts("\n")
    if a > b && b < a && a == 7.0 && a != b && !(b > a) {
        puts("cmp=ok\n")
    }
    let big: Float = 1000000.0
    puts("big=")
    put_uint((big / 1000.0).to_int())
    puts("\n")
    if avg(3.0, 4.5) == 3.75 && (a + b).to_int() == 9 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "floats");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(
        out,
        "sum=9\ndiff=5\nprod=14\ndiv=3\navg=3\ntrunc=2\nneg=-2\ncmp=ok\nbig=1000\n"
    );
}

#[test]
fn casts_between_integer_widths_truncate_and_extend() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
fn main() -> Int {
    let n1 = 300
    let n2 = 200
    let n3 = 70000
    let n4 = 40000
    let n5 = 5000000000
    let n6 = 3000000000
    let a: u8 = n1
    let b: i8 = n2
    let c: u16 = n3
    let d: i16 = n4
    let e: u32 = n5
    let f: i32 = n6
    let g: i64 = -5
    let h: u64 = 42
    puts("u8=")
    put_uint(a.to_int())
    puts("\n")
    puts("i8=")
    put_int(b.to_int())
    puts("\n")
    puts("u16=")
    put_uint(c.to_int())
    puts("\n")
    puts("i16=")
    put_int(d.to_int())
    puts("\n")
    puts("u32=")
    put_uint(e.to_int())
    puts("\n")
    puts("i32=")
    put_int(f.to_int())
    puts("\n")
    puts("i64=")
    put_int(g.to_int())
    puts("\n")
    puts("u64=")
    put_uint(h.to_int())
    puts("\n")
    puts("widen=")
    put_int(a.to_uint64().to_int() + b.to_int64().to_int())
    puts("\n")
    let ch: Char = 'A'
    puts("char=")
    put_uint(ch.to_int())
    puts("\n")
    let zero = 0
    let flag: Bool = 3.to_bool()
    puts("bool=")
    if flag && !zero.to_bool() {
        puts("ok")
    }
    puts("\n")
    let back: Int = Int(flag) + Int(ch)
    puts("back=")
    put_uint(back)
    puts("\n")
    let fl = Float(back)
    puts("float=")
    put_uint(fl.to_int())
    puts("\n")
    if a.to_int() == 44 && b.to_int() == -56 && c.to_int() == 4464 && d.to_int() == -25536 && e.to_int() == 705032704 && f.to_int() == -1294967296 && back == 66 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "casts");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(
        out,
        "u8=44\ni8=-56\nu16=4464\ni16=-25536\nu32=705032704\ni32=-1294967296\ni64=-5\nu64=42\nwiden=-12\nchar=65\nbool=ok\nback=66\nfloat=66\n"
    );
}

#[test]
fn control_flow_break_continue_ranges_and_short_circuit() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
var hit_count: Int = 0
fn hit() -> Bool {
    hit_count += 1
    return true
}
fn first_root(n: Int) -> Int {
    for i in 1..=n {
        if i * i > n {
            return i
        }
    }
    return -1
}
fn main() -> Int {
    var total = 0
    for i in 0..<10 {
        if i % 2 == 0 {
            continue
        }
        if i > 7 {
            break
        }
        total += i
    }
    puts("odd=")
    put_uint(total)
    puts("\n")
    var nested = 0
    for i in 0..<3 {
        for j in 0..<3 {
            if j == 1 {
                continue
            }
            if i == 2 {
                break
            }
            nested += 1
        }
    }
    puts("nested=")
    put_uint(nested)
    puts("\n")
    puts("root=")
    put_int(first_root(50))
    puts("\n")
    var k = 0
    loop {
        k += 1
        if k >= 5 {
            break
        }
    }
    puts("loop=")
    put_uint(k)
    puts("\n")
    var hits = 0
    let off = false
    if off && hit() {
        hits += 100
    }
    if !off || hit() {
        hits += 1
    }
    puts("hits=")
    put_uint(hits)
    puts(" calls=")
    put_uint(hit_count)
    puts("\n")
    if total == 16 && nested == 4 && first_root(50) == 8 && k == 5 && hits == 1 && hit_count == 0 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "flow");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(out, "odd=16\nnested=4\nroot=8\nloop=5\nhits=1 calls=0\n");
}

#[test]
fn globals_const_and_static_live_in_data_and_bss() {
    if skip_no_runner() {
        return;
    }
    let src = format!(
        "{}{}",
        IO,
        r##"
const BASE: Int = 40
const SCALE: Float = 2.5
const NAME: String = "cantle"
static hits: Int = 0
var counter: Int = 10
var ratio: Float = 1.25
var flag: Bool = true
var letter: Char = 'z'
var greeting: String = "hi"
fn bump() -> Int {
    hits += 1
    counter += 1
    return hits
}
fn main() -> Int {
    let a = bump() + bump()
    puts("hits=")
    put_uint(hits)
    puts(" a=")
    put_uint(a)
    puts(" counter=")
    put_uint(counter)
    puts("\n")
    puts("base=")
    put_uint(BASE)
    puts(" name=")
    puts(NAME)
    puts("\n")
    puts("ratio=")
    put_uint((ratio * SCALE).to_int())
    puts("\n")
    puts("flag=")
    if flag {
        puts("true")
    }
    puts(" letter=")
    putc(letter)
    puts("\n")
    puts("greeting=")
    puts(greeting)
    puts("\n")
    greeting = greeting + "!"
    puts("greeting=")
    puts(greeting)
    puts("\n")
    if hits == 2 && a == 3 && counter == 12 && (ratio * SCALE).to_int() == 3 && letter == 122 {
        return 0
    }
    return 1
}
"##
    );
    let (code, out) = run_host(&src, "globals");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(
        out,
        "hits=2 a=3 counter=12\nbase=40 name=cantle\nratio=3\nflag=true letter=z\ngreeting=hi\ngreeting=hi!\n"
    );
    // `static` and `var` globals are writable and live in .data / .bss.
    let a = asm("static hits: Int = 0\nvar counter: Int = 10\nconst BASE: Int = 40\nfn main() -> Int { hits += 1\n counter += BASE\n return hits + counter }");
    assert!(has(&a, ".quad 10"), "{}", a);
    assert!(has(&a, ".bss"), "{}", a);
    assert!(has(&a, "movq .Lglob_0(%rip), %rax"), "{}", a);
}

#[test]
fn match_must_be_exhaustive_and_variants_must_exist() {
    let e = err("enum E { A, B }\nfn main() -> Int { match E::A { E::A => 1 } }", HOST);
    assert!(e.contains("non-exhaustive `match`"), "{}", e);
    let e = err("fn main() -> Int { match 1 { 1 => 2 } }", HOST);
    assert!(e.contains("non-exhaustive `match`"), "{}", e);
    let e = err("enum E { A }\nfn main() -> Int { match E::A { E::B => 1, _ => 2 } }", HOST);
    assert!(e.contains("enum `E` has no variant `B`"), "{}", e);
    let e = err("enum E { A(Int, Int) }\nfn main() -> Int { let e = E::A(1)\n return 0 }", HOST);
    assert!(e.contains("variant `E::A` has 2 field(s), but the constructor gives 1"), "{}", e);
    let e = err("enum E { A(Int, Int) }\nfn main() -> Int { match E::A(1, 2) { E::A(x) => x } }", HOST);
    assert!(e.contains("variant `A` has 2 field(s) but the pattern gives 1"), "{}", e);
    let e = err("enum E { A }\nfn main() -> Int { match E::A { E::A => 1, _ => \"s\" } }", HOST);
    assert!(e.contains("`match` arms have different types: Int and String"), "{}", e);
    // A wildcard arm makes an enum match exhaustive.
    assert!(compile("enum E { A, B }\nfn main() -> Int { match E::B { E::A => 1, _ => 2 } }", HOST).is_ok());
}

#[test]
fn type_errors_for_structs_enums_arrays_and_pointers() {
    let e = err("struct P { x: Int }\nfn main() -> Int { let p = P { x: 1 }\n return p.y }", HOST);
    assert!(e.contains("struct `P` has no field `y`"), "{}", e);
    let e = err("struct P { x: Int, y: Int }\nfn main() -> Int { let p = P { x: 1 }\n return p.x }", HOST);
    assert!(e.contains("missing field `y` in struct `P`"), "{}", e);
    let e = err("struct P { x: Int }\nfn main() -> Int { let p = P { x: 1, z: 2 }\n return p.x }", HOST);
    assert!(e.contains("struct `P` has no field `z`"), "{}", e);
    let e = err("struct P { x: Int }\nfn main() -> Int { let p = P { x: \"s\" }\n return p.x }", HOST);
    assert!(e.contains("expected Int, found String"), "{}", e);
    let e = err("fn main() -> Int { let a: [Int; 2] = [1, \"x\"]\n return a[0] }", HOST);
    assert!(e.contains("expected Int, found String"), "{}", e);
    let e = err("fn main() -> Int { let a: [Int; 3] = [1, 2]\n return a[0] }", HOST);
    assert!(e.contains("this array literal has 2 item(s) but its type is [Int; 3]"), "{}", e);
    let e = err("fn main() -> Int { let f: Float = \"s\"\n return 0 }", HOST);
    assert!(e.contains("expected Float, found String"), "{}", e);
    let e = err("fn main() -> Int { let x = 1\n return *x }", HOST);
    assert!(e.contains("cannot dereference a value of type Int"), "{}", e);
    let e = err("fn main() -> Int { let x: Foo = 1\n return 0 }", HOST);
    assert!(e.contains("unknown type `Foo`"), "{}", e);
    let e = err("struct A { b: A }\nfn main() -> Int { return 0 }", HOST);
    assert!(e.contains("struct `A`: contains itself"), "{}", e);
    let e = err("enum E { A(E) }\nfn main() -> Int { return 0 }", HOST);
    assert!(e.contains("enum `E`: contains itself"), "{}", e);
    let e = err("struct A { x: Int }\nstruct A { y: Int }\nfn main() -> Int { return 0 }", HOST);
    assert!(e.contains("type `A` is defined more than once"), "{}", e);
    let e = err("enum E { A, A }\nfn main() -> Int { return 0 }", HOST);
    assert!(e.contains("enum `E` has two variants named `A`"), "{}", e);
    let e = err("fn main() -> Int { let x = 1\n return x.frob() }", HOST);
    assert!(e.contains("type Int has no method `frob`"), "{}", e);
    let e = err("struct P { x: Int }\nfn main() -> Int { let p = P { x: 1 }\n p.x = 2\n return p.x }", HOST);
    assert!(e.contains("read-only"), "{}", e);
    let e = err("fn main() -> Int { let a: [Int; 2] = [1, 2]\n a[0] = 5\n return a[0] }", HOST);
    assert!(e.contains("read-only"), "{}", e);
    let e = err("struct P { x: Int }\nfn main() -> Int { let p = P { x: 1 }\n return p }", HOST);
    assert!(e.contains("expected Int, found P"), "{}", e);
    let e = err("enum E { A }\nfn main() -> Int { let e = E::A\n let x = e.x\n return 0 }", HOST);
    assert!(e.contains("an enum value has no fields"), "{}", e);
    let e = err("fn f(x: Int) -> Int { x = 2\n return x }\nfn main() -> Int { return f(1) }", HOST);
    assert!(e.contains("cannot assign to immutable binding `x`"), "{}", e);
    // `mut` parameters are assignable.
    assert!(compile("fn f(mut x: Int) -> Int { x = 2\n return x }\nfn main() -> Int { return f(1) }", HOST).is_ok());
}

#[test]
fn floats_use_sse_and_match_compiles_to_tag_checks() {
    let a = asm(
        r##"
enum Color { Red, Green(Int) }
fn pick(c: Color) -> Int {
    match c {
        Color::Red => 0,
        Color::Green(v) => v,
    }
}
fn half(x: Float) -> Float {
    return x / 2.0
}
fn main() -> Int {
    let n = 3
    let g: Float = n.to_float()
    let f: Float = half(5.0)
    if f > g {
        return pick(Color::Green(f.to_int()))
    }
    return 0
}
"##,
    );
    for op in ["divsd", "ucomisd", "cvttsd2si", "cvtsi2sd", "movsd .Lflt0(%rip), %xmm0", "movsd %xmm0, -"] {
        assert!(has(&a, op), "missing `{}` in:\n{}", op, a);
    }
    assert!(has(&a, ".Lflt0:\n  .quad "), "{}", a);
    // The enum tag is a word at offset 0 compared against each variant's tag.
    assert!(has(&a, "cmp $0, %rax"), "{}", a);
    assert!(has(&a, "cmp $1, %rax"), "{}", a);
    assert!(has(&a, "jne .Larm_"), "{}", a);
    assert!(has(&a, ".Lmend_"), "{}", a);
    // Floats travel in %xmm0, never in the integer result register.
    assert!(!has(&a, "mov %rax, %xmm"), "{}", a);
}

#[test]
fn strings_and_bounds_checks_emit_runtime_helpers() {
    let a = asm(r##"
fn main() -> Int {
    let s = "a" + "b"
    if s == "ab" {
        return 1
    }
    let arr: [Int; 2] = [1, 2]
    var i = 1
    return arr[i]
}
"##);
    assert!(has(&a, "call .Lrt_concat"), "{}", a);
    assert!(has(&a, "call .Lrt_strcmp"), "{}", a);
    assert!(has(&a, ".Lrt_concat:"), "{}", a);
    assert!(has(&a, ".Lrt_strcmp:"), "{}", a);
    assert!(has(&a, ".Lstr_arena:\n  .skip 1048576"), "{}", a);
    assert!(has(&a, "cmp $2, %rax"), "{}", a);
    assert!(has(&a, "jae .Lpanic_bounds"), "{}", a);
    assert!(has(&a, ".Lpanic_bounds:"), "{}", a);
    // A program without strings or dynamic indexing carries none of this.
    let plain = asm("fn main() -> Int { return 1 + 2 }");
    assert!(!has(&plain, ".Lrt_concat"), "{}", plain);
    assert!(!has(&plain, ".Lstr_arena"), "{}", plain);
    assert!(!has(&plain, ".Lpanic_bounds"), "{}", plain);
}

#[test]
fn i686_target_compiles_and_assembles_the_extended_language() {
    let src = r##"
struct Point { x: Int, y: Int }
enum Shape { Circle(Int), Rect(Int, Int), Empty }
fn area(s: Shape) -> Int {
    match s {
        Shape::Circle(r) => 3 * r * r,
        Shape::Rect(w, h) => w * h,
        Shape::Empty => 0,
    }
}
fn main() -> Int {
    var p = Point { x: 3, y: 4 }
    p.x = p.x + 1
    let a: [Int; 3] = [1, 2, 3]
    var sum = 0
    for i in 0..<3 {
        sum += a[i]
    }
    let s = "a" + "b"
    let f: Float = 1.5 * 2.0
    let n = __strlen(s)
    return p.x + p.y + sum + n + f.to_int() + area(Shape::Rect(2, 5)) - 35
}
"##;
    let a = asm32(src);
    assert!(has(&a, ".code32"), "{}", a);
    assert!(has(&a, "%eax"), "{}", a);
    for reg in ["%rax", "%rbx", "%rcx", "%rdx", "%rsi", "%rdi", "%rbp", "%rsp", "%r8d", "%r9d", "%r10d", "%r11d"] {
        assert!(!has(&a, reg), "32-bit output must not use {}:\n{}", reg, a);
    }
    assert!(has(&a, "movsd .Lflt0, %xmm0"), "{}", a);
    assert!(has(&a, "call .Lrt_concat"), "{}", a);
    // The i686 output assembles and links into a Multiboot kernel ELF.
    let dir = temp_dir("i686");
    match assemble(&a, BARE, &dir.join("kernel.elf")) {
        Ok(()) => {}
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("no assembler") || msg.contains("no linker") {
                eprintln!("skipping: {}", msg);
            } else {
                panic!("i686 kernel did not assemble: {}", msg);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn example_programs_run_correctly_under_qemu() {
    if skip_no_runner() {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/native");
    let cases: [(&str, &str); 5] = [
        (
            "hello.cnt",
            "hello from native Cantle\nfib(20) = 6765\nsquares: 1 4 9 16 25 36 49 64 81 100 \n",
        ),
        (
            "strings.cnt",
            "hello, cantle!\nlength: 14\ngreeting == \"hello, cantle!\": true\ngreeting != hello: true\nfirst char: h (104)\nlast char: !\nrepeat: abababab\ncount of 'l' in hello: 2\nescaped: \"quoted\"\tbackslash: \\\n",
        ),
        (
            "structs.cnt",
            "p = (3, 4)\nafter translate(&p, 10, -2): (13, 2)\np + (1, 1) = (14, 3)\nrect origin.y = 2, area = 60\nrect contains (11, 6): true\nrect contains (12, 6): false\n",
        ),
        (
            "arrays.cnt",
            "before: 42 7 19 3 25 11 8 30\nsorted: 3 7 8 11 19 25 30 42\nsum: 145\nreversed: 42 30 25 19 11 8 7 3\nmin: 3, len: 8\n",
        ),
        (
            "match.cnt",
            "circle area=12\nrect area=12\ntriangle area=15\nempty area=0\ntotal area: 39\nturn left: -90, turn right: 90, wait: 0\ngrade(0) = zero\ngrade(1) = one\ngrade(2) = two\ngrade(3) = many\n",
        ),
    ];
    for (name, expected) in cases {
        let src = std::fs::read_to_string(root.join(name)).unwrap_or_else(|e| panic!("cannot read {}: {}", name, e));
        let (code, out) = run_host(&src, name.trim_end_matches(".cnt"));
        assert_eq!(code, 0, "{} failed with output:\n{}", name, out);
        assert_eq!(out, expected, "{} printed unexpected output", name);
    }
}
#[test]
fn function_pointers_use_the_fn_type_in_params_arrays_and_structs() {
    let src = format!(
        "{}{}",
        IO,
        r##"
struct Ops { op: fn, tag: Int }
fn add(a: Int, b: Int) -> Int { a + b }
fn sub(a: Int, b: Int) -> Int { a - b }
fn apply(f: fn, a: Int, b: Int) -> Int { f(a, b) }
fn main() -> Int {
    var table: [fn; 2] = [&add, &sub]
    let f = table[0]
    let g = table[1]
    var o = Ops { op: &add, tag: 7 }
    let h = o.op
    puts("table: ")
    put_int(apply(f, 20, 22))
    putc(32)
    put_int(apply(g, 50, 8))
    putc(32)
    put_int(apply(h, 1, 2))
    putc(32)
    put_int(o.tag)
    putc(32)
    if Int(f) != 0 && Int(h) != 0 && Int(f) == Int(table[0]) && Int(g) != Int(f) {
        puts("ptr-ok")
    }
    puts("\n")
    return 0
}
"##
    );
    let (code, out) = run_host(&src, "fnptr");
    assert_eq!(code, 0, "output: {}", out);
    assert_eq!(out, "table: 42 42 3 7 ptr-ok\n");
    // `fn` is a first-class type name: wrong initialisers are rejected.
    let e = err("fn main() -> Int { let x: fn = 5 return 0 }", HOST);
    assert!(e.contains("expected fn, found Int"), "error: {}", e);
    // A function pointer lives in a register-sized slot.
    let a = asm("fn f() -> Int { 1 }\nfn main() -> Int { let g: fn = &f return Int(g) }");
    assert!(has(&a, "lea f(%rip)") || has(&a, "mov $f,"), "{}", a);
}
#[test]
fn control_register_and_descriptor_intrinsics_are_bare_metal_only() {
    let a = asm32(
        "fn main() -> Int { let a = __read_cr0() let b = __read_cr2() let c = __read_cr3() let d = __read_cr4() __write_cr3(c) __write_cr0(a | 0x80000000) return b + d }",
    );
    for op in ["mov %cr0, %eax", "mov %cr2, %eax", "mov %cr3, %eax", "mov %cr4, %eax", "mov %eax, %cr3", "mov %eax, %cr0"] {
        assert!(has(&a, op), "missing `{}` in:\n{}", op, a);
    }
    let k = asm32(
        "fn main() -> Int { __lgdt(0x1000) __lidt(0x1000) __ltr(0x28) __load_data_segments(0x10) __invlpg(0x2000) __pusha() __popa() __ud2() return 0 }",
    );
    for op in ["lgdt (%eax)", "lidt (%eax)", "ltr %ax", "mov %ax, %ds", "mov %ax, %es", "mov %ax, %fs", "mov %ax, %gs", "mov %ax, %ss", "invlpg (%eax)", "pusha", "popa", "ud2"] {
        assert!(has(&k, op), "missing `{}` in:\n{}", op, k);
    }
    for name in ["__read_cr0", "__read_cr3", "__write_cr0", "__lgdt", "__ltr", "__iret", "__esp"] {
        let e = err(&format!("fn main() -> Int {{ {}() }}", name), HOST);
        assert!(e.contains("only available for bare-metal targets"), "{}: {}", name, e);
    }
}
