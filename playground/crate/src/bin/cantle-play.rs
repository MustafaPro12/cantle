//! `cantle-play <file.cnt | ->`: runs a file (or standard input) through the
//! playground core on the native target. Handy for checking an example without
//! a browser: the program's own `print` output goes to standard output as
//! usual, and this tool adds the value of a fragment and any diagnostic.

use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("usage: cantle-play [file.cnt | -]\n\nRuns Cantle source with the playground core (stdin when no file is given).");
        return;
    }
    let path = args.first().map(|s| s.as_str()).unwrap_or("-");
    let src = if path == "-" {
        let mut s = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut s) {
            eprintln!("error: cannot read standard input: {e}");
            std::process::exit(2);
        }
        s
    } else {
        match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read `{path}`: {e}");
                std::process::exit(2);
            }
        }
    };
    let out = cantle_playground::run_source(&src);
    for w in &out.warnings {
        eprintln!("warning: {w}");
    }
    if let Some(err) = &out.error {
        eprint!("{}", err.rendered);
        if !err.rendered.ends_with('\n') {
            eprintln!();
        }
    }
    if let Some(v) = &out.value {
        println!("=> {v}");
    }
    eprintln!(
        "[{} · {} · {:.2} ms]",
        if out.ok { "ok" } else { "failed" },
        out.mode,
        out.duration_ms
    );
    if !out.ok {
        std::process::exit(1);
    }
}
