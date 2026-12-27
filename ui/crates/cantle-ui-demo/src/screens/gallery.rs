//! Widget gallery: every widget kind in one tall page (light and dark).

use cantle_ui::prelude::*;

use super::{brand_mark, caption, chip, overline, panel, GALLERY_H};

/// Card with a title, a hint line and a body column.
fn section(theme: &Theme, title: &str, hint: &str) -> Element {
    panel(theme, 20.0, 14.0)
        .grow(1.0)
        .child(
            column()
                .gap(2.0)
                .child(text(title).text_style(TextStyle::Heading).color(theme.text))
                .child(caption(theme, hint)),
        )
}

fn row_of(children: Vec<Element>) -> Element {
    row().fill_width().gap(10.0).align_items(Align::Center).children(children)
}

fn typography(theme: &Theme) -> Element {
    let spans = vec![
        span("Rich text: ").color(theme.text_muted),
        span("bold").weight(Weight::Bold),
        span(" and "),
        span("accent colored").color(theme.accent).weight(Weight::Medium),
        span(" spans in one paragraph, "),
        span("plus a larger word").size(18.0).weight(Weight::Medium),
        span("."),
    ];
    section(theme, "Typography", "Eight text styles plus inline rich text spans")
        .child(text("Display · 34 bold").text_style(TextStyle::Display).color(theme.text))
        .child(text("Title · 26 bold").text_style(TextStyle::Title).color(theme.text))
        .child(text("Heading · 19 medium").text_style(TextStyle::Heading).color(theme.text))
        .child(text("Subheading · 16 medium").text_style(TextStyle::Subheading).color(theme.text))
        .child(
            text("Body · 14.5 regular. The quick brown fox jumps over the lazy dog while the layout engine measures every line.")
                .text_style(TextStyle::Body)
                .color(theme.text_muted),
        )
        .child(text("Label · 13.5 medium").text_style(TextStyle::Label).color(theme.text))
        .child(text("Caption · 12 regular, muted secondary text").text_style(TextStyle::Caption).color(theme.text_muted))
        .child(text("OVERLINE · 11 BOLD").text_style(TextStyle::Overline).color(theme.accent))
        .child(rich_text(spans).text_style(TextStyle::Body).color(theme.text))
}

fn buttons(theme: &Theme) -> Element {
    section(theme, "Buttons", "Five variants, three sizes, icons and disabled states")
        .child(row_of(vec![
            button("Primary").variant(ButtonVariant::Primary),
            button("Secondary").variant(ButtonVariant::Secondary),
            button("Soft").variant(ButtonVariant::Soft),
            button("Ghost").variant(ButtonVariant::Ghost),
            button("Danger").variant(ButtonVariant::Danger),
        ]))
        .child(row_of(vec![
            button("Small").variant(ButtonVariant::Primary).button_size(ButtonSize::Small),
            button("With icon").variant(ButtonVariant::Secondary).icon("download"),
            button("Large").variant(ButtonVariant::Primary).button_size(ButtonSize::Large).icon("arrow-right"),
            button("Small soft").variant(ButtonVariant::Soft).button_size(ButtonSize::Small).icon("sparkles"),
        ]))
        .child(row_of(vec![
            button("Disabled").variant(ButtonVariant::Primary).disabled(true),
            button("Disabled").variant(ButtonVariant::Secondary).disabled(true),
            button("Disabled").variant(ButtonVariant::Ghost).disabled(true),
            button("Danger soft").variant(ButtonVariant::Danger).button_size(ButtonSize::Small).icon("trash"),
        ]))
        .child(row_of(vec![
            icon_button("search", "Search"),
            icon_button("bell", "Notifications").variant(ButtonVariant::Soft),
            icon_button("settings", "Settings").variant(ButtonVariant::Secondary),
            icon_button("trash", "Delete").variant(ButtonVariant::Danger),
            icon_button("edit", "Edit").style(Style::new().background(theme.accent_soft)),
            caption(theme, "Icon buttons · ghost, soft, secondary, danger"),
        ]))
}

fn badges_and_avatars(theme: &Theme) -> Element {
    section(theme, "Badges & avatars", "Five tones, status dots and initials avatars")
        .child(overline(theme, "BADGES"))
        .child(row_of(vec![
            badge("Neutral").tone(Tone::Neutral),
            badge("Accent").tone(Tone::Accent),
            badge("Success").tone(Tone::Success),
            badge("Warning").tone(Tone::Warning),
            badge("Danger").tone(Tone::Danger),
            badge("Live").tone(Tone::Success).dot(true),
            badge("3 new").tone(Tone::Accent).dot(true),
        ]))
        .child(overline(theme, "AVATARS"))
        .child(row_of(vec![
            avatar("AE", 28.0).tone(Tone::Accent),
            avatar("MK", 36.0).tone(Tone::Success).online(true),
            avatar("JT", 44.0).tone(Tone::Warning).online(true),
            avatar("SL", 52.0).tone(Tone::Danger),
            avatar("+3", 36.0).tone(Tone::Neutral),
        ]))
        .child(row_of(vec![
            icon_button("bell", "Notifications"),
            badge("4").tone(Tone::Danger),
            caption(theme, "Badges also work as counters next to icon buttons"),
        ]))
}

fn inputs(theme: &Theme) -> Element {
    let name = signal("Alex Rivera".to_string());
    let email = signal("alex@cantle.dev".to_string());
    let bad = signal("alex@".to_string());
    let locked = signal("Workspace owner".to_string());
    let pw = signal("correct-horse".to_string());
    let bio = signal("Building interfaces with Cantle UI.".to_string());
    section(theme, "Text inputs", "Default, icon, error, disabled, masked and multiline")
        .child(
            row().fill_width().gap(12.0)
                .child(column().gap(6.0).grow(1.0).child(caption(theme, "Default")).child(text_input(&name, "Full name").fill_width()))
                .child(column().gap(6.0).grow(1.0).child(caption(theme, "With icon")).child(text_input(&email, "you@company.com").icon("mail").fill_width())),
        )
        .child(
            row().fill_width().gap(12.0)
                .child(column().gap(6.0).grow(1.0).child(caption(theme, "Error")).child(text_input(&bad, "you@company.com").icon("mail").error(true).fill_width()))
                .child(column().gap(6.0).grow(1.0).child(caption(theme, "Disabled")).child(text_input(&locked, "").icon("lock").disabled(true).fill_width())),
        )
        .child(column().gap(6.0).fill_width().child(caption(theme, "Masked (password)")).child(text_input(&pw, "Password").icon("lock").mask(true).fill_width()))
        .child(column().gap(6.0).fill_width().child(caption(theme, "Text area · 2 rows")).child(text_area(&bio, "Tell us about your project", 2).fill_width()))
}

fn selection(theme: &Theme) -> Element {
    let updates = signal(true);
    let digest = signal(false);
    let notify = signal(true);
    let autosave = signal(false);
    let plan = signal(1usize);
    let volume = signal(64.0f32);
    section(theme, "Selection controls", "Checkbox, switch, radio group and slider")
        .child(
            column().gap(8.0)
                .child(checkbox(&updates, "Email me product updates"))
                .child(checkbox(&digest, "Send the weekly digest")),
        )
        .child(
            column().gap(10.0)
                .child(switch(&notify, "Desktop notifications"))
                .child(switch(&autosave, "Auto-save drafts")),
        )
        .child(
            row().gap(18.0).align_items(Align::Center)
                .child(radio(&plan, 0, "Starter"))
                .child(radio(&plan, 1, "Team"))
                .child(radio(&plan, 2, "Enterprise")),
        )
        .child(
            row().fill_width().gap(12.0).align_items(Align::Center)
                .child(caption(theme, "Volume"))
                .child(slider(&volume, 0.0, 100.0, 1.0).grow(1.0))
                .child(badge(reactive(&volume, |v| format!("{:.0}%", v))).tone(Tone::Accent)),
        )
}

fn overlays_card(theme: &Theme) -> Element {
    let dd_sel = signal(1usize);
    let dd_open = signal(true);
    let opts: Vec<String> = ["Design", "Engineering", "Marketing", "Operations"].iter().map(|s| s.to_string()).collect();
    let items = vec![
        MenuItem { label: "Duplicate".into(), icon: Some("edit"), shortcut: Some("Ctrl D".into()), disabled: false, danger: false },
        MenuItem { label: "Move to folder".into(), icon: Some("folder"), shortcut: None, disabled: false, danger: false },
        MenuItem { label: "Share".into(), icon: Some("send"), shortcut: Some("Ctrl S".into()), disabled: true, danger: false },
        MenuItem { label: "Delete".into(), icon: Some("trash"), shortcut: Some("Del".into()), disabled: false, danger: true },
    ];
    section(theme, "Dropdown, menu & tooltip", "Popups paint above their neighbours in the same frame")
        .child(
            row().fill_width().gap(20.0).align_items(Align::Start)
                .child(
                    column().gap(6.0).width(250.0)
                        .child(caption(theme, "Dropdown · open"))
                        .child(dropdown(opts, &dd_sel, &dd_open).fill_width())
                        .child(spacer().height(150.0)),
                )
                .child(
                    column().gap(6.0).width(250.0)
                        .child(caption(theme, "Menu · shortcuts, disabled, danger"))
                        .child(menu(items)),
                )
                .child(
                    column().gap(6.0).grow(1.0)
                        .child(caption(theme, "Tooltip"))
                        .child(tooltip("Tooltips show while the info icon is hovered.")),
                ),
        )
}

fn tabs_and_progress(theme: &Theme) -> Element {
    let t1 = signal(1usize);
    let t2 = signal(0usize);
    let names: Vec<String> = ["Overview", "Analytics", "Reports", "Settings"].iter().map(|s| s.to_string()).collect();
    let pills: Vec<String> = ["All", "Open", "Done"].iter().map(|s| s.to_string()).collect();
    let bar = |label: &str, value: f32, tone: Tone, color: Color| {
        row().fill_width().gap(12.0).align_items(Align::Center)
            .child(text(label.to_string()).text_style(TextStyle::Caption).color(theme.text_muted).width(72.0))
            .child(progress(value).tone(tone).grow(1.0))
            .child(text(format!("{:.0}%", value * 100.0)).text_style(TextStyle::Caption).color(color).font_weight(Weight::Medium).width(40.0))
    };
    section(theme, "Tabs, progress & spinners", "Underline and pill tabs, four tones, three spinner sizes")
        .child(tabs(names, &t1))
        .child(tabs(pills, &t2).tabs_variant(TabsVariant::Pills))
        .child(
            column().gap(10.0).fill_width()
                .child(bar("Storage", 0.72, Tone::Accent, theme.text))
                .child(bar("Builds", 0.46, Tone::Success, theme.text))
                .child(bar("Quota", 0.88, Tone::Warning, theme.text))
                .child(bar("Errors", 0.24, Tone::Danger, theme.text)),
        )
        .child(
            row().gap(16.0).align_items(Align::Center)
                .child(spinner(16.0))
                .child(spinner(24.0))
                .child(spinner(32.0))
                .child(caption(theme, "Spinners · 16, 24 and 32 px")),
        )
}

fn table_and_list(theme: &Theme) -> Element {
    let columns = vec![
        TableColumn { title: "Member".into(), width: Some(170.0), align: TextAlign::Left },
        TableColumn { title: "Role".into(), width: Some(130.0), align: TextAlign::Left },
        TableColumn { title: "Status".into(), width: None, align: TextAlign::Left },
        TableColumn { title: "Joined".into(), width: Some(96.0), align: TextAlign::Right },
    ];
    let rows = vec![
        vec!["Alex Rivera".into(), "Design lead".into(), "Active".into(), "Mar 2024".into()],
        vec!["Mina Kaya".into(), "Engineer".into(), "Active".into(), "Jun 2024".into()],
        vec!["Jonas Tan".into(), "Product".into(), "Invited".into(), "Jan 2025".into()],
        vec!["Sara Lind".into(), "Data".into(), "Active".into(), "Feb 2025".into()],
    ];
    let sel = signal(0usize);
    let items = vec![
        ListItem { title: "Alex Rivera".into(), subtitle: Some("alex@cantle.dev".into()), trailing: Some("Online".into()), icon: Some("user"), tone: Some(Tone::Success) },
        ListItem { title: "Design review".into(), subtitle: Some("Today · 14:30".into()), trailing: Some("30 min".into()), icon: Some("calendar"), tone: None },
        ListItem { title: "Invoice 2041".into(), subtitle: Some("Paid via card".into()), trailing: Some("$1,280".into()), icon: Some("mail"), tone: Some(Tone::Accent) },
    ];
    section(theme, "Table & list", "Striped table rows and an icon list with trailing meta")
        .child(table(columns, rows).fill_width())
        .child(list(items, &sel, 52.0).fill_width())
        .child(
            row().gap(12.0)
                .child(image(148.0, 76.0, "Cover").tone(Tone::Accent))
                .child(image(148.0, 76.0, "Avatar").tone(Tone::Success))
                .child(image(148.0, 76.0, "Screenshot").tone(Tone::Warning)),
        )
}

fn scroll_and_layout(theme: &Theme) -> Element {
    let mut rows = Vec::new();
    for i in 1..=8 {
        rows.push(
            row().fill_width().gap(10.0).align_items(Align::Center)
                .child(badge(format!("{:02}", i)).tone(if i % 3 == 0 { Tone::Accent } else { Tone::Neutral }))
                .child(text(format!("Scrollable row {i} — drag or wheel inside this box")).text_style(TextStyle::Body).color(theme.text)),
        );
    }
    let mut tiles = Vec::new();
    for (i, name) in ["Stack", "Grid", "Card", "Spacer", "Divider", "Wrap"].iter().enumerate() {
        tiles.push(
            column().gap(2.0).padding(10.0).style(Style::new().background(theme.surface_alt).radius(theme.radius_md))
                .child(text(format!("0{}", i + 1)).text_style(TextStyle::Caption).color(theme.text_faint))
                .child(text(name.to_string()).text_style(TextStyle::Label).color(theme.text).font_weight(Weight::Medium)),
        );
    }
    section(theme, "Scroll & layout", "Scroll container with a clipped viewport, plus a 3-column grid")
        .child(column().gap(6.0).fill_width().child(caption(theme, "Scroll · 110 px viewport, 8 rows of content")).child(scroll().height(110.0).fill_width().child(column().gap(8.0).fill_width().children(rows))))
        .child(caption(theme, "Grid · 3 columns, 8 px gap"))
        .child(grid(3, 8.0).fill_width().children(tiles))
        .child(divider())
        .child(row().gap(10.0).align_items(Align::Center).child(icon("layers", 16.0).color(theme.accent)).child(caption(theme, "Every tile, row and divider above is a node in the same arena.")))
}

fn canvas_card(theme: &Theme) -> Element {
    let t = theme.clone();
    let chart = canvas(500.0, 150.0, move |g| {
        let w = g.width;
        let h = g.height;
        let bars = [0.38, 0.52, 0.44, 0.61, 0.73, 0.58, 0.81, 0.69, 0.9, 0.77, 0.86, 0.96];
        let n = bars.len() as f32;
        let gap = 8.0;
        let bw = (w - gap * (n - 1.0)) / n;
        for (i, v) in bars.iter().enumerate() {
            let x = i as f32 * (bw + gap);
            let bh = v * (h - 10.0);
            let y = h - bh;
            let color = if i == bars.len() - 1 { t.accent } else { t.accent.fade(0.28 + 0.5 * v) };
            g.rect(x, y, bw, bh, color, 5.0);
        }
        g.line(0.0, h, w, h, t.border_strong, 1.0);
    });
    section(theme, "Canvas & icons", "Immediate-mode drawing commands translated into render commands")
        .child(chart)
        .child(
            row().fill_width().gap(14.0).align_items(Align::Center)
                .child(icon("sparkles", 20.0).color(theme.accent))
                .child(icon("bolt", 20.0).color(theme.warning))
                .child(icon("shield-check", 20.0).color(theme.success))
                .child(icon("cpu", 20.0).color(theme.text_muted))
                .child(icon("database", 20.0).color(theme.text_muted))
                .child(icon("globe", 20.0).color(theme.text_muted))
                .child(caption(theme, "Vector icons · 16 × 16 design grid, stroked at any size")),
        )
}

/// The full gallery.
pub fn gallery(theme: Theme) -> Element {
    let mode_label = match theme.mode {
        ThemeMode::Light => "Light",
        ThemeMode::Dark => "Dark",
    };
    let header = row().fill_width().align_items(Align::Center).gap(14.0)
        .child(brand_mark(&theme, 44.0))
        .child(
            column().gap(2.0)
                .child(text("Cantle UI · Widget Gallery").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "Every widget kind and state, built once as a declarative tree and rendered by cantle-ui-render.")),
        )
        .child(spacer())
        .child(chip(format!("{mode_label} theme"), Tone::Accent))
        .child(chip("1200 × 2420", Tone::Neutral));

    column()
        .width(1200.0)
        .height(GALLERY_H)
        .padding(28.0)
        .gap(16.0)
        .style(Style::new().background(theme.bg))
        .child(header)
        .child(row().fill_width().gap(16.0).align_items(Align::Start).child(typography(&theme)).child(buttons(&theme)))
        .child(row().fill_width().gap(16.0).align_items(Align::Start).child(badges_and_avatars(&theme)).child(inputs(&theme)))
        .child(row().fill_width().gap(16.0).align_items(Align::Start).child(selection(&theme)).child(overlays_card(&theme)))
        .child(row().fill_width().gap(16.0).align_items(Align::Start).child(tabs_and_progress(&theme)).child(table_and_list(&theme)))
        .child(row().fill_width().gap(16.0).align_items(Align::Start).child(scroll_and_layout(&theme)).child(canvas_card(&theme)))
        .child(
            row().fill_width().align_items(Align::Center).gap(8.0)
                .child(icon("info", 14.0).color(theme.text_faint))
                .child(caption(&theme, "Dialog, Sheet and Toast are shown on the overlays screen. All widgets above share one arena, one theme and one layout pass.")),
        )
}
