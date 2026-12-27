//! The counter screen — the Rust mirror of the Cantle sample from the
//! project plan (§12.3):
//!
//! ```text
//! Column(gap: 12, padding: 16, style: .card) {
//!     Text("Count: {self.count.value}", style: .heading)
//!     Row(gap: 8) {
//!         Button("−", on_click: || self.count.update(|n| n - 1))
//!         Button("+", on_click: || self.count.update(|n| n + 1))
//!     }
//! }
//! ```

use cantle_ui::prelude::*;

use super::{brand_mark, caption};

/// State of the counter demo, shared with the scenario tests.
pub struct CounterState {
    pub count: Signal<i32>,
    pub history: Signal<Vec<i32>>,
}

impl CounterState {
    pub fn new() -> CounterState {
        CounterState { count: signal(0), history: signal(vec![0]) }
    }
}

fn push_history(state: &CounterState) {
    let n = state.count.get();
    state.history.update(|h| {
        h.push(n);
        if h.len() > 8 {
            h.remove(0);
        }
    });
}

/// Build the counter screen. `state` is kept by the caller so tests can
/// dispatch clicks and read the value back.
pub fn build(theme: &Theme, state: &CounterState) -> Element {
    let count = state.count.clone();
    let big = reactive(&count, |n| n.to_string());
    let sub = reactive(&count, |n| if *n == 1 { "1 click registered".into() } else { format!("{n} clicks registered") });
    let history = reactive(&state.history, |h| {
        h.iter().map(|n| n.to_string()).collect::<Vec<_>>().join("  →  ")
    });

    let dec = {
        let s = state.clone_handle();
        move || {
            s.count.update(|n| *n -= 1);
            push_history(&s);
        }
    };
    let inc = {
        let s = state.clone_handle();
        move || {
            s.count.update(|n| *n += 1);
            push_history(&s);
        }
    };
    let reset = {
        let s = state.clone_handle();
        move || {
            s.count.set(0);
            s.history.set(vec![0]);
        }
    };

    let card = column()
        .width(560.0)
        .gap(22.0)
        .padding_each(40.0, 40.0, 34.0, 40.0)
        .align_items(Align::Center)
        .style(Style::card(theme))
        .child(
            row()
                .gap(10.0)
                .align_items(Align::Center)
                .child(brand_mark(theme, 34.0))
                .child(text("CANTLE UI").text_style(TextStyle::Overline).color(theme.text_muted))
                .child(divider_vertical().height(14.0))
                .child(text("REACTIVE COUNTER").text_style(TextStyle::Overline).color(theme.accent)),
        )
        .child(
            text(big)
                .font_size(104.0)
                .font_weight(Weight::Bold)
                .color(theme.accent)
                .text_align(TextAlign::Center)
                .width(480.0)
                .height(124.0),
        )
        .child(
            text(sub)
                .text_style(TextStyle::Subheading)
                .color(theme.text)
                .text_align(TextAlign::Center)
                .width(480.0),
        )
        .child(
            text("Signals update the labels and history. The arena stores the interface without a tracing garbage collector, while dirty tracking limits layout work.")
                .text_style(TextStyle::Body)
                .color(theme.text_muted)
                .text_align(TextAlign::Center)
                .width(440.0),
        )
        .child(
            row()
                .gap(10.0)
                .align_items(Align::Center)
                .justify(Justify::Center)
                .child(button("1").icon("minus").variant(ButtonVariant::Secondary).button_size(ButtonSize::Large).on_click(dec))
                .child(button("Reset").variant(ButtonVariant::Ghost).button_size(ButtonSize::Large).on_click(reset))
                .child(button("1").icon("plus").variant(ButtonVariant::Primary).button_size(ButtonSize::Large).on_click(inc)),
        )
        .child(divider().width(480.0))
        .child(
            row()
                .gap(8.0)
                .align_items(Align::Center)
                .justify(Justify::Center)
                .child(badge("Signal<i32>").tone(Tone::Accent))
                .child(badge("Arena-backed nodes").tone(Tone::Neutral))
                .child(badge("Zero GC").tone(Tone::Success))
                .child(badge("Fine-grained updates").tone(Tone::Warning)),
        )
        .child(
            row()
                .gap(8.0)
                .align_items(Align::Center)
                .justify(Justify::Center)
                .child(caption(theme, "History"))
                .child(text(history).text_style(TextStyle::Caption).color(theme.text).font_weight(Weight::Medium)),
        );

    column()
        .fill_width()
        .fill_height()
        .align_items(Align::Center)
        .justify(Justify::Center)
        .gap(18.0)
        .padding(40.0)
        .style(Style::new().background(theme.bg))
        .child(card)
        .child(
            row()
                .gap(10.0)
                .align_items(Align::Center)
                .child(text("Cantle UI").text_style(TextStyle::Label).color(theme.text_muted))
                .child(text("·").color(theme.text_faint))
                .child(text("declarative · GC-free · headless").text_style(TextStyle::Label).color(theme.text_faint)),
        )
}

impl CounterState {
    /// Shared handle for closures (`Rc`-backed signals are cheap to clone).
    pub fn clone_handle(&self) -> CounterState {
        CounterState { count: self.count.clone(), history: self.history.clone() }
    }
}

/// Ready-to-mount counter screen with fresh state.
pub fn counter(theme: Theme) -> Element {
    let state = CounterState::new();
    build(&theme, &state)
}

/// The counter screen plus its state, for tests.
pub fn counter_with_state(theme: Theme) -> (Element, CounterState) {
    let state = CounterState::new();
    let el = build(&theme, &state);
    (el, state)
}
