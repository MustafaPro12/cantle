//! `cantle build`: ahead-of-time native compilation of Cantle programs.
//!
//! The native backend (`cantle-codegen`) compiles a statically typed subset of
//! Cantle to x86 machine code without the interpreter:
//!
//! * `--target x86_64-linux` (default) — a freestanding 64-bit Linux executable
//!   that exits with `main`'s return value.
//! * `--target i686-unknown-none` — a 32-bit Multiboot kernel image that QEMU
//!   boots with `-kernel`, for operating-system kernels written in Cantle.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cantle_codegen::Target;

use crate::project;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Emit {
    Asm,
    Bin,
}

pub fn build_help() -> String {
    format!(
        "\
cantle build — compile Cantle to native x86 code (no interpreter, no libc)

USAGE
    cantle build [options] [file.cnt|dir]

Without a path, the `entry` of the nearest Cantle.toml is built. The native
backend compiles a single file of a statically typed subset of Cantle:
`fn` and `const` declarations, `let` / `var`, assignments, `if` / `else`,
`while`, `loop`, `break`, `continue`, `return`, and the `__` intrinsics for
ports, memory-mapped I/O and system calls. Packages and `match` are not
available in native builds; use `cantle run` for the full language.

OPTIONS
    --target <triple>     Target to build for (default: x86_64-linux)
    --emit <asm|bin>      asm: GNU as text; bin: executable or kernel image (default: bin)
    -o, --output <path>   Output path (asm default: <name>.s, bin default: <name> or <name>.bin)
                          `-o -` prints assembly to standard output
    --print-targets       List the supported targets and exit
    -h, --help            Print this help

TARGETS
{targets}

TOOLCHAIN
    GNU as and ld are looked up as `x86_64-linux-gnu-as` / `x86_64-linux-gnu-ld`
    and then `as` / `ld`; set CANTLE_AS and CANTLE_LD to override them.

EXAMPLES
    cantle build examples/hello.cnt                      # ./hello, run it directly
    cantle build --emit asm examples/hello.cnt           # ./hello.s
    cantle build --target i686-unknown-none os           # ./kernel.bin
    qemu-system-x86_64 -kernel kernel.bin -nographic
",
        targets = target_lines()
    )
}

fn target_lines() -> String {
    Target::ALL
        .iter()
        .map(|t| format!("    {:<20} {}", t.name(), t.description()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("error: {}", msg);
    eprintln!("usage: cantle build [--target <triple>] [--emit asm|bin] [-o <path>] [file.cnt|dir]");
    eprintln!("run `cantle build --help` for details");
    ExitCode::from(2)
}

pub fn cmd_build(args: &[String]) -> ExitCode {
    let mut target: Option<Target> = None;
    let mut emit: Option<Emit> = None;
    let mut output: Option<String> = None;
    let mut input: Option<String> = None;
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-h" | "--help" => {
                print!("{}", build_help());
                return ExitCode::SUCCESS;
            }
            "--print-targets" => {
                println!("{}", target_lines());
                return ExitCode::SUCCESS;
            }
            "--target" | "--emit" | "-o" | "--output" => {
                i += 1;
                if i >= args.len() {
                    return usage_error(&format!("`{}` needs a value", a));
                }
                if let Err(code) = set_option(a, &args[i], &mut target, &mut emit, &mut output) {
                    return code;
                }
            }
            s if s.starts_with("--target=") => {
                if let Err(code) = set_option("--target", &s["--target=".len()..], &mut target, &mut emit, &mut output) {
                    return code;
                }
            }
            s if s.starts_with("--emit=") => {
                if let Err(code) = set_option("--emit", &s["--emit=".len()..], &mut target, &mut emit, &mut output) {
                    return code;
                }
            }
            s if s.starts_with("--output=") => {
                if let Err(code) = set_option("--output", &s["--output=".len()..], &mut target, &mut emit, &mut output) {
                    return code;
                }
            }
            s if s.starts_with('-') && s != "-" => {
                return usage_error(&format!("unknown option `{}` for `cantle build`", s));
            }
            _ => {
                if input.is_some() {
                    return usage_error("`cantle build` takes a single file or directory");
                }
                input = Some(a.to_string());
            }
        }
        i += 1;
    }

    let target = target.unwrap_or(Target::X86_64Linux);
    let emit = emit.unwrap_or(Emit::Bin);

    // Resolve the input: a directory means its Cantle.toml entry; no path
    // means the project in the current directory.
    let path = match &input {
        Some(p) => PathBuf::from(p),
        None => PathBuf::from("."),
    };
    let file = match resolve_input(&path) {
        Ok(f) => f,
        Err((msg, code)) => {
            eprintln!("error: {}", msg);
            return ExitCode::from(code);
        }
    };
    let src = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {}", file.display(), e);
            return ExitCode::from(2);
        }
    };
    let display = file.display().to_string();
    let asm = match cantle_codegen::compile(&src, target) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{}", e.render(&display));
            return ExitCode::from(1);
        }
    };
    let stem = file
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "main".to_string());

    match emit {
        Emit::Asm => {
            if output.as_deref() == Some("-") {
                print!("{}", asm);
                return ExitCode::SUCCESS;
            }
            let out = output.clone().unwrap_or_else(|| format!("{}.s", stem));
            if let Err(e) = write_output(&out, asm.as_bytes()) {
                eprintln!("error: cannot write `{}`: {}", out, e);
                return ExitCode::from(1);
            }
            println!("wrote {} ({} lines of assembly, target {})", out, asm.lines().count(), target.name());
            ExitCode::SUCCESS
        }
        Emit::Bin => {
            let default_out = if target.is_64() { stem.clone() } else { format!("{}.bin", stem) };
            let out = output.clone().unwrap_or(default_out);
            if out == "-" {
                return usage_error("`-o -` is only supported with `--emit asm`");
            }
            let out_path = PathBuf::from(&out);
            if let Err(e) = cantle_codegen::assemble(&asm, target, &out_path) {
                eprintln!("error: {}", e.message);
                return ExitCode::from(1);
            }
            let size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
            println!("built {} for {} ({} bytes)", out, target.name(), size);
            if target.is_64() {
                if out.contains('/') {
                    println!("run it with: {}", out);
                } else {
                    println!("run it with: ./{}", out);
                }
            } else {
                println!("boot it with: qemu-system-x86_64 -kernel {} -nographic", out);
            }
            ExitCode::SUCCESS
        }
    }
}

fn set_option(
    name: &str,
    value: &str,
    target: &mut Option<Target>,
    emit: &mut Option<Emit>,
    output: &mut Option<String>,
) -> Result<(), ExitCode> {
    match name {
        "--target" => match Target::parse(value) {
            Some(t) => {
                *target = Some(t);
                Ok(())
            }
            None => Err(usage_error(&format!(
                "unknown target `{}`; supported targets: {}, web (alias wasm32-web)",
                value,
                Target::ALL.iter().map(|t| t.name()).collect::<Vec<_>>().join(", ")
            ))),
        },
        "--emit" => match value {
            "asm" => {
                *emit = Some(Emit::Asm);
                Ok(())
            }
            "bin" => {
                *emit = Some(Emit::Bin);
                Ok(())
            }
            other => Err(usage_error(&format!("unknown emit kind `{}`; use `asm` or `bin`", other))),
        },
        "-o" | "--output" => {
            if value.is_empty() {
                return Err(usage_error("the output path must not be empty"));
            }
            *output = Some(value.to_string());
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Turns the input path into a source file: a directory resolves to the
/// `entry` of its Cantle.toml; `-` reads standard input.
fn resolve_input(path: &Path) -> Result<PathBuf, (String, u8)> {
    if path.as_os_str() == "-" {
        return Err(("`cantle build` needs a file path, not standard input".to_string(), 2));
    }
    if path.is_dir() {
        let proj = match project::load_project(path) {
            Ok(Some(p)) => p,
            Ok(None) => {
                return Err((
                    format!("`{}` is not a Cantle project (no Cantle.toml found)", path.display()),
                    2,
                ))
            }
            Err(e) => return Err((e, 1)),
        };
        let entry = proj.entry_path();
        if !entry.is_file() {
            return Err((
                format!(
                    "entry file `{}` not found; set `entry` in Cantle.toml or pass a file",
                    proj.manifest.entry
                ),
                1,
            ));
        }
        return Ok(entry);
    }
    if !path.is_file() {
        return Err((format!("`{}` does not exist", path.display()), 2));
    }
    Ok(path.to_path_buf())
}

fn write_output(out: &str, bytes: &[u8]) -> std::io::Result<()> {
    let path = Path::new(out);
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)?;
        }
    }
    std::fs::write(path, bytes)
}
