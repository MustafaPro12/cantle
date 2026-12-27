//! HTML snapshot renderer: a self-contained page with the SVG picture, the
//! embedded Roboto `@font-face` rules and a screen-reader copy of the
//! semantic tree (`aria-*` attributes derived from [`A11yNode`]).

use std::fmt::Write as _;

use cantle_ui_core::{A11yNode, RenderCommand, Theme};

use crate::font::{ROBOTO_BOLD, ROBOTO_MEDIUM, ROBOTO_REGULAR};
use crate::svg::{render_svg, xml_escape};

/// Options for [`render_html`].
pub struct HtmlOptions<'a> {
    pub title: &'a str,
    pub theme: &'a Theme,
    /// Semantic tree to mirror as hidden ARIA markup.
    pub a11y: Option<&'a A11yNode>,
    /// Extra HTML appended inside `<body>` (e.g. a script for the live demo).
    pub extra_body: &'a str,
    /// Extra CSS appended to the page `<style>`.
    pub extra_css: &'a str,
    /// Show a small caption under the stage.
    pub caption: Option<&'a str>,
}

impl<'a> HtmlOptions<'a> {
    pub fn new(title: &'a str, theme: &'a Theme) -> Self {
        HtmlOptions { title, theme, a11y: None, extra_body: "", extra_css: "", caption: None }
    }
}

/// Standard base64 (RFC 4648) — avoids pulling a crate for three font blobs.
pub fn base64_encode(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// Render an [`A11yNode`] tree as hidden semantic HTML.
pub fn a11y_html(node: &A11yNode) -> String {
    let mut out = String::new();
    fn walk(node: &A11yNode, out: &mut String, depth: usize) {
        for _ in 0..depth {
            out.push_str("  ");
        }
        let _ = write!(out, "<div role=\"{}\"", node.role.aria());
        if !node.label.is_empty() {
            let _ = write!(out, " aria-label=\"{}\"", xml_escape(&node.label));
        }
        if node.disabled {
            out.push_str(" aria-disabled=\"true\"");
        }
        if let Some(c) = node.checked {
            let _ = write!(out, " aria-checked=\"{c}\"");
        }
        if let Some(l) = node.level {
            let _ = write!(out, " aria-level=\"{l}\"");
        }
        if let Some(v) = &node.value {
            let _ = write!(out, " aria-valuetext=\"{}\"", xml_escape(v));
        }
        if node.focused {
            out.push_str(" data-focused=\"true\"");
        }
        if node.children.is_empty() {
            out.push_str("></div>\n");
        } else {
            out.push_str(">\n");
            for c in &node.children {
                walk(c, out, depth + 1);
            }
            for _ in 0..depth {
                out.push_str("  ");
            }
            out.push_str("</div>\n");
        }
    }
    walk(node, &mut out, 0);
    out
}

fn font_face(weight: u16, bytes: &[u8]) -> String {
    format!(
        "@font-face{{font-family:'Roboto';font-style:normal;font-weight:{weight};src:url(data:font/ttf;base64,{}) format('truetype');}}",
        base64_encode(bytes)
    )
}

/// Render a complete, self-contained HTML page showing the display list.
pub fn render_html(commands: &[RenderCommand], width: f32, height: f32, opts: &HtmlOptions<'_>) -> String {
    let svg = render_svg(commands, width, height);
    let theme = opts.theme;
    let bg = theme.bg.css();
    let text = theme.text.css();
    let muted = theme.text_muted.css();
    let surface = theme.surface.css();
    let border = theme.border.css();
    let mut out = String::with_capacity(svg.len() + 24_000);
    out.push_str("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n");
    out.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    let _ = writeln!(out, "<title>{}</title>", xml_escape(opts.title));
    out.push_str("<style>\n");
    out.push_str(&font_face(400, ROBOTO_REGULAR));
    out.push('\n');
    out.push_str(&font_face(500, ROBOTO_MEDIUM));
    out.push('\n');
    out.push_str(&font_face(700, ROBOTO_BOLD));
    out.push('\n');
    let _ = write!(
        out,
        "html,body{{margin:0;padding:0;}}
body{{background:{bg};color:{text};font-family:'Roboto','Segoe UI',system-ui,sans-serif;min-height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:14px;padding:28px 16px;box-sizing:border-box;}}
.stage{{width:100%;max-width:{w}px;line-height:0;border-radius:14px;overflow:hidden;box-shadow:0 18px 50px rgba(15,23,42,.16),0 0 0 1px {border};background:{surface};isolation:isolate;}}
.stage svg{{display:block;width:100%;height:auto;}}
.caption{{font-size:13px;color:{muted};letter-spacing:.01em;}}
.caption b{{font-weight:700;color:{text};}}
.sr-only{{position:absolute;width:1px;height:1px;margin:-1px;padding:0;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap;border:0;}}
{extra_css}
</style>\n</head>\n<body>\n<main class=\"stage\">\n{svg}</main>\n",
        w = width,
        extra_css = opts.extra_css
    );
    if let Some(cap) = opts.caption {
        let _ = writeln!(out, "<div class=\"caption\">{}</div>", cap);
    }
    if let Some(a11y) = opts.a11y {
        out.push_str("<div class=\"sr-only\" aria-hidden=\"false\">\n");
        out.push_str(&a11y_html(a11y));
        out.push_str("</div>\n");
    }
    if !opts.extra_body.is_empty() {
        out.push_str(opts.extra_body);
        out.push('\n');
    }
    out.push_str("</body>\n</html>\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cantle_ui_core::{A11y, Color, Rect, Role};

    #[test]
    fn base64_matches_known_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn html_page_embeds_svg_fonts_and_a11y() {
        let theme = Theme::light();
        let mut root = A11yNode {
            role: Role::Button,
            label: "Save".into(),
            value: None,
            description: None,
            disabled: false,
            checked: None,
            level: None,
            focused: false,
            children: vec![],
        };
        root.children.push(A11yNode {
            role: Role::Checkbox,
            label: "Done".into(),
            value: None,
            description: None,
            disabled: false,
            checked: Some(true),
            level: None,
            focused: false,
            children: vec![],
        });
        let cmds = vec![RenderCommand::fill(Rect::new(0.0, 0.0, 100.0, 50.0), Color::WHITE, 0.0)];
        let mut opts = HtmlOptions::new("Test <page>", &theme);
        opts.a11y = Some(&root);
        opts.caption = Some("caption");
        let html = render_html(&cmds, 100.0, 50.0, &opts);
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("<title>Test &lt;page&gt;</title>"));
        assert!(html.contains("@font-face"));
        assert!(html.contains("data:font/ttf;base64,"));
        assert!(html.contains("<svg xmlns"));
        assert!(html.contains("role=\"button\" aria-label=\"Save\""));
        assert!(html.contains("role=\"checkbox\" aria-label=\"Done\" aria-checked=\"true\""));
        assert!(html.contains("</html>"));
    }

    #[test]
    fn html_carries_effects_through_svg() {
        use cantle_ui_core::{Gradient, BoxShadow};
        let theme = Theme::light();
        let cmds = vec![
            RenderCommand::fill(Rect::new(0.0, 0.0, 100.0, 50.0), Color::rgb(10, 20, 30), 0.0),
            RenderCommand::gradient(Rect::new(10.0, 10.0, 80.0, 30.0), 6.0, Gradient::linear(90.0, Color::WHITE, Color::BLACK)),
            RenderCommand::shadows(Rect::new(10.0, 10.0, 80.0, 30.0), 6.0, vec![BoxShadow::drop(0.0, 4.0, 10.0, Color::rgba(0, 0, 0, 90))]),
            RenderCommand::BackdropBlur { rect: Rect::new(20.0, 15.0, 40.0, 20.0), radius: 4.0, blur: 6.0, tint: Color::rgba(255, 255, 255, 40) },
        ];
        let opts = HtmlOptions::new("Effects", &theme);
        let html = render_html(&cmds, 100.0, 50.0, &opts);
        assert!(html.contains("<linearGradient"));
        assert!(html.contains("feGaussianBlur"));
        assert!(html.contains("backdrop-filter: blur(6.00px)"));
        assert!(html.contains("isolation:isolate"));
    }

    #[test]
    fn a11y_roles_are_valid_aria() {
        // Every role maps to a non-empty ARIA role name.
        for role in [Role::Button, Role::Checkbox, Role::TextInput, Role::Heading, Role::Dialog, Role::Slider] {
            assert!(!role.aria().is_empty());
        }
        let _ = A11y::default();
    }
}
