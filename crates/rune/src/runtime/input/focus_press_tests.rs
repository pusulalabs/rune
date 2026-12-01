//! `Cx::keyboard_focus_only`: a pointer press focuses text fields and `El::focus_on_press`
//! elements only, while Tab and `Tx::focus` still reach every control.

use super::*;
use crate::{Mods, TextEdit, TextStyle, col, el, text_input};

#[derive(Default)]
struct Ribbon {
    /// `Cx::keyboard_focus_only` on this run of the view.
    rule: bool,
    field: TextEdit,
    pressed: Vec<&'static str>,
    window_keys: Vec<Key>,
}

fn view(s: &Ribbon, cx: &mut Cx<Ribbon>) -> El {
    if s.rule {
        cx.keyboard_focus_only();
    }
    let button = |key: &'static str| {
        el().key(key)
            .role("button")
            .size(80.0, 24.0)
            .focusable(true)
            .on_press(move |s: &mut Ribbon| s.pressed.push(key))
    };
    col()
        .size(300.0, 300.0)
        .child(button("draw"))
        .child(button("measure"))
        .child(button("picker").focus_on_press())
        .child(
            col()
                .key("list")
                .size(100.0, 40.0)
                .focusable(true)
                .on_key(|_: &mut Ribbon, _, _| false)
                .child(el().key("row").size(100.0, 20.0)),
        )
        .child(
            text_input(&s.field, TextStyle::new(14.0, 400.0))
                .key("field")
                .size(120.0, 24.0)
                .on_edit(|s: &mut Ribbon| &mut s.field),
        )
        .child(el().key("canvas").size(200.0, 60.0))
}

fn runtime(rule: bool) -> Runtime<Ribbon> {
    let mut rt = Runtime::new(
        Ribbon {
            rule,
            ..Ribbon::default()
        },
        view,
        (300.0, 300.0),
        Env::new(true, 1.0),
    );
    rt.on_key = Some(|s, ev, _| {
        s.window_keys.push(ev.key.clone());
        false
    });
    rt.frame(0.0);
    rt
}

fn click(rt: &mut Runtime<Ribbon>, key: &str) {
    let (x, y) = rt.find(key).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

fn send(rt: &mut Runtime<Ribbon>, key: Key) {
    rt.key(KeyEvent {
        key,
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

#[test]
fn a_clicked_button_leaves_space_and_tab_to_the_window() {
    let mut rt = runtime(true);
    click(&mut rt, "draw");
    assert_eq!(rt.state.pressed, ["draw"]);
    assert_eq!(
        rt.focused_key(),
        None,
        "the click ran the button without focusing it"
    );
    send(&mut rt, Key::Text(" ".into()));
    assert_eq!(
        rt.state.pressed,
        ["draw"],
        "Space doesn't press the button again"
    );
    assert_eq!(
        rt.state.window_keys,
        [Key::Text(" ".into())],
        "Space reaches the window"
    );
    click(&mut rt, "row");
    assert_eq!(
        rt.focused_key(),
        None,
        "a click inside a list that owns its keys doesn't focus it"
    );
}

#[test]
fn without_the_rule_a_clicked_button_takes_focus() {
    let mut rt = runtime(false);
    click(&mut rt, "draw");
    assert_eq!(rt.focused_key().as_deref(), Some("draw"));
    click(&mut rt, "row");
    assert_eq!(rt.focused_key().as_deref(), Some("list"));
}

#[test]
fn a_click_still_focuses_a_field_and_an_element_that_opts_in() {
    let mut rt = runtime(true);
    click(&mut rt, "field");
    assert_eq!(rt.focused_key().as_deref(), Some("field"));
    click(&mut rt, "measure");
    assert_eq!(rt.state.pressed, ["measure"]);
    assert_eq!(
        rt.focused_key(),
        None,
        "a button's click blurs the field, as a click on plain content does"
    );
    click(&mut rt, "picker");
    assert_eq!(rt.focused_key().as_deref(), Some("picker"));
}

#[test]
fn tab_and_tx_focus_still_reach_every_control() {
    let mut rt = runtime(true);
    let mut seen = Vec::new();
    for _ in 0..5 {
        send(&mut rt, Key::Tab);
        seen.push(rt.focused_key().unwrap_or_default());
    }
    assert_eq!(seen, ["draw", "measure", "picker", "list", "field"]);
    rt.update(|_, tx| tx.focus("measure", true));
    rt.frame(0.0);
    assert_eq!(rt.focused_key().as_deref(), Some("measure"));
}
