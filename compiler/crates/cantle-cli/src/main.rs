//! `cantle` command line tool: run, test and inspect Cantle programs, manage
//! projects and packages, and use the interactive REPL.
//!
//! Commands: `run`, `eval`, `test`, `repl`, `lex`, `parse`, `check`, `fmt`,
//! `lsp`, `new`, `init`, `add`, `remove`, `install`, `list`, `search`,
//! `update`, `info`, `publish`, `help`, `version`.
mod fmt;
mod json;
mod lsp;
mod native;
mod pkg;
mod project;
mod repl;
mod sha256;
mod toml;
mod ui;
mod web;

use std::cell::RefCell;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use cantle_diag::{json_string, sort_diagnostics, Diagnostic, LineIndex, Renderer};
use cantle_interp::{show, show_nested, Interpreter, LoadFailure, ModuleEnv, ModuleHost, RunError, Value};
use cantle_lexer::lex;
use cantle_parser::{parse, parse_fragment};

use project::{DepSpec, Lock, Manifest, Project};

/// Toolchain version (from Cargo.toml).
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

// ---------------------------------------------------------------------------
// small output / process helpers
// ---------------------------------------------------------------------------

/// Prints one line to standard output, ignoring a closed pipe (`cantle ... |
/// head`). `println!` would panic in that case.
fn outln(line: &str) {
    let stdout = std::io::stdout();
    let mut h = stdout.lock();
    let _ = h.write_all(line.as_bytes());
    let _ = h.write_all(b"\n");
}

/// Runs an interpreter command on a worker thread with a large stack. A
/// tree-walking interpreter uses the host stack for every Cantle call, so the
/// large stack lets deeply recursive Cantle programs reach the interpreter's
/// own call-depth limit and report a clean runtime error instead of aborting
/// the process with a stack overflow.
fn with_big_stack<F>(work: F) -> ExitCode
where
    F: FnOnce() -> ExitCode + Send + 'static,
{
    const STACK_BYTES: usize = 128 * 1024 * 1024;
    match std::thread::Builder::new()
        .name("cantle-interp".to_string())
        .stack_size(STACK_BYTES)
        .spawn(work)
    {
        Ok(handle) => match handle.join() {
            Ok(code) => code,
            Err(_) => {
                eprintln!("error: the interpreter thread stopped unexpectedly");
                ExitCode::from(1)
            }
        },
        Err(e) => {
            eprintln!("error: cannot start the interpreter thread: {}", e);
            ExitCode::from(2)
        }
    }
}

fn clamp_exit(code: i32) -> u8 {
    if code < 0 {
        1
    } else if code > 255 {
        255
    } else {
        code as u8
    }
}

fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        format!("{} {}", n, word)
    } else {
        format!("{} {}s", n, word)
    }
}

pub(crate) fn version_line() -> String {
    format!(
        "cantle {} — Cantle language toolchain (lexer, parser, interpreter, modules, packages)",
        VERSION
    )
}

// ---------------------------------------------------------------------------
// help
// ---------------------------------------------------------------------------

fn help_text() -> String {
    format!(
        "\
cantle {version} — Cantle language toolchain

USAGE
    cantle <command> [options] [arguments]

COMMANDS
    Programs
        run [file|dir] [-- args...]   Run a program (default: the package entry from Cantle.toml)
                                      --no-check             skip the type checker
        serve [file|dir]              Alias for `run`: start a server example and keep it running
        eval \"<source>\"               Evaluate a source fragment or module and print the last value
        test [file.cnt|dir]           Run `test \"name\" {{ ... }}` blocks (default: tests/ or the package entry)
                                      --no-check             skip the type checker
        repl                          Start the interactive REPL
    Interfaces
        ui run [file|dir]             Show a `std.ui` program in a native window, or render it
                                      --screenshot out.png   render headlessly (no display needed)
                                      --theme light|dark     override the theme
                                      --size WxH             override the logical size
                                      --app                  open the window too
        ui render [file|dir] -o out.png   Headless render of a `std.ui` program (see docs/UI-LANGUAGE.md)
    Native builds
        build [file.cnt|dir]          Compile a Cantle file to native x86 code (no interpreter, no libc)
                                      --target x86_64-linux (default) or i686-unknown-none (Multiboot kernel)
                                      --emit asm|bin, -o <path>
                                      --target web builds one self-contained HTML page (docs/WEB.md)
    Source tools
        lex <file>                    Tokenize a file and list the tokens
        parse <file>                  Parse a file and dump the syntax tree
        check <file>                  Report lexical, syntax and type diagnostics
                                      --no-types             skip the type checker
                                      --types-only           print only type diagnostics
        fmt [--check] [--write] <path>...   Format source files (4-space indent, LF endings)
                                      --check                list files that need formatting; exit 1
                                      --write                rewrite the files in place
                                      -                      read standard input and print the result
    Editor support
        lsp                           Language Server Protocol server on stdin/stdout
                                      (diagnostics, hover, completion, symbols, definition, formatting)
    Projects and packages
        new <name>                    Create a new Cantle project
        init [dir]                    Add Cantle.toml to an existing directory
        add <name>[@<version>]        Add a dependency to Cantle.toml and install it
        remove <name>                 Remove a dependency
        install                       Install the dependencies listed in Cantle.toml
        list                          List the project's dependencies
        search [query]                Search the package registry
        update [name]                 Update dependencies to the newest matching versions
        info <name>                   Show registry information about a package
        publish [dir]                 Validate a package and register it in the registry index
    Other
        help                          Print this help
        version                       Print the version

OPTIONS
    --json                  Print the output as a single JSON document (lex, parse, check, list, search, info)
    --no-types              `check`: skip the type checker (syntax diagnostics only)
    --types-only            `check`: report only type diagnostics
    --no-check              `run`, `serve` and `test`: skip the type checker
    --registry <dir|url>    Use this package registry for the command
    -h, --help              Print help
    -V, --version           Print the version

FILES
    A path, or `-` to read from standard input

EXIT CODES
    0   success, no error diagnostics
    1   error diagnostics in the source / runtime error / failed test
    2   usage error, or a file could not be read
    70  `panic` (runtime panic)

EXAMPLES
    cantle new hello && cd hello && cantle run
    cantle add json && cantle run
    cantle serve examples/server/rest_api
    cantle build examples/hello.cnt
    cantle build --target i686-unknown-none os -o os/build/cantleos.bin
    cantle repl
    cantle check examples/merhaba.cnt
    cantle parse --json examples/tur.cnt
    cantle fmt --check examples/fibonacci.cnt
    cantle fmt --write examples packages
    cantle lsp
    cantle eval \"1 + 2 * 3\"
    cantle test examples
",
        version = VERSION
    )
}

// ---------------------------------------------------------------------------
// main dispatch
// ---------------------------------------------------------------------------

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprint!("{}", help_text());
        return ExitCode::from(2);
    }
    match args[0].as_str() {
        "-h" | "--help" | "help" => {
            print!("{}", help_text());
            return ExitCode::SUCCESS;
        }
        "-V" | "--version" | "version" => {
            println!("{}", version_line());
            return ExitCode::SUCCESS;
        }
        // The native window needs the main thread, so `ui` runs here
        // instead of on the big-stack worker thread.
        "ui" => return ui::cmd_ui(&args[1..]),
        "fmt" => return fmt::cmd_fmt(&args[1..]),
        "lsp" => {
            let rest = args[1..].to_vec();
            return with_big_stack(move || lsp::cmd_lsp(&rest));
        }
        "build" => {
            let rest = args[1..].to_vec();
            if web::wants_build(&rest) {
                return with_big_stack(move || web::cmd_build(&rest));
            }
            return with_big_stack(move || native::cmd_build(&rest));
        }
        "run" | "serve" | "eval" | "test" | "repl" => {
            let cmd = args[0].clone();
            let rest = args[1..].to_vec();
            return with_big_stack(move || match cmd.as_str() {
                "run" | "serve" => cmd_run(&rest),
                "eval" => cmd_eval(&rest),
                "test" => cmd_test(&rest),
                _ => repl::cmd_repl(&rest),
            });
        }
        _ => {}
    }
    let mut json = false;
    let mut no_types = false;
    let mut types_only = false;
    let mut registry: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut after_dd = false;
    let mut i = 0usize;
    while i < args.len() {
        let a = args[i].as_str();
        if after_dd {
            positional.push(a.to_string());
            i += 1;
            continue;
        }
        match a {
            "--" => after_dd = true,
            "--json" => json = true,
            // `check` type-checker switches; ignored by the other commands.
            "--no-types" => no_types = true,
            "--types-only" => types_only = true,
            "--registry" => {
                i += 1;
                if i >= args.len() {
                    eprintln!("error: `--registry` needs a directory or URL");
                    eprintln!("run `cantle --help` for usage");
                    return ExitCode::from(2);
                }
                registry = Some(args[i].clone());
            }
            "-" => positional.push(a.to_string()),
            s if s.starts_with("--registry=") => {
                registry = Some(s["--registry=".len()..].to_string());
            }
            // `cantle <command> --help`: hand the flag to the command so it
            // can print its own help text.
            "-h" | "--help" if !positional.is_empty() => positional.push(a.to_string()),
            s if s.starts_with('-') => {
                eprintln!("error: unknown option `{}`", s);
                eprintln!("run `cantle --help` for usage");
                return ExitCode::from(2);
            }
            _ => positional.push(a.to_string()),
        }
        i += 1;
    }
    if positional.is_empty() {
        eprintln!("error: a command is expected");
        eprintln!("run `cantle --help` for usage");
        return ExitCode::from(2);
    }
    let cmd = positional[0].clone();
    let rest = positional[1..].to_vec();
    match cmd.as_str() {
        "lex" | "parse" | "check" => cmd_source_tool(&cmd, &rest, json, no_types, types_only),
        "new" => cmd_new(&rest),
        "init" => cmd_init(&rest),
        "add" => cmd_add(&rest, registry.as_deref()),
        "remove" => cmd_remove(&rest),
        "install" => cmd_install(&rest, registry.as_deref()),
        "list" => cmd_list(&rest, json),
        "search" => cmd_search(&rest, json, registry.as_deref()),
        "update" => cmd_update(&rest, registry.as_deref()),
        "info" => cmd_info(&rest, json, registry.as_deref()),
        "publish" => cmd_publish(&rest, registry.as_deref()),
        other => {
            eprintln!("error: unknown command `{}`", other);
            eprintln!("commands: run, serve, build, eval, test, repl, ui, lex, parse, check, fmt, lsp, new, init, add, remove, install, list, search, update, info, publish, help, version");
            ExitCode::from(2)
        }
    }
}

// ---------------------------------------------------------------------------
// lex / parse / check
// ---------------------------------------------------------------------------

fn read_source(file: &str) -> Result<String, String> {
    if file == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| e.to_string())?;
        Ok(s)
    } else {
        std::fs::read_to_string(file).map_err(|e| e.to_string())
    }
}

/// Shortens token text to one printable line.
fn show_token_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    let max = 48;
    if out.chars().count() > max {
        let mut k: String = out.chars().take(max).collect();
        k.push('…');
        k
    } else {
        out
    }
}

fn cmd_source_tool(
    cmd: &str,
    rest: &[String],
    json: bool,
    no_types: bool,
    types_only: bool,
) -> ExitCode {
    if rest.iter().any(|a| a == "-h" || a == "--help") {
        let what = match cmd {
            "lex" => "tokenize a file and list the tokens",
            "parse" => "parse a file and dump the syntax tree",
            _ => "report lexical, syntax and type diagnostics",
        };
        if cmd == "check" {
            print!(
                "cantle check — {}\n\nUSAGE\n    cantle check [--json] [--no-types] [--types-only] <file>\n\nA file of `-` reads the source from standard input. `--json` writes one JSON\ndocument to stdout; in text mode the result goes to stdout and the diagnostics\nto stderr.\n\n`cantle check` parses the file and then runs the gradual type checker\n(cantle-typeck) on the syntax tree. `--no-types` skips the type checker and\nreports only lexical and syntax diagnostics; `--types-only` prints only the\ntype diagnostics. When the file has syntax errors the type checker is skipped.\nType diagnostics use the `T0xxx` code range; see compiler/README.md.\n",
                what
            );
        } else {
            print!(
                "cantle {} — {}\n\nUSAGE\n    cantle {} [--json] <file>\n\nA file of `-` reads the source from standard input. `--json` writes one JSON\ndocument to stdout; in text mode the result goes to stdout and the diagnostics\nto stderr.\n",
                cmd, what, cmd
            );
        }
        return ExitCode::SUCCESS;
    }
    if rest.is_empty() {
        eprintln!("error: `cantle {}` needs a file path", cmd);
        eprintln!("run `cantle --help` for usage");
        return ExitCode::from(2);
    }
    if rest.len() > 1 {
        eprintln!("error: `cantle {}` takes a single file", cmd);
        return ExitCode::from(2);
    }
    let file = &rest[0];
    let src = match read_source(file) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {}", file, e);
            return ExitCode::from(2);
        }
    };
    let display = if file == "-" {
        "<stdin>".to_string()
    } else {
        file.clone()
    };
    match cmd {
        "lex" => cmd_lex(&src, &display, json),
        "parse" => cmd_parse(&src, &display, json),
        _ => cmd_check(&src, &display, json, no_types, types_only),
    }
}

fn cmd_lex(src: &str, file: &str, json: bool) -> ExitCode {
    let r = lex(src);
    let index = LineIndex::new(src);
    let renderer = Renderer::new(file, src);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    if json {
        let mut out = String::new();
        out.push_str("{\"file\":");
        out.push_str(&json_string(file));
        out.push_str(",\"tokens\":[");
        for (i, t) in r.tokens.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let (line, col) = index.line_col(src, t.span.start);
            out.push_str(&format!(
                "{{\"kind\":{},\"text\":{},\"start\":{},\"end\":{},\"line\":{},\"column\":{}}}",
                json_string(t.kind.name()),
                json_string(t.text(src)),
                t.span.start,
                t.span.end,
                line,
                col
            ));
        }
        out.push_str("],\"diagnostics\":");
        out.push_str(&renderer.render_json_all(&r.diagnostics));
        out.push('}');
        println!("{}", out);
    } else {
        let mut stdout = std::io::stdout().lock();
        for t in &r.tokens {
            let (line, col) = index.line_col(src, t.span.start);
            let _ = writeln!(
                stdout,
                "{:>4}:{:<3} {:<12} {}",
                line,
                col,
                t.kind.name(),
                show_token_text(t.text(src))
            );
        }
        let _ = stdout.flush();
        if !r.diagnostics.is_empty() {
            eprint!("{}", renderer.render_all(&r.diagnostics));
        }
    }
    if has_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_parse(src: &str, file: &str, json: bool) -> ExitCode {
    let r = parse(src, file);
    let renderer = Renderer::new(file, src);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    if json {
        let mut out = String::new();
        out.push_str("{\"file\":");
        out.push_str(&json_string(file));
        out.push_str(",\"tree\":");
        out.push_str(&r.tree.dump_json(src));
        out.push_str(",\"diagnostics\":");
        out.push_str(&renderer.render_json_all(&r.diagnostics));
        out.push('}');
        println!("{}", out);
    } else {
        println!("{}", r.tree.dump(src));
        if !r.diagnostics.is_empty() {
            eprint!("{}", renderer.render_all(&r.diagnostics));
        }
    }
    if has_error {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn cmd_check(src: &str, file: &str, json: bool, no_types: bool, types_only: bool) -> ExitCode {
    let r = parse(src, file);
    let renderer = Renderer::new(file, src);
    let syntax_errors = r.diagnostics.iter().filter(|d| d.is_error()).count();
    // The type checker needs a complete syntax tree, so it runs only when the
    // file parsed cleanly and `--no-types` was not given.
    let run_types = !no_types && syntax_errors == 0;
    let mut diags: Vec<Diagnostic> = Vec::new();
    let mut report: Option<cantle_typeck::TypeReport> = None;
    if run_types {
        if !types_only {
            diags.extend(r.diagnostics.iter().cloned());
        }
        let (type_diags, rep) = cantle_typeck::check_with_report(&r.tree, src, file);
        diags.extend(type_diags);
        report = Some(rep);
    } else {
        diags.extend(r.diagnostics.iter().cloned());
    }
    sort_diagnostics(&mut diags);
    let errors = diags.iter().filter(|d| d.is_error()).count();
    let warnings = diags.len() - errors;
    if json {
        let mut out = String::new();
        out.push_str("{\"file\":");
        out.push_str(&json_string(file));
        out.push_str(",\"diagnostics\":");
        out.push_str(&renderer.render_json_all(&diags));
        out.push_str(&format!(",\"errors\":{},\"warnings\":{}", errors, warnings));
        match &report {
            Some(rep) => {
                out.push_str(",\"types\":{");
                out.push_str(&format!(
                    "\"errors\":{},\"warnings\":{},\"functions\":{},\"methods\":{},\"structs\":{},\"enums\":{},\"interfaces\":{},\"aliases\":{},\"consts\":{},\"impls\":{},\"tests\":{},\"checked_expressions\":{}",
                    rep.errors,
                    rep.warnings,
                    rep.functions,
                    rep.methods,
                    rep.structs,
                    rep.enums,
                    rep.interfaces,
                    rep.aliases,
                    rep.consts,
                    rep.impls,
                    rep.tests,
                    rep.checked_expressions
                ));
                out.push('}');
            }
            None => out.push_str(",\"types\":null"),
        }
        out.push('}');
        println!("{}", out);
    } else {
        if !diags.is_empty() {
            eprint!("{}", renderer.render_all(&diags));
        }
        if errors == 0 && warnings == 0 {
            println!("{}: no errors", file);
        } else if errors == 0 {
            println!("{}: no errors ({})", file, plural(warnings, "warning"));
        } else if warnings == 0 {
            println!("{}: {}", file, plural(errors, "error"));
        } else {
            println!(
                "{}: {}, {}",
                file,
                plural(errors, "error"),
                plural(warnings, "warning")
            );
        }
    }
    if errors > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

// ---------------------------------------------------------------------------
// shared rendering / environment helpers
// ---------------------------------------------------------------------------

/// Renders syntax diagnostics as `error[Exxxx]: ...` with location, source
/// snippet, label and help.
pub(crate) fn render_syntax_errors(file: &str, src: &str, diags: &[Diagnostic]) -> String {
    let index = LineIndex::new(src);
    let mut out = String::new();
    for d in diags.iter().filter(|d| d.is_error()) {
        out.push_str(&format!("error[{}]: {}\n", d.code, d.message));
        let (line, col) = index.line_col(src, d.span.start);
        out.push_str(&format!("  --> {}:{}:{}\n", file, line, col));
        let text = index.line_text(src, line - 1);
        let l = line.to_string();
        let pad = " ".repeat(l.len());
        out.push_str(&format!("{} |\n", pad));
        out.push_str(&format!("{} | {}\n", l, text));
        let start_col = index.line_col(src, index.line_start(line - 1)).1;
        let caret_col = col.saturating_sub(start_col);
        out.push_str(&format!("{} | {}{}\n", pad, " ".repeat(caret_col), "^"));
        if let Some(label) = &d.label {
            out.push_str(&format!("{} | {}{}\n", pad, " ".repeat(caret_col), label));
        }
        if let Some(help) = &d.help {
            out.push_str(&format!("  = help: {}\n", help));
        }
    }
    out
}

/// Renders a module loading failure (syntax errors or an import error).
pub(crate) fn render_load_failure(failure: &LoadFailure) -> String {
    match failure {
        LoadFailure::Parse {
            file,
            source,
            diagnostics,
        } => render_syntax_errors(file, source, diagnostics),
        LoadFailure::Module(e) => e.render(),
    }
}

pub(crate) fn show_eval(v: &Value) -> String {
    match v {
        Value::Str(_) | Value::Char(_) => show_nested(v),
        other => show(other),
    }
}

fn cwd() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// Module search environment for a source file: the project that contains it
/// (nearest `Cantle.toml`), or an empty environment.
fn env_for_file(path: &Path) -> Result<ModuleEnv, String> {
    let dir = match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    match project::load_project(&dir)? {
        Some(p) => p.module_env(),
        None => Ok(ModuleEnv::empty()),
    }
}

/// Module search environment for the current directory.
fn env_for_cwd() -> Result<ModuleEnv, String> {
    match project::load_project(&cwd())? {
        Some(p) => p.module_env(),
        None => Ok(ModuleEnv::empty()),
    }
}

fn project_root_or_error() -> Result<PathBuf, ExitCode> {
    match project::find_project_root(&cwd()) {
        Some(root) => Ok(root),
        None => {
            eprintln!("error: not inside a Cantle project (no Cantle.toml found)");
            eprintln!("create one with `cantle new <name>` or `cantle init`");
            Err(ExitCode::from(1))
        }
    }
}

// ---------------------------------------------------------------------------
// type checking before running
// ---------------------------------------------------------------------------

/// Parses `src` and runs the type checker on it. Syntax errors come first:
/// when the source does not parse there is no tree for the type checker.
fn type_check_source(file: &str, src: &str) -> Vec<Diagnostic> {
    let r = parse(src, file);
    if r.diagnostics.iter().any(|d| d.is_error()) {
        return r.diagnostics;
    }
    cantle_typeck::check_with_report(&r.tree, src, file).0
}

/// The type diagnostics of one module: where it came from, its source (needed
/// to render the snippets) and the diagnostics themselves.
struct ModuleDiagnostics {
    file: String,
    source: Rc<str>,
    diagnostics: Vec<Diagnostic>,
}

impl ModuleDiagnostics {
    fn errors(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.is_error()).count()
    }
}

/// Type checks every module loaded for a program — the entry file and every
/// module it imports, each once — and returns the modules that produced
/// diagnostics, in load order.
fn type_check_loaded(host: &Rc<RefCell<ModuleHost>>) -> Vec<ModuleDiagnostics> {
    let host = host.borrow();
    let mut out = Vec::new();
    for m in &host.modules {
        let mut diagnostics = type_check_source(&m.file, &m.source);
        if diagnostics.is_empty() {
            continue;
        }
        sort_diagnostics(&mut diagnostics);
        out.push(ModuleDiagnostics {
            file: m.file.clone(),
            source: m.source.clone(),
            diagnostics,
        });
    }
    out
}

fn type_error_count(groups: &[ModuleDiagnostics]) -> usize {
    groups.iter().map(|g| g.errors()).sum()
}

fn type_error_files(groups: &[ModuleDiagnostics]) -> usize {
    groups.iter().filter(|g| g.errors() > 0).count()
}

/// Renders the diagnostics of every module that produced any.
fn render_module_diagnostics(groups: &[ModuleDiagnostics]) -> String {
    let mut out = String::new();
    for g in groups {
        out.push_str(&Renderer::new(&g.file, &g.source).render_all(&g.diagnostics));
    }
    out
}

// ---------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------

fn run_help() -> &'static str {
    "cantle run — execute a Cantle program with the tree-walking interpreter\n\n\
USAGE\n    \
    cantle run [--no-check] [file.cnt] [-- args...]\n\n\
Without a file, the `entry` of the nearest Cantle.toml is run; a directory runs\n\
the entry of the Cantle.toml inside it. A file of `-` reads the program from\n\
standard input. Everything after `--` is passed to the program as a list of\n\
strings, read with `std.env.args()`.\n\n\
TYPE CHECKING\n    \
    The entry file and every module it imports are type checked before the\n    \
    program starts. Type errors (`error[T0xxx]: ...`) are printed and nothing\n    \
    runs; `--no-check` skips the checker and runs the program as it is.\n\n\
EXIT CODES\n    \
    0   the program finished successfully\n    \
    1   syntax error, type error, import error or runtime error\n    \
    2   usage error, or the file could not be read\n    \
    70  panic (`panic(...)`, failed assert, out-of-bounds index, division by zero, ...)\n"
}

fn cmd_run(args: &[String]) -> ExitCode {
    let mut file: Option<String> = None;
    let mut prog_args: Vec<String> = Vec::new();
    let mut after = false;
    let mut no_check = false;
    for a in args {
        if after {
            prog_args.push(a.clone());
            continue;
        }
        match a.as_str() {
            "--" => after = true,
            "--no-check" => no_check = true,
            "-h" | "--help" => {
                print!("{}", run_help());
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') && s != "-" => {
                eprintln!("error: unknown option `{}` for `cantle run`", s);
                eprintln!("usage: cantle run [--no-check] [file.cnt] [-- args...]");
                return ExitCode::from(2);
            }
            _ => {
                if file.is_some() {
                    eprintln!("error: `cantle run` takes a single file");
                    eprintln!("usage: cantle run [file.cnt] [-- args...]");
                    return ExitCode::from(2);
                }
                file = Some(a.clone());
            }
        }
    }
    let cwd = cwd();
    let file = match file {
        Some(f) => f,
        None => {
            let proj = match project::load_project(&cwd) {
                Ok(Some(p)) => p,
                Ok(None) => {
                    eprintln!("error: `cantle run` needs a file path");
                    eprintln!("usage: cantle run [file.cnt] [-- args...]");
                    return ExitCode::from(2);
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    return ExitCode::from(1);
                }
            };
            let entry = proj.entry_path();
            if !entry.is_file() {
                eprintln!(
                    "error: entry file `{}` not found; set `entry` in Cantle.toml or pass a file",
                    proj.manifest.entry
                );
                return ExitCode::from(1);
            }
            entry.display().to_string()
        }
    };
    // A directory stands for the project in it: run the entry named by its Cantle.toml.
    let file = if file != "-" && Path::new(&file).is_dir() {
        let dir = Path::new(&file);
        if !dir.join("Cantle.toml").is_file() {
            eprintln!("error: `{}` is a directory without a Cantle.toml; pass a .cnt file or a project directory", file);
            return ExitCode::from(2);
        }
        let proj = match project::Project::load(dir) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: {}", e);
                return ExitCode::from(1);
            }
        };
        let entry = proj.entry_path();
        if !entry.is_file() {
            eprintln!(
                "error: entry file `{}` not found; set `entry` in Cantle.toml or pass a file",
                proj.manifest.entry
            );
            return ExitCode::from(1);
        }
        entry.display().to_string()
    } else {
        file
    };
    let loaded = if file == "-" {
        let src = match read_source("-") {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read standard input: {}", e);
                return ExitCode::from(2);
            }
        };
        let env = match env_for_cwd() {
            Ok(e) => e,
            Err(msg) => {
                eprintln!("error: {}", msg);
                return ExitCode::from(2);
            }
        };
        ModuleHost::load_source("<stdin>", &cwd, src, env)
    } else {
        let path = PathBuf::from(&file);
        if let Err(e) = std::fs::read_to_string(&path) {
            eprintln!("error: cannot read `{}`: {}", file, e);
            return ExitCode::from(2);
        }
        let env = match env_for_file(&path) {
            Ok(e) => e,
            Err(msg) => {
                eprintln!("error: {}", msg);
                return ExitCode::from(2);
            }
        };
        ModuleHost::load(&path, env)
    };
    let loaded = match loaded {
        Ok(l) => l,
        Err(f) => {
            eprint!("{}", render_load_failure(&f));
            return ExitCode::from(1);
        }
    };
    for w in &loaded.warnings {
        eprintln!("warning: {}", w);
    }
    if !no_check {
        let groups = type_check_loaded(&loaded.host);
        if !groups.is_empty() {
            eprint!("{}", render_module_diagnostics(&groups));
        }
        let errors = type_error_count(&groups);
        if errors > 0 {
            eprintln!(
                "error: type checking found {} in {}; nothing was run",
                plural(errors, "type error"),
                plural(type_error_files(&groups), "file")
            );
            eprintln!("note: fix the errors, or pass `--no-check` to run without type checking");
            return ExitCode::from(1);
        }
    }
    let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, prog_args);
    match interp.run_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(RunError::Runtime(e)) => {
            eprint!("{}", interp.render_error(&e));
            ExitCode::from(e.exit_code())
        }
        Err(RunError::Exit(code)) => ExitCode::from(clamp_exit(code)),
    }
}

// ---------------------------------------------------------------------------
// eval
// ---------------------------------------------------------------------------

fn eval_help() -> &'static str {
    "cantle eval — evaluate a Cantle source fragment and print the value of the last expression\n\n\
USAGE\n    \
    cantle eval \"<source>\"\n\n\
Statements are allowed and `use` lines import modules; the value of the final\n\
expression is printed (nothing is printed when the fragment ends in a statement).\n\
When the source is a whole module with a `main` function, it is run instead.\n\
`print`/`println`/`eprintln` are available without an import. `-` reads the\n\
source from standard input.\n"
}

/// True when the source starts like a module item (so module diagnostics are
/// the useful ones).
fn looks_like_module(src: &str) -> bool {
    const STARTS: &[&str] = &[
        "fn ", "pub ", "struct ", "enum ", "impl ", "test ", "bench ", "const ", "type ", "mod ",
        "use ", "extern ", "actor ", "interface ", "#[",
    ];
    src.lines()
        .map(|l| l.trim_start())
        .any(|l| STARTS.iter().any(|s| l.starts_with(s)))
}

fn cmd_eval(args: &[String]) -> ExitCode {
    let mut source: Option<String> = None;
    for a in args {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{}", eval_help());
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') && s != "-" => {
                eprintln!("error: unknown option `{}` for `cantle eval`", s);
                eprintln!("usage: cantle eval \"<source>\"");
                return ExitCode::from(2);
            }
            _ => {
                if source.is_some() {
                    eprintln!("error: `cantle eval` takes a single source string (quote the source)");
                    return ExitCode::from(2);
                }
                source = Some(a.clone());
            }
        }
    }
    let Some(source) = source else {
        eprintln!("error: `cantle eval` needs a source string");
        eprintln!("usage: cantle eval \"<source>\"");
        return ExitCode::from(2);
    };
    let src = if source == "-" {
        match read_source("-") {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read standard input: {}", e);
                return ExitCode::from(2);
            }
        }
    } else {
        source
    };
    let cwd = cwd();
    let env = match env_for_cwd() {
        Ok(e) => e,
        Err(msg) => {
            eprintln!("error: {}", msg);
            return ExitCode::from(2);
        }
    };
    let masked = cantle_interp::mask_uses(&src);
    let frag = parse_fragment(&masked, "<eval>");
    let full = parse(&src, "<eval>");
    let module_mode = if !frag.has_errors() {
        false
    } else if !full.has_errors() {
        true
    } else {
        looks_like_module(&src)
    };
    if !module_mode {
        if frag.has_errors() {
            eprint!("{}", render_syntax_errors("<eval>", &src, &frag.diagnostics));
            return ExitCode::from(1);
        }
        let loaded = match ModuleHost::load_eval("<eval>", &cwd, src.clone(), env) {
            Ok(l) => l,
            Err(f) => {
                eprint!("{}", render_load_failure(&f));
                return ExitCode::from(1);
            }
        };
        let mut interp = Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new())
            .with_io_prelude();
        return match interp.eval_fragment(&frag.tree) {
            Ok(Some(v)) if !v.is_unit() => {
                outln(&show_eval(&v));
                ExitCode::SUCCESS
            }
            Ok(_) => ExitCode::SUCCESS,
            Err(RunError::Runtime(e)) => {
                eprint!("{}", interp.render_error(&e));
                ExitCode::from(e.exit_code())
            }
            Err(RunError::Exit(code)) => ExitCode::from(clamp_exit(code)),
        };
    }
    if full.has_errors() {
        eprint!("{}", render_syntax_errors("<eval>", &src, &full.diagnostics));
        return ExitCode::from(1);
    }
    let loaded = match ModuleHost::load_eval("<eval>", &cwd, src.clone(), env) {
        Ok(l) => l,
        Err(f) => {
            eprint!("{}", render_load_failure(&f));
            return ExitCode::from(1);
        }
    };
    let has_main = loaded.host.borrow().modules[loaded.entry]
        .prog
        .fns
        .contains_key("main");
    if !has_main {
        eprintln!("error: no `main` function found in `<eval>`");
        return ExitCode::from(1);
    }
    let mut interp =
        Interpreter::with_host(loaded.host.clone(), loaded.entry, Vec::new()).with_io_prelude();
    match interp.run_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(RunError::Runtime(e)) => {
            eprint!("{}", interp.render_error(&e));
            ExitCode::from(e.exit_code())
        }
        Err(RunError::Exit(code)) => ExitCode::from(clamp_exit(code)),
    }
}

// ---------------------------------------------------------------------------
// test
// ---------------------------------------------------------------------------

fn test_help() -> &'static str {
    "cantle test — run `test \"name\" { ... }` blocks\n\n\
USAGE\n    \
    cantle test [--no-check] [file.cnt|dir]\n\n\
Without an argument the `tests/` directory of the current directory is used, or\n\
the package entry when the project has no `tests/` directory. A directory is\n\
searched recursively for `.cnt` files. Each test prints `ok` or `FAILED` with the\n\
failure message, followed by a `N passed, M failed` summary. Tests of modules\n\
imported by a file are prefixed with the module name (`json::parses numbers`).\n\
TYPE CHECKING\n    \
    Every file is type checked (with the modules it imports) before its tests\n    \
    run. A file with type errors is reported as `FAILED (type errors)` and its\n    \
    tests do not run; `--no-check` skips the checker.\n\n\
The exit code is 1 when any test failed or any file could not be loaded.\n"
}

fn collect_cnt_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect_cnt_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("cnt") {
            out.push(p);
        }
    }
}

fn cmd_test(args: &[String]) -> ExitCode {
    let mut target: Option<String> = None;
    let mut no_check = false;
    for a in args {
        match a.as_str() {
            "--no-check" => no_check = true,
            "-h" | "--help" => {
                print!("{}", test_help());
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') => {
                eprintln!("error: unknown option `{}` for `cantle test`", s);
                eprintln!("usage: cantle test [--no-check] [file.cnt|dir]");
                return ExitCode::from(2);
            }
            _ => {
                if target.is_some() {
                    eprintln!("error: `cantle test` takes at most one file or directory");
                    return ExitCode::from(2);
                }
                target = Some(a.clone());
            }
        }
    }
    let cwd = cwd();
    let target = match target {
        Some(t) => t,
        None => {
            if Path::new("tests").is_dir() {
                "tests".to_string()
            } else {
                match project::load_project(&cwd) {
                    Ok(Some(p)) if p.entry_path().is_file() => p.entry_path().display().to_string(),
                    Ok(_) => {
                        eprintln!("error: `cantle test` needs a file or directory (no `tests/` directory and no Cantle.toml entry in the current directory)");
                        eprintln!("usage: cantle test [file.cnt|dir]");
                        return ExitCode::from(2);
                    }
                    Err(e) => {
                        eprintln!("error: {}", e);
                        return ExitCode::from(2);
                    }
                }
            }
        }
    };
    let path = Path::new(&target);
    let mut files: Vec<PathBuf> = Vec::new();
    if path.is_dir() {
        collect_cnt_files(path, &mut files);
        files.sort();
        if files.is_empty() {
            eprintln!("error: no `.cnt` files found in `{}`", target);
            return ExitCode::from(2);
        }
    } else if path.is_file() {
        files.push(path.to_path_buf());
    } else {
        eprintln!("error: cannot read `{}`: no such file or directory", target);
        return ExitCode::from(2);
    }
    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut broken_files = 0usize;
    for f in &files {
        let display = f.display().to_string();
        let env = match env_for_file(f) {
            Ok(e) => e,
            Err(msg) => {
                eprintln!("error: {}", msg);
                eprintln!("test file {} ... FAILED (load error)", display);
                broken_files += 1;
                continue;
            }
        };
        let loaded = match ModuleHost::load(f, env) {
            Ok(l) => l,
            Err(fail) => {
                eprint!("{}", render_load_failure(&fail));
                match &fail {
                    LoadFailure::Parse { .. } => {
                        eprintln!("test file {} ... FAILED (syntax errors)", display)
                    }
                    LoadFailure::Module(_) => {
                        eprintln!("test file {} ... FAILED (load error)", display)
                    }
                }
                broken_files += 1;
                continue;
            }
        };
        for w in &loaded.warnings {
            eprintln!("warning: {}", w);
        }
        if !no_check {
            let groups = type_check_loaded(&loaded.host);
            if !groups.is_empty() {
                eprint!("{}", render_module_diagnostics(&groups));
            }
            if type_error_count(&groups) > 0 {
                eprintln!("test file {} ... FAILED (type errors)", display);
                broken_files += 1;
                continue;
            }
        }
        let outcomes = ModuleHost::run_all_tests(&loaded.host);
        for o in outcomes {
            match &o.failure {
                None => {
                    passed += 1;
                    outln(&format!("test {} ... ok", o.name));
                }
                Some(msg) => {
                    failed += 1;
                    outln(&format!("test {} ... FAILED", o.name));
                    for line in msg.lines() {
                        outln(&format!("    {}", line));
                    }
                }
            }
        }
    }
    outln("");
    outln(&format!("{} passed, {} failed", passed, failed));
    if broken_files > 0 {
        eprintln!("{} file(s) failed to load or type check", broken_files);
    }
    if failed > 0 || broken_files > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

// ---------------------------------------------------------------------------
// new / init
// ---------------------------------------------------------------------------

fn usage_err(msg: &str, usage: &str) -> ExitCode {
    eprintln!("error: {}", msg);
    eprintln!("usage: {}", usage);
    ExitCode::from(2)
}

fn cmd_new(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle new — create a new Cantle project\n\nUSAGE\n    cantle new <name>\n\nCreates `<name>/` with Cantle.toml, src/main.cnt and tests/main_test.cnt.\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle new`", bad), "cantle new <name>");
    }
    if args.len() != 1 {
        return usage_err("`cantle new` needs a package name", "cantle new <name>");
    }
    let name = &args[0];
    if !project::valid_package_name(name) {
        eprintln!(
            "error: invalid package name `{}` (use lowercase letters, digits and `_`, starting with a letter)",
            name
        );
        return ExitCode::from(2);
    }
    let dir = cwd().join(name);
    if dir.exists() {
        eprintln!("error: `{}` already exists", dir.display());
        return ExitCode::from(1);
    }
    if let Err(e) = create_project(&dir, name, &format!("The {} package", name), true) {
        eprintln!("error: {}", e);
        return ExitCode::from(1);
    }
    println!("Created package `{}` in ./{}", name, name);
    println!("  Cantle.toml");
    println!("  src/main.cnt");
    println!("  tests/main_test.cnt");
    println!();
    println!("Next steps:");
    println!("  cd {}", name);
    println!("  cantle run");
    println!("  cantle test");
    ExitCode::SUCCESS
}

fn create_project(dir: &Path, name: &str, description: &str, with_tests: bool) -> Result<(), String> {
    std::fs::create_dir_all(dir.join("src"))
        .map_err(|e| format!("cannot create `{}`: {}", dir.join("src").display(), e))?;
    let manifest_path = dir.join(project::MANIFEST_FILE);
    if !manifest_path.exists() {
        std::fs::write(&manifest_path, pkg::new_manifest(name, description))
            .map_err(|e| format!("cannot write `{}`: {}", manifest_path.display(), e))?;
    }
    let main_path = dir.join("src").join("main.cnt");
    if !main_path.exists() {
        std::fs::write(&main_path, pkg::new_main_source(name))
            .map_err(|e| format!("cannot write `{}`: {}", main_path.display(), e))?;
    }
    if with_tests {
        std::fs::create_dir_all(dir.join("tests"))
            .map_err(|e| format!("cannot create `{}`: {}", dir.join("tests").display(), e))?;
        let test_path = dir.join("tests").join("main_test.cnt");
        if !test_path.exists() {
            std::fs::write(&test_path, pkg::new_test_source(name))
                .map_err(|e| format!("cannot write `{}`: {}", test_path.display(), e))?;
        }
    }
    Ok(())
}

fn cmd_init(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle init — add Cantle.toml to an existing directory\n\nUSAGE\n    cantle init [dir]\n\nUses the directory name as the package name and creates src/main.cnt when\nit is missing.\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle init`", bad), "cantle init [dir]");
    }
    if args.len() > 1 {
        return usage_err("`cantle init` takes at most one directory", "cantle init [dir]");
    }
    let dir = match args.first() {
        Some(d) => cwd().join(d),
        None => cwd(),
    };
    if !dir.is_dir() {
        eprintln!("error: `{}` is not a directory", dir.display());
        return ExitCode::from(1);
    }
    if dir.join(project::MANIFEST_FILE).exists() {
        eprintln!(
            "error: `{}` already contains a {}",
            dir.display(),
            project::MANIFEST_FILE
        );
        return ExitCode::from(1);
    }
    let raw = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("package")
        .to_lowercase();
    let mut name: String = raw
        .chars()
        .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' { c } else { '_' })
        .collect();
    if !name.chars().next().map(|c| c.is_ascii_lowercase()).unwrap_or(false) {
        name = format!("pkg_{}", name);
    }
    let desc = format!("The {} package", name);
    match create_project(&dir, &name, &desc, false) {
        Ok(()) => {
            println!("Initialized package `{}` in {}", name, dir.display());
            println!("  Cantle.toml");
            println!("  src/main.cnt");
            println!();
            println!("Next steps:");
            println!("  cantle run");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(1)
        }
    }
}

// ---------------------------------------------------------------------------
// add / remove / install / update
// ---------------------------------------------------------------------------

fn print_outcome(o: &pkg::InstallOutcome) {
    match &o.path {
        Some(p) => println!(
            "  {:<9} {} {} ({}, path: {})",
            o.status, o.name, o.version, o.source, p
        ),
        None => {
            let short = o
                .checksum
                .strip_prefix("sha256:")
                .map(|h| h.chars().take(12).collect::<String>())
                .unwrap_or_default();
            if short.is_empty() {
                println!("  {:<9} {} {} ({})", o.status, o.name, o.version, o.source);
            } else {
                println!(
                    "  {:<9} {} {} ({}, sha256:{})",
                    o.status, o.name, o.version, o.source, short
                );
            }
        }
    }
}

fn cmd_add(args: &[String], registry: Option<&str>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle add — add a dependency and install it\n\nUSAGE\n    cantle add <name>[@<version>]\n\nWithout a version the newest registry version is used as `^<version>`.\nExamples:\n    cantle add json\n    cantle add json@^1.0.0\n    cantle add text@1.2.0\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle add`", bad), "cantle add <name>[@<version>]");
    }
    if args.len() != 1 {
        return usage_err("`cantle add` needs a package name", "cantle add <name>[@<version>]");
    }
    let root = match project_root_or_error() {
        Ok(r) => r,
        Err(c) => return c,
    };
    let (name, requested) = match args[0].split_once('@') {
        Some((n, v)) => (n.to_string(), Some(v.to_string())),
        None => (args[0].clone(), None),
    };
    if !project::valid_package_name(&name) {
        eprintln!(
            "error: invalid package name `{}` (use lowercase letters, digits and `_`, starting with a letter)",
            name
        );
        return ExitCode::from(2);
    }
    let reg = pkg::resolve_registry(registry);
    let index = match pkg::Index::load(&reg) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    let req = match requested {
        Some(r) => r,
        None => match index.latest(&name) {
            Some(e) => format!("^{}", e.version),
            None => {
                eprintln!(
                    "error: package `{}` was not found in the registry `{}`",
                    name,
                    reg.describe()
                );
                return ExitCode::from(1);
            }
        },
    };
    if index.find(&name, &req).is_none() {
        if index.versions(&name).is_empty() {
            eprintln!(
                "error: package `{}` was not found in the registry `{}`",
                name,
                reg.describe()
            );
        } else {
            eprintln!(
                "error: no version of `{}` matches `{}` in the registry `{}` (available: {})",
                name,
                req,
                reg.describe(),
                index
                    .versions(&name)
                    .iter()
                    .map(|e| e.version.clone())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        return ExitCode::from(1);
    }
    if let Err(e) = pkg::add_dependency(&root, &name, DepSpec::Registry(req.clone())) {
        eprintln!("error: {}", e);
        return ExitCode::from(1);
    }
    println!("Added `{}` {} to Cantle.toml", name, req);
    let mut proj = match Project::load(&root) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    match pkg::install(&mut proj, &reg, Some(&name), false) {
        Ok(outcomes) => {
            for o in &outcomes {
                print_outcome(o);
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: added `{}` to Cantle.toml but installation failed: {}", name, e);
            ExitCode::from(1)
        }
    }
}

fn cmd_remove(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle remove — remove a dependency\n\nUSAGE\n    cantle remove <name>\n\nRemoves the dependency from Cantle.toml and Cantle.lock. Cached packages stay\nin the package cache.\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle remove`", bad), "cantle remove <name>");
    }
    if args.len() != 1 {
        return usage_err("`cantle remove` needs a package name", "cantle remove <name>");
    }
    let root = match project_root_or_error() {
        Ok(r) => r,
        Err(c) => return c,
    };
    match pkg::remove_dependency(&root, &args[0]) {
        Ok(true) => {
            println!("Removed `{}` from Cantle.toml and Cantle.lock", args[0]);
            ExitCode::SUCCESS
        }
        Ok(false) => {
            eprintln!("error: `{}` is not a dependency of this project", args[0]);
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(1)
        }
    }
}

fn cmd_install(args: &[String], registry: Option<&str>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle install — install the dependencies listed in Cantle.toml\n\nUSAGE\n    cantle install\n\nRegistry packages are downloaded into $CANTLE_HOME/packages/<name>/<version>\n(default ~/.cantle) and verified against the checksum in the registry index.\nResolved versions are written to Cantle.lock.\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle install`", bad), "cantle install");
    }
    if !args.is_empty() {
        return usage_err("`cantle install` takes no arguments", "cantle install");
    }
    let root = match project_root_or_error() {
        Ok(r) => r,
        Err(c) => return c,
    };
    let mut proj = match Project::load(&root) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    let reg = pkg::resolve_registry(registry);
    match pkg::install(&mut proj, &reg, None, false) {
        Ok(outcomes) => {
            if outcomes.is_empty() {
                println!("No dependencies to install");
            } else {
                for o in &outcomes {
                    print_outcome(o);
                }
                println!("Wrote {}", proj.lock_path().display());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(1)
        }
    }
}

fn cmd_update(args: &[String], registry: Option<&str>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle update — update dependencies to the newest matching versions\n\nUSAGE\n    cantle update [name]\n\nRe-resolves registry dependencies against the registry index (ignoring the\nversions recorded in Cantle.lock), installs the new versions and rewrites\nCantle.lock. Path dependencies are always re-linked.\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle update`", bad), "cantle update [name]");
    }
    if args.len() > 1 {
        return usage_err("`cantle update` takes at most one package name", "cantle update [name]");
    }
    let root = match project_root_or_error() {
        Ok(r) => r,
        Err(c) => return c,
    };
    let mut proj = match Project::load(&root) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    let reg = pkg::resolve_registry(registry);
    let only = args.first().map(|s| s.as_str());
    let before = proj.lock.clone();
    match pkg::install(&mut proj, &reg, only, true) {
        Ok(outcomes) => {
            if outcomes.is_empty() {
                println!("No dependencies to update");
            } else {
                for o in &outcomes {
                    let prev = before.as_ref().and_then(|l| l.get(&o.name)).map(|p| p.version.clone());
                    match prev {
                        Some(v) if v != o.version => {
                            println!("  updated   {} {} -> {}", o.name, v, o.version)
                        }
                        _ => print_outcome(o),
                    }
                }
                println!("Wrote {}", proj.lock_path().display());
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(1)
        }
    }
}

// ---------------------------------------------------------------------------
// list / search / info / publish
// ---------------------------------------------------------------------------

fn cmd_list(args: &[String], json: bool) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle list — list the project's dependencies\n\nUSAGE\n    cantle list [--json]\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle list`", bad), "cantle list");
    }
    let root = match project_root_or_error() {
        Ok(r) => r,
        Err(c) => return c,
    };
    let proj = match Project::load(&root) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    if json {
        let mut items = Vec::new();
        for (name, spec) in &proj.manifest.dependencies {
            let locked = proj.lock.as_ref().and_then(|l| l.get(name));
            let (source, version, installed) = match spec {
                DepSpec::Path(rel) => {
                    let dir = project::normalize_path(&root.join(rel));
                    (
                        "path".to_string(),
                        locked.map(|p| p.version.clone()).unwrap_or_default(),
                        dir.join(project::MANIFEST_FILE).is_file(),
                    )
                }
                DepSpec::Registry(_) => {
                    let v = locked.map(|p| p.version.clone()).unwrap_or_default();
                    let installed = !v.is_empty()
                        && project::package_cache_dir(name, &v)
                            .join(project::MANIFEST_FILE)
                            .is_file();
                    ("registry".to_string(), v, installed)
                }
            };
            items.push(json::Json::Obj(vec![
                ("name".into(), json::Json::Str(name.clone())),
                ("requirement".into(), json::Json::Str(spec.describe())),
                ("locked".into(), json::Json::Str(version)),
                ("source".into(), json::Json::Str(source)),
                ("installed".into(), json::Json::Bool(installed)),
            ]));
        }
        let doc = json::Json::Obj(vec![
            ("package".into(), json::Json::Str(proj.manifest.name.clone())),
            ("version".into(), json::Json::Str(proj.manifest.version.clone())),
            ("dependencies".into(), json::Json::Arr(items)),
        ]);
        println!("{}", doc.render());
        return ExitCode::SUCCESS;
    }
    if proj.manifest.dependencies.is_empty() {
        println!("No dependencies in {}", project::MANIFEST_FILE);
        return ExitCode::SUCCESS;
    }
    println!(
        "dependencies of `{}` {}:",
        proj.manifest.name, proj.manifest.version
    );
    for (name, spec) in &proj.manifest.dependencies {
        let locked = proj.lock.as_ref().and_then(|l| l.get(name));
        match spec {
            DepSpec::Path(rel) => {
                let dir = project::normalize_path(&root.join(rel));
                let ok = dir.join(project::MANIFEST_FILE).is_file();
                println!(
                    "  {:<10} {:<14} {} (path: {})",
                    name,
                    format!("path:{}", rel),
                    locked.map(|p| p.version.clone()).unwrap_or_else(|| "-".into()),
                    if ok { "linked" } else { "missing" }
                );
            }
            DepSpec::Registry(req) => {
                let v = locked.map(|p| p.version.clone());
                let installed = v
                    .as_ref()
                    .map(|v| {
                        project::package_cache_dir(name, v)
                            .join(project::MANIFEST_FILE)
                            .is_file()
                    })
                    .unwrap_or(false);
                println!(
                    "  {:<10} {:<14} {} ({})",
                    name,
                    req,
                    v.as_deref().unwrap_or("-"),
                    if v.is_none() {
                        "not locked"
                    } else if installed {
                        "installed"
                    } else {
                        "not installed"
                    }
                );
            }
        }
    }
    ExitCode::SUCCESS
}

fn cmd_search(args: &[String], json: bool, registry: Option<&str>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle search — search the package registry\n\nUSAGE\n    cantle search [query]\n\nMatches package names, descriptions and tags (case-insensitive).\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle search`", bad), "cantle search [query]");
    }
    if args.len() > 1 {
        return usage_err("`cantle search` takes at most one query", "cantle search [query]");
    }
    let query = args.first().map(|s| s.as_str()).unwrap_or("");
    let reg = pkg::resolve_registry(registry);
    let index = match pkg::Index::load(&reg) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    let results = pkg::search(&index, query);
    if json {
        let items = results
            .iter()
            .map(|e| {
                json::Json::Obj(vec![
                    ("name".into(), json::Json::Str(e.name.clone())),
                    ("version".into(), json::Json::Str(e.version.clone())),
                    ("description".into(), json::Json::Str(e.description.clone())),
                    (
                        "tags".into(),
                        json::Json::Arr(e.tags.iter().map(|t| json::Json::Str(t.clone())).collect()),
                    ),
                ])
            })
            .collect();
        let doc = json::Json::Obj(vec![
            ("registry".into(), json::Json::Str(reg.describe())),
            ("query".into(), json::Json::Str(query.to_string())),
            ("packages".into(), json::Json::Arr(items)),
        ]);
        println!("{}", doc.render());
        return ExitCode::SUCCESS;
    }
    if results.is_empty() {
        println!("No packages match `{}` in {}", query, reg.describe());
        return ExitCode::SUCCESS;
    }
    println!("{:<12} {:<8} {}", "NAME", "VERSION", "DESCRIPTION");
    for e in &results {
        println!("{:<12} {:<8} {}", e.name, e.version, e.description);
    }
    ExitCode::SUCCESS
}

fn cmd_info(args: &[String], json: bool, registry: Option<&str>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle info — show registry information about a package\n\nUSAGE\n    cantle info <name>\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle info`", bad), "cantle info <name>");
    }
    if args.len() != 1 {
        return usage_err("`cantle info` needs a package name", "cantle info <name>");
    }
    let name = &args[0];
    let reg = pkg::resolve_registry(registry);
    let index = match pkg::Index::load(&reg) {
        Ok(i) => i,
        Err(e) => {
            eprintln!("error: {}", e);
            return ExitCode::from(1);
        }
    };
    let versions = index.versions(name);
    if versions.is_empty() {
        eprintln!(
            "error: package `{}` was not found in the registry `{}`",
            name,
            reg.describe()
        );
        return ExitCode::from(1);
    }
    let latest = versions[0].clone();
    // Project status, when run inside a project that depends on the package.
    let status = project::find_project_root(&cwd())
        .and_then(|root| Project::load(&root).ok())
        .and_then(|p| {
            p.manifest.dependencies.get(name).cloned().map(|spec| {
                let locked = p.lock.as_ref().and_then(|l| l.get(name)).cloned();
                (spec, locked)
            })
        });
    if json {
        let doc = json::Json::Obj(vec![
            ("name".into(), json::Json::Str(latest.name.clone())),
            ("description".into(), json::Json::Str(latest.description.clone())),
            (
                "tags".into(),
                json::Json::Arr(latest.tags.iter().map(|t| json::Json::Str(t.clone())).collect()),
            ),
            ("latest".into(), json::Json::Str(latest.version.clone())),
            (
                "versions".into(),
                json::Json::Arr(versions.iter().map(|v| json::Json::Str(v.version.clone())).collect()),
            ),
            ("registry".into(), json::Json::Str(reg.describe())),
            ("checksum".into(), json::Json::Str(latest.checksum.clone())),
            (
                "files".into(),
                json::Json::Arr(latest.files.iter().map(|f| json::Json::Str(f.clone())).collect()),
            ),
        ]);
        println!("{}", doc.render());
        return ExitCode::SUCCESS;
    }
    println!("{} {}", latest.name, latest.version);
    if !latest.description.is_empty() {
        println!("  {}", latest.description);
    }
    if !latest.tags.is_empty() {
        println!("  tags: {}", latest.tags.join(", "));
    }
    println!(
        "  versions: {}",
        versions
            .iter()
            .map(|v| v.version.clone())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!("  registry: {}", reg.describe());
    if !latest.checksum.is_empty() {
        println!("  checksum: {}", latest.checksum);
    }
    if let Some((spec, locked)) = status {
        match (&spec, &locked) {
            (DepSpec::Path(rel), _) => println!("  this project: path dependency `{}`", rel),
            (DepSpec::Registry(req), Some(l)) => {
                let installed = project::package_cache_dir(name, &l.version)
                    .join(project::MANIFEST_FILE)
                    .is_file();
                println!(
                    "  this project: requires `{}`, locked to {} ({})",
                    req,
                    l.version,
                    if installed { "installed" } else { "not installed" }
                );
            }
            (DepSpec::Registry(req), None) => {
                println!("  this project: requires `{}` (not locked; run `cantle install`)", req)
            }
        }
    }
    ExitCode::SUCCESS
}

fn cmd_publish(args: &[String], registry: Option<&str>) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle publish — validate a package and register it in the registry index\n\nUSAGE\n    cantle publish [dir]\n\nChecks Cantle.toml, the entry file and the file list, computes the package\nchecksum and updates `index.json` when the package lives inside a local registry\ndirectory. For a remote registry the index entry is printed so it can be added\nto the repository's `packages/index.json`.\n");
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        return usage_err(&format!("unknown option `{}` for `cantle publish`", bad), "cantle publish [dir]");
    }
    if args.len() > 1 {
        return usage_err("`cantle publish` takes at most one directory", "cantle publish [dir]");
    }
    let dir = match args.first() {
        Some(d) => cwd().join(d),
        None => cwd(),
    };
    let reg = pkg::resolve_registry(registry);
    match pkg::publish(&dir, &reg) {
        Ok(outcome) => {
            let e = &outcome.entry;
            match &outcome.index_path {
                Some(index_path) => {
                    println!("Published {} {} to the registry `{}`", e.name, e.version, outcome.registry);
                    println!("  checksum: {}", e.checksum);
                    println!("  files: {}", e.files.len());
                    println!("  updated: {}", index_path.display());
                }
                None => {
                    println!("Package {} {} is ready for the registry `{}`", e.name, e.version, outcome.registry);
                    println!("  checksum: {}", e.checksum);
                    println!("  files: {}", e.files.len());
                    println!();
                    println!("Copy the package directory to `packages/{}` and add this entry to `packages/index.json`:", e.name);
                    println!("{}", e.to_json().render());
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {}", e);
            ExitCode::from(1)
        }
    }
}

// Keep the `Lock` and `Manifest` imports used by helper functions above even
// when the code paths that touch them change.
#[allow(dead_code)]
fn _type_anchors(_: Option<Lock>, _: Option<Manifest>) {}
