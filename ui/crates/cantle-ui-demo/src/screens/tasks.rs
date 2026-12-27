//! Task board demo: sidebar navigation, KPI cards, filter tabs, a keyed list
//! of tasks with checkboxes and an "add a task" input.

use cantle_ui::prelude::*;

use super::{brand_mark, caption, panel};

/// A single task in the board.
pub struct Task {
    pub title: &'static str,
    pub project: &'static str,
    pub time: &'static str,
    pub tag: &'static str,
    pub tone: Tone,
    pub done: bool,
}

pub const TASKS: [Task; 6] = [
    Task { title: "Design tokens for the dark theme", project: "Design", time: "10:00", tag: "Design", tone: Tone::Accent, done: false },
    Task { title: "Wire keyboard navigation for Tabs", project: "Engineering", time: "11:30", tag: "Engineering", tone: Tone::Success, done: false },
    Task { title: "Write reconciliation fuzz tests", project: "Engineering", time: "13:00", tag: "Engineering", tone: Tone::Success, done: false },
    Task { title: "Review PR #128: generational arena ids", project: "Review", time: "15:00", tag: "Review", tone: Tone::Warning, done: false },
    Task { title: "Prepare the 10k-node benchmark report", project: "Research", time: "16:30", tag: "Research", tone: Tone::Neutral, done: true },
    Task { title: "Publish release notes for 0.1", project: "Docs", time: "17:00", tag: "Docs", tone: Tone::Accent, done: true },
];

/// Reactive state of the task board.
pub struct TasksState {
    /// One signal per task (`true` = done).
    pub checks: Vec<Signal<bool>>,
    pub filter: Signal<usize>,
    pub draft: Signal<String>,
    pub tasks: Signal<Vec<String>>,
}

impl TasksState {
    pub fn new() -> TasksState {
        TasksState {
            checks: TASKS.iter().map(|t| signal(t.done)).collect(),
            filter: signal(0),
            draft: signal(String::new()),
            tasks: signal(TASKS.iter().map(|t| t.title.to_string()).collect()),
        }
    }
}

fn nav_item(theme: &Theme, icon_name: &'static str, label: &str, active: bool, badge_text: Option<&'static str>) -> Element {
    let mut row = row()
        .fill_width()
        .gap(10.0)
        .align_items(Align::Center)
        .padding_xy(12.0, 9.0)
        .style(Style::new().radius(theme.radius_md).background(if active { theme.accent_soft } else { Color::TRANSPARENT }))
        .child(icon(icon_name, 17.0).color(if active { theme.accent } else { theme.text_muted }))
        .child(
            text(label.to_string())
                .text_style(TextStyle::Label)
                .font_weight(if active { Weight::Medium } else { Weight::Regular })
                .color(if active { theme.accent } else { theme.text }),
        );
    if let Some(b) = badge_text {
        row = row.child(spacer()).child(badge(b).tone(if active { Tone::Accent } else { Tone::Neutral }));
    }
    row
}

/// Left navigation sidebar shared by the task board and the dashboard.
pub fn sidebar(theme: &Theme, items: &[(&'static str, &'static str, Option<&'static str>)], active: usize, footer_title: &str, footer_sub: &str) -> Element {
    let mut nav = column().fill_width().gap(4.0);
    for (i, (icon_name, label, b)) in items.iter().enumerate() {
        nav = nav.child(nav_item(theme, icon_name, label, i == active, *b));
    }
    column()
        .width(236.0)
        .fill_height()
        .padding_each(22.0, 18.0, 20.0, 18.0)
        .gap(6.0)
        .style(Style::new().background(theme.surface).border(1.0, theme.border))
        .child(
            row()
                .gap(10.0)
                .align_items(Align::Center)
                .padding_each(0.0, 0.0, 14.0, 4.0)
                .child(brand_mark(theme, 34.0))
                .child(
                    column()
                        .gap(0.0)
                        .child(text("Cantle").font_size(17.0).font_weight(Weight::Bold).color(theme.text))
                        .child(text("UI workspace").text_style(TextStyle::Caption).color(theme.text_faint)),
                ),
        )
        .child(text("MENU").text_style(TextStyle::Overline).color(theme.text_faint).padding_each(0.0, 0.0, 6.0, 10.0))
        .child(nav)
        .child(spacer())
        .child(divider().fill_width())
        .child(
            row()
                .gap(10.0)
                .align_items(Align::Center)
                .padding_each(8.0, 0.0, 0.0, 2.0)
                .child(avatar("AE", 34.0).online(true))
                .child(
                    column()
                        .gap(0.0)
                        .child(text("Alex Erdem").text_style(TextStyle::Label).color(theme.text))
                        .child(text("Pro workspace").text_style(TextStyle::Caption).color(theme.text_muted)),
                ),
        )
        .child(
            row()
                .gap(4.0)
                .align_items(Align::Center)
                .padding_each(2.0, 0.0, 0.0, 6.0)
                .child(text("Signed in").text_style(TextStyle::Caption).color(theme.text_faint))
                .child(text(footer_title).text_style(TextStyle::Caption).color(theme.text_faint))
                .child(text("·").color(theme.text_faint))
                .child(text(footer_sub).text_style(TextStyle::Caption).color(theme.text_faint)),
        )
}

fn stat_card(theme: &Theme, label: &str, value: &str, suffix: &str, badge_text: &str, tone: Tone, progress_value: f32, tone_bar: Tone) -> Element {
    panel(theme, 16.0, 8.0)
        .grow(1.0)
        .child(
            row()
                .fill_width()
                .align_items(Align::Center)
                .child(caption(theme, label.to_string()))
                .child(spacer())
                .child(badge(badge_text).tone(tone)),
        )
        .child(
            row()
                .gap(6.0)
                .align_items(Align::End)
                .child(text(value).font_size(26.0).font_weight(Weight::Bold).color(theme.text))
                .child(text(suffix).text_style(TextStyle::Caption).color(theme.text_faint).padding_each(0.0, 0.0, 5.0, 0.0)),
        )
        .child(progress(progress_value).tone(tone_bar))
}

fn task_row(theme: &Theme, idx: usize, task: &Task, check: &Signal<bool>) -> Element {
    let done = check.get();
    row()
        .key(format!("task-{idx}"))
        .fill_width()
        .gap(14.0)
        .align_items(Align::Center)
        .padding_each(15.0, 18.0, 15.0, 18.0)
        .child(checkbox(check, ""))
        .child(
            column()
                .gap(2.0)
                .grow(1.0)
                .child(
                    text(task.title)
                        .text_style(TextStyle::Label)
                        .font_weight(Weight::Medium)
                        .color(if done { theme.text_faint } else { theme.text }),
                )
                .child(text(format!("{}  ·  {}", task.project, task.time)).text_style(TextStyle::Caption).color(theme.text_muted)),
        )
        .child(badge(task.tag).tone(if done { Tone::Neutral } else { task.tone }))
        .child(icon("chevron-right", 16.0).color(theme.text_faint))
}

/// The task board screen.
pub fn tasks(theme: Theme) -> Element {
    let state = TasksState::new();
    build(&theme, &state)
}

/// Build the task board with explicit state (used by interaction tests).
pub fn build(theme: &Theme, state: &TasksState) -> Element {
    let sidebar = sidebar(
        theme,
        &[
            ("mail", "Inbox", Some("12")),
            ("sun", "Today", Some("6")),
            ("calendar", "Upcoming", None),
            ("folder", "Projects", None),
            ("chart", "Analytics", None),
            ("settings", "Settings", None),
        ],
        1,
        "Cantle Cloud",
        "synced",
    );

    let done_count = state.checks.iter().filter(|c| c.get()).count();
    let total = TASKS.len();
    let open = total - done_count;
    let pct = (done_count as f32 / total as f32 * 100.0).round() as i32;

    let mut list = column().fill_width().gap(0.0);
    for (i, task) in TASKS.iter().enumerate() {
        if i > 0 {
            list = list.child(divider().fill_width());
        }
        list = list.child(task_row(theme, i, task, &state.checks[i]));
    }

    // Live summary computed from the checkbox signals.
    let summary = {
        let checks: Vec<Signal<bool>> = state.checks.clone();
        let refs: Vec<&dyn Track> = checks.iter().map(|c| c as &dyn Track).collect();
        computed(&refs, {
            let checks = checks.clone();
            move || {
                let d = checks.iter().filter(|c| c.get()).count();
                let p = (d as f32 / checks.len().max(1) as f32 * 100.0).round() as i32;
                format!("{d} of {} done · {p}% complete", checks.len())
            }
        })
    };

    let new_task = state.draft.clone();
    let add_click = {
        let draft = state.draft.clone();
        let tasks = state.tasks.clone();
        move || {
            let title = draft.get();
            if !title.trim().is_empty() {
                tasks.update(|t| t.push(title.trim().to_string()));
                draft.set(String::new());
            }
        }
    };
    let add_submit = add_click.clone();

    let main = column()
        .grow(1.0)
        .fill_height()
        .padding_each(28.0, 32.0, 26.0, 32.0)
        .gap(16.0)
        .child(
            row()
                .fill_width()
                .gap(12.0)
                .align_items(Align::Center)
                .child(
                    column()
                        .gap(2.0)
                        .child(text("Today").text_style(TextStyle::Title).color(theme.text))
                        .child(caption(theme, "Tuesday, 12 March · 6 tasks scheduled")),
                )
                .child(spacer())
                .child(icon_button("search", "Search").style(Style::new().background(theme.surface).border(1.0, theme.border)))
                .child(icon_button("bell", "Notifications").style(Style::new().background(theme.surface).border(1.0, theme.border)))
                .child(button("New task").icon("plus").variant(ButtonVariant::Primary)),
        )
        .child(
            row()
                .fill_width()
                .gap(14.0)
                .child(stat_card(theme, "Open tasks", &format!("{open}"), "left", "3 high priority", Tone::Danger, open as f32 / total as f32, Tone::Accent))
                .child(stat_card(theme, "Completed today", &format!("{done_count}"), "done", &format!("{pct}% of total"), Tone::Success, done_count as f32 / total as f32, Tone::Success))
                .child(stat_card(theme, "Focus time", "3h 20m", "today", "on track", Tone::Accent, 0.66, Tone::Warning)),
        )
        .child(
            row()
                .fill_width()
                .gap(12.0)
                .align_items(Align::Center)
                .child(tabs(vec!["All".into(), "Open".into(), "Done".into()], &state.filter))
                .child(spacer())
                .child(text(summary).text_style(TextStyle::Caption).color(theme.text_muted)),
        )
        .child(panel(theme, 0.0, 0.0).fill_width().child(list))
        .child(spacer())
        .child(
            row()
                .fill_width()
                .gap(10.0)
                .align_items(Align::Center)
                .padding_each(14.0, 14.0, 14.0, 16.0)
                .style(Style::new().background(theme.surface).radius(theme.radius_lg).border(1.0, theme.border))
                .child(icon("plus", 18.0).color(theme.accent))
                .child(text_input(&new_task, "Add a task and press Enter…").fill_width().grow(1.0).on_submit(add_submit).style(Style::new().border(0.0, Color::TRANSPARENT).background(Color::TRANSPARENT)))
                .child(button("Add task").variant(ButtonVariant::Primary).icon("plus").on_click(add_click)),
        );

    row()
        .fill_width()
        .fill_height()
        .style(Style::new().background(theme.bg))
        .child(sidebar)
        .child(main)
}
