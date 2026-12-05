//! A macOS control-click over an element that keeps it a primary press
//! (`El::control_click_presses`), against one everywhere else.
use super::*;
use crate::{Cx, El, Env, Mods, PointerButton, Runtime, el};

#[derive(Default)]
struct S {
    canvas: Vec<Mods>,
    row: usize,
    secondary: Vec<&'static str>,
}

fn view(_: &S, _: &mut Cx<S>) -> El {
    el().w_full()
        .h_full()
        .child(
            el().key("canvas")
                .size(100.0, 40.0)
                .control_click_presses()
                .on_secondary_press(|s: &mut S, _, _| s.secondary.push("canvas"))
                .child(
                    el().key("handle")
                        .size(10.0, 10.0)
                        .on_press_tx(|s: &mut S, tx| s.canvas.push(tx.mods())),
                ),
        )
        .child(
            el().key("row")
                .size(100.0, 40.0)
                .on_press(|s: &mut S| s.row += 1)
                .on_secondary_press(|s: &mut S, _, _| s.secondary.push("row")),
        )
}

/// A primary press and release at `key` with Ctrl held, as macOS reports a control-click.
fn control_click(
    rt: &mut Runtime<S>,
    control_click: &mut bool,
    key: &str,
) -> (ButtonAction, ButtonAction) {
    let (x, y) = rt.find(key).unwrap();
    rt.pointer_move(x, y);
    let mods = Mods {
        ctrl: true,
        ..Default::default()
    };
    let mut button = |pressed| {
        let (core, mut app) = rt.split_mut();
        let input = MouseButtonInput {
            x,
            y,
            button: PointerButton::Primary,
            pressed,
            mods,
            ctrl_click_is_secondary: true,
            queue_mods_on_primary_down: true,
        };
        mouse_button_core(core, &mut app, input, control_click)
    };
    let down = button(true);
    let up = button(false);
    rt.frame(0.0);
    (down, up)
}

#[test]
fn a_control_click_presses_over_an_element_that_asked_and_opens_a_menu_elsewhere() {
    let mut rt = Runtime::new(S::default(), view, (100.0, 80.0), Env::default());
    rt.frame(0.0);
    let mut pending = false;

    assert_eq!(
        control_click(&mut rt, &mut pending, "handle"),
        (ButtonAction::PrimaryDown, ButtonAction::PrimaryUp)
    );
    assert_eq!(
        rt.state.canvas.len(),
        1,
        "what is inside the element pressed"
    );
    assert!(
        rt.state.canvas[0].ctrl,
        "with Ctrl held, as the press saw it"
    );

    assert_eq!(
        control_click(&mut rt, &mut pending, "row"),
        (ButtonAction::SecondaryDown, ButtonAction::SecondaryUp)
    );
    assert_eq!(
        (rt.state.row, rt.state.secondary.as_slice()),
        (0, &["row"][..]),
        "elsewhere it stays the secondary press"
    );
    assert!(!pending);
}

#[test]
fn the_query_follows_the_element_under_the_pointer_and_its_ancestors() {
    let mut rt = Runtime::new(S::default(), view, (100.0, 80.0), Env::default());
    rt.frame(0.0);
    let presses = |rt: &Runtime<S>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.core().control_click_presses_at(x, y)
    };
    assert!(presses(&rt, "canvas"));
    assert!(presses(&rt, "handle"), "and over what is inside it");
    assert!(!presses(&rt, "row"));
    assert!(
        !rt.core().control_click_presses_at(500.0, 50.0),
        "nor off the window"
    );
}
