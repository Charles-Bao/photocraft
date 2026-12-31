//! #30134: Filter › Blur › Radial Blur shows Method and Quality as two titled groups of radio buttons, "Blur Method"
//! over "Quality", so all five choices show at once. The `method` and `quality` values, their defaults and what the
//! command and the preview get stay as they were with the two dropdowns.

use craft::ui::dialog::DialogId;
use craft::ui::patterns::form_dialogs::{HostedParamDialog, Param, ParamKind};
use egui::accesskit::{Role, Toggled};
use egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use crate::PhotocraftApp;
use crate::dialogs::filter_dialog::{command_params, open, params};
use crate::new_layer_ui::testing::set;

type H = Harness<'static, Box<PhotocraftApp>>;

const COMMAND: &str = "filter.blur.radialBlur";
/// The buttons from the top: the two of Blur Method, then the three of Quality.
const LABELS: [&str; 5] = ["Spin", "Zoom", "Draft", "Good", "Best"];

/// The dialogs alone over a small document, so no tool or menu shares a name with a button.
fn app() -> H {
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    app.background_jobs = false;
    app.run("file.new", json!({"width": 48, "height": 32, "background": "white"})).unwrap();
    let mut h = Harness::builder()
        .with_context(app.ctx().clone())
        .with_size(vec2(1000.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui_state(|ui, app: &mut Box<PhotocraftApp>| crate::dialogs::run(app, ui), app);
    PhotocraftApp::setup_context(&h.ctx, Default::default());
    h.run_steps(2);
    h
}

fn open_dialog(h: &mut H) -> DialogId {
    let id = open(h.state_mut(), COMMAND).expect("the dialog opens");
    h.run_steps(4);
    id
}

/// The selected buttons, from the top.
fn selected(h: &H) -> Vec<&'static str> {
    LABELS.into_iter().filter(|label| h.get_by_role_and_label(Role::RadioButton, label).accesskit_node().toggled() == Some(Toggled::True)).collect()
}

/// The button among `labels` that has the keyboard focus.
fn focused(h: &H, labels: &[&'static str]) -> Option<&'static str> {
    labels.iter().copied().find(|label| h.get_by_role_and_label(Role::RadioButton, label).is_focused())
}

/// The method and quality OK would run the command with.
fn sent(h: &H, id: DialogId) -> (Option<String>, Option<String>) {
    let dialog = h.state().framework.dialogs.get_by_id::<HostedParamDialog>(id).expect("the dialog is open");
    pair(&command_params(COMMAND, dialog.fields()))
}

/// The method and quality the canvas preview of the open dialog ran with, once it shows a result.
fn previewed(h: &mut H) -> Option<(Option<String>, Option<String>)> {
    let app = h.state_mut();
    let ctx = app.ctx().clone();
    crate::canvas::ensure_filter_preview(app, 0, &ctx);
    let preview = app.filter_preview.as_ref()?;
    preview.result.as_ref()?;
    Some(pair(&preview.key.params))
}

fn pair(params: &Value) -> (Option<String>, Option<String>) {
    let text = |key: &str| params.get(key).and_then(Value::as_str).map(str::to_owned);
    (text("method"), text("quality"))
}

fn chosen(method: &str, quality: &str) -> (Option<String>, Option<String>) {
    (Some(method.to_owned()), Some(quality.to_owned()))
}

/// The values and the default of the choice or radio row `key`.
fn choices(rows: &[Param], key: &str) -> (Vec<String>, Option<String>) {
    match rows.iter().find(|row| row.key == key).map(|row| &row.kind) {
        Some(ParamKind::Choice { options, default, .. } | ParamKind::Radio { options, default, .. }) => {
            (options.iter().map(|(id, _)| id.clone()).collect(), default.clone())
        }
        _ => panic!("{key} is neither a choice nor a radio row"),
    }
}

/// Moves the focus down its group to the button `label`, then presses Space.
fn choose_with_arrow_down_and_space(h: &mut H, label: &'static str) {
    for _ in 0..LABELS.len() {
        if focused(h, &[label]).is_some() {
            break;
        }
        h.key_press(Key::ArrowDown);
        h.run_steps(2);
    }
    assert_eq!(focused(h, &LABELS), Some(label), "Arrow Down moves the focus to {label}");
    h.key_press(Key::Space);
    h.run_steps(3);
}

#[test]
fn method_and_quality_are_two_titled_radio_groups_opening_on_spin_and_good() {
    let mut h = app();
    let id = open_dialog(&mut h);
    let tops = LABELS.map(|label| h.get_by_role_and_label(Role::RadioButton, label).rect().top());
    assert!(tops.windows(2).all(|pair| pair[0] < pair[1]), "Spin, Zoom, Draft, Good, Best, one below the other: {tops:?}");
    for group in ["Blur Method", "Quality"] {
        h.get_by_role_and_label(Role::RadioGroup, group);
    }
    assert!(h.query_by_role(Role::ComboBox).is_none(), "no dropdown remains");
    assert_eq!(selected(&h), ["Spin", "Good"], "nothing remembered");
    assert_eq!(sent(&h, id), chosen("spin", "good"));
}

/// A choice the command gains, renames or reorders, or a default it changes, shows here until the groups follow.
#[test]
fn the_groups_offer_the_commands_own_choices_and_defaults() {
    let spec = photocraft_engine::commands::find(COMMAND).expect("the command").params;
    let mut app = PhotocraftApp::new(photocraft_engine::Session::new(), crate::Services::default());
    let shown = params(&mut app, COMMAND, spec);
    let own = Param::parse_list(spec);
    for key in ["method", "quality"] {
        assert_eq!(choices(&shown, key), choices(&own, key), "{key}");
    }
}

#[test]
fn a_click_chooses_and_the_command_and_the_preview_follow() {
    let mut h = app();
    let id = open_dialog(&mut h);
    for label in ["Zoom", "Best"] {
        h.get_by_role_and_label(Role::RadioButton, label).click();
        h.run_steps(3);
    }
    assert_eq!(selected(&h), ["Zoom", "Best"]);
    assert_eq!(sent(&h, id), chosen("zoom", "best"));
    assert_eq!(previewed(&mut h), Some(chosen("zoom", "best")), "the preview runs what was clicked");
}

#[test]
fn values_set_from_outside_select_their_buttons_and_come_back_after_ok() {
    let mut h = app();
    let id = open_dialog(&mut h);
    set(h.state_mut(), id, "method", json!("zoom")).unwrap();
    set(h.state_mut(), id, "quality", json!("draft")).unwrap();
    h.run_steps(3);
    assert_eq!(selected(&h), ["Zoom", "Draft"], "`ui.dialog.set` takes the command's values");
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);

    let id = open_dialog(&mut h);
    assert_eq!(selected(&h), ["Zoom", "Draft"], "remembered after OK");
    assert_eq!(sent(&h, id), chosen("zoom", "draft"));
}

/// Tab reaches each group; inside one the arrow keys move the focus and Space chooses the focused button.
#[test]
fn the_keyboard_alone_reaches_both_groups_and_chooses_in_each() {
    let mut h = app();
    let id = open_dialog(&mut h);
    let (methods, qualities) = LABELS.split_at(2);
    for _ in 0..20 {
        if focused(&h, methods).is_some() {
            break;
        }
        h.key_press(Key::Tab);
        h.run_steps(2);
    }
    assert!(focused(&h, methods).is_some(), "Tab reaches the Blur Method group");
    choose_with_arrow_down_and_space(&mut h, "Zoom");
    assert_eq!(selected(&h), ["Zoom", "Good"], "Space chooses the focused method");

    h.key_press(Key::Tab);
    h.run_steps(2);
    assert!(focused(&h, qualities).is_some(), "the next Tab stop is the Quality group");
    choose_with_arrow_down_and_space(&mut h, "Best");
    assert_eq!(selected(&h), ["Zoom", "Best"], "Space chooses the focused quality");
    assert_eq!(sent(&h, id), chosen("zoom", "best"));
}
