//! A headless frame whose step a timer deadline splits: what the previous frame's commit queued
//! runs at the timer's step, as a window would run it in the frame the timer wakes, and input
//! queued for the frame runs after the reports the timer's commit queued.
use crate::{Cx, El, Env, Runtime, Tx, el};
use std::time::Duration;

#[derive(Default)]
struct S {
    widths: Vec<f32>,
    pressed: Vec<Option<f32>>,
    deadline: Option<f64>,
    timer: bool,
}

fn view(_: &S, _: &mut Cx<S>) -> El {
    el().key("row")
        .w_full()
        .h(40.0)
        .on_layout(|s: &mut S, r| s.widths.push(r[2]))
        .on_press(|s: &mut S| s.pressed.push(s.widths.last().copied()))
}

/// Keeps one timer armed, as an app with a debounce does.
fn poll(s: &mut S, now: f64, tx: &mut Tx) -> bool {
    if !s.timer {
        return false;
    }
    let deadline = match s.deadline {
        Some(d) if d > now => d,
        _ => now + 0.055,
    };
    s.deadline = Some(deadline);
    tx.wake_after(Duration::from_secs_f64(deadline - now));
    false
}

fn width(rt: &Runtime<S>) -> f32 {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("row"))
        .expect("the row is shown")
        .rect[2]
}

#[test]
fn the_last_layout_report_is_the_rect_the_element_has() {
    // A frame a little longer than 1/60 s, so the timer's deadline falls inside some steps.
    let dt = 0.01675;
    let mut rt = Runtime::new(
        S {
            timer: true,
            ..S::default()
        },
        view,
        (1600.0, 100.0),
        Env::new(true, 1.0),
    );
    rt.poll = Some(poll);
    rt.frame(0.0);
    rt.frame(dt);
    for width in [1590.0, 1580.0, 1570.0] {
        rt.set_viewport((width, 100.0), 1.0);
        rt.frame(dt);
    }
    for _ in 0..120 {
        rt.frame(dt);
    }
    assert_eq!(width(&rt), 1570.0);
    assert_eq!(rt.state.widths, [1600.0, 1590.0, 1580.0, 1570.0]);
}

#[test]
fn a_press_queued_for_a_split_frame_sees_the_rect_the_timer_step_laid_out() {
    let mut rt = Runtime::new(S::default(), view, (400.0, 100.0), Env::new(true, 1.0));
    rt.poll = Some(poll);
    rt.frame(0.0);
    for _ in 0..5 {
        rt.frame(0.1);
    }
    // Nothing is due: this frame commits the new size and queues its report for the next frame,
    // and its poll arms a deadline halfway into the next one.
    rt.state.timer = true;
    rt.set_viewport((350.0, 100.0), 1.0);
    rt.frame(0.1);
    assert_eq!(rt.state.widths, [400.0]);
    // The timer's step commits this size; the press arrives for the end of the frame.
    rt.set_viewport((300.0, 100.0), 1.0);
    rt.pointer_down(10.0, 10.0);
    rt.pointer_up(10.0, 10.0);
    rt.frame(0.1);
    rt.state.timer = false;
    for _ in 0..5 {
        rt.frame(0.1);
    }
    assert_eq!(width(&rt), 300.0);
    assert_eq!(rt.state.widths, [400.0, 350.0, 300.0]);
    assert_eq!(
        rt.state.pressed,
        [Some(300.0)],
        "the press ran on the tree the timer's step laid out"
    );
}
