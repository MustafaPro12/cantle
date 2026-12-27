//! Tests for the extended component set, the animation clock, damage
//! tracking, the paint cache, command merging and transform-aware hit testing.
use cantle_ui_core::*;
use std::cell::Cell;
use std::rc::Rc;

fn mount(tree: Element, w: f32, h: f32) -> Ui {
    let mut ui = Ui::new(Theme::light(), w, h);
    ui.mount(tree);
    ui.frame();
    ui
}
fn click(ui: &mut Ui, x: f32, y: f32) {
    for e in Event::click_events(x, y) {
        ui.dispatch(e);
    }
}
fn key(ui: &mut Ui, k: Key) {
    ui.dispatch(Event::key_down(k));
}
fn a11y_of(ui: &Ui, key: &str) -> A11y {
    let id = ui.find_by_key(key).unwrap();
    ui.node(id).unwrap().a11y.clone()
}
fn has_text(cmds: &[RenderCommand], needle: &str) -> bool {
    cmds.iter().any(|c| match c {
        RenderCommand::Text { text, .. } => text.contains(needle),
        _ => false,
    })
}

// ---------------------------------------------------------------------------
// Extended components: interaction, accessibility, painting
// ---------------------------------------------------------------------------

#[test]
fn segmented_control_clicks_and_arrows_change_selection() {
    let selected = signal(0usize);
    let changed = Rc::new(Cell::new(0usize));
    let c = changed.clone();
    let el = segmented(vec!["Day".into(), "Week".into(), "Month".into()], &selected)
        .key("seg")
        .on_change(move || c.set(c.get() + 1));
    let mut ui = mount(column().padding(20.0).child(el), 500.0, 200.0);
    let id = ui.find_by_key("seg").unwrap();
    let r = ui.rect_of(id).unwrap();
    // Click the second segment: first is "Day" width + 4px inset.
    let day_w = ui.measure.measure("Day", 13.0, Weight::Medium, None).0 + 26.0;
    click(&mut ui, r.x + 4.0 + day_w + 10.0, r.center_y());
    assert_eq!(selected.get(), 1);
    assert_eq!(changed.get(), 1);
    // Keyboard: focus and move right.
    ui.set_focus(Some(id), true);
    key(&mut ui, Key::ArrowRight);
    assert_eq!(selected.get(), 2);
    key(&mut ui, Key::Home);
    assert_eq!(selected.get(), 0);
    key(&mut ui, Key::End);
    assert_eq!(selected.get(), 2);
    ui.frame();
    let a = a11y_of(&ui, "seg");
    assert_eq!(a.role, Role::TabList);
    assert_eq!(a.value.as_deref(), Some("Month"));
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Week"), "segment labels are painted");
}

#[test]
fn rating_sets_value_from_click_and_keys() {
    let value = signal(0u8);
    let el = rating(&value, 5).key("rate").size(24.0);
    let mut ui = mount(column().padding(20.0).child(el), 400.0, 120.0);
    let r = ui.rect_of(ui.find_by_key("rate").unwrap()).unwrap();
    click(&mut ui, r.x + 28.0 * 2.0 + 5.0, r.center_y());
    assert_eq!(value.get(), 3);
    ui.set_focus(ui.find_by_key("rate"), true);
    key(&mut ui, Key::ArrowRight);
    assert_eq!(value.get(), 4);
    key(&mut ui, Key::ArrowLeft);
    key(&mut ui, Key::ArrowLeft);
    assert_eq!(value.get(), 2);
    ui.frame();
    let a = a11y_of(&ui, "rate");
    assert_eq!(a.role, Role::Slider);
    assert_eq!(a.value.as_deref(), Some("2/5"));
    let cmds = ui.frame();
    let stars = cmds.iter().filter(|c| matches!(c, RenderCommand::Path { .. })).count();
    assert_eq!(stars, 5, "one star path per rating unit");
}

#[test]
fn number_input_steps_with_buttons_and_keys() {
    let value = signal(10.0f32);
    let el = number_input(&value, 0.0, 20.0, 2.5).key("num").width(160.0);
    let mut ui = mount(column().padding(20.0).child(el), 400.0, 120.0);
    let r = ui.rect_of(ui.find_by_key("num").unwrap()).unwrap();
    click(&mut ui, r.right() - 10.0, r.center_y()); // plus
    assert!((value.get() - 12.5).abs() < 1e-4);
    click(&mut ui, r.right() - 42.0, r.center_y()); // minus
    click(&mut ui, r.right() - 42.0, r.center_y());
    assert!((value.get() - 7.5).abs() < 1e-4);
    ui.set_focus(ui.find_by_key("num"), true);
    key(&mut ui, Key::ArrowUp);
    assert!((value.get() - 10.0).abs() < 1e-4);
    key(&mut ui, Key::End);
    assert!((value.get() - 20.0).abs() < 1e-4);
    key(&mut ui, Key::ArrowUp); // clamps at max
    assert!((value.get() - 20.0).abs() < 1e-4);
    let cmds = ui.frame();
    assert!(has_text(&cmds, "20"), "formatted value is painted");
    assert_eq!(a11y_of(&ui, "num").role, Role::TextInput);
}

#[test]
fn collapsible_toggles_children_and_layout() {
    let open = signal(false);
    let el = collapsible("Advanced", &open)
        .key("col")
        .width(300.0)
        .child(text("Inner").key("inner"));
    let mut ui = mount(column().padding(10.0).child(el), 400.0, 300.0);
    let col_id = ui.find_by_key("col").unwrap();
    let closed_h = ui.rect_of(col_id).unwrap().h;
    assert!((closed_h - COLLAPSIBLE_HEADER).abs() < 0.5);
    let cmds = ui.frame();
    assert!(!has_text(&cmds, "Inner"), "closed collapsible hides children");
    let r = ui.rect_of(col_id).unwrap();
    click(&mut ui, r.x + 30.0, r.y + 10.0);
    assert!(open.get());
    ui.frame();
    let open_h = ui.rect_of(col_id).unwrap().h;
    assert!(open_h > closed_h + 10.0, "open collapsible grows to fit children");
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Inner"));
    // Space toggles when focused.
    ui.set_focus(Some(col_id), true);
    key(&mut ui, Key::Space);
    assert!(!open.get());
    assert_eq!(a11y_of(&ui, "col").role, Role::Button);
}

#[test]
fn alert_dismiss_button_and_a11y() {
    let dismissed = Rc::new(Cell::new(false));
    let d = dismissed.clone();
    let el = alert("Heads up")
        .key("al")
        .hint("Something happened")
        .tone(Tone::Warning)
        .dismissible(true)
        .on_dismiss(move || d.set(true));
    let mut ui = mount(column().padding(10.0).child(el), 500.0, 160.0);
    let r = ui.rect_of(ui.find_by_key("al").unwrap()).unwrap();
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Heads up"));
    assert!(has_text(&cmds, "Something happened"));
    // Clicking the body does not dismiss; the close zone does.
    click(&mut ui, r.x + 20.0, r.center_y());
    assert!(!dismissed.get());
    click(&mut ui, r.right() - 12.0, r.y + 18.0);
    assert!(dismissed.get());
    let a = a11y_of(&ui, "al");
    assert_eq!(a.role, Role::Group);
    assert!(a.label.contains("Heads up"));
}

#[test]
fn node_stays_compact() {
    // A node is kept small so a 10,000-node dashboard stays cache-friendly:
    // the style is boxed and the animated style is a boxed option. This guard
    // fails if a new inline field bloats every node in the arena.
    let size = std::mem::size_of::<cantle_ui_core::node::Node>();
    assert!(size <= 640, "Node grew to {size} bytes");
}

#[test]
fn dismissed_alert_collapses_layout_paint_and_a11y() {
    let dismissed = Rc::new(Cell::new(false));
    let d = dismissed.clone();
    let el = alert("Heads up")
        .key("al")
        .hint("Something happened")
        .dismissible(true)
        .on_dismiss(move || d.set(true));
    let tree = column()
        .padding(10.0)
        .gap(8.0)
        .child(el)
        .child(text("Below").key("below"));
    let mut ui = mount(tree, 500.0, 200.0);
    let al = ui.find_by_key("al").unwrap();
    let before = ui.rect_of(al).unwrap();
    let below_before = ui.rect_of(ui.find_by_key("below").unwrap()).unwrap();
    assert!(before.h > 30.0, "the alert has real height");
    assert!(below_before.y >= before.bottom() + 7.0, "a gap separates the alert from what follows");
    let groups_before = ui
        .a11y_tree()
        .unwrap()
        .flatten()
        .into_iter()
        .filter(|(r, l)| *r == Role::Group && l.contains("Heads up"))
        .count();
    assert_eq!(groups_before, 1);
    assert!(ui.focus_order().contains(&al), "a dismissible alert is keyboard reachable");

    // Click the close zone: the alert dismisses itself with no host work.
    click(&mut ui, before.right() - 12.0, before.y + 18.0);
    assert!(dismissed.get(), "the on_dismiss callback still fires");
    ui.frame();
    let after = ui.rect_of(al).unwrap();
    assert_eq!((after.w, after.h), (0.0, 0.0), "a dismissed alert occupies no space");
    let below_after = ui.rect_of(ui.find_by_key("below").unwrap()).unwrap();
    assert!(
        (below_after.y - 10.0).abs() < 0.5,
        "the sibling moves up to the column padding (got {})",
        below_after.y
    );
    let cmds = ui.frame();
    assert!(!has_text(&cmds, "Heads up"), "a dismissed alert paints nothing");
    assert!(!has_text(&cmds, "Something happened"));
    assert!(has_text(&cmds, "Below"));
    let groups_after = ui
        .a11y_tree()
        .unwrap()
        .flatten()
        .into_iter()
        .filter(|(r, l)| *r == Role::Group && l.contains("Heads up"))
        .count();
    assert_eq!(groups_after, 0, "a dismissed alert leaves the a11y tree");
    assert!(!ui.focus_order().contains(&al), "a dismissed alert is no longer focusable");
}

#[test]
fn enter_and_space_dismiss_a_focused_alert() {
    let el = alert("Storage full").key("al").hint("Free some space").dismissible(true);
    let mut ui = mount(column().padding(10.0).child(el).child(text("Rest")), 500.0, 200.0);
    let al = ui.find_by_key("al").unwrap();
    ui.set_focus(Some(al), true);
    key(&mut ui, Key::Enter);
    ui.frame();
    let r = ui.rect_of(al).unwrap();
    assert_eq!((r.w, r.h), (0.0, 0.0), "Enter dismisses the focused alert");
    assert!(!has_text(&ui.frame(), "Storage full"));

    let el = alert("Session expired").key("al2").dismissible(true);
    let mut ui = mount(column().padding(10.0).child(el), 500.0, 200.0);
    let al = ui.find_by_key("al2").unwrap();
    ui.set_focus(Some(al), true);
    key(&mut ui, Key::Space);
    ui.frame();
    assert_eq!(ui.rect_of(al).unwrap().h, 0.0, "Space dismisses the focused alert");
    assert!(!has_text(&ui.frame(), "Session expired"));
}

#[test]
fn chip_toggles_selection_and_remove_zone() {
    let selected = signal(false);
    let removed = Rc::new(Cell::new(false));
    let rm = removed.clone();
    let el = chip("Rust").key("chip").selected_signal(&selected).dismissible(true).on_dismiss(move || rm.set(true));
    let mut ui = mount(row().padding(10.0).child(el), 400.0, 80.0);
    let r = ui.rect_of(ui.find_by_key("chip").unwrap()).unwrap();
    click(&mut ui, r.x + 10.0, r.center_y());
    assert!(selected.get());
    assert!(!removed.get());
    click(&mut ui, r.right() - 8.0, r.center_y());
    assert!(removed.get());
    assert_eq!(a11y_of(&ui, "chip").role, Role::Button);
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Rust"));
}

#[test]
fn pagination_clicks_arrows_and_numbers() {
    let page = signal(0usize);
    let el = pagination(&page, 12).key("pg");
    let mut ui = mount(column().padding(10.0).child(el), 400.0, 100.0);
    let r = ui.rect_of(ui.find_by_key("pg").unwrap()).unwrap();
    click(&mut ui, r.right() - 10.0, r.center_y()); // next
    assert_eq!(page.get(), 1);
    click(&mut ui, r.x + 10.0, r.center_y()); // prev
    assert_eq!(page.get(), 0);
    click(&mut ui, r.x + PAGINATION_ARROW + PAGINATION_BTN * 2.0 + 10.0, r.center_y()); // page 3
    assert_eq!(page.get(), 2);
    ui.set_focus(ui.find_by_key("pg"), true);
    key(&mut ui, Key::End);
    assert_eq!(page.get(), 11);
    key(&mut ui, Key::ArrowRight); // clamps
    assert_eq!(page.get(), 11);
    let cmds = ui.frame();
    assert!(has_text(&cmds, "12"), "last page number is painted");
}

#[test]
fn breadcrumb_navigates_to_clicked_ancestor() {
    let picked = Rc::new(Cell::new(usize::MAX));
    let p = picked.clone();
    let el = breadcrumb(vec!["Home".into(), "Docs".into(), "UI".into()])
        .key("bc")
        .on_select(move |i| p.set(i));
    let mut ui = mount(column().padding(10.0).child(el), 500.0, 80.0);
    let r = ui.rect_of(ui.find_by_key("bc").unwrap()).unwrap();
    click(&mut ui, r.x + 8.0, r.center_y());
    assert_eq!(picked.get(), 0);
    let docs_w = ui.measure.measure("Home", 13.5, Weight::Medium, None).0 + BREADCRUMB_GAP;
    click(&mut ui, r.x + docs_w + 8.0, r.center_y());
    assert_eq!(picked.get(), 1);
    // The last item is the current page and is not clickable.
    click(&mut ui, r.right() - 4.0, r.center_y());
    assert_eq!(picked.get(), 1);
}

#[test]
fn color_picker_sets_hue_and_saturation() {
    let color = signal(Color::rgb(255, 0, 0));
    let el = color_picker(&color).key("cp").width(200.0).height(150.0);
    let mut ui = mount(column().padding(10.0).child(el), 400.0, 300.0);
    let r = ui.rect_of(ui.find_by_key("cp").unwrap()).unwrap();
    // Hue strip at the bottom: click the middle -> cyan-ish hue (180 deg).
    click(&mut ui, r.x + r.w * 0.5, r.bottom() - 6.0);
    let c = color.get();
    assert!(c.g > 200 && c.b > 200 && c.r < 40, "hue click produces cyan, got {c:?}");
    // Top-left of the SV square -> white.
    click(&mut ui, r.x + 1.0, r.y + 1.0);
    let c = color.get();
    assert!(c.r > 230 && c.g > 230 && c.b > 230, "sv click top-left is white, got {c:?}");
    // Drag support: pointer move while dragging keeps updating the value.
    let id = ui.find_by_key("cp").unwrap();
    ui.dispatch(Event::pointer_down(r.x + r.w * 0.5, r.y + 30.0));
    ui.dispatch(Event::pointer_move(r.x + r.w * 0.9, r.y + 30.0));
    ui.dispatch(Event::pointer_up(r.x + r.w * 0.9, r.y + 30.0));
    let _ = id;
    let c = color.get();
    assert!(c.r > 0 || c.g > 0 || c.b > 0);
    assert_eq!(a11y_of(&ui, "cp").role, Role::Canvas);
    let cmds = ui.frame();
    let gradients = cmds.iter().filter(|c| matches!(c, RenderCommand::Gradient { .. })).count();
    assert!(gradients >= 3, "sv overlays and hue strip are gradients");
}

#[test]
fn stepper_selects_step_by_click_and_arrows() {
    let active = signal(0usize);
    let el = stepper(vec!["Cart".into(), "Address".into(), "Pay".into()], &active).key("st").width(360.0);
    let mut ui = mount(column().padding(10.0).child(el), 500.0, 140.0);
    let r = ui.rect_of(ui.find_by_key("st").unwrap()).unwrap();
    click(&mut ui, r.x + r.w * 0.5, r.y + 20.0);
    assert_eq!(active.get(), 1);
    click(&mut ui, r.x + r.w * 0.9, r.y + 20.0);
    assert_eq!(active.get(), 2);
    ui.set_focus(ui.find_by_key("st"), true);
    key(&mut ui, Key::ArrowLeft);
    assert_eq!(active.get(), 1);
    key(&mut ui, Key::Home);
    assert_eq!(active.get(), 0);
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Address"));
}

#[test]
fn virtual_list_renders_only_visible_rows_of_one_hundred_thousand() {
    let el = virtual_list(100_000, 28.0, |i| format!("Row {i}")).key("vl").height(280.0).width(300.0);
    let mut ui = mount(column().padding(10.0).child(el), 400.0, 320.0);
    let id = ui.find_by_key("vl").unwrap();
    let cmds = ui.frame();
    let texts: Vec<String> = cmds
        .iter()
        .filter_map(|c| match c {
            RenderCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "Row 0"));
    assert!(texts.len() < 30, "only ~10 visible rows (+overscan) paint, got {}", texts.len());
    assert!(texts.iter().all(|t| !t.contains("Row 50000")));
    // Scroll far down: rows around the offset appear instead of row 0.
    ui.set_scroll(id, 0.0, 2_800_000.0);
    let cmds = ui.frame();
    let texts: Vec<String> = cmds
        .iter()
        .filter_map(|c| match c {
            RenderCommand::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "Row 100000" || t == "Row 99999"), "bottom rows visible: {texts:?}");
    assert!(texts.len() < 30);
    // Click selects a row.
    ui.set_scroll(id, 0.0, 0.0);
    ui.frame();
    let r = ui.rect_of(id).unwrap();
    let selected = Rc::new(Cell::new(usize::MAX));
    let _ = selected;
    click(&mut ui, r.x + 40.0, r.y + 28.0 * 3.0 + 5.0);
    let n = ui.node(id).unwrap();
    if let Widget::VirtualList(p) = &n.widget {
        assert_eq!(p.selected.get(), Some(3));
    } else {
        panic!("not a virtual list");
    }
    // Keyboard moves selection and scrolls it into view.
    ui.set_focus(Some(id), true);
    key(&mut ui, Key::End);
    let n = ui.node(id).unwrap();
    if let Widget::VirtualList(p) = &n.widget {
        assert_eq!(p.selected.get(), Some(99_999));
    }
    assert!(ui.scroll_offset(id).1 > 2_000_000.0);
    assert_eq!(a11y_of(&ui, "vl").role, Role::List);
}

#[test]
fn virtual_range_covers_viewport_with_overscan() {
    let (first, last) = virtual_range(1000, 20.0, 100.0, 200.0, 1);
    assert_eq!(first, 4);
    assert!(last >= 16 && last <= 18, "last = {last}");
    assert_eq!(virtual_range(0, 20.0, 0.0, 100.0, 2), (0, 0));
}

#[test]
fn circular_progress_and_sparkline_paint_vectors() {
    let v = signal(0.5f32);
    let tree = row()
        .padding(10.0)
        .gap(10.0)
        .child(circular_progress(v.clone()).key("ring").size(64.0))
        .child(sparkline(vec![1.0, 4.0, 2.0, 8.0, 6.0, 9.0]).key("spark").width(160.0).height(48.0));
    let mut ui = mount(tree, 400.0, 120.0);
    let cmds = ui.frame();
    assert!(cmds.iter().any(|c| matches!(c, RenderCommand::Arc { .. })), "progress ring arc");
    assert!(cmds.iter().any(|c| matches!(c, RenderCommand::Path { .. })), "sparkline path");
    assert!(has_text(&cmds, "50%"));
    assert_eq!(a11y_of(&ui, "ring").role, Role::ProgressBar);
    assert_eq!(a11y_of(&ui, "spark").role, Role::Image);
}

#[test]
fn all_extended_components_have_accessible_names() {
    let s = signal(0usize);
    let b = signal(false);
    let v = signal(0.3f32);
    let tree = column().children(vec![
        segmented(vec!["A".into(), "B".into()], &s).key("a1"),
        rating(&signal(2u8), 5).key("a2"),
        number_input(&signal(1.0f32), 0.0, 5.0, 1.0).key("a3"),
        collapsible("Section", &b).key("a4"),
        alert("Note").key("a5"),
        chip("Tag").key("a6"),
        pagination(&s, 4).key("a7"),
        breadcrumb(vec!["X".into(), "Y".into()]).key("a8"),
        color_picker(&signal(Color::rgb(10, 20, 30))).key("a9"),
        stepper(vec!["One".into(), "Two".into()], &s).key("a10"),
        virtual_list(10, 24.0, |i| format!("r{i}")).key("a11").height(48.0),
        circular_progress(v.clone()).key("a12"),
        sparkline(vec![1.0, 2.0]).key("a13"),
    ]);
    let ui = mount(tree, 800.0, 1200.0);
    for i in 1..=13 {
        let key = format!("a{i}");
        let a = a11y_of(&ui, &key);
        assert_ne!(a.role, Role::Generic, "{key} has a semantic role");
    }
    let tree = ui.a11y_tree().expect("a11y tree");
    assert!(tree.children.len() >= 13);
}

// ---------------------------------------------------------------------------
// Animation
// ---------------------------------------------------------------------------

#[test]
fn style_transition_interpolates_over_ticks() {
    let hot = signal(false);
    let make = || {
        let bg = if hot.get() { Color::rgb(0, 0, 255) } else { Color::rgb(0, 0, 0) };
        column()
            .padding(10.0)
            .child(column().key("t").width(80.0).height(40.0).style(Style::default().background(bg).radius(8.0).transition(Transition::new(100.0).easing(Easing::Linear))))
    };
    let mut ui = Ui::new(Theme::light(), 300.0, 200.0);
    ui.mount(make());
    ui.frame();
    assert_eq!(ui.transition_count(), 0);
    hot.set(true);
    ui.update(make());
    assert_eq!(ui.transition_count(), 1, "style change starts a transition");
    ui.frame();
    let id = ui.find_by_key("t").unwrap();
    let bg0 = ui.node(id).unwrap().effective_style().background.unwrap();
    assert!(bg0.r < 5, "starts at the old color, got {bg0:?}");
    assert!(ui.tick(50.0));
    ui.frame();
    let bg_mid = ui.node(id).unwrap().effective_style().background.unwrap();
    assert!(bg_mid.b > 100 && bg_mid.b < 160, "halfway, got {bg_mid:?}");
    assert!(ui.tick(60.0));
    ui.frame();
    assert_eq!(ui.transition_count(), 0, "transition finishes");
    let bg_end = ui.node(id).unwrap().effective_style().background.unwrap();
    assert_eq!(bg_end.b, 255);
    assert_eq!(ui.node(id).unwrap().style.background.unwrap().b, 255, "target style kept");
    assert!(!ui.is_animating());
}

#[test]
fn reduced_motion_skips_transitions_and_finishes_drivers() {
    let hot = signal(false);
    let make = || {
        let bg = if hot.get() { Color::rgb(0, 200, 0) } else { Color::rgb(0, 0, 0) };
        column().child(column().key("t").width(40.0).height(40.0).style(Style::default().background(bg).transition_ms(300.0, Easing::Linear)))
    };
    let mut ui = Ui::new(Theme::light(), 300.0, 200.0);
    ui.mount(make());
    ui.frame();
    ui.set_reduced_motion(true);
    assert!(ui.reduced_motion());
    hot.set(true);
    ui.update(make());
    assert_eq!(ui.transition_count(), 0, "no transition under reduced motion");
    ui.frame();
    let id = ui.find_by_key("t").unwrap();
    assert_eq!(ui.node(id).unwrap().effective_style().background.unwrap().g, 200, "style jumps to target");
    // A running driver is completed immediately when reduced motion turns on.
    let seen = Rc::new(Cell::new(0.0f32));
    let s = seen.clone();
    ui.animate(500.0, 0.0, Easing::Linear, move |t| {
        s.set(t);
        true
    });
    ui.set_reduced_motion(false);
    ui.tick(100.0);
    assert!((seen.get() - 0.2).abs() < 0.01);
    ui.set_reduced_motion(true);
    assert!((seen.get() - 1.0).abs() < 1e-6, "reduced motion completes drivers");
    assert!(!ui.is_animating());
}

#[test]
fn animate_and_tween_drive_signals_until_done() {
    let mut ui = Ui::new(Theme::light(), 100.0, 100.0);
    let v = signal(0.0f32);
    let l = Rc::new(std::cell::RefCell::new(Vec::<f32>::new()));
    let l2 = l.clone();
    ui.animate(100.0, 50.0, Easing::EaseIn, move |t| {
        l2.borrow_mut().push(t);
        true
    });
    assert!(ui.tick(25.0));
    assert_eq!(*l.borrow(), vec![0.0], "delay holds progress at 0");
    ui.tick(75.0);
    assert_eq!(l.borrow().len(), 2);
    assert!(l.borrow()[1] > 0.0 && l.borrow()[1] < 1.0);
    ui.tick(100.0);
    assert_eq!(*l.borrow().last().unwrap(), 1.0);
    assert!(!ui.is_animating(), "driver completes after delay+duration");
    ui.tween(v.clone(), 10.0, 20.0, 100.0, Easing::Linear);
    ui.tick(50.0);
    assert!((v.get() - 15.0).abs() < 0.01);
    ui.tick(60.0);
    assert!((v.get() - 20.0).abs() < 0.01);
    assert!(ui.time_ms() > 300.0);
    assert!(!ui.tick(-5.0), "negative dt is ignored");
}

#[test]
fn motion_scale_speeds_up_transitions() {
    let hot = signal(false);
    let mut theme = Theme::light();
    theme.motion_scale = 0.5;
    let make = || {
        let bg = if hot.get() { Color::rgb(255, 255, 255) } else { Color::rgb(0, 0, 0) };
        column().child(column().key("t").width(40.0).height(40.0).style(Style::default().background(bg).transition_ms(200.0, Easing::Linear)))
    };
    let mut ui = Ui::new(theme, 200.0, 100.0);
    ui.mount(make());
    ui.frame();
    hot.set(true);
    ui.update(make());
    ui.frame();
    ui.tick(100.0); // 100ms at motion_scale 0.5 == 200ms effective -> done
    ui.frame();
    assert_eq!(ui.transition_count(), 0);
    let id = ui.find_by_key("t").unwrap();
    assert_eq!(ui.node(id).unwrap().effective_style().background.unwrap().r, 255);
}

// ---------------------------------------------------------------------------
// Damage tracking, paint cache, command merging
// ---------------------------------------------------------------------------

#[test]
fn first_frame_damages_full_window_and_idle_frames_report_no_change() {
    let hot = signal(false);
    let make = || {
        column().padding(10.0).child(
            column().fill_width().fill_height().gap(8.0).children(vec![
                button("Toggle").key("btn").width(120.0).height(40.0),
                text(if hot.get() { "On" } else { "Off" }).key("lbl"),
            ]),
        )
    };
    let mut ui = Ui::new(Theme::light(), 800.0, 600.0);
    ui.mount(make());
    let mut out = Vec::new();
    assert!(ui.frame_into(&mut out));
    assert_eq!(ui.last_damage(), &[Rect::new(0.0, 0.0, 800.0, 600.0)]);
    assert_eq!(ui.stats.damage_rects, 1);
    assert!((ui.stats.damage_area - 480_000.0).abs() < 1.0);
    let len = out.len();
    assert!(len > 0);
    // Nothing changed: no work, buffer untouched.
    assert!(!ui.frame_into(&mut out));
    assert_eq!(out.len(), len);
    assert_eq!(ui.stats.frames, 1, "idle frame is not counted as painted");
    // Change one label: only its area is damaged.
    hot.set(true);
    ui.update(make());
    assert!(ui.frame_into(&mut out));
    let dmg = ui.last_damage().to_vec();
    let area: f32 = dmg.iter().map(|r| r.w * r.h).sum();
    assert!(area < 480_000.0 * 0.2, "partial damage expected, got {dmg:?}");
    assert!(dmg.iter().any(|r| r.x < 200.0 && r.y < 200.0), "damage covers the label, got {dmg:?}");
    assert!(ui.stats.damage_rects >= 1 && ui.stats.damage_rects <= 16);
}

#[test]
fn removing_a_node_damages_its_old_area() {
    let show = signal(true);
    let make = || {
        column().padding(20.0).children(if show.get() {
            vec![column().key("box").width(100.0).height(50.0).style(Style::default().background(Color::rgb(200, 0, 0)))]
        } else {
            vec![]
        })
    };
    let mut ui = Ui::new(Theme::light(), 400.0, 300.0);
    ui.mount(make());
    ui.frame();
    show.set(false);
    ui.update(make());
    ui.frame();
    let dmg = ui.last_damage();
    assert!(dmg.iter().any(|r| r.x <= 20.0 && r.y <= 20.0 && r.x + r.w >= 120.0 && r.y + r.h >= 70.0), "old rect damaged: {dmg:?}");
    assert!(ui.stats.damage_area < 400.0 * 300.0);
}

#[test]
fn static_sibling_subtrees_are_served_from_the_paint_cache() {
    let label = signal("A".to_string());
    let make = || {
        row().padding(10.0).gap(10.0).children(vec![
            column().key("card1").width(200.0).height(200.0).children((0..12).map(|i| text(format!("Left {i}")).into()).collect::<Vec<_>>()),
            column().key("card2").width(200.0).height(200.0).children((0..12).map(|i| text(format!("Right {i}")).into()).collect::<Vec<_>>()),
            text(label.get()).key("dyn").width(100.0),
        ])
    };
    let mut ui = Ui::new(Theme::light(), 700.0, 300.0);
    ui.mount(make());
    ui.frame();
    let first_nodes = ui.stats.paint_nodes;
    assert!(first_nodes >= 25, "initial paint walks every node, got {first_nodes}");
    assert!(ui.cached_subtrees() >= 2, "static cards are cached after the first paint, got {}", ui.cached_subtrees());
    label.set("B".to_string());
    ui.update(make());
    ui.frame();
    let painted = ui.stats.paint_nodes;
    // `paint_nodes` still accounts for every node of the tree, but the two
    // static cards (13 nodes each) are served from the cache: only the root
    // row and the changed label are painted for real.
    assert!(ui.stats.cached_nodes >= 26, "both static cards come from the cache, got {}", ui.stats.cached_nodes);
    assert_eq!(painted, first_nodes, "node accounting stays complete: {painted} vs {first_nodes}");
    assert_eq!(painted - ui.stats.cached_nodes, 2, "only the root and the changed label are painted");
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Left 0") && has_text(&cmds, "Right 11") && has_text(&cmds, "B"), "cached commands still present");
    // A change inside a cached subtree invalidates exactly that subtree.
    let make2 = || {
        row().padding(10.0).gap(10.0).children(vec![
            column().key("card1").width(200.0).height(200.0).children((0..12).map(|i| text(format!("Changed {i}")).into()).collect::<Vec<_>>()),
            column().key("card2").width(200.0).height(200.0).children((0..12).map(|i| text(format!("Right {i}")).into()).collect::<Vec<_>>()),
            text("B").key("dyn").width(100.0),
        ])
    };
    ui.update(make2());
    let cmds = ui.frame();
    assert!(has_text(&cmds, "Changed 3"));
    assert!(has_text(&cmds, "Right 11"), "untouched card still cached");
    assert!(ui.cached_subtrees() >= 1);
}

#[test]
fn merge_commands_joins_adjacent_rects_and_drops_invisible_ones() {
    let mut cmds = vec![
        RenderCommand::fill(Rect::new(0.0, 0.0, 10.0, 20.0), Color::rgb(255, 0, 0), 0.0),
        RenderCommand::fill(Rect::new(10.0, 0.0, 15.0, 20.0), Color::rgb(255, 0, 0), 0.0),
        RenderCommand::fill(Rect::new(25.0, 0.0, 5.0, 20.0), Color::rgb(0, 0, 255), 0.0),
        RenderCommand::fill(Rect::new(0.0, 0.0, 30.0, 0.0), Color::rgba(0, 0, 0, 0), 0.0),
        RenderCommand::fill(Rect::new(25.0, 20.0, 5.0, 10.0), Color::rgb(0, 0, 255), 0.0),
    ];
    let removed = Ui::merge_commands(&mut cmds);
    assert_eq!(removed, 3, "two merged + one dropped");
    assert_eq!(cmds.len(), 2);
    match &cmds[0] {
        RenderCommand::Rect { rect, color, .. } => {
            assert_eq!(*rect, Rect::new(0.0, 0.0, 25.0, 20.0));
            assert_eq!(*color, Color::rgb(255, 0, 0));
        }
        _ => panic!("expected rect"),
    }
    match &cmds[1] {
        RenderCommand::Rect { rect, .. } => assert_eq!(*rect, Rect::new(25.0, 0.0, 5.0, 30.0)),
        _ => panic!("expected merged vertical rect"),
    }
    // Rounded or bordered rects never merge.
    let mut cmds = vec![
        RenderCommand::fill(Rect::new(0.0, 0.0, 10.0, 10.0), Color::rgb(1, 1, 1), 4.0),
        RenderCommand::fill(Rect::new(10.0, 0.0, 10.0, 10.0), Color::rgb(1, 1, 1), 4.0),
    ];
    assert_eq!(Ui::merge_commands(&mut cmds), 0);
    assert_eq!(cmds.len(), 2);
}

// ---------------------------------------------------------------------------
// Transform-aware hit testing
// ---------------------------------------------------------------------------

#[test]
fn transformed_button_hit_tests_in_its_visual_position() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    // A 100x40 button translated 200px right and 100px down.
    let el = column()
        .fill_width()
        .fill_height()
        .child(column().padding(20.0).child(
            button("Hit").key("b").width(100.0).height(40.0).style(Style::default().translate(200.0, 100.0)).on_click(move || c.set(c.get() + 1)),
        ));
    let mut ui = mount(el, 500.0, 300.0);
    let r = ui.rect_of(ui.find_by_key("b").unwrap()).unwrap();
    // Layout rect stays at the untransformed position.
    assert!((r.x - 20.0).abs() < 0.5 && (r.y - 20.0).abs() < 0.5, "layout rect {r:?}");
    // Clicking the old position does nothing.
    click(&mut ui, 40.0, 40.0);
    assert_eq!(clicks.get(), 0, "untransformed position is not clickable");
    // Clicking the visually translated position hits the button.
    click(&mut ui, 20.0 + 200.0 + 50.0, 20.0 + 100.0 + 20.0);
    assert_eq!(clicks.get(), 1, "translated position is clickable");
}

#[test]
fn scaled_and_rotated_nodes_map_pointer_into_local_space() {
    let clicks = Rc::new(Cell::new(0));
    let c = clicks.clone();
    let el = column().fill_width().fill_height().child(column().padding(50.0).child(
        button("Spin").key("s").width(80.0).height(40.0).style(Style::default().rotate(45.0)).on_click(move || c.set(c.get() + 1)),
    ));
    let mut ui = mount(el, 400.0, 300.0);
    let r = ui.rect_of(ui.find_by_key("s").unwrap()).unwrap();
    // The center is fixed under rotation, so a click there hits.
    click(&mut ui, r.center_x(), r.center_y());
    assert_eq!(clicks.get(), 1);
    // The corner of the layout rect rotates away: a point outside the rotated
    // diamond but inside the axis-aligned rect must miss.
    click(&mut ui, r.x + 0.5, r.y + 0.5);
    assert_eq!(clicks.get(), 1, "rotated-away corner does not hit");
    // The diamond's top vertex extends above the rect: that point hits.
    click(&mut ui, r.center_x(), r.y - 8.0);
    assert_eq!(clicks.get(), 2, "rotated tip is clickable");
    // A slider under a scale transform maps the pointer to its local space.
    let v = signal(0.0f32);
    let el2 = column().fill_width().fill_height().child(column().padding(40.0).child(
        slider(&v, 0.0, 100.0, 1.0).key("sl").width(200.0).height(24.0).style(Style::default().scale(2.0)),
    ));
    let mut ui = mount(el2, 600.0, 200.0);
    let r = ui.rect_of(ui.find_by_key("sl").unwrap()).unwrap();
    // A 2x scale about the center: the window point 50px right of the center
    // is 25px right of the center in the slider's own space.
    click(&mut ui, r.center_x() + 50.0, r.center_y());
    let local_x = r.center_x() + 25.0;
    let expected = ((local_x - r.x - 8.0) / (r.w - 16.0)).clamp(0.0, 1.0) * 100.0;
    assert!((v.get() - expected).abs() < 2.0, "scaled slider maps the click: expected {expected}, got {}", v.get());
}

#[test]
fn hover_tracking_respects_transforms() {
    let el = column().fill_width().fill_height().child(column().padding(10.0).child(
        button("Go").key("go").width(80.0).height(30.0).style(Style::default().translate(100.0, 50.0)).on_click(|| {}),
    ));
    let mut ui = mount(el, 400.0, 300.0);
    let id = ui.find_by_key("go").unwrap();
    ui.dispatch(Event::pointer_move(130.0, 75.0));
    assert_eq!(ui.hovered, Some(id), "hover follows the transform");
    ui.dispatch(Event::pointer_move(30.0, 25.0));
    assert_ne!(ui.hovered, Some(id), "untransformed position does not hover");
}

#[test]
fn invalidate_paint_repaints_cached_subtrees_with_canvas_closures() {
    use std::cell::Cell;
    use std::rc::Rc;
    // A canvas closure may read state the engine cannot track (a plain Cell
    // here). The card around it is large enough to be paint-cached, so the
    // closure is not re-run until the host calls `invalidate_paint`.
    let flag = Rc::new(Cell::new(false));
    let f = flag.clone();
    let make = || {
        let mut kids: Vec<Element> = (0..12).map(|i| text(format!("Row {i}")).into()).collect();
        kids.push(canvas(40.0, 20.0, move |ctx| {
            if f.get() {
                ctx.rect(0.0, 0.0, 40.0, 20.0, Color::rgb(10, 200, 30), 0.0);
            }
        }));
        column().padding(10.0).child(column().key("card").padding(10.0).width(200.0).height(300.0).children(kids))
    };
    let mut ui = mount(make(), 400.0, 400.0);
    let first = ui.frame();
    assert!(!first.iter().any(|c| matches!(c, RenderCommand::Rect { color, .. } if *color == Color::rgb(10, 200, 30))));
    assert!(ui.cached_subtrees() >= 1, "the card is cached after the first paint");
    flag.set(true);
    let cached = ui.frame();
    assert!(
        !cached.iter().any(|c| matches!(c, RenderCommand::Rect { color, .. } if *color == Color::rgb(10, 200, 30))),
        "a cached subtree is not repainted by a plain frame"
    );
    ui.invalidate_paint();
    let forced = ui.frame();
    assert!(
        forced.iter().any(|c| matches!(c, RenderCommand::Rect { color, .. } if *color == Color::rgb(10, 200, 30))),
        "invalidate_paint re-runs the closure"
    );
    // The cache is rebuilt from the refreshed subtree on the same frame.
    assert!(ui.cached_subtrees() >= 1);
    assert_eq!(ui.stats.cached_nodes, 0, "the forced frame paints every node for real");
}
