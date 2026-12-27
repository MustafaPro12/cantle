//! Native code generator for Cantle (`cantle build`).
//!
//! The interpreter runs Cantle programs; this crate compiles a statically typed
//! subset of Cantle ahead of time to x86 machine code through GNU `as` and
//! `ld`, with no libc and no runtime:
//!
//! * [`Target::X86_64Linux`] — a freestanding 64-bit Linux executable.
//! * [`Target::I686None`] — a 32-bit Multiboot 1 kernel image for bare metal
//!   (QEMU `-kernel`), with port I/O, memory-mapped reads/writes and `hlt`
//!   intrinsics.
//!
//! ```
//! use cantle_codegen::{compile, Target};
//! let asm = compile("fn main() -> Int { 1 + 2 }", Target::X86_64Linux).unwrap();
//! assert!(asm.contains("_start:"));
//! ```

pub mod emit;
pub mod lexer;
pub mod parser;
pub mod toolchain;
pub mod types;

use std::fmt;

pub use toolchain::{assemble, BuildError};
pub use lexer::lex;

/// A position in the source text (1-based line and column).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

/// A compile error with a source position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub message: String,
    pub line: u32,
    pub col: u32,
}

impl Error {
    pub fn new(message: impl Into<String>, pos: Pos) -> Self {
        Error { message: message.into(), line: pos.line, col: pos.col }
    }

    /// Formats the error with the source file, in the same style as the other
    /// Cantle diagnostics: `error: ... --> file:line:col`.
    pub fn render(&self, file: &str) -> String {
        format!("error: {}\n --> {}:{}:{}", self.message, file, self.line, self.col)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: error: {}", self.line, self.col, self.message)
    }
}

impl std::error::Error for Error {}

/// A compilation target of the native backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Freestanding x86_64 Linux executable (`_start` → `main` → `exit`).
    X86_64Linux,
    /// 32-bit Multiboot 1 kernel image for bare metal (QEMU `-kernel`).
    I686None,
}

impl Target {
    /// Every target, in the order shown by `--help`.
    pub const ALL: [Target; 2] = [Target::X86_64Linux, Target::I686None];

    /// Parses a target triple or one of its short aliases.
    pub fn parse(text: &str) -> Option<Target> {
        match text {
            "x86_64-linux" | "x86_64-unknown-linux-gnu" | "linux-x86_64" | "x86_64" | "native" => {
                Some(Target::X86_64Linux)
            }
            "i686-unknown-none" | "i686-none" | "i686-bare" | "x86-bare" | "x86" => Some(Target::I686None),
            _ => None,
        }
    }

    /// The canonical name of the target.
    pub fn name(self) -> &'static str {
        match self {
            Target::X86_64Linux => "x86_64-linux",
            Target::I686None => "i686-unknown-none",
        }
    }

    /// One-line description for help text and build output.
    pub fn description(self) -> &'static str {
        match self {
            Target::X86_64Linux => "freestanding x86_64 Linux executable",
            Target::I686None => "32-bit Multiboot kernel image (bare metal, QEMU -kernel)",
        }
    }

    /// True when values and addresses are 64-bit.
    pub fn is_64(self) -> bool {
        matches!(self, Target::X86_64Linux)
    }

    /// True when the target runs on the build machine's OS (Linux syscalls).
    pub fn is_host(self) -> bool {
        matches!(self, Target::X86_64Linux)
    }

    /// True when the target runs on bare metal without an operating system.
    pub fn is_freestanding(self) -> bool {
        !self.is_host()
    }
}

/// Stack reserved for the recursive front end and code generator. Debug
/// builds use generous frames per recursion level, so parsing and code
/// generation run on a dedicated thread with a large stack; the parser's
/// depth limits keep the recursion itself bounded well inside it.
const COMPILER_STACK_BYTES: usize = 64 * 1024 * 1024;

/// Runs `work` on a worker thread with a large stack (falling back to the
/// calling stack if no thread can be started) and returns its result.
fn with_large_stack<T, F>(work: F) -> T
where
    T: Send,
    F: FnOnce() -> T + Send,
{
    let slot = std::sync::Mutex::new(Some(work));
    let mut result: Option<T> = None;
    let mut ran = false;
    std::thread::scope(|scope| {
        let spawned = std::thread::Builder::new()
            .name("cantle-codegen".to_string())
            .stack_size(COMPILER_STACK_BYTES)
            .spawn_scoped(scope, || {
                let f = slot.lock().unwrap().take().expect("compiler work runs once");
                f()
            });
        match spawned {
            Ok(handle) => {
                ran = true;
                match handle.join() {
                    Ok(value) => result = Some(value),
                    Err(payload) => std::panic::resume_unwind(payload),
                }
            }
            Err(_) => {
                // No thread available: `slot` still holds the work, which runs
                // on the calling stack below.
            }
        }
    });
    if ran {
        result.expect("compiler thread returned a result")
    } else {
        let f = slot.lock().unwrap().take().expect("compiler work runs once");
        f()
    }
}

/// Parses Cantle source text into an abstract syntax tree.
pub fn parse_program(source: &str) -> Result<parser::Program, Error> {
    with_large_stack(|| parser::parse_program(source))
}

/// Compiles Cantle source text to GNU `as` assembly for `target`.
pub fn compile(source: &str, target: Target) -> Result<String, Error> {
    with_large_stack(|| {
        let program = parser::parse_program(source)?;
        emit::compile(&program, target)
    })
}

/// Compiles, assembles and links Cantle source text into an executable file.
pub fn build(source: &str, target: Target, out: &std::path::Path) -> Result<(), BuildError> {
    let asm = compile(source, target)?;
    assemble(&asm, target, out)
}
