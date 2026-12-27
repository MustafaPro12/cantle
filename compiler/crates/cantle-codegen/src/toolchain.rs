//! Assembler and linker driver for the native backend.
//!
//! Assembly text is written to a temporary directory, assembled with GNU `as`
//! (`--64` or `--32`), and linked with GNU `ld` into a static executable or a
//! Multiboot kernel image. No C library is involved.
//!
//! Tool lookup: `CANTLE_AS` / `CANTLE_LD` override the programs; otherwise
//! `x86_64-linux-gnu-as` / `x86_64-linux-gnu-ld` are preferred and plain `as` /
//! `ld` are the fallback.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Error, Target};

/// A failure while assembling or linking (missing tool, assembler error, ...).
#[derive(Debug, Clone)]
pub struct BuildError {
    pub message: String,
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for BuildError {}

impl From<Error> for BuildError {
    fn from(e: Error) -> Self {
        BuildError { message: e.to_string() }
    }
}

fn tool_error(message: impl Into<String>) -> BuildError {
    BuildError { message: message.into() }
}

/// The linker script used for the bare-metal target.
const KERNEL_LD: &str = "\
/* Linker script for CantleOS-style Multiboot kernels. */
ENTRY(_start)
SECTIONS
{
  . = 1M;
  .multiboot : { *(.multiboot) }
  .text : { *(.text) }
  .rodata : { *(.rodata*) }
  .data : { *(.data) }
  .bss : { *(.bss) *(COMMON) }
}
";

/// Finds the assembler and linker programs for this machine.
pub fn find_tools() -> Result<(String, String), BuildError> {
    let asm = find_one("CANTLE_AS", &["x86_64-linux-gnu-as", "as"]).ok_or_else(|| {
        tool_error(
            "no assembler found: install GNU binutils (for example the package `binutils`) or set CANTLE_AS",
        )
    })?;
    let ld = find_one("CANTLE_LD", &["x86_64-linux-gnu-ld", "ld"]).ok_or_else(|| {
        tool_error("no linker found: install GNU binutils (for example the package `binutils`) or set CANTLE_LD")
    })?;
    Ok((asm, ld))
}

fn find_one(env_var: &str, names: &[&str]) -> Option<String> {
    if let Some(v) = std::env::var_os(env_var) {
        let s = v.to_string_lossy().trim().to_string();
        if !s.is_empty() {
            return Some(s);
        }
    }
    names.iter().find(|n| in_path(n)).map(|n| (*n).to_string())
}

fn in_path(name: &str) -> bool {
    if name.contains('/') {
        return is_executable(Path::new(name));
    }
    match std::env::var_os("PATH") {
        Some(paths) => std::env::split_paths(&paths).any(|dir| is_executable(&dir.join(name))),
        None => false,
    }
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        match std::fs::metadata(path) {
            Ok(m) => m.is_file() && m.permissions().mode() & 0o111 != 0,
            Err(_) => false,
        }
    }
    #[cfg(not(unix))]
    {
        // Windows has no execute bit; a file with a runnable extension counts.
        if !path.is_file() {
            return false;
        }
        match path.extension().and_then(|e| e.to_str()) {
            Some(ext) => {
                let e = ext.to_ascii_lowercase();
                e == "exe" || e == "bat" || e == "cmd" || e == "com"
            }
            None => true,
        }
    }
}

/// Assembles `asm` for `target` and links the result to `out`.
pub fn assemble(asm: &str, target: Target, out: &Path) -> Result<(), BuildError> {
    let (as_prog, ld_prog) = find_tools()?;
    let tmp = temp_dir()?;
    let result = assemble_in(&tmp, &as_prog, &ld_prog, asm, target, out);
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn assemble_in(
    tmp: &Path,
    as_prog: &str,
    ld_prog: &str,
    asm: &str,
    target: Target,
    out: &Path,
) -> Result<(), BuildError> {
    let src = tmp.join("unit.s");
    let obj = tmp.join("unit.o");
    std::fs::write(&src, asm).map_err(|e| tool_error(format!("cannot write temporary assembly: {}", e)))?;

    let word_flag = if target.is_64() { "--64" } else { "--32" };
    let mut as_cmd = Command::new(as_prog);
    as_cmd.arg(word_flag).arg("-o").arg(&obj).arg(&src);
    run(&mut as_cmd, "assembler")?;

    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() && !parent.exists() {
            std::fs::create_dir_all(parent)
                .map_err(|e| tool_error(format!("cannot create `{}`: {}", parent.display(), e)))?;
        }
    }

    let mut ld_cmd = Command::new(ld_prog);
    match target {
        Target::X86_64Linux => {
            ld_cmd.arg("-m").arg("elf_x86_64").arg("-static").arg("-o").arg(out).arg(&obj);
        }
        Target::I686None => {
            let script = tmp.join("kernel.ld");
            std::fs::write(&script, KERNEL_LD)
                .map_err(|e| tool_error(format!("cannot write temporary linker script: {}", e)))?;
            ld_cmd.arg("-m").arg("elf_i386").arg("-T").arg(&script).arg("-o").arg(out).arg(&obj);
        }
    }
    run(&mut ld_cmd, "linker")
}

fn run(cmd: &mut Command, what: &str) -> Result<(), BuildError> {
    match cmd.output() {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => {
            let stderr = String::from_utf8_lossy(&o.stderr);
            let stdout = String::from_utf8_lossy(&o.stdout);
            let detail = if !stderr.trim().is_empty() { stderr.trim() } else { stdout.trim() };
            Err(tool_error(format!("{} failed: {}", what, detail)))
        }
        Err(e) => Err(tool_error(format!("cannot run the {}: {}", what, e))),
    }
}

fn temp_dir() -> Result<PathBuf, BuildError> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("cantle-build-{}-{}", std::process::id(), nanos));
    std::fs::create_dir_all(&dir)
        .map_err(|e| tool_error(format!("cannot create temporary directory: {}", e)))?;
    Ok(dir)
}
