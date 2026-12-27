//! Analytics dashboard demo: sidebar, KPI cards, an immediate-mode Canvas
//! chart, traffic-source progress bars, a data table and an activity feed.

use cantle_ui::prelude::*;

use super::tasks::sidebar;
use super::{caption, panel};

fn kpi(theme: &Theme, label: &str, value: &str, delta: &str, tone: Tone, icon_name: &'static str, icon_tone: Tone) -> Element {
    let (soft, fg) = match icon_tone {
        Tone::Accent => (theme.accent_soft, theme.accent),
        Tone::Success => (theme.success_soft, theme.success),
        Tone::Warning => (theme.warning_soft, theme.warning),
        Tone::Danger => (theme.danger_soft, theme.danger),
        Tone::Neutral => (theme.surface_alt, theme.text_muted),
    };
    panel(theme, 14.0, 8.0)
        .grow(1.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(8.0)
                .child(text(label.to_string()).text_style(TextStyle::Caption).color(theme.text_muted))
                .child(spacer())
                .child(
                    stack()
                        .width(30.0)
                        .height(30.0)
                        .align_items(Align::Center)
                        .justify(Justify::Center)
                        .style(Style::new().background(soft).radius(9.0))
                        .child(icon(icon_name, 16.0).color(fg)),
                ),
        )
        .child(text(value).font_size(25.0).font_weight(Weight::Bold).color(theme.text))
        .child(
            row()
                .gap(6.0)
                .align_items(Align::Center)
                .child(badge(delta).tone(tone))
                .child(text("vs last month").text_style(TextStyle::Caption).color(theme.text_faint)),
        )
}

/// Immediate-mode line chart drawn on a `Canvas` widget.
pub fn activity_chart(theme: &Theme, w: f32, h: f32) -> Element {
    let theme = theme.clone();
    canvas(w, h, move |g| {
        let (w, h) = (g.width, g.height);
        let left = 34.0;
        let right = 8.0;
        let top = 12.0;
        let bottom = 24.0;
        let pw = w - left - right;
        let ph = h - top - bottom;
        let base = top + ph;

        // Horizontal grid + y labels (0k .. 8k).
        for i in 0..=4 {
            let y = top + ph * i as f32 / 4.0;
            g.line(left, y, w - right, y, theme.border.fade(0.75), 1.0);
            let label = format!("{}k", 8 - i * 2);
            g.text(left - 28.0, y - 8.0, label, 10.5, Weight::Regular, theme.text_faint);
        }

        let a: [f32; 12] = [0.34, 0.42, 0.38, 0.55, 0.50, 0.63, 0.58, 0.71, 0.66, 0.82, 0.76, 0.90];
        let b: [f32; 12] = [0.22, 0.27, 0.31, 0.33, 0.38, 0.36, 0.43, 0.47, 0.51, 0.54, 0.59, 0.64];
        let n = a.len();
        let x_at = |i: usize| left + pw * i as f32 / (n - 1) as f32;
        let y_at = |v: f32| top + ph * (1.0 - v);

        // Soft area fill under series A: one hairline per pixel column.
        let steps = pw.round().max(2.0) as usize;
        for s in 0..steps {
            let t = s as f32 / (steps - 1) as f32 * (n - 1) as f32;
            let i = (t.floor() as usize).min(n - 2);
            let f = t - i as f32;
            let v = a[i] + (a[i + 1] - a[i]) * f;
            let x = left + s as f32;
            g.line(x, y_at(v), x, base, theme.accent.fade(0.11), 1.0);
        }

        let pts_b: Vec<(f32, f32)> = (0..n).map(|i| (x_at(i), y_at(b[i]))).collect();
        g.polyline(&pts_b, theme.success.fade(0.8), 2.0);
        let pts_a: Vec<(f32, f32)> = (0..n).map(|i| (x_at(i), y_at(a[i]))).collect();
        g.polyline(&pts_a, theme.accent, 2.6);
        for i in 0..n {
            g.circle(x_at(i), y_at(a[i]), 3.4, theme.surface);
            g.circle(x_at(i), y_at(a[i]), 2.3, theme.accent);
        }

        // Highlighted point with a guide line and a tooltip chip.
        let hi = 9;
        let (hx, hy) = (x_at(hi), y_at(a[hi]));
        g.line(hx, top, hx, base, theme.accent.fade(0.4), 1.0);
        g.circle(hx, hy, 6.5, theme.surface);
        g.circle(hx, hy, 4.2, theme.accent);
        let chip_w = 112.0;
        let chip_h = 38.0;
        let cx = (hx - chip_w * 0.5).clamp(left, w - right - chip_w);
        let cy = (hy - chip_h - 12.0).max(0.0);
        g.rect(cx, cy, chip_w, chip_h, theme.text, 8.0);
        g.text(cx + 10.0, cy + 3.0, "Thu · 8.2k users", 10.5, Weight::Medium, theme.surface);
        g.text(cx + 10.0, cy + 19.0, "+14.0% week over week", 9.5, Weight::Regular, theme.surface.fade(0.72));

        let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
        for i in (0..n).step_by(2) {
            g.text(x_at(i) - 9.0, base + 7.0, months[i], 10.5, Weight::Regular, theme.text_faint);
        }
    })
}

fn legend(theme: &Theme, color: Color, label: &str) -> Element {
    row()
        .gap(6.0)
        .align_items(Align::Center)
        .child(stack().width(8.0).height(8.0).style(Style::new().background(color).radius(4.0)))
        .child(text(label.to_string()).text_style(TextStyle::Caption).color(theme.text_muted))
}

fn source_row(theme: &Theme, name: &str, pct: f32, tone: Tone) -> Element {
    column()
        .fill_width()
        .gap(6.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text(name.to_string()).text_style(TextStyle::Label).color(theme.text))
                .child(spacer())
                .child(text(format!("{}%", (pct * 100.0).round() as i32)).text_style(TextStyle::Caption).color(theme.text_muted).font_weight(Weight::Medium)),
        )
        .child(progress(pct).tone(tone))
}

fn activity_row(theme: &Theme, initials: &str, tone: Tone, name: &str, action: &str, time: &str) -> Element {
    row()
        .fill_width()
        .gap(10.0)
        .align_items(Align::Center)
        .child(avatar(initials, 30.0).tone(tone))
        .child(
            column()
                .gap(0.0)
                .grow(1.0)
                .child(text(name.to_string()).text_style(TextStyle::Label).color(theme.text))
                .child(text(action.to_string()).text_style(TextStyle::Caption).color(theme.text_muted)),
        )
        .child(text(time.to_string()).text_style(TextStyle::Caption).color(theme.text_faint))
}

/// The dashboard screen.
pub fn dashboard(theme: Theme) -> Element {
    let side = sidebar(
        &theme,
        &[
            ("grid", "Overview", None),
            ("chart", "Analytics", None),
            ("layers", "Reports", None),
            ("user", "Customers", None),
            ("mail", "Messages", Some("4")),
            ("settings", "Settings", None),
        ],
        0,
        "Cantle Cloud",
        "live",
    );

    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(10.0)
        .child(
            column()
                .gap(2.0)
                .child(text("Overview").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "Product analytics · March 2026")),
        )
        .child(spacer())
        .child(button("Last 30 days").icon("calendar").variant(ButtonVariant::Secondary))
        .child(button("Export").icon("download").variant(ButtonVariant::Primary));

    let kpis = row()
        .fill_width()
        .gap(14.0)
        .child(kpi(&theme, "Revenue", "$48,290", "+12.4%", Tone::Success, "trend-up", Tone::Accent))
        .child(kpi(&theme, "Active users", "8,421", "+3.2%", Tone::Success, "user", Tone::Success))
        .child(kpi(&theme, "Conversion", "3.84%", "−0.4%", Tone::Danger, "target", Tone::Danger))
        .child(kpi(&theme, "Avg. response", "42 ms", "−18%", Tone::Success, "bolt", Tone::Warning));

    let chart_card = panel(&theme, 18.0, 10.0)
        .grow(1.0)
        .height(292.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(10.0)
                .child(
                    column()
                        .gap(1.0)
                        .child(text("Weekly active users").text_style(TextStyle::Subheading).color(theme.text))
                        .child(caption(&theme, "Unique users per day, last 12 weeks")),
                )
                .child(spacer())
                .child(legend(&theme, theme.accent, "This quarter"))
                .child(legend(&theme, theme.success, "Last quarter")),
        )
        .child(activity_chart(&theme, 562.0, 196.0));

    let sources_card = panel(&theme, 18.0, 14.0)
        .width(300.0)
        .height(292.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text("Traffic sources").text_style(TextStyle::Subheading).color(theme.text))
                .child(spacer())
                .child(badge("Live").tone(Tone::Success)),
        )
        .child(source_row(&theme, "Direct", 0.42, Tone::Accent))
        .child(source_row(&theme, "Organic search", 0.28, Tone::Success))
        .child(source_row(&theme, "Social", 0.18, Tone::Warning))
        .child(source_row(&theme, "Referral", 0.12, Tone::Neutral))
        .child(spacer())
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .align_items(Align::Center)
                .padding(10.0)
                .style(Style::new().background(theme.accent_soft).radius(theme.radius_md))
                .child(icon("sparkles", 16.0).color(theme.accent))
                .child(text("AI insight: Social traffic grew 2.1× after the launch post.").text_style(TextStyle::Caption).color(theme.accent).font_weight(Weight::Medium).grow(1.0)),
        );

    let table_card = panel(&theme, 18.0, 10.0)
        .grow(1.0)
        .height(256.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text("Recent transactions").text_style(TextStyle::Subheading).color(theme.text))
                .child(spacer())
                .child(button("View all").variant(ButtonVariant::Ghost).button_size(ButtonSize::Small).icon("arrow-right")),
        )
        .child(table(
            vec![
                TableColumn { title: "Customer".into(), width: Some(180.0), align: TextAlign::Left },
                TableColumn { title: "Plan".into(), width: Some(110.0), align: TextAlign::Left },
                TableColumn { title: "Amount".into(), width: Some(110.0), align: TextAlign::Right },
                TableColumn { title: "Status".into(), width: Some(120.0), align: TextAlign::Left },
            ],
            vec![
                vec!["Northwind Labs".into(), "Team".into(), "$1,240.00".into(), "Paid".into()],
                vec!["Aster Studio".into(), "Pro".into(), "$480.00".into(), "Paid".into()],
                vec!["Kestrel & Co".into(), "Enterprise".into(), "$4,900.00".into(), "Pending".into()],
                vec!["Mintline".into(), "Starter".into(), "$120.00".into(), "Paid".into()],
            ],
        ));

    let activity_card = panel(&theme, 18.0, 12.0)
        .width(300.0)
        .height(256.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text("Team activity").text_style(TextStyle::Subheading).color(theme.text))
                .child(spacer())
                .child(icon("clock", 16.0).color(theme.text_faint)),
        )
        .child(activity_row(&theme, "MK", Tone::Success, "Maya Kaya", "Shipped the new dashboard", "2m"))
        .child(activity_row(&theme, "JT", Tone::Warning, "Jonas Tan", "Opened PR #128 for review", "18m"))
        .child(activity_row(&theme, "SL", Tone::Neutral, "Sofia Lind", "Commented on the design tokens", "1h"))
        .child(spacer())
        .child(button("View all activity").variant(ButtonVariant::Ghost).button_size(ButtonSize::Small).icon("arrow-right").fill_width());

    let main = column()
        .grow(1.0)
        .fill_height()
        .padding_each(22.0, 26.0, 18.0, 26.0)
        .gap(12.0)
        .child(header)
        .child(kpis)
        .child(row().fill_width().gap(14.0).child(chart_card).child(sources_card))
        .child(row().fill_width().gap(14.0).child(table_card).child(activity_card));

    row()
        .fill_width()
        .fill_height()
        .style(Style::new().background(theme.bg))
        .child(side)
        .child(main)
}
