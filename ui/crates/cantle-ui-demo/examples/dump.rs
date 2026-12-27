//! Developer helper: print the laid-out tree for a screen.
//! `cargo run -p cantle-ui-demo --example dump -- gallery-light 2`
use cantle_ui::prelude::*;
use cantle_ui_demo::screens::{all_screens, build_ui};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = args.first().cloned().unwrap_or_else(|| "gallery-light".to_string());
    let depth: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let spec = all_screens().into_iter().find(|s| s.file == file).expect("unknown screen");
    let theme = Theme::by_mode(spec.theme);
    let mut ui = build_ui(theme, spec.width, spec.height, (spec.build)(Theme::by_mode(spec.theme)));
    let _ = ui.frame();
    for line in ui.debug_tree().lines() {
        let ind = line.len() - line.trim_start().len();
        if ind / 2 <= depth {
            println!("{line}");
        }
    }
}
