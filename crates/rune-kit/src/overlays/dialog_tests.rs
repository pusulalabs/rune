use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime, col};

use super::*;

#[derive(Default)]
struct App {
    open: bool,
    shown: bool,
}

fn view(s: &App, _: &mut Cx<App>) -> El {
    let k = Kit::neutral(true);
    let mut layer = Vec::new();
    Dialog::new("d", "Delete “Notes”?")
        .open(s.open)
        .close_button(s.shown)
        .on_close(|s: &mut App| s.open = false)
        .child(col().w(200.0).h(40.0))
        .build(&k, &mut layer);
    crate::root(col().w_full().h_full(), layer)
}

fn close_button_shown(rt: &Runtime<App>) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some("close"))
}

#[test]
fn close_button_false_leaves_out_the_x_and_escape_still_closes() {
    let mut rt = Runtime::new(App { open: true, shown: true }, view, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(close_button_shown(&rt), "the default shows it");

    let mut rt = Runtime::new(App { open: true, shown: false }, view, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(!close_button_shown(&rt), "close_button(false) leaves it out");
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(1.0);
    assert!(!rt.state.open, "Escape still requests dismissal");
}

#[derive(Default)]
struct Form {
    open: bool,
    modal: bool,
    at: [f32; 2],
    behind: usize,
    fill: Option<rune::Color>,
    danger: bool,
}

fn form_view(s: &Form, _: &mut Cx<Form>) -> El {
    let k = Kit::neutral(true);
    let mut layer = Vec::new();
    let mut dialog = Dialog::new("form", "Rename layer")
        .open(s.open)
        .fit()
        .modal(s.modal)
        .movable(s.at, |s: &mut Form, at| s.at = at)
        .on_close(|s: &mut Form| s.open = false)
        .child(col().key("content").w(200.0).h(400.0))
        .footer(rune::row().key("actions").w(120.0).h(28.0));
    if let Some(fill) = s.fill {
        dialog = dialog.footer_fill(fill);
    }
    if s.danger {
        dialog = dialog.close_variant(IconButtonVariant::Danger);
    }
    dialog.build(&k, &mut layer);
    let page =
        col().w_full().h_full().child(el().key("behind").size(12.0, 12.0).on_press(|s: &mut Form| s.behind += 1));
    crate::root(page, layer)
}

fn form(form: Form) -> Runtime<Form> {
    let mut rt = Runtime::new(Form { open: true, ..form }, form_view, (400.0, 300.0), Env::new(true, 1.0));
    rt.frame(0.0);
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// Where `key` is drawn, `[x, y, width, height]`.
fn rect(rt: &Runtime<Form>, key: &str) -> [f32; 4] {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect
}

fn info(rt: &Runtime<Form>, key: &str) -> rune::ElementInfo {
    rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}"))
}

#[test]
fn a_footer_sits_under_the_body_behind_a_divider_and_keeps_its_height_in_a_short_window() {
    let rt = form(Form { modal: true, ..Form::default() });
    let k = Kit::neutral(true);
    let pad = k.dialog_metrics().padding;
    let (panel, body, band, actions) =
        (rect(&rt, "form-dialog"), rect(&rt, "body"), rect(&rt, "footer"), rect(&rt, "actions"));
    let bottom = |r: [f32; 4]| r[1] + r[3];
    assert!(bottom(panel) <= 300.0 - 16.0 + 0.5, "the panel fits the window: {panel:?}");
    assert!(body[3] < 400.0, "the body shrank: {body:?}");
    assert!(
        (band[1] - bottom(body)).abs() < 0.5 && (bottom(band) - bottom(panel)).abs() < 0.5,
        "the band closes the panel under the body"
    );
    assert!((band[3] - (28.0 + 2.0 * pad)).abs() < 0.5, "the band keeps its height: {band:?}");
    assert!((actions[0] + actions[2] - (band[0] + band[2] - pad)).abs() < 0.5, "its content sits at its end");
    let footer = info(&rt, "footer");
    assert_eq!(footer.border_color, Some(k.c.border_base), "a divider sets it apart");
    assert_eq!(footer.fill, rune::Color::TRANSPARENT, "the panel's own fill shows through");

    let fill = k.c.layer_02;
    let rt = form(Form { modal: true, fill: Some(fill), ..Form::default() });
    assert_eq!(info(&rt, "footer").fill, fill);
}

#[test]
fn the_close_button_paints_as_its_variant_says() {
    let k = Kit::neutral(true);
    let rt = form(Form { modal: true, ..Form::default() });
    assert_eq!(info(&rt, "close").fill, rune::Color::TRANSPARENT, "ghost by default");
    let rt = form(Form { modal: true, danger: true, ..Form::default() });
    assert_eq!(info(&rt, "close").fill, k.c.danger.bg);
    let icon = rt
        .elements()
        .into_iter()
        .find(|e| e.path.starts_with(&info(&rt, "close").path) && e.key.as_deref() == Some("icon"));
    assert_eq!(icon.and_then(|e| e.text_color), Some(k.c.danger.fg));
}

/// Presses the header, moves `by` in four steps and ends the gesture with `then`, given where
/// the pointer is.
fn drag_header(rt: &mut Runtime<Form>, by: [f32; 2], then: impl FnOnce(&mut Runtime<Form>, f32, f32)) {
    let header = rect(rt, "header");
    let (x, y) = (header[0] + 10.0, header[1] + 10.0);
    rt.pointer_down(x, y);
    rt.frame(0.0);
    for step in 1..=4u8 {
        let t = f32::from(step) / 4.0;
        rt.pointer_move(x + by[0] * t, y + by[1] * t);
        rt.frame(0.0);
    }
    then(rt, x + by[0], y + by[1]);
    rt.frame(0.0);
}

#[test]
fn dragging_the_header_moves_the_panel_and_a_cancelled_drag_puts_it_back() {
    let mut rt = form(Form { modal: true, ..Form::default() });
    let before = rect(&rt, "form-dialog");
    drag_header(&mut rt, [30.0, -20.0], |rt, x, y| rt.pointer_up(x, y));
    assert_eq!(rt.state.at, [30.0, -20.0]);
    let moved = rect(&rt, "form-dialog");
    assert!(
        (moved[0] - before[0] - 30.0).abs() < 0.5 && (moved[1] - before[1] + 20.0).abs() < 0.5,
        "drawn where it was dropped: {moved:?}"
    );
    assert!(rt.state.open, "a drag doesn't close it");

    drag_header(&mut rt, [50.0, 50.0], |rt, _, _| rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() }));
    assert_eq!(rt.state.at, [30.0, -20.0], "Escape mid-drag puts it back where the drag began");
    assert!(rt.state.open, "and ends the drag, not the dialog");
}

#[test]
fn a_modeless_dialog_leaves_the_window_behind_it_working_and_escape_closes_it() {
    let mut rt = form(Form { modal: false, ..Form::default() });
    assert!(rt.elements().iter().all(|e| e.key.as_deref() != Some(&scrim_key("form"))), "no scrim");
    let (x, y) = rt.find("behind").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
    assert_eq!(rt.state.behind, 1, "a press behind it reaches the window");
    assert!(rt.state.open, "and leaves it open");
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(0.0);
    assert!(!rt.state.open, "Escape closes it");
}

#[derive(Default)]
struct Growing {
    tall: bool,
}

fn growing_view(s: &Growing, _: &mut Cx<Growing>) -> El {
    let k = Kit::neutral(true);
    let mut layer = Vec::new();
    Dialog::new("grow", "Grow")
        .open(true)
        .fit()
        .child(col().w(200.0).h(if s.tall { 160.0 } else { 40.0 }))
        .build(&k, &mut layer);
    crate::root(col().w_full().h_full(), layer)
}

#[test]
fn a_fitted_dialog_springs_to_its_new_height_when_its_content_grows() {
    let mut rt = Runtime::new(Growing::default(), growing_view, (400.0, 400.0), Env::new(true, 1.0));
    let height = |rt: &Runtime<Growing>| {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some("grow-dialog")).unwrap().rect[3]
    };
    rt.frame(0.0);
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    let short = height(&rt);
    rt.update(|s, _| s.tall = true);
    rt.frame(1.0 / 60.0);
    rt.frame(1.0 / 60.0);
    let between = height(&rt);
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    let tall = height(&rt);
    assert!((tall - short - 120.0).abs() < 0.5, "{short} → {tall}");
    assert!(short < between && between < tall, "on its way: {short} < {between} < {tall}");
}
