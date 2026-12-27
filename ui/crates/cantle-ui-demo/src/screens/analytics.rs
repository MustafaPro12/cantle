//! Analytics demo: radial gauges with sparklines, a conversion funnel driven
//! by the `Stepper`, a paginated table, filter chips, dismissible alerts and a
//! star rating — all from the extended component set.

use cantle_ui::prelude::*;

use super::{brand_mark, caption, chip as tag, overline, panel};

/// One gauge card: a progress ring, a label and a trend sparkline.
fn gauge(theme: &Theme, label: &str, pct: f32, tone: Tone, value: &str, delta: &str, values: Vec<f32>) -> Element {
    panel(theme, 14.0, 6.0)
        .grow(1.0)
        .height(146.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(12.0)
                .child(circular_progress(pct).size(60.0).thickness(6.0).tone(tone))
                .child(
                    column()
                        .gap(1.0)
                        .grow(1.0)
                        .child(text(label.to_string()).text_style(TextStyle::Caption).color(theme.text_muted))
                        .child(text(value.to_string()).font_size(20.0).font_weight(Weight::Bold).color(theme.text))
                        .child(badge(delta.to_string()).tone(tone)),
                ),
        )
        .child(sparkline(values).size(244.0).height(34.0).tone(tone))
}

/// A single funnel stage: label, absolute count and a share bar.
fn funnel_row(theme: &Theme, name: &str, count: &str, pct: f32, tone: Tone) -> Element {
    column()
        .fill_width()
        .gap(5.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text(name.to_string()).text_style(TextStyle::Label).color(theme.text))
                .child(spacer())
                .child(text(count.to_string()).text_style(TextStyle::Caption).color(theme.text_muted).font_weight(Weight::Medium)),
        )
        .child(progress(pct).tone(tone))
}

fn page_row(theme: &Theme, path: &str, views: &str, rate: &str, tone: Tone) -> Element {
    row()
        .fill_width()
        .align_items(Align::Center)
        .gap(10.0)
        .padding_each(8.0, 0.0, 8.0, 0.0)
        .child(icon("layers", 15.0).color(theme.text_faint))
        .child(text(path.to_string()).text_style(TextStyle::Label).color(theme.text).grow(1.0))
        .child(text(views.to_string()).text_style(TextStyle::Caption).color(theme.text_muted).width(70.0))
        .child(badge(rate.to_string()).tone(tone))
}

/// The analytics screen.
pub fn analytics(theme: Theme) -> Element {
    // Reactive state owned by this screen instance.
    let range = Signal::new(1usize);
    let stage = Signal::new(2usize);
    let page = Signal::new(0usize);
    let stars = Signal::new(4u8);
    let pages: usize = 6;

    let page_label = {
        let refs: Vec<&dyn Track> = vec![&page];
        let page = page.clone();
        computed(&refs, move || format!("Page {} of {pages} · 24 rows", page.get() + 1))
    };
    let rating_label = {
        let refs: Vec<&dyn Track> = vec![&stars];
        let stars = stars.clone();
        computed(&refs, move || format!("{} / 5", stars.get()))
    };

    // Filter chips.
    let f_direct = Signal::new(true);
    let f_search = Signal::new(true);
    let f_social = Signal::new(false);
    let f_ai = Signal::new(false);

    let header = row()
        .fill_width()
        .align_items(Align::Center)
        .gap(12.0)
        .child(brand_mark(&theme, 36.0))
        .child(
            column()
                .gap(1.0)
                .child(text("Cantle Analytics").text_style(TextStyle::Title).color(theme.text))
                .child(caption(&theme, "Growth report · conversion, retention and traffic quality")),
        )
        .child(spacer())
        .child(segmented(vec!["7d".into(), "30d".into(), "90d".into(), "12m".into()], &range))
        .child(button("Export report").icon("download").variant(ButtonVariant::Primary));

    let gauges = row()
        .fill_width()
        .gap(14.0)
        .child(gauge(
            &theme,
            "Retention",
            0.78,
            Tone::Accent,
            "78%",
            "+4.2 pts",
            vec![0.52, 0.56, 0.55, 0.61, 0.64, 0.62, 0.68, 0.71, 0.70, 0.74, 0.76, 0.78],
        ))
        .child(gauge(
            &theme,
            "Activation",
            0.64,
            Tone::Success,
            "64%",
            "+2.8 pts",
            vec![0.40, 0.43, 0.47, 0.45, 0.50, 0.54, 0.53, 0.57, 0.60, 0.59, 0.62, 0.64],
        ))
        .child(gauge(
            &theme,
            "Trial to paid",
            0.41,
            Tone::Warning,
            "41%",
            "−1.1 pts",
            vec![0.47, 0.46, 0.45, 0.44, 0.46, 0.43, 0.42, 0.44, 0.42, 0.41, 0.42, 0.41],
        ))
        .child(gauge(
            &theme,
            "Uptime",
            0.999,
            Tone::Success,
            "99.9%",
            "SLA met",
            vec![0.99, 1.0, 0.995, 1.0, 0.998, 0.999, 1.0, 0.997, 0.999, 1.0, 0.999, 1.0],
        ));

    // ---------------------------------------------------------------- Funnel
    let funnel = panel(&theme, 18.0, 10.0)
        .grow(1.0)
        .height(296.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(
                    column()
                        .gap(1.0)
                        .child(text("Conversion funnel").text_style(TextStyle::Subheading).color(theme.text))
                        .child(caption(&theme, "Click a step to focus it — the stepper is fully keyboard accessible")),
                )
                .child(spacer())
                .child(tag("Last 30 days", Tone::Neutral)),
        )
        .child(stepper(vec!["Visited".into(), "Signed up".into(), "Activated".into(), "Subscribed".into(), "Renewed".into()], &stage))
        .child(funnel_row(&theme, "Visited landing page", "128,400 sessions", 1.0, Tone::Accent))
        .child(funnel_row(&theme, "Signed up", "41,088 accounts", 0.32, Tone::Accent))
        .child(funnel_row(&theme, "Activated workspace", "26,296 workspaces", 0.205, Tone::Success))
        .child(funnel_row(&theme, "Subscribed", "8,420 teams", 0.066, Tone::Warning));

    // ------------------------------------------------------ Alerts + rating
    let signals = panel(&theme, 16.0, 10.0)
        .width(332.0)
        .height(296.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text("Signals").text_style(TextStyle::Subheading).color(theme.text))
                .child(spacer())
                .child(badge("3 new").tone(Tone::Accent)),
        )
        .child(
            alert("Funnel improved")
                .hint("Activation rose 2.8 pts after the new onboarding checklist.")
                .tone(Tone::Success)
                .dismissible(true),
        )
        .child(
            alert("Trial churn risk")
                .hint("41 accounts with no activity for 14 days.")
                .tone(Tone::Warning)
                .dismissible(true),
        )
        .child(
            alert("Payment failures")
                .hint("7 renewals failed this week — retry queue is active.")
                .tone(Tone::Danger)
                .dismissible(true),
        )
        .child(spacer())
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .gap(10.0)
                .child(text("Rate this report").text_style(TextStyle::Caption).color(theme.text_muted))
                .child(rating(&stars, 5).size(18.0))
                .child(spacer())
                .child(text(rating_label).text_style(TextStyle::Caption).color(theme.text_faint)),
        );

    // ------------------------------------------------------- Pages + paging
    let table_card = panel(&theme, 18.0, 6.0)
        .grow(1.0)
        .height(210.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text("Top pages").text_style(TextStyle::Subheading).color(theme.text))
                .child(spacer())
                .child(text(page_label).text_style(TextStyle::Caption).color(theme.text_faint)),
        )
        .child(page_row(&theme, "/pricing", "18,204 views", "9.4% conv", Tone::Success))
        .child(divider().fill_width())
        .child(page_row(&theme, "/docs/quickstart", "12,871 views", "7.1% conv", Tone::Success))
        .child(divider().fill_width())
        .child(page_row(&theme, "/blog/ui-toolkit", "9,540 views", "3.2% conv", Tone::Warning))
        .child(divider().fill_width())
        .child(page_row(&theme, "/changelog", "6,118 views", "2.4% conv", Tone::Neutral))
        .child(spacer())
        .child(row().fill_width().align_items(Align::Center).child(pagination(&page, pages)).child(spacer()).child(tag("6 pages", Tone::Neutral)));

    // ---------------------------------------------------------- Segments
    let segments = panel(&theme, 16.0, 10.0)
        .width(332.0)
        .height(210.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(text("Segments").text_style(TextStyle::Subheading).color(theme.text))
                .child(spacer())
                .child(overline(&theme, "FILTERS")),
        )
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .child(chip("Direct").tone(Tone::Accent).selected_signal(&f_direct))
                .child(chip("Search").tone(Tone::Success).selected_signal(&f_search))
                .child(chip("Social").tone(Tone::Warning).selected_signal(&f_social))
                .child(chip("AI").tone(Tone::Accent).selected_signal(&f_ai)),
        )
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .child(chip("Enterprise").tone(Tone::Neutral).dismissible(true))
                .child(chip("Pro").tone(Tone::Neutral).dismissible(true))
                .child(chip("Starter").tone(Tone::Neutral).dismissible(true)),
        )
        .child(spacer())
        .child(caption(&theme, "Chips toggle with click or Space; removable chips expose a close button to assistive tech."));

    let main = column()
        .fill_width()
        .fill_height()
        .padding(22.0)
        .gap(12.0)
        .child(header)
        .child(gauges)
        .child(row().fill_width().gap(14.0).child(funnel).child(signals))
        .child(row().fill_width().gap(14.0).child(table_card).child(segments));

    main.style(Style::new().background(theme.bg))
}
