//! `Tx::text_focused` outside `App::on_key_capture`: in the window's `on_key`, for keys and lone
//! modifiers a focused element passed on, in `on_modifiers`, and in a pointer handler.
use super::*;
use crate::{
    Cx, El, Env, Key, KeyEvent, Modifier, Mods, PhysicalInput, PhysicalKeyCode as Code, TextEdit,
    TextStyle, col, el, text_input,
};

#[derive(Default)]
struct Form {
    edit: TextEdit,
    read_only: bool,
    keys: Vec<(Key, bool)>,
    mods: Vec<bool>,
    hovers: Vec<bool>,
}

fn view(s: &Form, _: &mut Cx<Form>) -> El {
    col()
        .size(300.0, 200.0)
        .child(
            text_input(&s.edit, TextStyle::new(14.0, 400.0))
                .single_line()
                .key("field")
                .size(200.0, 32.0)
                .read_only(s.read_only)
                .on_edit(|s: &mut Form| &mut s.edit),
        )
        .child(
            el().key("toggle")
                .size(40.0, 40.0)
                .focusable(true)
                .role("button"),
        )
        .child(
            el().key("canvas")
                .size(100.0, 40.0)
                .on_hover_change(|s: &mut Form, _, tx: &mut Tx| s.hovers.push(tx.text_focused())),
        )
}

fn runtime(form: Form) -> Runtime<Form> {
    let mut rt = Runtime::new(form, view, (300.0, 200.0), Env::new(true, 1.0));
    rt.set_modifier_keys(true);
    rt.on_key = Some(|s, ev, tx| {
        s.keys.push((ev.key.clone(), tx.text_focused()));
        false
    });
    rt.hooks.on_mods = Some(|s, _, tx| s.mods.push(tx.text_focused()));
    rt.frame(0.0);
    rt
}

fn click(rt: &mut Runtime<Form>, key: &str) {
    let (x, y) = rt.find(key).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.0);
}

/// Ctrl pressed and let go on its own, as hosts send it (the key with the modifiers from before
/// the change, then the modifiers after it), then F5: what a canvas binds and a field passes on.
fn ctrl_tap_then_f5(rt: &mut Runtime<Form>) {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for (pressed, before, after) in [
        (true, Mods::default(), ctrl),
        (false, ctrl, Mods::default()),
    ] {
        let key = PhysicalInput::Key {
            key: Code::ControlLeft,
            mods: before,
            pressed,
            repeat: false,
            text: None,
            consumed_mods: Default::default(),
        };
        rt.physical_with_fallback(key, None);
        rt.physical_with_fallback(PhysicalInput::Modifiers(after), None);
        rt.frame(0.0);
    }
    rt.key(KeyEvent {
        key: Key::Function(5),
        mods: Mods::default(),
    });
    rt.frame(0.0);
}

/// What `on_key` heard, and the one answer every `on_modifiers` call gave.
fn heard(rt: &mut Runtime<Form>) -> (Vec<(Key, bool)>, Option<bool>) {
    let mods = std::mem::take(&mut rt.state.mods);
    assert!(!mods.is_empty(), "on_modifiers heard Ctrl");
    let agreed = mods
        .iter()
        .all(|&focused| focused == mods[0])
        .then_some(mods[0]);
    (std::mem::take(&mut rt.state.keys), agreed)
}

fn tap(focused: bool) -> Vec<(Key, bool)> {
    vec![
        (
            Key::Modifier {
                modifier: Modifier::ControlLeft,
                pressed: true,
            },
            focused,
        ),
        (
            Key::Modifier {
                modifier: Modifier::ControlLeft,
                pressed: false,
            },
            focused,
        ),
        (Key::Function(5), focused),
    ]
}

#[test]
fn key_and_modifier_handlers_hear_whether_a_text_field_has_focus() {
    let mut rt = runtime(Form::default());

    click(&mut rt, "field");
    ctrl_tap_then_f5(&mut rt);
    assert_eq!(
        heard(&mut rt),
        (tap(true), Some(true)),
        "typing in the field"
    );

    click(&mut rt, "toggle");
    assert_eq!(rt.focused_key().as_deref(), Some("toggle"));
    ctrl_tap_then_f5(&mut rt);
    assert_eq!(
        heard(&mut rt),
        (tap(false), Some(false)),
        "a focused control takes no text"
    );

    click(&mut rt, "canvas");
    assert_eq!(rt.focused_key(), None);
    ctrl_tap_then_f5(&mut rt);
    assert_eq!(
        heard(&mut rt),
        (tap(false), Some(false)),
        "nothing has focus"
    );
}

#[test]
fn a_read_only_field_takes_no_typing() {
    let mut rt = runtime(Form {
        read_only: true,
        ..Form::default()
    });
    click(&mut rt, "field");
    assert_eq!(rt.focused_key().as_deref(), Some("field"));
    ctrl_tap_then_f5(&mut rt);
    assert_eq!(heard(&mut rt), (tap(false), Some(false)));
}

#[test]
fn a_field_that_has_focus_from_its_model_counts_before_any_click() {
    let mut edit = TextEdit::new("");
    edit.focused = true;
    let mut rt = runtime(Form {
        edit,
        ..Form::default()
    });
    assert_eq!(rt.focused_key().as_deref(), Some("field"));
    rt.key(KeyEvent {
        key: Key::Function(5),
        mods: Mods::default(),
    });
    rt.frame(0.0);
    assert_eq!(
        std::mem::take(&mut rt.state.keys),
        [(Key::Function(5), true)]
    );
}

#[test]
fn a_pointer_handler_hears_whether_a_text_field_has_focus() {
    let mut rt = runtime(Form::default());
    click(&mut rt, "field");
    let (x, y) = rt.find("canvas").unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.0);
    assert_eq!(
        std::mem::take(&mut rt.state.hovers),
        [true],
        "the field keeps focus under a hover"
    );
    click(&mut rt, "toggle");
    rt.state.hovers.clear();
    rt.pointer_move(x, y);
    rt.frame(0.0);
    assert_eq!(
        std::mem::take(&mut rt.state.hovers),
        [false],
        "a focused button takes no text"
    );
}
