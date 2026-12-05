//! The not-allowed cursor a window sets with `Cx::disabled_cursor` over disabled controls, and
//! `El::no_disabled_cursor`.
use super::*;
use crate::el::{Cursor, text};

#[derive(Default)]
struct State {
    enabled: bool,
    press_cursor: bool,
    card_presses: u32,
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    cx.disabled_cursor(Cursor::NotAllowed);
    if s.press_cursor {
        cx.press_cursor(Cursor::Pointer);
    }
    // A button as rune-kit builds one: a role and a label, and no press handler while disabled.
    let button = |key: &str| {
        let b = el()
            .key(key)
            .role("button")
            .size(120.0, 30.0)
            .child(text("Save"));
        if s.enabled {
            b.on_press(|_: &mut State| {})
        } else {
            b.disabled(true)
        }
    };
    col()
        .size(300.0, 420.0)
        .child(button("kit-button"))
        .child(
            el().key("menu-row")
                .role("menuitem")
                .size(200.0, 30.0)
                .disabled(!s.enabled),
        )
        .child(
            el().key("aria-option")
                .role("option")
                .size(200.0, 30.0)
                .aria_disabled(!s.enabled),
        )
        .child(
            el().key("raw-press")
                .size(200.0, 30.0)
                .disabled(true)
                .on_press(|_: &mut State| {}),
        )
        .child(
            el().key("explicit")
                .role("button")
                .size(200.0, 30.0)
                .disabled(true)
                .cursor(Cursor::Help),
        )
        .child(
            el().key("card")
                .size(200.0, 30.0)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut State| s.card_presses += 1)
                .child(
                    el().key("in-card")
                        .role("checkbox")
                        .size(30.0, 30.0)
                        .disabled(true),
                )
                .child(
                    el().key("in-card-opt-out")
                        .role("checkbox")
                        .size(30.0, 30.0)
                        .disabled(true)
                        .no_disabled_cursor(),
                ),
        )
        .child(
            el().key("group-card")
                .size(200.0, 30.0)
                .cursor(Cursor::Pointer)
                .on_press(|_: &mut State| {})
                .child(
                    el().key("group")
                        .role("radiogroup")
                        .size(200.0, 30.0)
                        .disabled(true)
                        .child(
                            el().key("in-group")
                                .role("radio")
                                .size(30.0, 30.0)
                                .disabled(true),
                        ),
                ),
        )
        .child(
            el().key("canvas-holder")
                .size(200.0, 60.0)
                .child(
                    el().key("canvas")
                        .size(200.0, 60.0)
                        .cursor(Cursor::Crosshair)
                        .on_press(|_: &mut State| {}),
                )
                .child(
                    el().key("over-canvas")
                        .role("button")
                        .size(60.0, 30.0)
                        .absolute(0.0, 0.0)
                        .disabled(true),
                ),
        )
        .child(
            el().key("group-alone")
                .role("group")
                .size(200.0, 30.0)
                .disabled(true)
                .hit(),
        )
}

fn cursor_at(rt: &mut Runtime<State>, x: f32, y: f32) -> Cursor {
    rt.pointer_move(x, y);
    rt.cursor()
}

fn cursor_over(rt: &mut Runtime<State>, key: &str) -> Cursor {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
    cursor_at(rt, x, y)
}

fn origin(rt: &Runtime<State>, key: &str) -> (f32, f32) {
    let n = rt
        .tree
        .nodes
        .iter()
        .find(|n| n.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing {key}"));
    (n.target[0], n.target[1])
}

#[test]
fn disabled_controls_show_not_allowed_where_they_used_to_show_what_lay_under_them() {
    let mut rt = Runtime::new(State::default(), view, (300.0, 420.0), Env::new(true, 1.0));
    rt.frame(0.0);

    assert_eq!(
        cursor_over(&mut rt, "kit-button"),
        Cursor::NotAllowed,
        "a disabled button without a handler"
    );
    assert_eq!(
        cursor_over(&mut rt, "menu-row"),
        Cursor::NotAllowed,
        "a disabled menu row"
    );
    assert_eq!(
        cursor_over(&mut rt, "aria-option"),
        Cursor::NotAllowed,
        "aria_disabled counts as disabled"
    );
    assert_eq!(
        cursor_over(&mut rt, "raw-press"),
        Cursor::NotAllowed,
        "a disabled element that kept its press handler"
    );
    assert_eq!(
        cursor_over(&mut rt, "explicit"),
        Cursor::Help,
        "the control's own cursor still wins"
    );
    assert_eq!(
        cursor_over(&mut rt, "in-card"),
        Cursor::NotAllowed,
        "over the enclosing card's cursor"
    );
    assert_eq!(cursor_over(&mut rt, "in-group"), Cursor::NotAllowed);
    assert_eq!(
        cursor_over(&mut rt, "over-canvas"),
        Cursor::NotAllowed,
        "over a sibling it covers"
    );
    let (cx, cy) = origin(&rt, "canvas");
    assert_eq!(
        cursor_at(&mut rt, cx + 150.0, cy + 45.0),
        Cursor::Crosshair,
        "the canvas beside it keeps its cursor"
    );

    // A disabled container isn't a control: its gaps keep what they sit in.
    let (gx, gy) = origin(&rt, "group");
    assert_eq!(
        cursor_at(&mut rt, gx + 150.0, gy + 15.0),
        Cursor::Pointer,
        "a disabled radiogroup's gap"
    );
    assert_eq!(
        cursor_over(&mut rt, "group-alone"),
        Cursor::Default,
        "a disabled group hit target"
    );

    // Opting out leaves the cursor and the press to the card around it.
    assert_eq!(
        cursor_over(&mut rt, "in-card-opt-out"),
        Cursor::Pointer,
        "no_disabled_cursor keeps the card's cursor"
    );

    // Presses go where they went: through a disabled control to the card holding it.
    for key in ["in-card", "in-card-opt-out"] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.0);
    }
    assert_eq!(
        rt.state.card_presses, 2,
        "a press on a disabled control still reaches the card holding it"
    );

    // Enabled again, the controls show what they did before.
    rt.update(|s, _| s.enabled = true);
    rt.frame(0.0);
    assert_eq!(cursor_over(&mut rt, "kit-button"), Cursor::Default);
    assert_eq!(
        cursor_over(&mut rt, "menu-row"),
        Cursor::Default,
        "an enabled bare row is no hit target"
    );
    assert_eq!(cursor_over(&mut rt, "aria-option"), Cursor::Default);
}

#[test]
fn press_cursor_neither_shows_on_a_disabled_control_nor_hides_the_card_around_one_that_opted_out() {
    let mut rt = Runtime::new(
        State {
            press_cursor: true,
            ..State::default()
        },
        view,
        (300.0, 420.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);

    assert_eq!(cursor_over(&mut rt, "raw-press"), Cursor::NotAllowed);
    assert_eq!(cursor_over(&mut rt, "in-card"), Cursor::NotAllowed);
    assert_eq!(
        cursor_over(&mut rt, "in-card-opt-out"),
        Cursor::Pointer,
        "the card's press cursor"
    );

    rt.update(|s, _| s.enabled = true);
    rt.frame(0.0);
    assert_eq!(
        cursor_over(&mut rt, "kit-button"),
        Cursor::Pointer,
        "an enabled button takes the press cursor"
    );
}
