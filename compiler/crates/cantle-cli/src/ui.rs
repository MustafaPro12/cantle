//! `cantle ui` — run Cantle programs that draw an interface with `std.ui`.
//!
//! A Cantle program describes its interface with `ui.*` calls; this command
//! runs it, renders the interface to a PNG / SVG / HTML file and/or opens it
//! in a native window:
//!
//! ```text
//! cantle ui run examples/ui/counter.cnt --screenshot counter.png --theme dark
//! cantle ui run examples/ui/counter.cnt --app
//! cantle ui render examples/ui/counter.cnt -o counter.png --size 800x600
//! ```
//!
//! `--screenshot` renders headlessly (no display server needed). Without it
//! the program's interface is shown in a real window; `--app` adds the window
//! on top of a screenshot.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::rc::Rc;

use cantle_interp::ui as scene;
use cantle_interp::{Interpreter, ModuleHost, RunError};
use cantle_ui_lang::{run_window, UiRuntime};

use crate::{clamp_exit, cwd, env_for_cwd, env_for_file, project, render_load_failure};

fn ui_help() -> &'static str {
    "cantle ui — run a Cantle program that draws an interface with std.ui\n\n\
USAGE\n    \
    cantle ui run <file.cnt|dir> [options] [-- args...]\n    \
    cantle ui render <file.cnt|dir> -o out.png [options] [-- args...]\n    \
    cantle ui --help\n\n\
A directory stands for the project in it (its Cantle.toml entry is run).\n\
`run` opens the interface in a native window unless --screenshot is given;\n\
`render` is headless and always writes an image.\n\n\
OPTIONS\n    \
    --screenshot <out.png>   Render the interface to a PNG file (headless, no display needed)\n    \
    --svg <out.svg>          Also write the interface as SVG\n    \
    --html <out.html>        Also write the interface as a standalone HTML page\n    \
    -o, --out <out.png>      Alias for --screenshot (`render` requires it or --svg/--html)\n    \
    --theme <spec>           Override the theme: light, dark, from_seed:#rrggbb,\n                             \
                             from_seed_light:#rrggbb or from_seed_dark:#rrggbb\n    \
    --size <WxH>             Override the logical size, for example 800x600\n    \
    --scale <n>              Pixel scale of the PNG (default 1; 2 = retina, 0.5 = half)\n    \
    --app                    Also open the native window when --screenshot is given\n    \
    -h, --help               Print this help\n\n\
EXAMPLES\n    \
    cantle ui run examples/ui/counter.cnt --screenshot counter.png\n    \
    cantle ui run examples/ui/dashboard.cnt --theme dark --size 1000x700 --screenshot dashboard.png\n    \
    cantle ui run examples/ui/counter.cnt --app\n    \
    cantle ui render examples/ui/login.cnt -o login.png --scale 2\n\n\
EXIT CODES\n    \
    0   rendered and/or the window was closed normally\n    \
    1   runtime error, no interface was created, or no window could be opened\n    \
    2   usage error, or the file could not be read\n"
}

/// Parsed command line of `cantle ui run` / `cantle ui render`.
struct Options {
    file: Option<String>,
    screenshot: Option<String>,
    svg: Option<String>,
    html: Option<String>,
    theme: Option<String>,
    size: Option<(f32, f32)>,
    scale: f32,
    app: bool,
    prog_args: Vec<String>,
}

impl Options {
    fn new() -> Options {
        Options {
            file: None,
            screenshot: None,
            svg: None,
            html: None,
            theme: None,
            size: None,
            scale: 1.0,
            app: false,
            prog_args: Vec::new(),
        }
    }
}

/// Parses `WxH` (for example `800x600`).
fn parse_size(text: &str) -> Result<(f32, f32), String> {
    let lower = text.to_ascii_lowercase();
    let (w, h) = lower
        .split_once('x')
        .ok_or_else(|| format!("invalid size `{text}`; expected WxH, for example 800x600"))?;
    let w: f32 = w
        .trim()
        .parse()
        .map_err(|_| format!("invalid width in `{text}`; expected a number"))?;
    let h: f32 = h
        .trim()
        .parse()
        .map_err(|_| format!("invalid height in `{text}`; expected a number"))?;
    if !(w.is_finite() && h.is_finite()) || w <= 0.0 || h <= 0.0 || w > 10000.0 || h > 10000.0 {
        return Err(format!("invalid size `{text}`; width and height must be between 1 and 10000"));
    }
    Ok((w, h))
}

fn usage_error(msg: &str) -> ExitCode {
    eprintln!("error: {}", msg);
    eprintln!("run `cantle ui --help` for usage");
    ExitCode::from(2)
}

/// Parses the arguments of `run` (or `render`, which is `run` forced headless).
fn parse_options(args: &[String], render: bool) -> Result<Options, String> {
    let mut o = Options::new();
    let mut i = 0usize;
    let mut after = false;
    while i < args.len() {
        let a = args[i].as_str();
        if after {
            o.prog_args.push(a.to_string());
            i += 1;
            continue;
        }
        // `--name value` or `--name=value`
        let (flag, inline): (&str, Option<&str>) = match a.split_once('=') {
            Some((f, v)) if f.starts_with("--") => (f, Some(v)),
            _ => (a, None),
        };
        let mut value = |what: &str| -> Result<String, String> {
            if let Some(v) = inline {
                return Ok(v.to_string());
            }
            i += 1;
            args.get(i)
                .cloned()
                .ok_or_else(|| format!("`{what}` needs a value"))
        };
        match flag {
            "--" => after = true,
            "-h" | "--help" => return Err(String::from("__help__")),
            "--screenshot" | "-o" | "--out" => o.screenshot = Some(value(flag)?),
            "--svg" => o.svg = Some(value(flag)?),
            "--html" => o.html = Some(value(flag)?),
            "--theme" => o.theme = Some(value(flag)?),
            "--size" => {
                let text = value(flag)?;
                o.size = Some(parse_size(&text).map_err(|e| format!("--size: {e}"))?);
            }
            "--scale" => {
                let text = value(flag)?;
                let s: f32 = text
                    .parse()
                    .map_err(|_| format!("invalid scale `{text}`; expected a number such as 1 or 2"))?;
                if !(s.is_finite() && s > 0.0) || s > 8.0 {
                    return Err(format!("invalid scale `{text}`; expected a number above 0 and at most 8"));
                }
                o.scale = s;
            }
            "--app" => o.app = true,
            s if s.starts_with('-') && s != "-" => {
                return Err(format!("unknown option `{s}` for `cantle ui`"));
            }
            _ => {
                if o.file.is_some() {
                    return Err(String::from("`cantle ui` takes a single file or project directory"));
                }
                o.file = Some(a.to_string());
            }
        }
        i += 1;
    }
    if render {
        if o.screenshot.is_none() && o.svg.is_none() && o.html.is_none() {
            return Err(String::from("`cantle ui render` needs an output: -o out.png, --svg out.svg or --html out.html"));
        }
        o.app = false;
    }
    Ok(o)
}

/// Resolves the entry file from the positional argument (or the project in
/// the current directory), mirroring `cantle run`.
fn resolve_entry(file: Option<String>) -> Result<String, ExitCode> {
    let cwd = cwd();
    let file = match file {
        Some(f) => f,
        None => {
            let proj = match project::load_project(&cwd) {
                Ok(Some(p)) => p,
                Ok(None) => {
                    return Err(usage_error("`cantle ui` needs a file path or a project directory"));
                }
                Err(e) => {
                    eprintln!("error: {}", e);
                    return Err(ExitCode::from(1));
                }
            };
            let entry = proj.entry_path();
            if !entry.is_file() {
                eprintln!(
                    "error: entry file `{}` not found; set `entry` in Cantle.toml or pass a file",
                    proj.manifest.entry
                );
                return Err(ExitCode::from(1));
            }
            entry.display().to_string()
        }
    };
    if file != "-" && Path::new(&file).is_dir() {
        let dir = Path::new(&file);
        if !dir.join("Cantle.toml").is_file() {
            eprintln!(
                "error: `{}` is a directory without a Cantle.toml; pass a .cnt file or a project directory",
                file
            );
            return Err(ExitCode::from(2));
        }
        let proj = match project::Project::load(dir) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("error: {}", e);
                return Err(ExitCode::from(1));
            }
        };
        let entry = proj.entry_path();
        if !entry.is_file() {
            eprintln!(
                "error: entry file `{}` not found; set `entry` in Cantle.toml or pass a file",
                proj.manifest.entry
            );
            return Err(ExitCode::from(1));
        }
        return Ok(entry.display().to_string());
    }
    Ok(file)
}

/// Runs the `ui` command. Must be called on the main thread (the native
/// window needs it).
pub(crate) fn cmd_ui(args: &[String]) -> ExitCode {
    let Some(first) = args.first() else {
        eprint!("{}", ui_help());
        return ExitCode::from(2);
    };
    let (render, rest): (bool, &[String]) = match first.as_str() {
        "-h" | "--help" | "help" => {
            print!("{}", ui_help());
            return ExitCode::SUCCESS;
        }
        "run" => (false, &args[1..]),
        "render" | "screenshot" | "png" => (true, &args[1..]),
        s if s.starts_with('-') => {
            return usage_error(&format!("unknown option `{s}` for `cantle ui`"));
        }
        // `cantle ui file.cnt` is shorthand for `cantle ui run file.cnt`.
        _ => (false, args),
    };
    if rest.iter().any(|a| a == "-h" || a == "--help") {
        print!("{}", ui_help());
        return ExitCode::SUCCESS;
    }
    let opts = match parse_options(rest, render) {
        Ok(o) => o,
        Err(msg) if msg == "__help__" => {
            print!("{}", ui_help());
            return ExitCode::SUCCESS;
        }
        Err(msg) => return usage_error(&msg),
    };
    run_ui(opts, render)
}

fn run_ui(opts: Options, render: bool) -> ExitCode {
    let file = match resolve_entry(opts.file) {
        Ok(f) => f,
        Err(code) => return code,
    };
    let loaded = if file == "-" {
        let src = match crate::read_source("-") {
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
        ModuleHost::load_source("<stdin>", &cwd(), src, env)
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

    // The PNG / SVG / HTML renderers behind `ui.screenshot` and friends.
    cantle_ui_lang::install();

    let interp = Rc::new(RefCell::new(Interpreter::with_host(
        loaded.host.clone(),
        loaded.entry,
        opts.prog_args.clone(),
    )));
    let outcome = interp.borrow_mut().run_main();
    match outcome {
        Ok(()) => {}
        Err(RunError::Runtime(e)) => {
            eprint!("{}", interp.borrow().render_error(&e));
            return ExitCode::from(e.exit_code());
        }
        Err(RunError::Exit(code)) => return ExitCode::from(clamp_exit(code)),
    }

    let app = match scene::take_run_request().or_else(scene::last_app) {
        Some(a) => a,
        None => {
            eprintln!("error: the program did not create a UI app; call `ui.app(...)` in main (import it with `use std.ui`)");
            return ExitCode::from(1);
        }
    };

    if let Some(spec) = &opts.theme {
        if let Err(msg) = scene::host_set_theme(app, spec) {
            eprintln!("error: --theme: {}", msg);
            return ExitCode::from(2);
        }
        scene::mark_dirty(app);
    }
    if let Some((w, h)) = opts.size {
        if let Err(msg) = scene::host_set_size(app, w, h) {
            eprintln!("error: --size: {}", msg);
            return ExitCode::from(2);
        }
        scene::mark_dirty(app);
    }

    // Headless outputs.
    let wants_image = opts.screenshot.is_some() || opts.svg.is_some() || opts.html.is_some();
    if wants_image {
        let mut rt = match UiRuntime::new(app, None) {
            Ok(rt) => rt,
            Err(e) => {
                eprintln!("error: {}", e);
                return ExitCode::from(1);
            }
        };
        if let Some(path) = &opts.screenshot {
            if let Err(e) = rt.save_png(path, opts.scale) {
                eprintln!("error: {}", e);
                return ExitCode::from(1);
            }
            let (w, h) = rt.size();
            println!(
                "wrote {} ({}x{} px, {}x{})",
                path,
                (w * opts.scale).round() as i64,
                (h * opts.scale).round() as i64,
                w.round() as i64,
                h.round() as i64
            );
        }
        if let Some(path) = &opts.svg {
            if let Err(e) = std::fs::write(path, rt.svg()) {
                eprintln!("error: cannot write `{}`: {}", path, e);
                return ExitCode::from(1);
            }
            println!("wrote {}", path);
        }
        if let Some(path) = &opts.html {
            if let Err(e) = std::fs::write(path, rt.html()) {
                eprintln!("error: cannot write `{}`: {}", path, e);
                return ExitCode::from(1);
            }
            println!("wrote {}", path);
        }
    }

    // Native window: the default for `run` without --screenshot, or whenever
    // --app is passed.
    let wants_window = !render && (opts.app || !wants_image);
    if wants_window {
        if let Err(e) = run_window(interp.clone(), app) {
            eprintln!("error: cannot open a window: {}", e);
            eprintln!("hint: add `--screenshot <out.png>` to render the interface to an image instead");
            return ExitCode::from(1);
        }
    }
    ExitCode::SUCCESS
}
