//! Kitchen sink: every extended component in one screen — segmented control,
//! rating, number input, collapsible, alert, chip, pagination, breadcrumb,
//! color picker, stepper, virtual list, circular progress and sparkline.

use cantle_ui::prelude::*;

use super::{brand_mark, caption, overline, panel};

fn section_title(theme: &Theme, title: &str, hint: &str) -> Element {
    row()
        .fill_width()
        .align_items(Align::Center)
        .child(text(title.to_string()).text_style(TextStyle::Subheading).color(theme.text))
        .child(spacer())
        .child(text(hint.to_string()).text_style(TextStyle::Caption).color(theme.text_faint))
}

fn labeled(theme: &Theme, label: &str, control: Element) -> Element {
    column()
        .fill_width()
        .gap(5.0)
        .child(text(label.to_string()).text_style(TextStyle::Caption).color(theme.text_muted))
        .child(control)
}

/// Palette ramps generated from the theme seed, drawn on an immediate-mode
/// canvas so the strip stays a handful of commands.
fn token_strip(theme: &Theme) -> Element {
    let theme = theme.clone();
    canvas(1104.0, 52.0, move |g| {
        let ramps: [(&str, &Ramp); 5] = [
            ("Primary", &theme.palette.primary),
            ("Secondary", &theme.palette.secondary),
            ("Success", &theme.palette.success),
            ("Warning", &theme.palette.warning),
            ("Danger", &theme.palette.danger),
        ];
        let col_w = g.width / ramps.len() as f32;
        for (i, (name, ramp)) in ramps.iter().enumerate() {
            let x0 = i as f32 * col_w;
            g.text(x0, 0.0, *name, 10.5, Weight::Medium, theme.text_faint);
            let sw = (col_w - 14.0) / ramp.shades.len() as f32;
            for (j, c) in ramp.shades.iter().enumerate() {
                g.rect(x0 + j as f32 * sw, 16.0, sw - 2.0, 20.0, *c, 5.0);
            }
            let steps = Ramp::STEPS;
            g.text(x0, 39.0, format!("50  300  {}  700  950", steps[5]), 9.5, Weight::Regular, theme.text_faint);
        }
    })
}

/// The kitchen-sink screen.
pub fn kitchen_sink(theme: Theme) -> Element {
    let view = Signal::new(0usize);
    let stars = Signal::new(4u8);
    let quantity = Signal::new(12.0f32);
    let open = Signal::new(true);
    let open_second = Signal::new(false);
    let page = Signal::new(2usize);
    let color = Signal::new(theme.accent);
    let step = Signal::new(1usize);
    let filter_a = Signal::new(true);
    let filter_b = Signal::new(false);
    let filter_c = Signal::new(true);

    let hex = {
        let refs: Vec<&dyn Track> = vec![&color];
        let color = color.clone();
        computed(&refs, move || {
            let c = color.get();
            format!("#{:02X}{:02X}{:02X} · alpha {}", c.r, c.g, c.b, c.a)
        })
    };
    let qty_label = {
        let refs: Vec<&dyn Track> = vec![&quantity];
        let quantity = quantity.clone();
        computed(&refs, move || format!("{} seats", quantity.get().round() as i32))
    };

    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(12.0)
        .child(brand_mark(&theme, 36.0))
        .child(
            column()
                .gap(1.0)
                .child(text("Cantle Kitchen Sink").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "Thirteen extended components, every one keyboard accessible and themed from the same tokens")),
        )
        .child(spacer())
        .child(badge("13 components").tone(Tone::Accent))
        .child(button("Docs").icon("arrow-up-right").variant(ButtonVariant::Secondary));

    // ------------------------------------------------------------- Column 1
    let inputs = panel(&theme, 14.0, 10.0)
        .fill_width()
        .child(section_title(&theme, "Inputs", "Segmented · Rating · Number"))
        .child(labeled(
            &theme,
            "Billing period",
            segmented(vec!["Monthly".into(), "Quarterly".into(), "Yearly".into()], &view),
        ))
        .child(
            row()
                .fill_width()
                .gap(14.0)
                .child(labeled(&theme, "Plan rating", rating(&stars, 5)))
                .child(labeled(&theme, "Seats", number_input(&quantity, 1.0, 250.0, 1.0).grow(1.0)))
        )
        .child(text(qty_label).text_style(TextStyle::Caption).color(theme.text_faint));

    let chips = panel(&theme, 14.0, 10.0)
        .fill_width()
        .child(section_title(&theme, "Chips", "Toggle · remove"))
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .child(chip("Design").tone(Tone::Accent).selected_signal(&filter_a))
                .child(chip("Engineering").tone(Tone::Success).selected_signal(&filter_b))
                .child(chip("Research").tone(Tone::Warning).selected_signal(&filter_c))
                .child(chip("Ops").tone(Tone::Neutral)),
        )
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .child(chip("v2.4").tone(Tone::Neutral).dismissible(true))
                .child(chip("beta").tone(Tone::Accent).dismissible(true))
                .child(chip("stable").tone(Tone::Success).dismissible(true)),
        );

    let alerts = panel(&theme, 14.0, 10.0)
        .fill_width()
        .child(section_title(&theme, "Alerts", "Tone · dismiss"))
        .child(
            alert("Deployment ready")
                .hint("The preview build passed all 232 checks in 41 seconds.")
                .tone(Tone::Success)
                .dismissible(true),
        )
        .child(alert("Review requested").tone(Tone::Accent));

    // ------------------------------------------------------------- Column 2
    let disclosure = panel(&theme, 14.0, 10.0)
        .fill_width()
        .child(section_title(&theme, "Collapsible", "Open · closed"))
        .child(
            collapsible("Rendering pipeline", &open)
                .fill_width()
                .hint("How commands become pixels")
                .child(
                    column()
                        .gap(4.0)
                        .padding_each(0.0, 4.0, 10.0, 4.0)
                        .child(caption(&theme, "Layout, paint, damage merge, CPU rasterizer."))
                        .child(caption(&theme, "Static subtrees are cached as display-list slices.")),
                ),
        )
        .child(divider().fill_width())
        .child(
            collapsible("Advanced options", &open_second)
                .fill_width()
                .hint("Hidden until expanded")
                .child(caption(&theme, "Nothing to see until this section is opened.")),
        );

    let nav = panel(&theme, 14.0, 12.0)
        .fill_width()
        .child(section_title(&theme, "Navigation", "Breadcrumb · Pagination"))
        .child(breadcrumb(vec!["Workspace".into(), "Projects".into(), "Cantle UI".into(), "Components".into()]))
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(pagination(&page, 9))
                .child(spacer())
                .child(overline(&theme, "STEP 2 OF 4")),
        )
        .child(stepper(vec!["Draft".into(), "Review".into(), "Build".into(), "Ship".into()], &step));

    let progress_card = panel(&theme, 14.0, 12.0)
        .fill_width()
        .child(section_title(&theme, "Progress", "Rings · Sparkline"))
        .child(
            row()
                .fill_width()
                .gap(18.0)
                .align_items(Align::Center)
                .child(circular_progress(0.72).size(62.0).thickness(7.0).tone(Tone::Accent))
                .child(circular_progress(0.48).size(62.0).thickness(7.0).tone(Tone::Success))
                .child(circular_progress(0.91).size(62.0).thickness(7.0).tone(Tone::Warning))
                .child(sparkline(vec![0.20, 0.34, 0.28, 0.46, 0.42, 0.58, 0.52, 0.70, 0.64, 0.80, 0.76, 0.92]).size(150.0).height(46.0).tone(Tone::Accent)),
        );

    // ------------------------------------------------------------- Column 3
    let color_card = panel(&theme, 14.0, 10.0)
        .fill_width()
        .child(section_title(&theme, "Color picker", "HSV + alpha"))
        .child(
            row()
                .fill_width()
                .gap(14.0)
                .align_items(Align::Center)
                .child(color_picker(&color).size(212.0).height(158.0))
                .child(
                    column()
                        .gap(8.0)
                        .grow(1.0)
                        .child(stack().width(64.0).height(64.0).style(Style::new().background(color.get()).radius(14.0).border(1.0, theme.border)))
                        .child(text(hex).text_style(TextStyle::Caption).color(theme.text_muted)),
                ),
        );

    let virtual_card = panel(&theme, 14.0, 10.0)
        .fill_width()
        .child(section_title(&theme, "Virtual list", "40 rows · 30 px"))
        .child(
            virtual_list(40, 30.0, |i| format!("Component #{:02} · {}", i + 1, ["Button", "Card", "Dialog", "Toast", "Table"][i % 5]))
                .fill_width()
                .height(186.0)
                .row_subtitle(|i| format!("{} props · {} bytes", 6 + i % 5, 512 + i * 37)),
        );

    let col1 = column().width(352.0).gap(12.0).child(inputs).child(chips).child(alerts);
    let col2 = column().width(352.0).gap(12.0).child(disclosure).child(nav).child(progress_card);
    let col3 = column().grow(1.0).gap(12.0).child(color_card).child(virtual_card);

    let body = row().fill_width().grow(1.0).gap(14.0).child(col1).child(col2).child(col3);

    let tokens = panel(&theme, 14.0, 8.0)
        .fill_width()
        .child(section_title(
            &theme,
            "Theme tokens",
            &format!(
                "Palette ramps from one seed · radius {:.0}/{:.0}/{:.0}/{:.0} · density {:?} · motion {:.1}x",
                theme.radius_sm, theme.radius_md, theme.radius_lg, theme.radius_xl, theme.density, theme.motion_scale
            ),
        ))
        .child(token_strip(&theme));

    column()
        .fill_width()
        .fill_height()
        .padding(22.0)
        .gap(12.0)
        .style(Style::new().background(theme.bg))
        .child(header)
        .child(body)
        .child(tokens)
}
