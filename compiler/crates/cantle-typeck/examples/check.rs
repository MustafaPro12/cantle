//! Development helper: type-check one or more `.cnt` files and print the
//! diagnostics.
//!
//! Usage: `cargo run -p cantle-typeck --example check -- file1.cnt file2.cnt`
//!
//! Exit code is 1 when any file has at least one type error.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("usage: check <file.cnt>...");
        return ExitCode::from(2);
    }
    let mut failed = false;
    for path in &args {
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("{}: {}", path, e);
                failed = true;
                continue;
            }
        };
        let parsed = cantle_parser::parse(&src, path);
        if parsed.diagnostics.iter().any(|d| d.is_error()) {
            let renderer = cantle_diag::Renderer::new(path, &src);
            eprint!("{}", renderer.render_all(&parsed.diagnostics));
            println!("{}: syntax error(s), not type-checked", path);
            failed = true;
            continue;
        }
        let (diags, report) = cantle_typeck::check_with_report(&parsed.tree, &src, path);
        let errors = diags.iter().filter(|d| d.is_error()).count();
        if errors > 0 {
            failed = true;
            let renderer = cantle_diag::Renderer::new(path, &src);
            eprint!("{}", renderer.render_all(&diags));
            println!("{}: {} type error(s) ({} expressions checked)", path, errors, report.checked_expressions);
        } else {
            println!("{}: ok ({} expressions checked)", path, report.checked_expressions);
        }
    }
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}
