//! Overlay screen: the dashboard as a backdrop with a confirmation dialog and
//! a success toast layered on top.

use cantle_ui::prelude::*;

use super::dashboard;

/// Dashboard + open dialog + visible toast.
pub fn overlays(theme: Theme) -> Element {
    let open = signal(true);
    let toast_visible = signal(true);

    let confirm = {
        let open = open.clone();
        move || open.set(false)
    };
    let dismiss = {
        let open = open.clone();
        move || open.set(false)
    };

    let dlg = dialog("Delete project?", &open)
        .description("This will permanently remove the “Mobile redesign” project and its 48 tasks. This action cannot be undone.")
        .gap(16.0)
        .on_dismiss(dismiss)
        .child(
            row()
                .fill_width()
                .gap(8.0)
                .align_items(Align::Center)
                .padding_each(10.0, 0.0, 0.0, 0.0)
                .child(icon("alert-circle", 16.0).color(theme.danger))
                .child(text("48 tasks · 6 members · 3 integrations").text_style(TextStyle::Caption).color(theme.text_muted)),
        )
        .child(
            row()
                .fill_width()
                .gap(10.0)
                .justify(Justify::End)
                .align_items(Align::Center)
                .child(button("Cancel").variant(ButtonVariant::Secondary).on_click(confirm))
                .child(button("Delete project").variant(ButtonVariant::Danger).icon("trash").on_click({
                    let open = open.clone();
                    move || open.set(false)
                })),
        );

    let toast_bar = toast("Task moved to Done", Tone::Success, &toast_visible);

    stack()
        .fill_width()
        .fill_height()
        .style(Style::new().background(theme.bg))
        .child(dashboard::dashboard(theme))
        .child(dlg)
        .child(toast_bar)
}
