//! Which press brought the window forward: the machine, and each handler of a press's gesture
//! hearing that press's answer.
use super::*;
use crate::{Cx, Drag, El, Env, Phase, col, el};
use PressActivation::{Activating, Ordinary, Unknown};

fn press(state: &mut State, platform: Option<bool>) -> PressActivation {
    let effects: Vec<_> = step(state, Event::Press { platform }).into_iter().collect();
    match effects.as_slice() {
        [Effect::Classified(press)] => *press,
        other => panic!("a press is classified once: {other:?}"),
    }
}

fn focus(state: &mut State, focused: bool) {
    let _ = step(
        state,
        Event::Focus {
            focused,
            pressing: false,
        },
    );
}

#[test]
fn a_window_that_never_reported_focus_takes_ordinary_presses() {
    let mut state = State::default();
    assert_eq!(
        (press(&mut state, None), press(&mut state, None)),
        (Ordinary, Ordinary)
    );
}

/// X11 can deliver the click before the window manager's focus: the press reached a window in
/// the background, which is what bringing it forward is.
#[test]
fn a_press_while_the_window_has_no_focus_activates_it_until_focus_comes() {
    let mut state = State::default();
    focus(&mut state, false);
    assert_eq!(press(&mut state, None), Activating);
    assert_eq!(
        press(&mut state, Some(false)),
        Activating,
        "still without focus: another click into the background"
    );
    let _ = step(
        &mut state,
        Event::Focus {
            focused: true,
            pressing: true,
        },
    );
    assert_eq!(
        press(&mut state, None),
        Ordinary,
        "the focus came with the held press, which was counted"
    );
}

/// X11 and Wayland report a click's focus before the click, as they report focus given from the
/// keyboard, so the first press after it is unknown unless the platform says.
#[test]
fn the_first_press_after_focus_is_unknown_unless_the_platform_says() {
    let mut state = State::default();
    focus(&mut state, false);
    focus(&mut state, true);
    assert_eq!(press(&mut state, None), Unknown);
    assert_eq!(
        press(&mut state, None),
        Ordinary,
        "only the first press can be the one"
    );

    for (platform, expected) in [(Some(true), Activating), (Some(false), Ordinary)] {
        focus(&mut state, false);
        focus(&mut state, true);
        assert_eq!(press(&mut state, platform), expected);
    }
    assert_eq!(
        press(&mut state, Some(true)),
        Unknown,
        "the platform's word against the window's own focus reports"
    );
}

#[test]
fn a_repeated_focus_report_makes_the_next_press_unknown_again() {
    let mut state = State::default();
    focus(&mut state, true);
    assert_eq!(
        press(&mut state, None),
        Unknown,
        "a window shown again without a blur in between"
    );
}

#[derive(Default)]
struct Canvas {
    heard: Vec<(&'static str, Option<PressActivation>)>,
}

fn view(_: &Canvas, _: &mut Cx<Canvas>) -> El {
    col()
        .size(200.0, 200.0)
        .child(
            el().key("canvas")
                .size(200.0, 100.0)
                .on_drag(|c: &mut Canvas, d: &mut Drag, tx| {
                    let phase = match d.phase {
                        Phase::Down => "down",
                        Phase::Move => "move",
                        Phase::Up => "up",
                    };
                    c.heard.push((phase, tx.press_activation()));
                }),
        )
        .child(
            el().key("button")
                .size(60.0, 40.0)
                .on_press_tx(|c: &mut Canvas, tx| c.heard.push(("click", tx.press_activation())))
                .on_hover_change(|c: &mut Canvas, _, tx| {
                    c.heard.push(("hover", tx.press_activation()))
                }),
        )
}

fn runtime() -> Runtime<Canvas> {
    let mut rt = Runtime::new(Canvas::default(), view, (200.0, 200.0), Env::new(true, 1.0));
    rt.on_key = Some(|c, _, tx| {
        c.heard.push(("key", tx.press_activation()));
        false
    });
    rt.frame(0.0);
    rt
}

fn drag(rt: &mut Runtime<Canvas>) {
    let (x, y) = rt.find("canvas").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 20.0, y);
    rt.pointer_up(x + 20.0, y);
}

fn heard(rt: &mut Runtime<Canvas>) -> Vec<(&'static str, Option<PressActivation>)> {
    rt.frame(0.0);
    std::mem::take(&mut rt.state.heard)
}

#[test]
fn every_handler_of_a_gesture_hears_its_own_press() {
    let mut rt = runtime();
    rt.window_focus(false);
    rt.window_focus(true);
    drag(&mut rt);
    assert_eq!(
        heard(&mut rt),
        [
            ("down", Some(Unknown)),
            ("move", Some(Unknown)),
            ("up", Some(Unknown))
        ]
    );

    drag(&mut rt);
    assert_eq!(
        heard(&mut rt),
        [
            ("down", Some(Ordinary)),
            ("move", Some(Ordinary)),
            ("up", Some(Ordinary))
        ]
    );

    rt.window_focus(false);
    rt.window_focus(true);
    rt.core_mut().press_activation_hint(Some(true));
    let (x, y) = rt.find("button").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    assert_eq!(
        heard(&mut rt),
        [("hover", None), ("click", Some(Activating))],
        "the platform said so; the hover came with no button held"
    );
}

/// Two gestures queued before one frame: each handler hears its own press's answer, not the
/// latest press's.
#[test]
fn presses_queued_in_one_frame_keep_their_own_answers() {
    let mut rt = runtime();
    rt.window_focus(false);
    drag(&mut rt);
    rt.window_focus(true);
    drag(&mut rt);
    let heard = heard(&mut rt);
    assert_eq!(
        heard[..3],
        [
            ("down", Some(Activating)),
            ("move", Some(Activating)),
            ("up", Some(Activating))
        ],
        "clicked in the background"
    );
    assert_eq!(
        heard[3..],
        [
            ("down", Some(Unknown)),
            ("move", Some(Unknown)),
            ("up", Some(Unknown))
        ],
        "focus came after that click's release"
    );
}

#[test]
fn handlers_no_mouse_press_runs_hear_none() {
    let mut rt = runtime();
    rt.window_focus(false);
    rt.key(crate::KeyEvent {
        key: crate::Key::Function(5),
        mods: crate::Mods::default(),
    });
    assert_eq!(heard(&mut rt), [("key", None)]);
}
