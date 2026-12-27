//! Virtual list demo: 100,000 rows with only the visible window painted, so
//! the frame stays flat no matter how far the user scrolls.

use cantle_ui::prelude::*;

use super::{brand_mark, caption, chip as tag, overline, panel};

/// Number of rows in the demo list.
pub const ROWS: usize = 100_000;
/// Height of one row in logical pixels.
pub const ROW_H: f32 = 44.0;

/// The virtual-list screen.
pub fn virtual_screen(theme: Theme) -> Element {
    let selected: Signal<Option<usize>> = Signal::new(Some(3));
    let selection_label = {
        let refs: Vec<&dyn Track> = vec![&selected];
        let selected = selected.clone();
        computed(&refs, move || match selected.get() {
            Some(i) => format!("Row #{:06} selected · index {i}", i + 1),
            None => "No row selected — click one or use the arrow keys".to_string(),
        })
    };
    let visible_label = {
        let refs: Vec<&dyn Track> = vec![&selected];
        let selected = selected.clone();
        computed(&refs, move || {
            let row = selected.get().unwrap_or(0);
            // Deterministic pseudo-metrics so the readout changes with the row.
            let latency = 0.4 + ((row * 37) % 23) as f32 / 10.0;
            format!("latency {latency:.1} ms · {} events", 1_200 + (row * 13) % 8_800)
        })
    };

    let list = {
        let mut el = virtual_list(ROWS, ROW_H, |i| format!("Event #{:06} · {}", i + 1, ["Page view", "Sign up", "Purchase", "Invite", "Export"][i % 5]))
            .fill_width()
            .height(638.0)
            .row_subtitle(|i| format!("{} · {} · {}", ["web", "ios", "android", "api"][i % 4], ["Istanbul", "Berlin", "Tokyo", "Austin", "São Paulo"][i % 5], format!("{} ms", 120 + (i * 7) % 880)));
        if let Widget::VirtualList(p) = &mut el.widget {
            p.selected = selected.clone();
        }
        el
    };

    let reset = {
        let selected = selected.clone();
        move || selected.set(None)
    };

    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(12.0)
        .child(brand_mark(&theme, 36.0))
        .child(
            column()
                .gap(1.0)
                .child(text("Cantle Virtual List").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "100,000 rows · only the visible window is laid out and painted")),
        )
        .child(spacer())
        .child(tag("100,000 rows", Tone::Accent))
        .child(button("Clear selection").icon("x").variant(ButtonVariant::Secondary).on_click(reset));

    let list_card = panel(&theme, 14.0, 10.0)
        .grow(1.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(10.0)
                .child(icon("layers", 16.0).color(theme.accent))
                .child(text(selection_label).text_style(TextStyle::Label).color(theme.text))
                .child(spacer())
                .child(text(visible_label).text_style(TextStyle::Caption).color(theme.text_faint)),
        )
        .child(divider().fill_width())
        .child(list);

    let stats = panel(&theme, 16.0, 12.0)
        .width(300.0)
        .child(overline(&theme, "WHY IT STAYS FAST"))
        .child(
            row()
                .fill_width()
                .gap(14.0)
                .align_items(Align::Center)
                .child(
                    stack()
                        .width(64.0)
                        .height(64.0)
                        .align_items(Align::Center)
                        .justify(Justify::Center)
                        .style(Style::new().background(theme.accent_soft).radius(16.0))
                        .child(text("16").font_size(24.0).font_weight(Weight::Bold).color(theme.accent)),
                )
                .child(
                    column()
                        .gap(1.0)
                        .grow(1.0)
                        .child(text("rows on screen at once").text_style(TextStyle::Label).color(theme.text))
                        .child(caption(&theme, "of 100,000 — only these become commands")),
                ),
        )
        .child(divider().fill_width())
        .child(
            column()
                .fill_width()
                .gap(4.0)
                .child(text("Frame time by list size").text_style(TextStyle::Label).color(theme.text))
                .child(sparkline(vec![0.30, 0.31, 0.30, 0.32, 0.31, 0.33, 0.32, 0.33, 0.34, 0.33, 0.34, 0.34]).size(264.0).height(48.0).tone(Tone::Success))
                .child(caption(&theme, "1k to 1M rows: flat, because paint cost depends on the viewport, not the data.")),
        )
        .child(divider().fill_width())
        .child(
            column()
                .fill_width()
                .gap(6.0)
                .child(text("Built in").text_style(TextStyle::Label).color(theme.text))
                .child(caption(&theme, "Scroll with the wheel or trackpad, drag the scrollbar, jump with Page Up / Page Down, select with the arrow keys.")),
        )
        .child(spacer())
        .child(
            alert("Constant memory")
                .hint("Rows are generated on demand from their index — no row widgets are allocated up front.")
                .tone(Tone::Accent),
        );

    let body = row().fill_width().grow(1.0).gap(14.0).align_items(Align::Stretch).child(list_card).child(stats);

    column()
        .fill_width()
        .fill_height()
        .padding(22.0)
        .gap(12.0)
        .style(Style::new().background(theme.bg))
        .child(header)
        .child(body)
}
