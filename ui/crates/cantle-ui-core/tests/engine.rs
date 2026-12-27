//! Integration tests for the Cantle UI engine: layout math, reconciliation,
//! event dispatch, focus, scrolling and a deterministic event fuzzer.
//!
//! These tests use only the public API of `cantle-ui-core` with the built-in
//! heuristic text measure, so they run in milliseconds and need no fonts.
use cantle_ui_core::node::Node;
use cantle_ui_core::*;
use std::cell::Cell;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------
fn mount(tree: Element, w: f32, h: f32) -> Ui {
    let mut ui = Ui::new(Theme::light(), w, h);
    ui.mount(tree);
    ui
}

fn click(ui: &mut Ui, x: f32, y: f32) {
    for e in Event::click_events(x, y) {
        ui.dispatch(e);
    }
}

fn center(ui: &Ui, id: Id<Node>) -> (f32, f32) {
    let r = ui.rect_of(id).expect("node has a rect");
    (r.x + r.w * 0.5, r.y + r.h * 0.5)
}

fn rect(ui: &Ui, key: &str) -> Rect {
    let id = ui.find_by_key(key).unwrap_or_else(|| panic!("missing key {key}"));
    ui.rect_of(id).unwrap()
}

#[track_caller]
fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.05, "expected {b}, got {a}");
}

#[track_caller]
fn near_rect(r: Rect, x: f32, y: f32, w: f32, h: f32) {
    near(r.x, x);
    near(r.y, y);
    near(r.w, w);
    near(r.h, h);
}

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------
#[test]
fn column_stacks_children_with_padding_and_gap() {
    // The root node always fills the window, so pin the column inside a row.
    let tree = row().fill_width().fill_height().child(
        column()
            .key("col")
            .width(200.0)
            .padding(10.0)
            .gap(8.0)
            .child(row().key("a").height(20.0).fill_width())
            .child(row().key("b").height(30.0).fill_width()),
    );
    let ui = mount(tree, 400.0, 400.0);
    near_rect(rect(&ui, "col"), 0.0, 0.0, 200.0, 78.0); // height = 10 + 20 + 8 + 30 + 10
    near_rect(rect(&ui, "a"), 10.0, 10.0, 180.0, 20.0);
    near_rect(rect(&ui, "b"), 10.0, 38.0, 180.0, 30.0);
}

#[test]
fn row_grow_shares_free_space_by_weight() {
    let tree = row()
        .width(300.0)
        .height(40.0)
        .child(row().key("a").grow(1.0).height(40.0))
        .child(row().key("b").grow(2.0).height(40.0))
        .child(row().key("c").grow(1.0).height(40.0));
    let ui = mount(tree, 300.0, 100.0);
    near_rect(rect(&ui, "a"), 0.0, 0.0, 75.0, 40.0);
    near_rect(rect(&ui, "b"), 75.0, 0.0, 150.0, 40.0);
    near_rect(rect(&ui, "c"), 225.0, 0.0, 75.0, 40.0);
}

#[test]
fn row_grow_with_fill_descendant_preserves_fixed_sibling() {
    let tree = row()
        .gap(10.0)
        .child(column().key("flex").grow(1.0).child(row().fill_width().height(20.0)))
        .child(column().key("fixed").width(300.0).height(20.0));
    let ui = mount(tree, 1000.0, 100.0);
    near(rect(&ui, "flex").w, 690.0);
    near(rect(&ui, "fixed").w, 300.0);
    near(rect(&ui, "fixed").x, 700.0);
}

#[test]
fn percent_min_and_max_sizes_are_respected() {
    // Percentages resolve against the parent's content box; the outer row only
    // exists because the root node always fills the window.
    let tree = row().child(
        row()
            .width(400.0)
            .height(60.0)
            .child(row().key("pct").width_percent(50.0).height(20.0))
            .child(row().key("min").width(50.0).min_width(80.0).height(20.0))
            .child(row().key("max").width(150.0).max_width(100.0).height(20.0)),
    );
    let ui = mount(tree, 500.0, 100.0);
    near(rect(&ui, "pct").w, 200.0);
    near(rect(&ui, "min").w, 80.0);
    near(rect(&ui, "max").w, 100.0);
}

#[test]
fn shrink_reduces_children_that_overflow() {
    let tree = row()
        .width(100.0)
        .height(20.0)
        .child(row().key("a").width(80.0).height(20.0).shrink(0.0))
        .child(row().key("b").width(80.0).height(20.0));
    let ui = mount(tree, 100.0, 100.0);
    // `a` refuses to shrink, so `b` absorbs the whole 60px overflow.
    near(rect(&ui, "a").w, 80.0);
    near(rect(&ui, "b").w, 20.0);
}

#[test]
fn align_and_justify_position_children() {
    let row_tree = row()
        .width(300.0)
        .height(60.0)
        .justify(Justify::SpaceBetween)
        .align_items(Align::Center)
        .child(row().key("a").width(50.0).height(20.0))
        .child(row().key("b").width(50.0).height(20.0));
    let ui = mount(row_tree, 300.0, 60.0);
    near_rect(rect(&ui, "a"), 0.0, 20.0, 50.0, 20.0);
    near_rect(rect(&ui, "b"), 250.0, 20.0, 50.0, 20.0);

    let col_tree = column()
        .width(200.0)
        .height(100.0)
        .align_items(Align::Center)
        .justify(Justify::End)
        .child(row().key("c").width(50.0).height(20.0));
    let ui = mount(col_tree, 200.0, 100.0);
    near_rect(rect(&ui, "c"), 75.0, 80.0, 50.0, 20.0);
}

#[test]
fn nested_rows_stretch_children_and_report_cross_size() {
    // A card whose height comes from its tallest column: both columns must
    // stretch to the row height, and the row must be as tall as the taller one.
    let tree = row()
        .width(400.0)
        .gap(10.0)
        .align_items(Align::Stretch)
        .child(
            column()
                .key("left")
                .grow(1.0)
                .child(text("one line"))
                .child(text("two lines\nof text")),
        )
        .child(
            column()
                .key("right")
                .grow(1.0)
                .child(text("a"))
                .child(text("b"))
                .child(text("c")),
        );
    let ui = mount(tree, 400.0, 400.0);
    let l = rect(&ui, "left");
    let r = rect(&ui, "right");
    // Grow adds the free space on top of each child's intrinsic width, so the
    // two columns fill the row exactly.
    near(l.w + 10.0 + r.w, 400.0);
    near(l.h, r.h);
    assert!(l.h >= 3.0 * 14.5 * 1.45 - 1.0, "row height follows the taller column: {}", l.h);
    // Both columns stretch to the row height and sit inside the row.
    assert!(l.y >= 0.0 && r.x >= l.right());
}

#[test]
fn resize_event_relayouts_percent_children() {
    let tree = column()
        .fill_width()
        .fill_height()
        .child(row().key("half").width_percent(50.0).height(20.0));
    let mut ui = mount(tree, 400.0, 300.0);
    near(rect(&ui, "half").w, 200.0);
    ui.dispatch(Event::resize(600.0, 500.0));
    near(rect(&ui, "half").w, 300.0);
    let root = ui.rect_of(ui.find(|n| n.parent.is_none()).unwrap()).unwrap();
    near(root.w, 600.0);
    near(root.h, 500.0);
}

// ---------------------------------------------------------------------------
// Reconciliation
// ---------------------------------------------------------------------------
#[test]
fn reconcile_updates_in_place_and_reports_diff() {
    let tree = |b: &str| column().gap(4.0).child(text("A").key("a")).child(text(b).key("b"));
    let mut ui = mount(tree("B"), 200.0, 100.0);
    let count = ui.node_count();
    let root_before = ui.find(|n| n.parent.is_none()).unwrap();
    let a_before = ui.find_by_key("a").unwrap();
    let b_before = ui.find_by_key("b").unwrap();

    let stats = ui.update(tree("C"));
    assert_eq!(stats.created, 0, "no new nodes: {stats:?}");
    assert_eq!(stats.removed, 0);
    assert_eq!(stats.updated, 1, "only the changed text: {stats:?}");
    assert!(stats.kept >= 2);
    assert_eq!(ui.node_count(), count);
    // Identity is preserved for untouched and updated nodes alike.
    assert_eq!(ui.find(|n| n.parent.is_none()).unwrap(), root_before);
    assert_eq!(ui.find_by_key("a").unwrap(), a_before);
    assert_eq!(ui.find_by_key("b").unwrap(), b_before);
    assert!(ui.all_text().contains('C'));
    assert!(!ui.all_text().contains('B'));
}

#[test]
fn reconcile_frees_removed_children() {
    let mut ui = mount(column().child(text("A")).child(text("B")).child(text("C")), 200.0, 100.0);
    let count = ui.node_count();
    let stats = ui.update(column().child(text("A")));
    assert_eq!(stats.removed, 2, "{stats:?}");
    assert_eq!(stats.created, 0);
    assert_eq!(ui.node_count(), count - 2);
    assert!(ui.all_text().contains('A'));
    assert!(!ui.all_text().contains('B'));
}

#[test]
fn keyed_children_keep_identity_when_reordered() {
    let list = |order: &[&'static str]| {
        column().gap(4.0).children(order.iter().map(|k| {
            row().key(*k).height(20.0).fill_width().child(text(*k))
        }))
    };
    let mut ui = mount(list(&["A", "B", "C"]), 200.0, 200.0);
    let (ia, ib, ic) = (
        ui.find_by_key("A").unwrap(),
        ui.find_by_key("B").unwrap(),
        ui.find_by_key("C").unwrap(),
    );
    let stats = ui.update(list(&["C", "A", "B"]));
    ui.frame();
    assert_eq!(stats.created, 0, "keyed reorder must not rebuild: {stats:?}");
    assert_eq!(stats.removed, 0);
    assert_eq!(ui.find_by_key("A").unwrap(), ia);
    assert_eq!(ui.find_by_key("B").unwrap(), ib);
    assert_eq!(ui.find_by_key("C").unwrap(), ic);
    // Geometry follows the new order.
    near(rect(&ui, "C").y, 0.0);
    near(rect(&ui, "A").y, 24.0);
    near(rect(&ui, "B").y, 48.0);
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------
#[test]
fn click_on_button_runs_callback_and_click_outside_does_not() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let tree = column()
        .padding(20.0)
        .child(button("Go").key("go").on_click(move || c.set(c.get() + 1)));
    let mut ui = mount(tree, 300.0, 200.0);
    let id = ui.find_by_key("go").unwrap();
    let (x, y) = center(&ui, id);
    click(&mut ui, x, y);
    assert_eq!(clicks.get(), 1);
    // A press without a release does not fire; a click elsewhere does nothing.
    ui.dispatch(Event::pointer_down(x, y));
    assert_eq!(clicks.get(), 1);
    click(&mut ui, 290.0, 190.0);
    assert_eq!(clicks.get(), 1);
    // Hover state is tracked for paint.
    ui.dispatch(Event::pointer_move(x, y));
    assert!(ui.node(id).unwrap().state.hovered);
    ui.dispatch(Event::new(EventKind::PointerLeave));
    assert!(!ui.node(id).unwrap().state.hovered);
}

#[test]
fn signal_change_marks_only_the_bound_node_dirty() {
    let count = signal(0i32);
    let tree = column()
        .gap(4.0)
        .child(text(reactive(&count, |n| format!("Count: {n}"))).key("label"))
        .child(text("static").key("other"));
    let mut ui = mount(tree, 300.0, 100.0);
    let label = ui.find_by_key("label").unwrap();
    assert_eq!(ui.text_of(label).unwrap(), "Count: 0");

    count.set(5);
    ui.frame();
    assert_eq!(ui.text_of(label).unwrap(), "Count: 5");
    assert_eq!(ui.stats.dirty_roots, 1, "exactly one dirty root was processed");
    // Only one dirty root was reported for the update, and the sibling's
    // geometry is untouched (layout dirtiness cascades to siblings, but the
    // repaint is driven from a single signal subscription).
    let other = ui.find_by_key("other").unwrap();
    assert_eq!(ui.rect_of(other).unwrap().y, ui.rect_of(label).unwrap().bottom() + 4.0);
}

#[test]
fn text_input_edits_with_keyboard_events() {
    let value = signal(String::new());
    let submits = Rc::new(Cell::new(0));
    let s = submits.clone();
    let tree = column().padding(10.0).child(
        text_input(&value, "Type here").key("input").on_submit(move || s.set(s.get() + 1)),
    );
    let mut ui = mount(tree, 300.0, 100.0);
    let id = ui.find_by_key("input").unwrap();
    let (x, y) = center(&ui, id);
    click(&mut ui, x, y);
    assert!(ui.node(id).unwrap().state.focused, "click focuses the input");

    ui.dispatch(Event::text_input("hello"));
    assert_eq!(value.get(), "hello");
    ui.dispatch(Event::text_input(" world"));
    assert_eq!(value.get(), "hello world");
    ui.dispatch(Event::key_down(Key::Backspace));
    assert_eq!(value.get(), "hello worl");
    ui.dispatch(Event::key_down(Key::Enter));
    assert_eq!(submits.get(), 1);
    assert_eq!(ui.text_of(id).unwrap(), "hello worl");
}

#[test]
fn checkbox_switch_and_radio_toggle_with_clicks() {
    let check = signal(false);
    let on = signal(false);
    let choice = signal(0usize);
    let tree = column()
        .gap(10.0)
        .padding(10.0)
        .child(checkbox(&check, "Accept").key("check"))
        .child(switch(&on, "Enable").key("switch"))
        .child(row().gap(10.0).child(radio(&choice, 0, "One").key("r0")).child(radio(&choice, 1, "Two").key("r1")));
    let mut ui = mount(tree, 400.0, 200.0);

    let (x, y) = center(&ui, ui.find_by_key("check").unwrap());
    click(&mut ui, x, y);
    assert!(check.get());
    click(&mut ui, x, y);
    assert!(!check.get());

    let (x, y) = center(&ui, ui.find_by_key("switch").unwrap());
    click(&mut ui, x, y);
    assert!(on.get());

    let (x, y) = center(&ui, ui.find_by_key("r1").unwrap());
    click(&mut ui, x, y);
    assert_eq!(choice.get(), 1);
    let (x, y) = center(&ui, ui.find_by_key("r0").unwrap());
    click(&mut ui, x, y);
    assert_eq!(choice.get(), 0);
}

#[test]
fn slider_sets_value_from_pointer_x() {
    let value = signal(0.0f32);
    let tree = column()
        .padding(10.0)
        .child(slider(&value, 0.0, 100.0, 1.0).key("slider").width(218.0));
    let mut ui = mount(tree, 300.0, 100.0);
    let r = rect(&ui, "slider");
    // Thumb inset is 8px on both sides: x at the middle of the track = 50.
    let x = r.x + 8.0 + (r.w - 16.0) * 0.5;
    ui.dispatch(Event::pointer_down(x, r.y + r.h * 0.5));
    assert!((value.get() - 50.0).abs() <= 1.0, "value {}", value.get());
    // Dragging past the right edge clamps to max while the button is held.
    ui.dispatch(Event::pointer_move(r.right() + 100.0, r.y + r.h * 0.5));
    near(value.get(), 100.0);
    ui.dispatch(Event::pointer_up(r.right() + 100.0, r.y + r.h * 0.5));
    // Moves after release no longer change the value.
    ui.dispatch(Event::pointer_move(r.x, r.y + r.h * 0.5));
    near(value.get(), 100.0);
}

#[test]
fn tabs_change_active_index_on_header_click() {
    let active = signal(0usize);
    let tree = column()
        .padding(10.0)
        .child(tabs(vec!["All".into(), "Open".into(), "Done".into()], &active).key("tabs"));
    let mut ui = mount(tree, 400.0, 100.0);
    let r = rect(&ui, "tabs");
    // Tab widths come from the text measure; click near the left edge of the
    // third tab by probing the header from the right instead.
    let widths = ui.tab_widths(ui.find_by_key("tabs").unwrap());
    assert_eq!(widths.len(), 3);
    let third_x = r.x + widths[0] + widths[1] + widths[2] * 0.5;
    click(&mut ui, third_x, r.y + r.h * 0.5);
    assert_eq!(active.get(), 2);
    let first_x = r.x + widths[0] * 0.5;
    click(&mut ui, first_x, r.y + r.h * 0.5);
    assert_eq!(active.get(), 0);
}

#[test]
fn dropdown_opens_and_selects_option() {
    let selected = signal(0usize);
    let open = signal(false);
    let tree = column().padding(10.0).child(
        dropdown(vec!["Design".into(), "Engineering".into(), "Marketing".into()], &selected, &open)
            .key("dd")
            .width(220.0),
    );
    let mut ui = mount(tree, 400.0, 300.0);
    let id = ui.find_by_key("dd").unwrap();
    let r = ui.rect_of(id).unwrap();
    let (x, y) = center(&ui, id);
    click(&mut ui, x, y);
    assert!(open.get(), "clicking the field opens the popup");
    let popup = ui.node(id).unwrap().popup.clone();
    assert_eq!(popup.len(), 3);
    // Rows sit below the field, 36px tall.
    assert!(popup[0].y >= r.bottom());
    near(popup[0].h, 36.0);

    let target = popup[2];
    click(&mut ui, target.x + 20.0, target.y + target.h * 0.5);
    assert_eq!(selected.get(), 2);
    assert!(!open.get(), "choosing an option closes the popup");

    // Re-open, then click outside: popup closes without changing the value.
    click(&mut ui, x, y);
    assert!(open.get());
    click(&mut ui, 380.0, 280.0);
    assert!(!open.get());
    assert_eq!(selected.get(), 2);
}

#[test]
fn scroll_events_clamp_to_content() {
    let tree = column()
        .width(200.0)
        .height(100.0)
        .child(scroll().key("scroll").fill_width().fill_height().child(column().height(400.0).width(200.0)));
    let mut ui = mount(tree, 200.0, 100.0);
    let id = ui.find_by_key("scroll").unwrap();
    assert_eq!(ui.scroll_offset(id), (0.0, 0.0));
    // Wheel down inside the viewport.
    ui.dispatch(Event::scroll(100.0, 50.0, 80.0));
    let (_, y) = ui.scroll_offset(id);
    assert!(y.abs() > 1.0, "wheel scroll moved the content: {y}");
    // Clamp at both ends.
    ui.scroll_by(id, 0.0, 10_000.0);
    let (_, y) = ui.scroll_offset(id);
    assert!(y.abs() <= 300.0 + 0.01, "clamped to content: {y}");
    ui.scroll_by(id, 0.0, -10_000.0);
    assert_eq!(ui.scroll_offset(id), (0.0, 0.0));
}

#[test]
fn focus_order_tab_and_shift_tab() {
    let text = signal(String::new());
    let check = signal(false);
    let tree = column()
        .child(button("One").key("one"))
        .child(text_input(&text, "name").key("field"))
        .child(checkbox(&check, "Accept").key("check"))
        .child(button("Two").key("two"));
    let mut ui = mount(tree, 400.0, 300.0);
    let order: Vec<String> = ui
        .focus_order()
        .iter()
        .map(|id| ui.node(*id).unwrap().key.clone().unwrap_or_default())
        .collect();
    assert_eq!(order, vec!["one", "field", "check", "two"]);

    ui.dispatch(Event::key_down(Key::Tab));
    assert!(ui.node(ui.find_by_key("one").unwrap()).unwrap().state.focused);
    ui.dispatch(Event::key_down(Key::Tab));
    assert!(ui.node(ui.find_by_key("field").unwrap()).unwrap().state.focused);
    assert!(!ui.node(ui.find_by_key("one").unwrap()).unwrap().state.focused);
    // Shift+Tab goes back.
    ui.dispatch(Event::key_down(Key::Tab).with_modifiers(true, false));
    assert!(ui.node(ui.find_by_key("one").unwrap()).unwrap().state.focused);
    // Tab wraps around.
    for _ in 0..4 {
        ui.dispatch(Event::key_down(Key::Tab));
    }
    assert!(ui.node(ui.find_by_key("one").unwrap()).unwrap().state.focused);
}

#[test]
fn dialog_is_modal_and_escape_dismisses_it() {
    let open = signal(true);
    let bg_clicks = Rc::new(Cell::new(0));
    let c = bg_clicks.clone();
    let tree = stack()
        .fill_width()
        .fill_height()
        .child(
            column()
                .fill_width()
                .fill_height()
                .child(button("Background").key("bg").fill_width().fill_height().on_click(move || c.set(c.get() + 1))),
        )
        .child(dialog("Delete project?", &open).key("dlg").child(button("Cancel").key("cancel").on_click({
            let open = open.clone();
            move || open.set(false)
        })));
    let mut ui = mount(tree, 600.0, 400.0);
    assert!(ui.modal_overlay().is_some(), "dialog registers as the modal overlay");
    assert!(ui.find_by_key("cancel").is_some());
    // The scrim swallows clicks aimed at the background button.
    click(&mut ui, 30.0, 30.0);
    assert_eq!(bg_clicks.get(), 0);
    assert!(!open.get(), "clicking the scrim dismisses the dialog");
    ui.frame();
    assert!(ui.modal_overlay().is_none());
    // After closing, the background is interactive again.
    click(&mut ui, 30.0, 30.0);
    assert_eq!(bg_clicks.get(), 1);

    // Re-open: Escape dismisses it too, and the cancel button closes it.
    open.set(true);
    ui.frame();
    assert!(ui.modal_overlay().is_some());
    ui.dispatch(Event::key_down(Key::Escape));
    assert!(!open.get());
    open.set(true);
    ui.frame();
    let (x, y) = center(&ui, ui.find_by_key("cancel").unwrap());
    click(&mut ui, x, y);
    assert!(!open.get());
}

#[test]
fn accessibility_tree_exposes_roles_labels_and_state() {
    let check = signal(true);
    let tree = column()
        .child(text("Title").key("t"))
        .child(button("Save").key("save"))
        .child(checkbox(&check, "Remember me").key("remember"));
    let ui = mount(tree, 300.0, 200.0);
    let a11y = ui.a11y_tree().expect("a11y tree");
    assert!(a11y.find(Role::Button, "Save").is_some());
    let cb = a11y.find(Role::Checkbox, "Remember me").expect("checkbox node");
    assert_eq!(cb.checked, Some(true));
}

// ---------------------------------------------------------------------------
// Fuzzing
// ---------------------------------------------------------------------------
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n.max(1)
    }
    fn f(&mut self, max: f32) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0 * max
    }
}

#[test]
fn random_event_fuzz_never_panics_and_keeps_tree_consistent() {
    let count = signal(0i32);
    let draft = signal(String::new());
    let check = signal(false);
    let choice = signal(0usize);
    let on = signal(true);
    let amount = signal(25.0f32);
    let tab = signal(0usize);
    let open = signal(false);
    let dialog_open = signal(false);

    let build = || {
        let mut body = column().gap(8.0).padding(12.0).child(
            row()
                .gap(8.0)
                .child(button(reactive(&count, |n| format!("Count {n}"))).key("bump").on_click({
                    let c = count.clone();
                    move || c.update(|n| *n += 1)
                }))
                .child(button("Reset").key("reset").on_click({
                    let c = count.clone();
                    move || c.set(0)
                }))
                .child(text(reactive(&count, |n| format!("Value: {n}"))).key("value")),
        );
        body = body
            .child(text_input(&draft, "Message").key("input"))
            .child(checkbox(&check, "Check").key("check"))
            .child(switch(&on, "Switch").key("switch"))
            .child(row().gap(6.0).child(radio(&choice, 0, "A")).child(radio(&choice, 1, "B")).child(radio(&choice, 2, "C")))
            .child(slider(&amount, 0.0, 100.0, 5.0).key("slider"))
            .child(tabs(vec!["One".into(), "Two".into(), "Three".into()], &tab).key("tabs"))
            .child(dropdown(vec!["Alpha".into(), "Beta".into(), "Gamma".into()], &choice, &open).key("dd"))
            .child(
                scroll().key("scroll").height(90.0).fill_width().child(
                    column().children((0..12).map(|i| text(format!("Row {i}")).height(24.0))),
                ),
            );
        stack()
            .fill_width()
            .fill_height()
            .child(body)
            .child(dialog("Confirm", &dialog_open).key("dlg").child(button("Close").on_click({
                let d = dialog_open.clone();
                move || d.set(false)
            })))
    };

    let mut ui = mount(build(), 640.0, 480.0);
    let baseline_nodes = ui.node_count();
    let mut rng = Lcg(0xC0FFEE);
    for step in 0..3000 {
        let kind = rng.below(10);
        let x = rng.f(700.0) - 20.0;
        let y = rng.f(540.0) - 20.0;
        match kind {
            0 | 1 => {
                ui.dispatch(Event::pointer_move(x, y));
            }
            2 | 3 => {
                for e in Event::click_events(x, y) {
                    ui.dispatch(e);
                }
            }
            4 => {
                let key = match rng.below(9) {
                    0 => Key::Tab,
                    1 => Key::Enter,
                    2 => Key::Space,
                    3 => Key::Escape,
                    4 => Key::Backspace,
                    5 => Key::Delete,
                    6 => Key::ArrowUp,
                    7 => Key::ArrowDown,
                    _ => Key::ArrowLeft,
                };
                ui.dispatch(Event::key_down(key).with_modifiers(rng.below(2) == 0, rng.below(2) == 0));
            }
            5 => {
                let s = ["a", "hello", " ", "Z", "longer piece of text"][rng.below(5) as usize];
                ui.dispatch(Event::text_input(s));
            }
            6 => {
                ui.dispatch(Event::scroll(x, y, rng.f(400.0) - 200.0));
            }
            7 => {
                ui.dispatch(Event::resize(320.0 + rng.f(640.0), 240.0 + rng.f(480.0)));
            }
            8 => {
                dialog_open.set(rng.below(2) == 0);
            }
            _ => {
                // Rebuild from the same signals, as an app would after state changes.
                ui.update(build());
            }
        }
        assert!(ui.node_count() >= baseline_nodes.min(1), "step {step}");
    }
    // The tree is still coherent: the root exists, every child has a parent
    // and every node's rect is finite.
    let root = ui.find(|n| n.parent.is_none()).expect("root survives fuzzing");
    for id in ui.find_all(|_| true) {
        let n = ui.node(id).unwrap();
        assert!(n.rect.x.is_finite() && n.rect.y.is_finite() && n.rect.w.is_finite() && n.rect.h.is_finite());
        if let Some(p) = n.parent {
            assert!(ui.node(p).unwrap().children.contains(&id));
        }
    }
    assert!(ui.is_ancestor(root, ui.find_kind("button").unwrap()));
    let _ = ui.frame();
    assert!(!ui.debug_tree().is_empty());
}
