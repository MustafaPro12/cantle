//! `cantle-ui-demo` — screenshots, web demo and benchmark for Cantle UI.
//!
//! ```text
//! cargo run -p cantle-ui-demo --release                  # render every screenshot
//! cargo run -p cantle-ui-demo --release -- --screenshots dashboard
//! cargo run -p cantle-ui-demo --release -- --bench
//! cargo run -p cantle-ui-demo --release -- --frames
//! cargo run -p cantle-ui-demo --release -- --web
//! cargo run -p cantle-ui-demo --release -- --all
//! cargo run -p cantle-ui-demo --release -- --app dashboard
//! cargo run -p cantle-ui-demo --release -- --app aurora --light
//! ```

use std::fs;
use std::time::Instant;

use cantle_ui::prelude::*;

use cantle_ui_demo::bench;
use cantle_ui_demo::frames;
use cantle_ui_demo::screens::{all_screens, build_ui};
use cantle_ui_demo::web;

fn help() {
    println!("cantle-ui-demo — Cantle UI demo, screenshots, web demo and benchmark\n");
    println!("USAGE:");
    println!("  cantle-ui-demo [--screenshots [filter]]   render PNG screenshots (default)");
    println!("  cantle-ui-demo --frames                   render the animated frame sequence");
    println!("  cantle-ui-demo --bench                    run the ~10k-node benchmark");
    println!("  cantle-ui-demo --web                      generate web-demo/");
    println!("  cantle-ui-demo --all                      screenshots + web + benchmark");
    println!("  cantle-ui-demo --list                     list the screens");
    println!("  cantle-ui-demo --app [screen] [--light]   open a live screen in a native window");
    println!("  cantle-ui-demo --list-live                list the live (interactive) screens");
    println!("  cantle-ui-demo --help                     show this help");
    println!();
    println!("--app opens one of the live screens with the winit + softbuffer backend.");
    println!("It needs a display server (X11 or Wayland); the default screen is `counter`.");
}

fn screenshots(filter: Option<&str>) -> Result<(), String> {
    let dir = web::screenshots_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    println!("Rendering screenshots into {}", dir.display());
    let mut total_ms = 0.0f64;
    let mut count = 0usize;
    for spec in all_screens() {
        if let Some(f) = filter {
            if !spec.file.contains(f) {
                continue;
            }
        }
        let t0 = Instant::now();
        let theme = Theme::by_mode(spec.theme);
        let tree = (spec.build)(theme.clone());
        let mut ui = build_ui(theme, spec.width, spec.height, tree);
        let cmds = ui.frame();
        let canvas = render(&cmds, spec.width, spec.height, spec.scale);
        let path = dir.join(format!("{}.png", spec.file));
        save_png(&canvas, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        total_ms += ms;
        count += 1;
        println!(
            "  {:<18} {:>4}x{:<4} @{:.0}x  {:>4}x{:<4} px  {:>9} bytes  {:>7.1} ms  ({} nodes, {} cmds)",
            spec.file, spec.width, spec.height, spec.scale, canvas.width, canvas.height, bytes, ms, ui.node_count(), cmds.len()
        );
    }
    println!("{count} screenshot(s) in {total_ms:.0} ms");
    Ok(())
}

/// Render the animated frame sequence into `web-demo/frames`.
fn render_frames() -> Result<(), String> {
    let dir = web::web_dir().join("frames");
    let t0 = Instant::now();
    let count = frames::render_frames(&dir)?;
    let bytes: u64 = frames::frame_files()
        .iter()
        .filter_map(|n| fs::metadata(dir.join(n)).ok())
        .map(|m| m.len())
        .sum();
    println!(
        "{count} frame(s) · {}×{} · {} ms/frame · {:.2} MB into {}",
        frames::FRAME_W as u32,
        frames::FRAME_H as u32,
        frames::FRAME_MS as u32,
        bytes as f64 / 1_048_576.0,
        dir.display()
    );
    println!("  rendered in {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
    Ok(())
}

/// `--app [screen] [--light]`: open a live screen in a native window.
#[cfg(not(target_arch = "wasm32"))]
fn app_mode(args: &[String]) -> Result<(), String> {
    let mut id: Option<&str> = None;
    let mut dark = true;
    for a in args {
        match a.as_str() {
            "--light" => dark = false,
            "--dark" => dark = true,
            other if other.starts_with('-') => return Err(format!("unknown flag for --app: {other}")),
            other => {
                if id.is_some() {
                    return Err(format!("unexpected argument for --app: {other}"));
                }
                id = Some(other);
            }
        }
    }
    cantle_ui_demo::app::run(id.unwrap_or("counter"), dark)
}

/// The wasm build has no window system to open a native window on.
#[cfg(target_arch = "wasm32")]
fn app_mode(_args: &[String]) -> Result<(), String> {
    Err("--app opens a native window; it is not available in the wasm build".to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(|s| s.as_str()).unwrap_or("--screenshots");
    let result = match first {
        "--help" | "-h" => {
            help();
            Ok(())
        }
        "--list" => {
            for s in all_screens() {
                println!("{:<18} {:<28} {}x{} @{}x", s.file, s.title, s.width, s.height, s.scale);
            }
            Ok(())
        }
        "--app" => app_mode(&args[1..]),
        "--list-live" => {
            print!("{}", cantle_ui_demo::live::list_live());
            Ok(())
        }
        "--screenshots" => screenshots(args.get(1).map(|s| s.as_str())),
        "--frames" => render_frames(),
        "--bench" => {
            let _ = bench::run();
            Ok(())
        }
        "--web" => match web::generate() {
            Ok(rep) => {
                println!("web-demo written to {}", rep.dir.display());
                println!("  index.html  {} bytes", rep.index_bytes);
                let mut total = 0usize;
                for (name, len) in &rep.files {
                    total += len;
                    println!("  {name:<34} {len:>9} bytes");
                }
                println!("  {} file(s), {:.2} MB total", rep.files.len() + 1, (total + rep.index_bytes) as f64 / 1_048_576.0);
                Ok(())
            }
            Err(e) => Err(format!("web-demo failed: {e}")),
        },
        "--all" => {
            let a = screenshots(None);
            let f = render_frames();
            let b = match web::generate() {
                Ok(rep) => {
                    println!("web-demo written to {} (index.html {} bytes, {} files)", rep.dir.display(), rep.index_bytes, rep.files.len() + 1);
                    Ok(())
                }
                Err(e) => Err(format!("web-demo failed: {e}")),
            };
            println!();
            let _ = bench::run();
            a.and(f).and(b)
        }
        other => Err(format!("unknown argument: {other}\nRun with --help for usage.")),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
