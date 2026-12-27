//! `cantle` komut satırı aracı — Cantle 0.1 derleyici iskeleti.
//!
//! Komutlar: `lex`, `parse`, `check`, `help`/`--help`, `version`/`--version`.
//! 0.1 iskeleti yalnızca sözlük çözümleme ve sözdizimi denetimi yapar; anlam
//! çözümlemesi, tür denetimi ve kod üretimi henüz yoktur.

use std::io::{Read, Write};
use std::process::ExitCode;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use cantle_diag::{json_string, Diagnostic, LineIndex, Renderer};
use cantle_interp::{show, show_nested, Interpreter, Program, RunError, Value};
use cantle_lexer::lex;
use cantle_parser::{parse, parse_fragment, Node, NodeKind};
use cantle_diag::Span;

const SURUM: &str = env!("CARGO_PKG_VERSION");

/// Runs an interpreter command (`run`, `eval`, `test`) on a worker thread
/// with a large stack. A tree-walking interpreter uses the host stack for
/// every Cantle call and a debug build needs tens of kilobytes per call, so
/// the large stack lets deeply recursive Cantle programs reach the
/// interpreter's own call-depth limit and report a clean runtime error
/// instead of aborting the process with a stack overflow.
/// Prints one line to standard output, ignoring a closed pipe (`cantle ... |
/// head`). `println!` would panic in that case.
fn outln(line: &str) {
    let stdout = std::io::stdout();
    let mut h = stdout.lock();
    let _ = h.write_all(line.as_bytes());
    let _ = h.write_all(b"\n");
}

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

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprint!("{}", yardim_metni());
        return ExitCode::from(2);
    }
    match args[0].as_str() {
        "run" | "eval" | "test" => {
            let cmd = args[0].clone();
            return with_big_stack(move || match cmd.as_str() {
                "run" => cmd_run(&args[1..]),
                "eval" => cmd_eval(&args[1..]),
                _ => cmd_test(&args[1..]),
            });
        }
        _ => {}
    }
    if args
        .iter()
        .any(|a| a == "-h" || a == "--help" || a == "help" || a == "yardım")
    {
        print!("{}", yardim_metni());
        return ExitCode::SUCCESS;
    }
    if args
        .iter()
        .any(|a| a == "-V" || a == "--version" || a == "version" || a == "sürüm")
    {
        println!("{}", surum_satiri());
        return ExitCode::SUCCESS;
    }
    let mut json = false;
    let mut positional: Vec<String> = Vec::new();
    for a in &args {
        match a.as_str() {
            "--json" => json = true,
            "-" => positional.push(a.clone()),
            s if s.starts_with('-') => {
                eprintln!("hata: bilinmeyen seçenek `{}`", s);
                eprintln!("kullanım için `cantle --help` yazın");
                return ExitCode::from(2);
            }
            _ => positional.push(a.clone()),
        }
    }
    if positional.is_empty() {
        eprintln!("hata: komut bekleniyordu (lex, parse veya check)");
        eprintln!("kullanım için `cantle --help` yazın");
        return ExitCode::from(2);
    }
    let cmd = positional[0].as_str();
    match cmd {
        "lex" | "parse" | "check" => {
            if positional.len() < 2 {
                eprintln!("hata: `cantle {}` için bir dosya yolu gerekli", cmd);
                eprintln!("kullanım için `cantle --help` yazın");
                return ExitCode::from(2);
            }
            if positional.len() > 2 {
                eprintln!("hata: `cantle {}` tek seferde tek dosya alır", cmd);
                return ExitCode::from(2);
            }
            let file = &positional[1];
            let src = match read_source(file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("hata: `{}` okunamadı: {}", file, e);
                    return ExitCode::from(2);
                }
            };
            let display = if file == "-" { "<stdin>".to_string() } else { file.clone() };
            match cmd {
                "lex" => cmd_lex(&src, &display, json),
                "parse" => cmd_parse(&src, &display, json),
                _ => cmd_check(&src, &display, json),
            }
        }
        other => {
            eprintln!("hata: bilinmeyen komut `{}`", other);
            eprintln!("komutlar: lex, parse, check, run, eval, test, help, version");
            ExitCode::from(2)
        }
    }
}

fn surum_satiri() -> String {
    format!(
        "cantle {} — Cantle derleyici iskeleti (sözlük + ayrıştırma; anlam çözümlemesi henüz yok)",
        SURUM
    )
}

fn yardim_metni() -> String {
    format!(
        "\
cantle {surum} — Cantle derleyici iskeleti

KULLANIM
    cantle <komut> [--json] <dosya>
    cantle run <dosya> [-- argümanlar...]
    cantle eval \"<kaynak>\"
    cantle test [dosya|dizin]

KOMUTLAR
    lex <dosya>      Kaynağı belirteçlere ayırır ve belirteçleri listeler
    parse <dosya>    Kaynağı ayrıştırır ve sözdizimi ağacını döker
    check <dosya>    Sözlüksel ve sözdizimsel tanıları raporlar (0.1: anlam
                     çözümlemesi ve tür denetimi henüz yok)
    run <dosya> [-- argümanlar...]
                     Programı ağaç yürüyen yorumlayıcıyla çalıştırır
                     (çıkış 0 başarı, 1 çalışma zamanı hatası, 70 panic)
    eval \"<kaynak>\"  Kaynağı değerlendirir ve son ifadenin değerini yazar
    test [dosya|dizin]
                     `test \"ad\" {{ ... }}` bloklarını çalıştırır ve sonucu bildirir
    help             Bu yardım metnini yazdırır
    version          Sürüm bilgisini yazdırır

SEÇENEKLER
    --json           Çıktıyı tek bir JSON belgesi olarak stdout'a yazar
    -h, --help       Yardımı yazdırır
    -V, --version    Sürümü yazdırır

DOSYA
    Bir yol ya da standart girdi için `-`

ÇIKIŞ KODLARI
    0   başarılı, hata tanısı yok
    1   kaynakta hata tanısı bulundu / çalışma zamanı hatası / başarısız test
    2   kullanım hatası ya da dosya okunamadı
    70  `panic` (çalışma zamanı paniği)

ÖRNEKLER
    cantle check examples/merhaba.cnt
    cantle parse --json examples/tur.cnt
    cantle lex examples/merhaba.cnt
    cantle run examples/tur.cnt
    cantle eval \"1 + 2 * 3\"
    cantle test examples
",
        surum = SURUM
    )
}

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

/// Belirteç metnini tek satırda gösterilecek biçime getirir.
fn goster(text: &str) -> String {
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

fn cmd_lex(src: &str, file: &str, json: bool) -> ExitCode {
    let r = lex(src);
    let index = LineIndex::new(src);
    let renderer = Renderer::new(file, src);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    if json {
        let mut out = String::new();
        out.push_str("{\"dosya\":");
        out.push_str(&json_string(file));
        out.push_str(",\"belirteçler\":[");
        for (i, t) in r.tokens.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let (line, col) = index.line_col(src, t.span.start);
            out.push_str(&format!(
                "{{\"tur\":{},\"metin\":{},\"baş\":{},\"son\":{},\"satır\":{},\"sütun\":{}}}",
                json_string(t.kind.name()),
                json_string(t.text(src)),
                t.span.start,
                t.span.end,
                line,
                col
            ));
        }
        out.push_str("],\"tanılar\":");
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
                goster(t.text(src))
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
        out.push_str("{\"dosya\":");
        out.push_str(&json_string(file));
        out.push_str(",\"ağaç\":");
        out.push_str(&r.tree.dump_json(src));
        out.push_str(",\"tanılar\":");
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

fn cmd_check(src: &str, file: &str, json: bool) -> ExitCode {
    let r = parse(src, file);
    let renderer = Renderer::new(file, src);
    let errors = r.diagnostics.iter().filter(|d| d.is_error()).count();
    let warnings = r.diagnostics.len() - errors;
    if json {
        let mut out = String::new();
        out.push_str("{\"dosya\":");
        out.push_str(&json_string(file));
        out.push_str(",\"tanılar\":");
        out.push_str(&renderer.render_json_all(&r.diagnostics));
        out.push_str(&format!(",\"hata\":{},\"uyarı\":{}}}", errors, warnings));
        println!("{}", out);
    } else {
        if !r.diagnostics.is_empty() {
            eprint!("{}", renderer.render_all(&r.diagnostics));
        }
        if errors == 0 && warnings == 0 {
            println!("{}: hata yok", file);
        } else if errors == 0 {
            println!("{}: hata yok ({} uyarı)", file, warnings);
        } else if warnings == 0 {
            println!("{}: {} hata", file, errors);
        } else {
            println!("{}: {} hata, {} uyarı", file, errors, warnings);
        }
    }
    if errors > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}


// ---------------------------------------------------------------------------
// run / eval / test
// ---------------------------------------------------------------------------

fn clamp_exit(code: i32) -> u8 {
    if code < 0 {
        1
    } else if code > 255 {
        255
    } else {
        code as u8
    }
}

fn run_yardim() -> &'static str {
    "cantle run — execute a Cantle program with the tree-walking interpreter\n\n\
USAGE\n    \
    cantle run <file.cnt> [-- args...]\n\n\
A file of `-` reads the program from standard input. Everything after `--` is\n\
passed to the program as a list of strings, read with `std.env.args()`.\n\n\
EXIT CODES\n    \
    0   the program finished successfully\n    \
    1   syntax error or runtime error\n    \
    2   usage error, or the file could not be read\n    \
    70  panic (`panic(...)`, failed assert, out-of-bounds index, division by zero, ...)\n"
}

fn eval_yardim() -> &'static str {
    "cantle eval — evaluate a Cantle source fragment and print the value of the last expression\n\n\
USAGE\n    \
    cantle eval \"<source>\"\n\n\
Statements are allowed; the value of the final expression is printed (nothing is\n\
printed when the fragment ends in a statement). `print`/`println`/`eprintln` are\n\
available without an import. `-` reads the source from standard input.\n"
}

fn test_yardim() -> &'static str {
    "cantle test — run `test \"name\" { ... }` blocks\n\n\
USAGE\n    \
    cantle test [file.cnt|dir]\n\n\
Without an argument the `tests/` directory of the current directory is used.\n\
A directory is searched recursively for `.cnt` files. Each test prints `ok` or\n\
`FAILED` with the failure message, followed by a `N passed, M failed` summary.\n\
The exit code is 1 when any test failed or any file had syntax errors.\n"
}

/// Renders syntax diagnostics in English layout (`error[Exxxx]: ...` + location
/// and source snippet). The message text itself comes from the parser.
fn render_syntax_errors(file: &str, src: &str, diags: &[Diagnostic]) -> String {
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

fn show_eval(v: &Value) -> String {
    match v {
        Value::Str(_) | Value::Char(_) => show_nested(v),
        other => show(other),
    }
}

fn cmd_run(args: &[String]) -> ExitCode {
    let mut file: Option<String> = None;
    let mut prog_args: Vec<String> = Vec::new();
    let mut after = false;
    for a in args {
        if after {
            prog_args.push(a.clone());
            continue;
        }
        match a.as_str() {
            "--" => after = true,
            "-h" | "--help" => {
                print!("{}", run_yardim());
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') && s != "-" => {
                eprintln!("error: unknown option `{}` for `cantle run`", s);
                eprintln!("usage: cantle run <file.cnt> [-- args...]");
                return ExitCode::from(2);
            }
            _ => {
                if file.is_some() {
                    eprintln!("error: `cantle run` takes a single file");
                    eprintln!("usage: cantle run <file.cnt> [-- args...]");
                    return ExitCode::from(2);
                }
                file = Some(a.clone());
            }
        }
    }
    let Some(file) = file else {
        eprintln!("error: `cantle run` needs a file path");
        eprintln!("usage: cantle run <file.cnt> [-- args...]");
        return ExitCode::from(2);
    };
    let src = match read_source(&file) {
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
    let parsed = parse(&src, &display);
    if parsed.has_errors() {
        eprint!("{}", render_syntax_errors(&display, &src, &parsed.diagnostics));
        return ExitCode::from(1);
    }
    let program = Program::build(&parsed.tree.root, &src);
    let mut interp = Interpreter::new(
        Rc::new(program),
        &display,
        Rc::from(src.as_str()),
        prog_args,
    );
    for w in interp.warnings() {
        eprintln!("warning: {}", w);
    }
    match interp.run_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(RunError::Runtime(e)) => {
            eprint!("{}", interp.render_error(&e));
            ExitCode::from(e.exit_code())
        }
        Err(RunError::Exit(code)) => ExitCode::from(clamp_exit(code)),
    }
}

fn cmd_eval(args: &[String]) -> ExitCode {
    let mut source: Option<String> = None;
    for a in args {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{}", eval_yardim());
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
    let frag = parse_fragment(&src, "<eval>");
    let full = parse(&src, "<eval>");
    if !frag.has_errors() {
        let empty = Node::new(NodeKind::Program, Span::new(0, 0), Vec::new());
        let program = Program::build(&empty, &src);
        let mut interp = Interpreter::new(
            Rc::new(program),
            "<eval>",
            Rc::from(src.as_str()),
            Vec::new(),
        )
        .with_io_prelude();
        match interp.eval_fragment(&frag.tree) {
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
        }
    } else if !full.has_errors() {
        let program = Program::build(&full.tree.root, &src);
        if program.fns.contains_key("main") {
            let mut interp = Interpreter::new(
                Rc::new(program),
                "<eval>",
                Rc::from(src.as_str()),
                Vec::new(),
            )
            .with_io_prelude();
            match interp.run_main() {
                Ok(()) => return ExitCode::SUCCESS,
                Err(RunError::Runtime(e)) => {
                    eprint!("{}", interp.render_error(&e));
                    return ExitCode::from(e.exit_code());
                }
                Err(RunError::Exit(code)) => return ExitCode::from(clamp_exit(code)),
            }
        }
        let diags = &frag.diagnostics;
        eprint!("{}", render_syntax_errors("<eval>", &src, diags));
        ExitCode::from(1)
    } else {
        let diags = if full.diagnostics.iter().any(|d| d.is_error()) {
            &full.diagnostics
        } else {
            &frag.diagnostics
        };
        eprint!("{}", render_syntax_errors("<eval>", &src, diags));
        ExitCode::from(1)
    }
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
    for a in args {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{}", test_yardim());
                return ExitCode::SUCCESS;
            }
            s if s.starts_with('-') => {
                eprintln!("error: unknown option `{}` for `cantle test`", s);
                eprintln!("usage: cantle test [file.cnt|dir]");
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
    let target = match target {
        Some(t) => t,
        None => {
            if Path::new("tests").is_dir() {
                "tests".to_string()
            } else {
                eprintln!("error: `cantle test` needs a file or directory (no `tests/` directory in the current directory)");
                eprintln!("usage: cantle test [file.cnt|dir]");
                return ExitCode::from(2);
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
        let src = match std::fs::read_to_string(f) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read `{}`: {}", display, e);
                broken_files += 1;
                continue;
            }
        };
        let parsed = parse(&src, &display);
        if parsed.has_errors() {
            eprint!("{}", render_syntax_errors(&display, &src, &parsed.diagnostics));
            eprintln!("test file {} ... FAILED (syntax errors)", display);
            broken_files += 1;
            continue;
        }
        let program = Program::build(&parsed.tree.root, &src);
        let interp = Interpreter::new(
            Rc::new(program),
            &display,
            Rc::from(src.as_str()),
            Vec::new(),
        );
        for w in interp.warnings() {
            eprintln!("warning: {}", w);
        }
        let outcomes = interp.run_tests();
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
        eprintln!("{} file(s) failed to parse or could not be read", broken_files);
    }
    if failed > 0 || broken_files > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
