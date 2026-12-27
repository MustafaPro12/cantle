//! `cantle repl` — an interactive read-eval-print loop.
//!
//! The REPL evaluates Cantle statements in a persistent scope: `let` and
//! `var` bindings, `fn`/`struct`/`enum`/`impl`/`const` definitions and `use`
//! imports stay available for the following lines. Bracket-balanced
//! multi-line input is accepted, and a few `:` commands control the session
//! (`:help`, `:load`, `:env`, `:clear`, `:quit`).

use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cantle_interp::{mask_uses, Interpreter, ModuleEnv, ModuleHost, RunError};
use cantle_parser::{parse, parse_fragment};

use crate::{render_load_failure, render_syntax_errors, show_eval, VERSION};

const REPL_HELP: &str = "\
REPL commands
    :help             Show this help
    :load <file>      Import a Cantle file (relative to the current directory)
    :env              Show the working directory, project and imports
    :clear            Reset the session (bindings and imports)
    :quit, :exit      Leave the REPL

Anything else is evaluated as Cantle code: statements run in order and the
value of the last expression is printed. `let`/`var` bindings, `fn`, `struct`,
`enum`, `impl`, `const` definitions and `use` imports stay available for the
following lines. Brackets may span several lines.
";

/// Entry point for `cantle repl [--help]`.
pub fn cmd_repl(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "-h" || a == "--help") {
        print!("cantle repl — interactive Cantle session\n\nUSAGE\n    cantle repl\n\n{}", REPL_HELP);
        return ExitCode::SUCCESS;
    }
    if let Some(bad) = args.iter().find(|a| a.starts_with('-')) {
        eprintln!("error: unknown option `{}` for `cantle repl`", bad);
        eprintln!("usage: cantle repl");
        return ExitCode::from(2);
    }
    let cwd = match std::env::current_dir() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: cannot determine the current directory: {}", e);
            return ExitCode::from(2);
        }
    };
    // The REPL always starts. When the current project cannot be loaded (a
    // broken manifest or a dependency that is not installed yet) the session
    // falls back to the standard library and says why, so `cantle install`
    // can fix it without leaving the prompt.
    let env = match crate::project::load_project(&cwd) {
        Ok(Some(p)) => match p.module_env() {
            Ok(e) => e,
            Err(msg) => {
                eprintln!("warning: {}", msg);
                eprintln!("warning: project modules are unavailable in this session");
                ModuleEnv::empty()
            }
        },
        Ok(None) => ModuleEnv::empty(),
        Err(msg) => {
            eprintln!("warning: {}", msg);
            eprintln!("warning: project modules are unavailable in this session");
            ModuleEnv::empty()
        }
    };
    let code = repl_loop(env, cwd);
    ExitCode::from(code)
}

struct Session {
    host: std::rc::Rc<std::cell::RefCell<ModuleHost>>,
    entry: usize,
    interp: Interpreter,
    /// Everything typed in this session so far (statements and items). Syntax
    /// trees of later chunks are parsed at their offset in this text, so
    /// runtime errors always point at the line that was typed.
    source: String,
}

impl Session {
    fn new(cwd: &Path, env: ModuleEnv) -> Result<Session, cantle_interp::LoadFailure> {
        let loaded = ModuleHost::load_eval("<repl>", cwd, String::new(), env)?;
        let host = loaded.host.clone();
        let interp = Interpreter::with_host(host.clone(), loaded.entry, Vec::new()).with_io_prelude();
        Ok(Session {
            host,
            entry: loaded.entry,
            interp,
            source: String::new(),
        })
    }
}

fn repl_loop(env: ModuleEnv, cwd: PathBuf) -> u8 {
    let mut session = match Session::new(&cwd, env.clone()) {
        Ok(s) => s,
        Err(f) => {
            eprint!("{}", render_load_failure(&f));
            return 1;
        }
    };
    let stdin = std::io::stdin();
    let tty = stdin.is_terminal();
    if tty {
        println!(
            "Cantle {} REPL — type :help for commands, :quit to exit",
            VERSION
        );
    }
    let mut buffer = String::new();
    loop {
        if tty {
            print!("{}", if buffer.is_empty() { "cantle> " } else { "  ...> " });
            let _ = std::io::stdout().flush();
        }
        let mut line = String::new();
        let n = match stdin.lock().read_line(&mut line) {
            Ok(n) => n,
            Err(e) => {
                eprintln!("error: cannot read input: {}", e);
                return 1;
            }
        };
        if n == 0 {
            if !buffer.trim().is_empty() {
                let chunk = std::mem::take(&mut buffer);
                match run_chunk(&chunk, &mut session, &cwd) {
                    Outcome::Continue => {}
                    Outcome::Exit(code) => return code,
                }
            }
            if tty {
                println!();
            }
            return 0;
        }
        if buffer.is_empty() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Some(code) = handle_command(t, &mut session, &cwd, &env) {
                match code {
                    Outcome::Continue => {
                        // Commands are not Cantle code, but they still occupy a
                        // line: keep one blank line so later diagnostics report
                        // the line number the user sees on screen.
                        session.source.push('\n');
                        continue;
                    }
                    Outcome::Exit(c) => return c,
                }
            }
        }
        buffer.push_str(&line);
        if is_complete(&buffer) {
            let chunk = std::mem::take(&mut buffer);
            match run_chunk(&chunk, &mut session, &cwd) {
                Outcome::Continue => {}
                Outcome::Exit(code) => return code,
            }
        }
    }
}

enum Outcome {
    Continue,
    Exit(u8),
}

/// Handles a `:` command line; returns `None` when the line is not a command.
fn handle_command(line: &str, session: &mut Session, cwd: &Path, env: &ModuleEnv) -> Option<Outcome> {
    if !line.starts_with(':') {
        return None;
    }
    let (cmd, rest) = match line.find(char::is_whitespace) {
        Some(i) => (&line[..i], line[i..].trim()),
        None => (line, ""),
    };
    match cmd {
        ":quit" | ":exit" | ":q" => Some(Outcome::Exit(0)),
        ":help" | ":h" | ":?" => {
            print!("{}", REPL_HELP);
            Some(Outcome::Continue)
        }
        ":env" => {
            println!("cwd: {}", cwd.display());
            match &env.project_root {
                Some(root) => println!(
                    "project: {} (package `{}`)",
                    root.join("Cantle.toml").display(),
                    env.package_name.as_deref().unwrap_or("?")
                ),
                None => println!("project: none (no Cantle.toml found)"),
            }
            let mut imports: Vec<String> = session
                .host
                .borrow()
                .modules[session.entry]
                .imports
                .keys()
                .cloned()
                .collect();
            imports.sort();
            if imports.is_empty() {
                println!("imports: none");
            } else {
                println!("imports: {}", imports.join(", "));
            }
            println!("modules loaded: {}", session.host.borrow().modules.len());
            Some(Outcome::Continue)
        }
        ":clear" => match Session::new(cwd, env.clone()) {
            Ok(s) => {
                *session = s;
                println!("session cleared");
                Some(Outcome::Continue)
            }
            Err(f) => {
                eprint!("{}", render_load_failure(&f));
                Some(Outcome::Continue)
            }
        },
        ":load" => {
            if rest.is_empty() {
                eprintln!("error: `:load` needs a file path (usage: :load path/to/file.cnt)");
                return Some(Outcome::Continue);
            }
            match load_file(session, cwd, rest) {
                Ok(name) => println!("loaded `{}` as `{}`", rest, name),
                Err(msg) => eprintln!("error: {}", msg),
            }
            Some(Outcome::Continue)
        }
        other => {
            eprintln!("error: unknown REPL command `{}` (try :help)", other);
            Some(Outcome::Continue)
        }
    }
}

fn load_file(session: &mut Session, cwd: &Path, path: &str) -> Result<String, String> {
    let p = Path::new(path);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    };
    if !abs.is_file() {
        return Err(format!("cannot read `{}`: no such file", path));
    }
    let rel = if p.is_absolute() {
        match abs.strip_prefix(cwd) {
            Ok(r) => r.to_path_buf(),
            Err(_) => {
                return Err(format!(
                    "`{}` is outside the working directory; use a path relative to it",
                    path
                ))
            }
        }
    } else {
        p.to_path_buf()
    };
    let mut rel_str = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    if let Some(stripped) = rel_str.strip_suffix(".cnt") {
        rel_str = stripped.to_string();
    }
    let line = format!("use ./{}", rel_str);
    session
        .host
        .borrow_mut()
        .repl_add_use(session.entry, &line)
        .map_err(|f| render_load_failure(&f))?;
    let stem = rel
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("module")
        .to_string();
    Ok(stem)
}

/// Keywords that start a module item rather than a statement.
fn starts_with_item(trimmed: &str) -> bool {
    const STARTS: &[&str] = &[
        "fn ", "pub ", "struct ", "enum ", "impl ", "const ", "test ", "bench ", "type ", "mod ",
        "extern ", "actor ", "interface ", "#[",
    ];
    STARTS.iter().any(|s| trimmed.starts_with(s))
}

/// Prepares the session source for a new chunk: returns the full source with
/// the chunk appended (starting on a fresh line) and the same text with the
/// previous content blanked out, ready to be parsed so that spans point into
/// the full source.
fn place_chunk(session_source: &str, chunk_text: &str) -> (String, String) {
    let mut full = session_source.to_string();
    if !full.is_empty() && !full.ends_with('\n') {
        full.push('\n');
    }
    let prefix: String = full
        .chars()
        .map(|c| if c == '\n' { '\n' } else { ' ' })
        .collect();
    full.push_str(chunk_text);
    (full, format!("{}{}", prefix, chunk_text))
}

fn run_chunk(chunk: &str, session: &mut Session, _cwd: &Path) -> Outcome {
    let trimmed = chunk.trim();
    if trimmed.is_empty() {
        return Outcome::Continue;
    }
    if trimmed.starts_with("use ") || trimmed.starts_with("pub use ") {
        // One `use` item per line.
        for line in trimmed.lines() {
            let l = line.trim();
            if l.is_empty() {
                continue;
            }
            if let Err(f) = session.host.borrow_mut().repl_add_use(session.entry, l) {
                eprint!("{}", render_load_failure(&f));
            }
        }
        return Outcome::Continue;
    }
    if starts_with_item(trimmed) {
        let (full, padded) = place_chunk(&session.source, chunk);
        let tree = parse(&padded, "<repl>");
        if tree.has_errors() {
            // Render against the accumulated session text so the diagnostic
            // points at the line number the user typed it on.
            eprint!("{}", render_syntax_errors("<repl>", &full, &tree.diagnostics));
            return Outcome::Continue;
        }
        let added = session
            .host
            .borrow_mut()
            .repl_add_items(session.entry, full.clone(), &tree.tree);
        match added {
            Ok(()) => {
                session.source = full;
                session.interp.repl_reload_program();
            }
            Err(f) => eprint!("{}", render_load_failure(&f)),
        }
        return Outcome::Continue;
    }
    let masked = mask_uses(chunk);
    let (full, padded) = place_chunk(&session.source, &masked);
    let frag = parse_fragment(&padded, "<repl>");
    if frag.has_errors() {
        eprint!("{}", render_syntax_errors("<repl>", &full, &frag.diagnostics));
        return Outcome::Continue;
    }
    session.source = full.clone();
    match session.interp.eval_repl(&frag.tree, &full) {
        Ok(Some(v)) if !v.is_unit() => {
            println!("{}", show_eval(&v));
            Outcome::Continue
        }
        Ok(_) => Outcome::Continue,
        Err(RunError::Runtime(e)) => {
            eprint!("{}", session.interp.render_error(&e));
            Outcome::Continue
        }
        Err(RunError::Exit(code)) => Outcome::Exit(clamp_exit(code)),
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

/// Heuristic completeness check: all brackets closed, no open string.
fn is_complete(src: &str) -> bool {
    let mut stack: Vec<char> = Vec::new();
    let mut in_str: Option<char> = None;
    let mut escaped = false;
    let bytes: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    while i < bytes.len() {
        let c = bytes[i];
        if let Some(q) = in_str {
            if escaped {
                escaped = false;
            } else if c == '\\' && q == '"' {
                escaped = true;
            } else if c == q {
                in_str = None;
            }
            i += 1;
            continue;
        }
        match c {
            '"' => in_str = Some('"'),
            '\'' => in_str = Some('\''),
            '/' if i + 1 < bytes.len() && bytes[i + 1] == '/' => {
                // Line comment: skip to the end of the line.
                while i < bytes.len() && bytes[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            '(' | '[' | '{' => stack.push(c),
            ')' => {
                if stack.last() == Some(&'(') {
                    stack.pop();
                }
            }
            ']' => {
                if stack.last() == Some(&'[') {
                    stack.pop();
                }
            }
            '}' => {
                if stack.last() == Some(&'{') {
                    stack.pop();
                }
            }
            _ => {}
        }
        i += 1;
    }
    in_str.is_none() && stack.is_empty()
}

#[cfg(test)]
mod tests {
    use super::is_complete;

    #[test]
    fn completeness_tracks_brackets_and_strings() {
        assert!(is_complete("let x = 1"));
        assert!(!is_complete("fn f() {"));
        assert!(is_complete("fn f() {\n  let x = 1\n}"));
        assert!(!is_complete("let s = \"abc"));
        assert!(is_complete("let s = \"abc\" // }"));
        assert!(!is_complete("let xs = [1, 2,"));
    }
}
