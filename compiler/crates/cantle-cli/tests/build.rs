//! End-to-end tests of `cantle build` (native backend) and the `serve` alias.
//!
//! Tests that need an assembler, linker or QEMU are skipped when the tools are
//! not installed, so the suite passes on any machine.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_cantle");

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN).args(args).output().expect("cannot run cantle")
}

fn run_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(BIN).current_dir(dir).args(args).output().expect("cannot run cantle")
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn code(o: &Output) -> i32 {
    o.status.code().unwrap_or(-1)
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("cantle-build-test-{}-{}-{}", tag, std::process::id(), nanos));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn have(prog: &str) -> bool {
    Command::new(prog).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false)
}

fn has_toolchain() -> bool {
    let asm = std::env::var("CANTLE_AS").unwrap_or_else(|_| {
        if have("x86_64-linux-gnu-as") {
            "x86_64-linux-gnu-as".into()
        } else {
            "as".into()
        }
    });
    let ld = std::env::var("CANTLE_LD").unwrap_or_else(|_| {
        if have("x86_64-linux-gnu-ld") {
            "x86_64-linux-gnu-ld".into()
        } else {
            "ld".into()
        }
    });
    have(&asm) && have(&ld)
}

/// Runs `cmd` feeding `input` on stdin, with a timeout. Returns (exit code, output).
fn run_with_input(mut cmd: Command, input: &str, timeout: Duration) -> (i32, String) {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().expect("cannot spawn");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().expect("wait");
                let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                return (out.status.code().unwrap_or(-1), text);
            }
            Ok(None) => {
                if start.elapsed() > timeout {
                    let _ = child.kill();
                    let out = child.wait_with_output().ok();
                    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
                    return (-999, text);
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(_) => return (-1, String::new()),
        }
    }
}

fn x86_64_runner() -> Option<String> {
    if cfg!(all(target_arch = "x86_64", target_os = "linux")) {
        return Some(String::new());
    }
    if have("qemu-x86_64") {
        return Some("qemu-x86_64".into());
    }
    None
}

// ---------------------------------------------------------------------------
// help and option handling
// ---------------------------------------------------------------------------

#[test]
fn help_lists_build_and_serve() {
    let top = run(&["--help"]);
    assert_eq!(code(&top), 0);
    let text = stdout(&top);
    assert!(text.contains("build"), "{}", text);
    assert!(text.contains("serve"), "{}", text);

    let b = run(&["build", "--help"]);
    assert_eq!(code(&b), 0);
    let text = stdout(&b);
    assert!(text.contains("cantle build"), "{}", text);
    assert!(text.contains("--target <triple>"), "{}", text);
    assert!(text.contains("--emit <asm|bin>"), "{}", text);
    assert!(text.contains("x86_64-linux"), "{}", text);
    assert!(text.contains("i686-unknown-none"), "{}", text);
    assert!(text.contains("qemu-system-x86_64"), "{}", text);
}

#[test]
fn serve_is_an_alias_for_run() {
    let s = run(&["serve", "--help"]);
    let r = run(&["run", "--help"]);
    assert_eq!(code(&s), 0, "{}", stderr(&s));
    assert_eq!(stdout(&s), stdout(&r));
    assert!(!stdout(&s).is_empty());
}

#[test]
fn print_targets_lists_both_targets() {
    let o = run(&["build", "--print-targets"]);
    assert_eq!(code(&o), 0);
    let text = stdout(&o);
    assert!(text.contains("x86_64-linux"), "{}", text);
    assert!(text.contains("i686-unknown-none"), "{}", text);
}

#[test]
fn unknown_target_and_emit_are_usage_errors() {
    let o = run(&["build", "--target", "riscv64", "x.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("unknown target `riscv64`"), "{}", stderr(&o));
    assert!(stderr(&o).contains("x86_64-linux"), "{}", stderr(&o));
    assert!(stderr(&o).contains("usage: cantle build"), "{}", stderr(&o));

    let o = run(&["build", "--emit", "llvm", "x.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("unknown emit kind `llvm`"), "{}", stderr(&o));

    let o = run(&["build", "--frobnicate", "x.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("unknown option `--frobnicate`"), "{}", stderr(&o));

    let o = run(&["build", "--target"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("needs a value"), "{}", stderr(&o));

    let o = run(&["build", "a.cnt", "b.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("single file or directory"), "{}", stderr(&o));
}

#[test]
fn missing_input_and_missing_project_are_reported() {
    let o = run(&["build", "/nonexistent/definitely-missing.cnt"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("does not exist"), "{}", stderr(&o));

    let dir = temp_dir("noproj");
    let o = run_in(&dir, &["build"]);
    assert_eq!(code(&o), 2);
    assert!(stderr(&o).contains("not a Cantle project"), "{}", stderr(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn option_equals_forms_are_accepted() {
    let dir = temp_dir("eq");
    let src = dir.join("p.cnt");
    std::fs::write(&src, "fn main() -> Int { 5 }").unwrap();
    let o = run_in(&dir, &["build", "--target=i686-unknown-none", "--emit=asm", "--output=out.s", "p.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let asm = std::fs::read_to_string(dir.join("out.s")).unwrap();
    assert!(asm.contains(".multiboot"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// assembly output (needs no toolchain)
// ---------------------------------------------------------------------------

#[test]
fn emit_asm_writes_a_file_with_a_default_name() {
    let dir = temp_dir("asmfile");
    std::fs::write(dir.join("hello.cnt"), "fn main() -> Int { 42 }").unwrap();
    let o = run_in(&dir, &["build", "--emit", "asm", "hello.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let text = stdout(&o);
    assert!(text.contains("wrote hello.s"), "{}", text);
    assert!(text.contains("x86_64-linux"), "{}", text);
    let asm = std::fs::read_to_string(dir.join("hello.s")).unwrap();
    assert!(asm.contains("_start:"));
    assert!(asm.contains("mov $42, %rax"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn emit_asm_to_stdout_prints_only_assembly() {
    let dir = temp_dir("asmstdout");
    std::fs::write(dir.join("p.cnt"), "fn main() -> Int { 1 }").unwrap();
    let o = run_in(&dir, &["build", "--emit", "asm", "-o", "-", "p.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let asm = stdout(&o);
    assert!(asm.contains(".section .text\n.globl _start\n_start:\n"), "{}", asm);
    assert!(!asm.contains("wrote "));
    assert!(stderr(&o).is_empty());
    assert!(!dir.join("p.s").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kernel_asm_has_a_multiboot_header() {
    let dir = temp_dir("kasm");
    std::fs::write(dir.join("k.cnt"), "fn main(magic: Int, info: Int) -> Int { 0 }").unwrap();
    let o = run_in(&dir, &["build", "--target", "i686-unknown-none", "--emit", "asm", "-o", "-", "k.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let asm = stdout(&o);
    assert!(asm.contains(".long 0x1BADB002"), "{}", asm);
    assert!(asm.contains("mov $stack_top, %esp"), "{}", asm);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn compile_errors_exit_1_with_a_rendered_diagnostic() {
    let dir = temp_dir("err");
    std::fs::write(dir.join("bad.cnt"), "fn main() {\n  let x = 1\n  return nope\n}\n").unwrap();
    let o = run_in(&dir, &["build", "--emit", "asm", "bad.cnt"]);
    assert_eq!(code(&o), 1);
    let text = stderr(&o);
    assert!(text.contains("error: unknown variable `nope`"), "{}", text);
    assert!(text.contains("--> bad.cnt:3:10"), "{}", text);
    assert!(!dir.join("bad.s").exists());

    std::fs::write(dir.join("priv.cnt"), "fn main() { __outb(0x3F8, 65) }").unwrap();
    let o = run_in(&dir, &["build", "--emit", "asm", "priv.cnt"]);
    assert_eq!(code(&o), 1);
    assert!(stderr(&o).contains("i686-unknown-none"), "{}", stderr(&o));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn directory_input_uses_the_project_entry() {
    let dir = temp_dir("proj");
    let src = dir.join("src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(dir.join("Cantle.toml"), "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nentry = \"src/main.cnt\"\n").unwrap();
    std::fs::write(src.join("main.cnt"), "fn main() -> Int { 9 }").unwrap();
    let o = run_in(&dir, &["build", "--emit", "asm", "-o", "-", "."]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("mov $9, %rax"));
    // Building the project directory without an explicit path works too.
    let o = run_in(&dir, &["build", "--emit", "asm"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(dir.join("main.s").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// full builds (need as and ld)
// ---------------------------------------------------------------------------

#[test]
fn builds_a_linux_executable() {
    if !has_toolchain() {
        eprintln!("skipping: no assembler/linker");
        return;
    }
    let dir = temp_dir("bin64");
    std::fs::write(dir.join("p.cnt"), "fn main() -> Int { 3 }").unwrap();
    let o = run_in(&dir, &["build", "-o", "p", "p.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let text = stdout(&o);
    assert!(text.contains("built p for x86_64-linux"), "{}", text);
    assert!(text.contains("run it with: ./p"), "{}", text);
    let exe = dir.join("p");
    let bytes = std::fs::read(&exe).unwrap();
    assert!(bytes.starts_with(b"\x7fELF"));
    assert!(bytes.len() > 1000);
    // static, not dynamically linked: no PT_INTERP (ld -static)
    assert_eq!(bytes[16], 2, "ELF type should be EXEC");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn builds_a_multiboot_kernel_image() {
    if !has_toolchain() {
        eprintln!("skipping: no assembler/linker");
        return;
    }
    let dir = temp_dir("kern");
    std::fs::write(dir.join("k.cnt"), "fn main(magic: Int, info: Int) -> Int { 0 }").unwrap();
    let o = run_in(&dir, &["build", "--target", "i686-unknown-none", "k.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let text = stdout(&o);
    assert!(text.contains("built k.bin for i686-unknown-none"), "{}", text);
    assert!(text.contains("boot it with: qemu-system-x86_64 -kernel k.bin -nographic"), "{}", text);
    let bytes = std::fs::read(dir.join("k.bin")).unwrap();
    assert!(bytes.starts_with(b"\x7fELF"));
    // ELF32 little-endian
    assert_eq!(bytes[4], 1);
    assert_eq!(bytes[5], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn built_executable_runs_and_exits_with_main() {
    if !has_toolchain() {
        eprintln!("skipping: no assembler/linker");
        return;
    }
    let Some(runner) = x86_64_runner() else {
        eprintln!("skipping: no x86_64 runner (install qemu-user for qemu-x86_64)");
        return;
    };
    let dir = temp_dir("run");
    let src = "fn puts(s: String) { __syscall3(1, 1, s, __strlen(s)) }\nfn main() -> Int {\n  puts(\"hi from cantle build\\n\")\n  return 42\n}\n";
    std::fs::write(dir.join("p.cnt"), src).unwrap();
    let o = run_in(&dir, &["build", "p.cnt"]);
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    let exe = dir.join("p");
    let cmd = if runner.is_empty() { Command::new(&exe) } else { let mut c = Command::new(&runner); c.arg(&exe); c };
    let (exit, out) = run_with_input(cmd, "", Duration::from_secs(10));
    assert_eq!(exit, 42, "output: {}", out);
    assert_eq!(out, "hi from cantle build\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn builds_and_boots_the_cantleos_kernel() {
    let os_dir = repo_root().join("os");
    if !os_dir.join("Cantle.toml").is_file() {
        eprintln!("skipping: os/ project not present");
        return;
    }
    if !has_toolchain() {
        eprintln!("skipping: no assembler/linker");
        return;
    }
    if !have("qemu-system-x86_64") {
        eprintln!("skipping: qemu-system-x86_64 not installed");
        return;
    }
    let dir = temp_dir("cantleos");
    let image = dir.join("cantleos.bin");
    let o = Command::new(BIN)
        .args(["build", "--target", "i686-unknown-none", "-o"])
        .arg(&image)
        .arg(&os_dir)
        .output()
        .expect("cannot run cantle");
    assert_eq!(code(&o), 0, "{}", stderr(&o));
    assert!(stdout(&o).contains("built"), "{}", stdout(&o));

    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.args(["-M", "pc", "-m", "64", "-kernel"]).arg(&image).args(["-display", "none", "-serial", "stdio", "-no-reboot", "-monitor", "none"]);
    let (exit, out) = run_with_input(cmd, "selftest\necho hi there\nshutdown\n", Duration::from_secs(30));
    assert_ne!(exit, -999, "qemu did not exit: {}", out);
    assert_eq!(exit, 0, "{}", out);
    assert!(out.contains("CantleOS"), "{}", out);
    assert!(out.contains("Multiboot"), "{}", out);
    assert!(out.contains("self tests passed"), "{}", out);
    assert!(out.contains("hi there"), "{}", out);
    let _ = std::fs::remove_dir_all(&dir);
}
