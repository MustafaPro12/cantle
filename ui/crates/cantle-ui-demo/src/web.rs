//! Web-demo generator.
//!
//! Writes `web-demo/`:
//! * `index.html` — a self-contained page with a live, interactive counter
//!   (plain DOM + the same design tokens) and a tabbed viewer for the screen
//!   snapshots in both themes.
//! * `screens/<name>.svg` — SVG snapshots produced by `cantle-ui-render`.
//! * `screens/<name>.html` — standalone HTML pages (inline SVG + embedded
//!   Roboto fonts + hidden semantic ARIA tree).
//! * `screens/<name>.png` — copies of the PNG screenshots when present.
//! * `frames/frame_NNN.png` — the animated frame sequence played by the
//!   motion section of the index page.

use std::fs;
use std::path::{Path, PathBuf};

use cantle_ui::prelude::*;

use crate::screens::{all_screens, build_ui, ScreenSpec};

/// Result of a web-demo build.
pub struct WebReport {
    pub dir: PathBuf,
    pub index_bytes: usize,
    pub files: Vec<(String, usize)>,
}

/// `.../ui/web-demo` (relative to the crate manifest, not the cwd).
pub fn web_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("web-demo")
}

/// `.../ui/screenshots`.
pub fn screenshots_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("screenshots")
}

fn render_screen(spec: &ScreenSpec) -> (Vec<RenderCommand>, Option<A11yNode>, Theme) {
    let theme = Theme::by_mode(spec.theme);
    let tree = (spec.build)(theme.clone());
    let mut ui = build_ui(theme.clone(), spec.width, spec.height, tree);
    let cmds = ui.frame();
    let a11y = ui.a11y_tree();
    (cmds, a11y, theme)
}

/// Generate the whole web demo and return a report.
pub fn generate() -> std::io::Result<WebReport> {
    let dir = web_dir();
    let screens_dir = dir.join("screens");
    fs::create_dir_all(&screens_dir)?;
    let shots = screenshots_dir();
    let mut files: Vec<(String, usize)> = Vec::new();

    for spec in all_screens() {
        let (cmds, a11y, theme) = render_screen(&spec);
        let svg = render_svg(&cmds, spec.width, spec.height);
        let svg_name = format!("screens/{}.svg", spec.file);
        fs::write(dir.join(&svg_name), &svg)?;
        files.push((svg_name, svg.len()));

        let caption = format!("{} — {} × {} at {}x, rendered by cantle-ui-render", spec.title, spec.width, spec.height, spec.scale);
        let mut opts = HtmlOptions::new(spec.title, &theme);
        opts.a11y = a11y.as_ref();
        opts.caption = Some(&caption);
        let html = render_html(&cmds, spec.width, spec.height, &opts);
        let html_name = format!("screens/{}.html", spec.file);
        fs::write(dir.join(&html_name), &html)?;
        files.push((html_name, html.len()));

        // Copy the PNG screenshot next to the markup when it has been rendered.
        let png_src = shots.join(format!("{}.png", spec.file));
        if png_src.exists() {
            let png_name = format!("screens/{}.png", spec.file);
            fs::copy(&png_src, dir.join(&png_name))?;
            let len = fs::metadata(dir.join(&png_name)).map(|m| m.len() as usize).unwrap_or(0);
            files.push((png_name, len));
        }
    }

    // Animated frame sequence for the motion player.
    let frames_dir = dir.join("frames");
    crate::frames::render_frames(&frames_dir).map_err(|e| std::io::Error::other(e))?;
    for name in crate::frames::frame_files() {
        let len = fs::metadata(frames_dir.join(&name)).map(|m| m.len() as usize).unwrap_or(0);
        files.push((format!("frames/{name}"), len));
    }

    let index = index_html();
    fs::write(dir.join("index.html"), &index)?;
    let index_bytes = index.len();

    Ok(WebReport { dir, index_bytes, files })
}

fn screen_entries_json() -> String {
    let mut out = String::from("[\n");
    let mut first = true;
    let mut seen: Vec<String> = Vec::new();
    // Group by base id so each tab knows whether a dark variant exists.
    let mut order: Vec<(String, String, f32, f32, f32)> = Vec::new();
    for s in all_screens() {
        let (base, dark) = match s.file.strip_suffix("-dark") {
            Some(b) => (b.to_string(), true),
            None => match s.file.strip_suffix("-light") {
                Some(b) => (b.to_string(), false),
                None => (s.file.to_string(), false),
            },
        };
        if let Some(entry) = order.iter_mut().find(|e| e.0 == base) {
            let _ = entry;
        } else {
            order.push((base, s.title.to_string(), s.width, s.height, s.scale));
        }
        let _ = dark;
    }
    for (id, title, w, h, scale) in &order {
        let has_dark = all_screens().iter().any(|s| s.file == format!("{id}-dark"));
        if !first {
            out.push_str(",\n");
        }
        first = false;
        out.push_str(&format!(
            "  {{ id: {:?}, title: {:?}, w: {}, h: {}, scale: {}, dark: {} }}",
            id, title, w, h, scale, has_dark
        ));
        seen.push(id.clone());
    }
    out.push_str("\n]");
    let _ = seen;
    out
}

/// JSON array of frame URLs for the motion player.
fn frame_entries_json() -> String {
    let mut out = String::from("[\n");
    for (i, name) in crate::frames::frame_files().iter().enumerate() {
        if i > 0 {
            out.push_str(",\n");
        }
        out.push_str(&format!("  \"frames/{name}\""));
    }
    out.push_str("\n]");
    out
}

fn index_html() -> String {
    let tpl = include_str!("web_index.html");
    tpl.replace("__SCREENS__", &screen_entries_json()).replace("__FRAMES__", &frame_entries_json())
}

/// Copy a directory listing helper used by the CLI to print what was written.
pub fn describe(dir: &Path) -> String {
    dir.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn index_lists_every_screen_and_theme() {
        let html = index_html();
        assert!(!html.contains("__SCREENS__"), "the template placeholder must be replaced");
        assert!(!html.contains("__FRAMES__"), "the frames placeholder must be replaced");
        for name in crate::frames::frame_files() {
            assert!(html.contains(&format!("\"frames/{name}\"")), "web-demo index is missing {name}");
        }
        assert!(html.contains("id=\"playBtn\""), "the animation player needs a play button");
        for s in all_screens() {
            let base = s.file.trim_end_matches("-light").trim_end_matches("-dark");
            assert!(
                html.contains(&format!("id: \"{base}\"")),
                "web-demo index is missing the tab for {base}"
            );
        }
        // Light screens with a dark twin are flagged so the theme toggle works,
        // and the HiDPI-only screen is not.
        assert!(html.contains("id: \"counter\", title: \"Counter · light\", w: 1200, h: 800, scale: 1, dark: true"));
        assert!(html.contains("id: \"dashboard@2x\""));
        assert!(html.contains("dark: false"));
        // The live counter in the index uses the same design tokens.
        assert!(html.contains("Cantle UI"));
    }
}
