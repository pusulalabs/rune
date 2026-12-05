use rune::accesskit::{Action, ActionData};
use rune::{Cx, Direction, El, Env, Key, KeyEvent, Mods, Runtime, col};

use super::*;

struct Harness {
    low: f32,
    high: f32,
    step: f32,
    gap: f32,
    disabled: bool,
    rtl: bool,
    events: Vec<(RangeHandle, f32, bool)>,
}

impl Default for Harness {
    fn default() -> Self {
        Harness { low: 20.0, high: 80.0, step: 0.0, gap: 0.0, disabled: false, rtl: false, events: Vec::new() }
    }
}

fn view(s: &Harness, _: &mut Cx<Harness>) -> El {
    let k = Kit::neutral(true);
    let slider = RangeSlider::new("clip", s.low, s.high)
        .range(0.0..=100.0)
        .step(s.step)
        .min_gap(s.gap)
        .label("Clip")
        .low_label("Low clip")
        .high_label("High clip")
        .low_value_text(format!("{:.1}%", s.low))
        .disabled(s.disabled)
        .on_change(|s: &mut Harness, handle, v, done| {
            match handle {
                RangeHandle::Low => s.low = v,
                RangeHandle::High => s.high = v,
            }
            s.events.push((handle, v, done));
        });
    let mut root = col().padding(20.0).child(slider.build(&k));
    if s.rtl {
        root = root.dir(Direction::Rtl);
    }
    root
}

fn mount(s: Harness) -> Runtime<Harness> {
    let mut rt = Runtime::new(s, view, (360.0, 140.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(1.0 / 60.0);
    rt
}

fn rect_of(rt: &Runtime<Harness>, key: &str) -> [f32; 4] {
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("missing element keyed {key:?}"))
        .rect
}

/// The knob of the handle keyed `handle` (`low-knob` or `high-knob` inside it).
fn knob_of(rt: &Runtime<Harness>, handle: &str) -> [f32; 4] {
    let knob = if handle.ends_with("-low") { "low-knob" } else { "high-knob" };
    rt.elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some(knob) && e.path.split('/').any(|p| p == handle))
        .unwrap_or_else(|| panic!("missing knob of {handle:?}"))
        .rect
}

fn center(r: [f32; 4]) -> (f32, f32) {
    (r[0] + r[2] * 0.5, r[1] + r[3] * 0.5)
}

fn press_key(rt: &mut Runtime<Harness>, key: Key) {
    rt.key(KeyEvent { key, mods: Mods::default() });
    rt.frame(1.0 / 60.0);
}

/// The rail's logical x for `value` on the 0..=100 harness slider (knob 18 pt on a 180 pt rail).
fn x_at(rt: &Runtime<Harness>, value: f32) -> f32 {
    rect_of(rt, "clip")[0] + 9.0 + value / 100.0 * 162.0
}

#[test]
fn a_press_moves_the_handle_on_its_side_and_a_drag_is_one_change() {
    let mut rt = mount(Harness::default());
    let y = center(rect_of(&rt, "clip")).1;

    // A press past the high handle jumps it there; the release ends the change.
    rt.pointer_down(x_at(&rt, 90.0), y);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(x_at(&rt, 90.0), y);
    rt.frame(1.0 / 60.0);
    assert!((rt.state.high - 90.0).abs() < 0.01, "high jumped: {}", rt.state.high);
    assert_eq!(rt.state.low, 20.0);
    assert_eq!(
        rt.state.events.iter().map(|e| (e.0, e.2)).collect::<Vec<_>>(),
        [(RangeHandle::High, false), (RangeHandle::High, true)]
    );

    // A press just below the midpoint (55) moves the low handle.
    rt.state.events.clear();
    rt.pointer_down(x_at(&rt, 50.0), y);
    rt.pointer_up(x_at(&rt, 50.0), y);
    rt.frame(1.0 / 60.0);
    assert!((rt.state.low - 50.0).abs() < 0.01, "low jumped: {}", rt.state.low);
    assert!(rt.state.events.iter().all(|e| e.0 == RangeHandle::Low));
    rt.settle_all();
    rt.frame(1.0 / 60.0);

    // A press on the low knob, off its center, drags it by the travel without jumping.
    rt.state.events.clear();
    let (kx, ky) = center(knob_of(&rt, "clip-low"));
    rt.pointer_down(kx + 5.0, ky);
    rt.frame(1.0 / 60.0);
    assert!(rt.state.events.is_empty(), "pressing a knob does not move it");
    rt.pointer_move(kx + 5.0 - 16.2, ky);
    rt.frame(1.0 / 60.0);
    assert!((rt.state.low - 40.0).abs() < 0.01, "dragged by 10% of the travel: {}", rt.state.low);
    rt.pointer_up(kx + 5.0 - 16.2, ky);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.events.last().map(|e| (e.0, e.2)), Some((RangeHandle::Low, true)));
    assert!(rt.state.events.iter().filter(|e| e.2).count() == 1, "one done per gesture: {:?}", rt.state.events);
    assert!((rt.state.high - 90.0).abs() < 0.01, "the other handle never moved");
}

#[test]
fn a_handle_stops_short_of_the_other_by_the_gap_and_escape_puts_it_back() {
    let mut rt = mount(Harness { low: 40.0, high: 60.0, gap: 5.0, ..Default::default() });
    let (kx, ky) = center(knob_of(&rt, "clip-low"));
    rt.pointer_down(kx, ky);
    rt.pointer_move(kx + 120.0, ky);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.low, 55.0, "the low handle stops the gap short of the high one");
    assert_eq!(rt.state.high, 60.0);
    rt.settle_all();
    rt.frame(1.0 / 60.0);
    let (low, high) = (knob_of(&rt, "clip-low"), knob_of(&rt, "clip-high"));
    assert!(low[0] < high[0], "the knobs keep their order: {low:?} {high:?}");

    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.low, 40.0, "Escape restores the pressed value");
    assert_eq!(rt.state.events.last(), Some(&(RangeHandle::Low, 40.0, true)));
    rt.pointer_up(kx + 120.0, ky);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.low, 40.0);

    // A press on the high side below the low handle stops the gap above it.
    rt.settle_all();
    rt.frame(1.0 / 60.0);
    let y = center(rect_of(&rt, "clip")).1;
    rt.pointer_down(x_at(&rt, 52.0), y);
    rt.pointer_move(x_at(&rt, 10.0), y);
    rt.pointer_up(x_at(&rt, 10.0), y);
    rt.frame(1.0 / 60.0);
    assert_eq!((rt.state.low, rt.state.high), (40.0, 45.0));
}

#[test]
fn knobs_that_meet_split_at_their_middle() {
    let mut rt = mount(Harness { low: 50.0, high: 50.0, ..Default::default() });
    let (x, y) = center(knob_of(&rt, "clip-low"));
    assert_eq!(center(knob_of(&rt, "clip-high")), (x, y), "both knobs drawn at 50");
    rt.pointer_down(x - 3.0, y);
    rt.pointer_move(x - 3.0 - 16.2, y);
    rt.pointer_up(x - 3.0 - 16.2, y);
    rt.frame(1.0 / 60.0);
    assert!(
        (rt.state.low - 40.0).abs() < 0.01 && rt.state.high == 50.0,
        "the start half drags the low handle: {} {}",
        rt.state.low,
        rt.state.high
    );

    rt.settle_all();
    rt.frame(1.0 / 60.0);
    rt.state.low = 50.0;
    rt.frame(1.0 / 60.0);
    rt.settle_all();
    rt.frame(1.0 / 60.0);
    rt.pointer_down(x + 3.0, y);
    rt.pointer_move(x + 3.0 + 16.2, y);
    rt.pointer_up(x + 3.0 + 16.2, y);
    rt.frame(1.0 / 60.0);
    assert!(
        rt.state.low == 50.0 && (rt.state.high - 60.0).abs() < 0.01,
        "the end half drags the high handle: {} {}",
        rt.state.low,
        rt.state.high
    );
}

#[test]
fn keys_step_each_handle_within_its_own_bounds() {
    let mut rt = mount(Harness { low: 20.0, high: 30.0, step: 5.0, gap: 5.0, ..Default::default() });
    rt.update(|_, tx| tx.focus("clip-low", true));
    rt.frame(0.0);
    press_key(&mut rt, Key::Right);
    assert_eq!(rt.state.low, 25.0);
    press_key(&mut rt, Key::Right);
    assert_eq!(rt.state.low, 25.0, "held the gap below the high handle");
    press_key(&mut rt, Key::Home);
    assert_eq!(rt.state.low, 0.0);
    press_key(&mut rt, Key::End);
    assert_eq!(rt.state.low, 25.0, "End goes to the low handle's own maximum");
    assert!(rt.state.events.iter().all(|e| e.0 == RangeHandle::Low && e.2));

    press_key(&mut rt, Key::Tab);
    press_key(&mut rt, Key::Left);
    assert_eq!(rt.state.high, 30.0, "Tab reaches the high handle, held above the low one");
    press_key(&mut rt, Key::PageUp);
    assert_eq!(rt.state.high, 80.0);
    press_key(&mut rt, Key::End);
    assert_eq!(rt.state.high, 100.0);
    assert_eq!(rt.state.events.last(), Some(&(RangeHandle::High, 100.0, true)));
}

#[test]
fn assistive_technology_sees_two_named_sliders_with_their_own_bounds() {
    let mut rt = mount(Harness { low: 20.0, high: 80.0, step: 0.5, gap: 1.0, ..Default::default() });
    let tree = rt.accessibility_json();
    let group = find_a11y(&tree, "clip").expect("group node");
    assert_eq!(group["role"], "group");
    assert_eq!(group["name"], "Clip");
    let low = find_a11y(&tree, "clip-low").expect("low slider");
    assert_eq!(low["role"], "slider");
    assert_eq!(low["name"], "Low clip");
    assert_eq!(low["value"], "20.0%");
    assert_eq!(low["range"], serde_json::json!([20.0, 0.0, 79.0, 0.5]));
    let high = find_a11y(&tree, "clip-high").expect("high slider");
    assert_eq!(high["name"], "High clip");
    assert_eq!(high["range"], serde_json::json!([80.0, 21.0, 100.0, 0.5]));
    let sliders = count_role(&tree, "slider");
    assert_eq!(sliders, 2, "only the two handles are sliders: {tree}");

    assert!(rt.accessibility_action("clip-low", Action::SetValue, Some(ActionData::NumericValue(95.0))));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.low, 79.0, "SetValue stops at the other handle");
    assert!(rt.accessibility_action("clip-high", Action::Decrement, None));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.high, 80.0, "Decrement stops at the other handle");
    assert!(rt.accessibility_action("clip-high", Action::Increment, None));
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.high, 80.5);
}

#[test]
fn rtl_mirrors_the_rail_and_the_arrows() {
    let mut rt = mount(Harness { low: 0.0, high: 100.0, step: 10.0, rtl: true, ..Default::default() });
    let r = rect_of(&rt, "clip");
    let (low, high) = (knob_of(&rt, "clip-low"), knob_of(&rt, "clip-high"));
    assert!(((low[0] + low[2]) - (r[0] + r[2])).abs() < 1.0, "RTL low handle sits at the right: {low:?} {r:?}");
    assert!((high[0] - r[0]).abs() < 1.0, "RTL high handle sits at the left: {high:?} {r:?}");

    rt.update(|_, tx| tx.focus("clip-low", true));
    rt.frame(0.0);
    press_key(&mut rt, Key::Left);
    assert_eq!(rt.state.low, 10.0, "RTL Left raises the value");

    // A press near the left end is on the high side, at 90.
    let y = r[1] + r[3] * 0.5;
    rt.pointer_down(r[0] + 9.0 + 16.2, y);
    rt.pointer_move(r[0] + 9.0 + 32.4, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.high, 80.0, "dragging right in RTL lowers the high handle");
    press_key(&mut rt, Key::Escape);
    assert_eq!(rt.state.high, 100.0);
}

#[test]
fn a_jump_leaves_the_other_knob_where_it_is() {
    let mut rt = mount(Harness::default());
    let before = knob_of(&rt, "clip-high");
    let y = center(rect_of(&rt, "clip")).1;
    rt.pointer_down(x_at(&rt, 45.0), y);
    rt.pointer_up(x_at(&rt, 45.0), y);
    for _ in 0..20 {
        rt.frame(1.0 / 60.0);
        assert_eq!(knob_of(&rt, "clip-high"), before, "the high knob holds still while the low one springs");
    }
    assert!((rt.state.low - 45.0).abs() < 0.01);
}

#[test]
fn a_disabled_range_slider_ignores_pointer_keys_and_assistive_actions() {
    let mut rt = mount(Harness { disabled: true, ..Default::default() });
    let y = center(rect_of(&rt, "clip")).1;
    rt.pointer_down(x_at(&rt, 90.0), y);
    rt.pointer_up(x_at(&rt, 90.0), y);
    rt.frame(1.0 / 60.0);
    rt.update(|_, tx| tx.focus("clip-low", true));
    rt.frame(0.0);
    press_key(&mut rt, Key::Right);
    assert!(!rt.accessibility_action("clip-high", Action::Increment, None));
    rt.frame(1.0 / 60.0);
    assert!(rt.state.events.is_empty());
    let tree = rt.accessibility_json();
    let states: Vec<_> =
        find_a11y(&tree, "clip-low").unwrap()["states"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert!(states.contains(&"disabled"));
}

fn find_a11y<'a>(v: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    if v["key"] == key {
        return Some(v);
    }
    v["children"].as_array()?.iter().find_map(|c| find_a11y(c, key))
}

fn count_role(v: &serde_json::Value, role: &str) -> usize {
    usize::from(v["role"] == role) + v["children"].as_array().map_or(0, |c| c.iter().map(|c| count_role(c, role)).sum())
}
