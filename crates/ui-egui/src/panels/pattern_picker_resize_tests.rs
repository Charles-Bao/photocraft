//! #31093: the pattern picker in a tool's options bar is resized by the grip in its bottom right corner. It opens
//! centred under its swatch and inside the window, a wider picker shows more tiles on a row, and the size the user
//! leaves it at is the one it opens with next, whichever tool opens it.

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, Rect, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::pattern_swatches;
use crate::PhotocraftApp;
use crate::state::Tool;

type H = Harness<'static, Box<PhotocraftApp>>;

/// The options bar of `tool`, over a library with more patterns than one row of the picker holds.
fn bar(tool: Tool) -> H {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.run("file.new", json!({"width": 40, "height": 40})).unwrap();
    for side in 4..16 {
        app.run("edit.definePattern", json!({"name": format!("Tile {side}"), "rect": [0, 0, side, side]})).unwrap();
    }
    choose(&mut app, tool);
    crate::theme::install_fonts(app.ctx());
    crate::theme::apply(app.ctx(), &crate::theme::AppTheme::pro());
    let mut h = Harness::builder()
        .with_context(app.ctx().clone())
        .with_size(vec2(1800.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut Box<PhotocraftApp>| crate::panels::options_bar(app, ui), app);
    h.run_steps(4);
    h
}

/// Makes `tool` the current tool, with the source that enables the pattern swatch on its bar.
fn choose(app: &mut PhotocraftApp, tool: Tool) {
    app.ui.tool = tool;
    app.ui.tool_options.bucket_fill_pattern = true;
    app.ui.tool_options.healing_source = "pattern".into();
}

/// The bar's pattern swatch: the smallest part named "Patterns" (the open picker and its list have that name too).
fn swatch(h: &H) -> Rect {
    h.query_all_by_label("Patterns")
        .filter(|n| n.accesskit_node().role() != Role::Label)
        .map(|n| n.rect())
        .filter(|r| r.width() > 1.0)
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .expect("the pattern swatch on the bar")
}

/// The picker's popup, while it is open.
fn popup(h: &H) -> Option<Rect> {
    h.query_all_by_role(Role::Dialog).find(|n| n.accesskit_node().label().as_deref() == Some("Patterns")).map(|n| n.rect())
}

fn press(h: &mut H, at: Pos2, down: bool) {
    h.event(Event::PointerMoved(at));
    h.event(Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: down, modifiers: Modifiers::NONE });
    h.run_steps(1);
}

/// Opens the picker with a click on the swatch. Returns the swatch and the popup.
fn open(h: &mut H) -> (Rect, Rect) {
    let field = swatch(h);
    press(h, field.center(), true);
    press(h, field.center(), false);
    h.run_steps(4);
    (field, popup(h).expect("a click on the swatch opens the picker"))
}

fn close(h: &mut H) {
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(popup(h).is_none(), "Escape closes the picker");
}

/// Drags the picker's bottom right corner by `by`. Returns the popup after the drag.
fn drag_grip(h: &mut H, by: Vec2) -> Rect {
    let at = popup(h).expect("the picker is open").max - vec2(2.0, 2.0);
    press(h, at, true);
    h.event(Event::PointerMoved(at + by));
    h.run_steps(3);
    press(h, at + by, false);
    h.run_steps(4);
    popup(h).expect("the picker stays open after the drag")
}

/// How many pattern tiles stand on the first row of the open picker.
fn tiles_on_the_first_row(h: &mut H) -> usize {
    let inside = popup(h).expect("the picker is open");
    let names: Vec<String> = pattern_swatches(h.state_mut()).into_iter().map(|swatch| swatch.name).collect();
    let tiles: Vec<Rect> = names
        .iter()
        .flat_map(|name| h.query_all_by_label(name.as_str()).map(|n| n.rect()).collect::<Vec<_>>())
        .filter(|r| r.width() > 1.0 && inside.contains(r.center()))
        .collect();
    let top = tiles.iter().map(|r| r.center().y).fold(f32::INFINITY, f32::min);
    // A tile may be more than one part of that name: count the columns.
    let mut columns: Vec<i32> = tiles.iter().filter(|r| (r.center().y - top).abs() <= 1.0).map(|r| r.center().x.round() as i32).collect();
    columns.sort_unstable();
    columns.dedup();
    columns.len()
}

#[test]
fn the_picker_opens_centred_under_its_swatch() {
    let mut h = bar(Tool::PatternStamp);
    let (field, shown) = open(&mut h);
    assert!((shown.center().x - field.center().x).abs() <= 1.0, "centred on the swatch: {shown:?} under {field:?}");
    assert!(shown.top() >= field.bottom() - 1.0, "below the swatch: {shown:?} under {field:?}");
    assert!(h.ctx.content_rect().contains_rect(shown), "inside the window: {shown:?}");
}

#[test]
fn the_bottom_right_grip_resizes_the_picker_and_a_wider_picker_shows_more_tiles_on_a_row() {
    let mut h = bar(Tool::PatternStamp);
    let (_, before) = open(&mut h);
    let tiles = tiles_on_the_first_row(&mut h);
    assert!(tiles > 0, "the picker shows its patterns as tiles");

    let by = vec2(200.0, 330.0);
    let resized = drag_grip(&mut h, by);
    assert!((resized.size() - before.size() - by).length() <= 2.0, "the corner follows the pointer: {before:?} to {resized:?}");
    assert!((resized.min - before.min).length() <= 1.0, "the top left corner stays where it was: {before:?} to {resized:?}");
    let wider = tiles_on_the_first_row(&mut h);
    assert!(wider > tiles, "a wider picker shows more tiles on a row: {tiles}, then {wider}");
}

#[test]
fn the_size_is_kept_for_the_next_opening_in_every_tool() {
    let mut h = bar(Tool::PatternStamp);
    let (_, before) = open(&mut h);
    let left = drag_grip(&mut h, vec2(80.0, 60.0)).size();
    assert!(left.x > before.width() + 60.0 && left.y > before.height() + 40.0, "the drag resized the picker: {before:?} to {left:?}");
    close(&mut h);

    for tool in [Tool::PatternStamp, Tool::PaintBucket, Tool::Healing] {
        choose(h.state_mut(), tool);
        h.run_steps(4);
        let (field, shown) = open(&mut h);
        assert!((shown.size() - left).length() <= 1.0, "{tool:?} opens the picker at the size it was left at: {:?}, not {left:?}", shown.size());
        assert!((shown.center().x - field.center().x).abs() <= 1.0, "{tool:?}: centred under its swatch at that size: {shown:?} under {field:?}");
        close(&mut h);
    }
}

#[test]
fn a_picker_too_wide_to_centre_under_its_swatch_stays_inside_the_window() {
    let mut h = bar(Tool::PaintBucket);
    let (field, _) = open(&mut h);
    // Wider than twice the swatch's distance from the window's edge: centred under the swatch it would start outside.
    let left = drag_grip(&mut h, vec2(2.0 * field.center().x, 0.0));
    assert!(left.width() > 2.0 * field.center().x, "the drag made the picker that wide: {left:?}");
    close(&mut h);

    let (_, shown) = open(&mut h);
    let window = h.ctx.content_rect();
    assert!(window.contains_rect(shown), "the picker stays inside the window: {shown:?} in {window:?}");
    assert!((shown.size() - left.size()).length() <= 1.0, "at the size it was left at: {shown:?}, not {left:?}");
}
