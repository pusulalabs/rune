//! Accessible two-handle range slider: a low and a high value on one rail with the span between
//! them filled, each handle its own `role="slider"` for the keyboard and assistive technology.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use rune::{Direction, Drag, El, Phase, TextStyle, Tx, col, el, text};

use super::slider::{Binding, metrics};
use crate::{ControlSize, Kit, State};

/// Which handle of a [`RangeSlider`] a change moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RangeHandle {
    /// The handle of the lower value, nearer the rail's start.
    Low,
    /// The handle of the higher value, nearer the rail's end.
    High,
}

impl RangeHandle {
    fn index(self) -> usize {
        match self {
            RangeHandle::Low => 0,
            RangeHandle::High => 1,
        }
    }
}

/// The rail's range, step and geometry, and the gap the handles keep, shared by the handlers.
#[derive(Clone, Copy, Debug)]
struct Rail {
    b: Binding,
    gap: f32,
    width: f32,
}

impl Rail {
    /// The values `handle` may take while the other handle holds its value in `values`: the
    /// rail's, short of the other handle by the gap.
    fn bounds(self, values: [f32; 2], handle: RangeHandle) -> (f32, f32) {
        let (min, max) = (self.b.min, self.b.max);
        match handle {
            RangeHandle::Low => (min, (values[1] - self.gap).clamp(min, max)),
            RangeHandle::High => ((values[0] + self.gap).clamp(min, max), max),
        }
    }

    fn travel(self) -> f32 {
        (self.width - self.b.knob).max(0.0)
    }

    /// Where a knob showing `v` has its center, in logical points along the rail.
    fn center(self, v: f32) -> f32 {
        self.b.knob * 0.5 + self.b.frac(v) * self.travel()
    }

    /// The value, on the step grid, of a knob centered at `center`.
    fn at(self, center: f32) -> f32 {
        let travel = self.travel();
        let frac = if travel > 0.0 { ((center - self.b.knob * 0.5) / travel).clamp(0.0, 1.0) } else { 0.0 };
        self.b.value_at(frac)
    }

    /// Moves `handle` to `v`, kept within its bounds, and returns where it landed.
    fn set(self, live: &Cell<[f32; 2]>, handle: RangeHandle, v: f32) -> f32 {
        let mut values = live.get();
        let (lo, hi) = self.bounds(values, handle);
        let v = if v.is_nan() { values[handle.index()] } else { v.clamp(lo, hi) };
        values[handle.index()] = v;
        live.set(values);
        v
    }

    /// One phase of a press on `handle`'s side of the rail. A press on its knob drags it from
    /// where it was; a press elsewhere on that side jumps it there first.
    fn drag(
        self,
        handle: RangeHandle,
        live: &Cell<[f32; 2]>,
        d: &mut Drag,
        tx: &mut Tx,
        mut emit: impl FnMut(f32, bool, &mut Tx),
    ) {
        let rtl = d.direction() == Direction::Rtl;
        let in_side = if rtl { d.w - d.start_x } else { d.start_x };
        // The low side starts at the rail's start and the high side ends at its end, and both
        // resize as the handles move: the pointer is placed from where the press landed on the
        // side as it was then (`w` is its width then), plus the travel since.
        let pressed_at = match handle {
            RangeHandle::Low => in_side,
            RangeHandle::High => self.width - d.w + in_side,
        };
        let travel = if rtl { -d.dx } else { d.dx };
        if d.phase == Phase::Down {
            d.data = live.get()[handle.index()];
        }
        let pre = d.data;
        let on_knob = (pressed_at - self.center(pre)).abs() <= self.b.knob * 0.5 + 2.0;
        let target = if on_knob { self.center(pre) } else { pressed_at } + travel;
        match d.phase {
            Phase::Down => {
                if !on_knob {
                    let v = self.set(live, handle, self.at(target));
                    emit(v, false, tx);
                }
            }
            Phase::Move => {
                let v = self.set(live, handle, self.at(target));
                tx.instant();
                emit(v, false, tx);
            }
            Phase::Up if d.cancelled() => {
                let mut values = live.get();
                values[handle.index()] = pre;
                live.set(values);
                emit(pre, true, tx);
            }
            Phase::Up => {
                let v = self.set(live, handle, self.at(target));
                emit(v, true, tx);
            }
        }
    }
}

type BindFn = Rc<dyn Fn(El, Rail, Rc<Cell<[f32; 2]>>, RangeHandle) -> El>;

/// A slider with two handles on one rail, choosing a range: a low and a high value with the span
/// between them filled, as a percent-clip stretch or a price filter shows it.
///
/// A handle never passes the other: each stays [`Self::min_gap`] short of it. A press on the
/// rail moves the handle on that side of the midpoint between them, jumping it to the press
/// unless the press is on its knob, and drags it from there; Escape or a lost pointer puts it
/// back. Each handle is a focusable `role="slider"` with its own name ([`Self::low_label`],
/// [`Self::high_label`]), value text, and bounds that stop at the other handle, as the WAI-ARIA
/// multi-thumb slider has it: Arrows step it, PageUp and PageDown by ten steps, Home and End go
/// to its bounds (mirrored in `Direction::Rtl`), and AccessKit's `Increment`, `Decrement` and
/// `SetValue` set it. [`Self::on_change`] hears which handle moved, its value, and whether the
/// gesture is done, so one drag is one change.
///
/// ```
/// # use rune_kit::{Kit, RangeHandle, RangeSlider};
/// # struct App { clip: (f32, f32) }
/// # let s = App { clip: (2.0, 98.0) };
/// # let k = &Kit::neutral(true);
/// let el = RangeSlider::new("clip", s.clip.0, s.clip.1)
///     .range(0.0..=100.0)
///     .step(0.1)
///     .min_gap(0.5)
///     .label("Clip")
///     .low_label("Low clip")
///     .high_label("High clip")
///     .on_change(|app: &mut App, handle, value, done| {
///         match handle {
///             RangeHandle::Low => app.clip.0 = value,
///             RangeHandle::High => app.clip.1 = value,
///         }
///         let _ = done;
///     })
///     .build(k);
/// # let _ = el;
/// ```
pub struct RangeSlider {
    key: String,
    values: [f32; 2],
    range: RangeInclusive<f32>,
    step: f32,
    min_gap: f32,
    label: Option<String>,
    hide_label: bool,
    handle_labels: [Option<String>; 2],
    value_texts: [Option<String>; 2],
    size: ControlSize,
    width: f32,
    state: State,
    bind: Option<BindFn>,
}

impl RangeSlider {
    /// A range slider with element key `key` choosing `low..=high`. Its knobs are keyed
    /// `"{key}-low"` and `"{key}-high"`, for [`Tx::focus`] and assistive technology.
    ///
    /// Defaults to range `0.0..=1.0`, continuous drag (`step = 0.0`, 1/20th keyboard step), no
    /// gap, `ControlSize::Regular`, and width `180.0` points.
    pub fn new(key: impl Into<String>, low: f32, high: f32) -> RangeSlider {
        RangeSlider {
            key: key.into(),
            values: [low, high],
            range: 0.0..=1.0,
            step: 0.0,
            min_gap: 0.0,
            label: None,
            hide_label: false,
            handle_labels: [None, None],
            value_texts: [None, None],
            size: ControlSize::Regular,
            width: 180.0,
            state: State::Rest,
            bind: None,
        }
    }

    /// Sets the inclusive minimum and maximum values (default `0.0..=1.0`).
    pub fn range(mut self, range: RangeInclusive<f32>) -> Self {
        self.range = range;
        self
    }

    /// Sets the step increment. Values `<= 0.0` (the default) drag continuously and step by
    /// 1/20th of the range on keyboard and assistive increment/decrement.
    pub fn step(mut self, step: f32) -> Self {
        self.step = step;
        self
    }

    /// Keeps the handles at least `gap` apart (default `0.0`, which lets them meet).
    pub fn min_gap(mut self, gap: f32) -> Self {
        self.min_gap = gap;
        self
    }

    /// Sets the slider's visible label and the accessible name of the group holding its
    /// handles, and of each handle without a name of its own.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Keeps [`Self::label`] for assistive technology without drawing visible label text.
    pub fn hide_label(mut self) -> Self {
        self.hide_label = true;
        self
    }

    /// The low handle's accessible name, such as `"Minimum price"`.
    pub fn low_label(mut self, label: impl Into<String>) -> Self {
        self.handle_labels[0] = Some(label.into());
        self
    }

    /// The high handle's accessible name, such as `"Maximum price"`.
    pub fn high_label(mut self, label: impl Into<String>) -> Self {
        self.handle_labels[1] = Some(label.into());
        self
    }

    /// The low handle's value as assistive technology reads it (`aria-valuetext`), such as
    /// `"2.0%"`.
    pub fn low_value_text(mut self, text: impl Into<String>) -> Self {
        self.value_texts[0] = Some(text.into());
        self
    }

    /// The high handle's value as assistive technology reads it (`aria-valuetext`).
    pub fn high_value_text(mut self, text: impl Into<String>) -> Self {
        self.value_texts[1] = Some(text.into());
        self
    }

    /// Sets the slider's rail and knob scale (default [`ControlSize::Regular`]).
    pub fn control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Sets the rail width in points (default `180.0`).
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Forces a visual state for galleries and stories (`State::Rest` uses live interaction).
    pub fn state(mut self, state: State) -> Self {
        self.state = state;
        self
    }

    /// Disables the slider, dimming it and stripping all pointer, keyboard, and assistive
    /// handlers.
    pub fn disabled(mut self, disabled: bool) -> Self {
        if disabled {
            self.state = State::Disabled;
        }
        self
    }

    /// Called when a handle moves, with the handle and its new value: `done` is `false` while a
    /// press drags it and `true` on release, on a cancelled drag putting it back, and on
    /// keyboard steps and assistive actions.
    pub fn on_change<S: 'static>(self, f: impl Fn(&mut S, RangeHandle, f32, bool) + 'static) -> Self {
        self.on_change_tx(move |s: &mut S, handle, value, done, _| f(s, handle, value, done))
    }

    /// [`Self::on_change`] with access to the commit transaction [`Tx`].
    pub fn on_change_tx<S: 'static>(mut self, f: impl Fn(&mut S, RangeHandle, f32, bool, &mut Tx) + 'static) -> Self {
        let f = Rc::new(f);
        self.bind = Some(Rc::new(move |el: El, rail: Rail, live: Rc<Cell<[f32; 2]>>, handle: RangeHandle| {
            let (f_drag, live_drag) = (Rc::clone(&f), Rc::clone(&live));
            let el = el.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                rail.drag(handle, &live_drag, d, tx, |v, done, tx| f_drag(s, handle, v, done, tx));
            });
            let (f_step, live_step) = (Rc::clone(&f), Rc::clone(&live));
            let el = el.on_step(move |s: &mut S, delta: i32, tx: &mut Tx| {
                let next = rail.b.step_by(live_step.get()[handle.index()], delta);
                let next = rail.set(&live_step, handle, next);
                f_step(s, handle, next, true, tx);
            });
            let (f_limit, live_limit) = (Rc::clone(&f), Rc::clone(&live));
            let el = el.on_step_limit(move |s: &mut S, to_max: bool, tx: &mut Tx| {
                let next = rail.set(&live_limit, handle, if to_max { rail.b.max } else { rail.b.min });
                f_limit(s, handle, next, true, tx);
            });
            let f_set = Rc::clone(&f);
            el.on_set_value(move |s: &mut S, target: f64, tx: &mut Tx| {
                let current = live.get()[handle.index()];
                let next = rail.set(&live, handle, rail.b.value_for_a11y(current, target));
                f_set(s, handle, next, true, tx);
            })
        }));
        self
    }

    /// Builds the slider element using semantic tokens from `k`.
    pub fn build(mut self, k: &Kit) -> El {
        let c = &k.c;
        let disabled = self.state == State::Disabled;
        let (hit_h, knob_d, bar_h) = metrics(self.size);
        let w = if self.width.is_finite() { self.width.max(knob_d) } else { 180.0 };
        let b = Binding::new(self.values[0], self.range.clone(), self.step, knob_d);
        let high = if self.values[1].is_nan() { b.max } else { self.values[1].clamp(b.min, b.max) };
        let values = [b.value, high];
        let gap = if self.min_gap.is_finite() { self.min_gap.clamp(0.0, b.max - b.min) } else { 0.0 };
        let rail = Rail { b, gap, width: w };
        let centers = values.map(|v| rail.center(v));
        let mid = (centers[0] + centers[1]) * 0.5;
        let live = Rc::new(Cell::new(values));

        let track = el()
            .key("track")
            .size(w, bar_h)
            .absolute(0.0, (hit_h - bar_h) * 0.5)
            .radius(bar_h * 0.5)
            .fill(c.layer_03)
            .a11y_hidden();
        let fill = el()
            .key("fill")
            .size((centers[1] - centers[0]).abs(), bar_h)
            .absolute(centers[0].min(centers[1]), (hit_h - bar_h) * 0.5)
            .radius(bar_h * 0.5)
            .fill(c.bg_accent)
            .a11y_hidden();

        let bind = if disabled { None } else { self.bind.take() };
        let [low, high] = [RangeHandle::Low, RangeHandle::High].map(|handle| {
            let i = handle.index();
            let suffix = match handle {
                RangeHandle::Low => "low",
                RangeHandle::High => "high",
            };
            let knob = el().key("knob").size(knob_d, knob_d).radius(knob_d * 0.5).border(1.0, c.border_base);
            let knob = k.surface_state(knob, self.state, c.knob, c.hover, c.pressed, !disabled);
            let knob = k.elevate(knob, &k.elevation.knob);
            let knob = k.focus_ring_state(knob, 2.0, 2.0, self.state == State::Focus).a11y_hidden();
            // Each handle is its side of the rail, holding its knob: the low side from the
            // rail's start to the midpoint between the knobs, the high side from there to the
            // rail's end. The knob takes no input of its own, so a press lands on the side under
            // it, and two knobs that meet split at their middle.
            let (side_x, side_w) = match handle {
                RangeHandle::Low => (0.0, mid),
                RangeHandle::High => (mid, w - mid),
            };
            let (lo, hi) = rail.bounds(values, handle);
            let mut side = el()
                .key(format!("{}-{suffix}", self.key))
                .role("slider")
                .range_value(f64::from(values[i]), f64::from(lo), f64::from(hi))
                .absolute(side_x, 0.0)
                .size(side_w, hit_h)
                .child(knob.absolute(centers[i] - knob_d * 0.5 - side_x, (hit_h - knob_d) * 0.5));
            if b.kbd_step > 0.0 {
                side = side.range_step(b.kbd_step);
            }
            if let Some(l) = self.handle_labels[i].as_ref().or(self.label.as_ref()) {
                side = side.label(l.clone());
            }
            if let Some(vt) = &self.value_texts[i] {
                side = side.a11y_value(vt.clone());
            }
            side = side.focusable(!disabled).disabled(disabled);
            match &bind {
                Some(bind) => bind(side, rail, Rc::clone(&live), handle),
                None => side,
            }
        });
        let mut control = el()
            .key(self.key.clone())
            .role("group")
            .size(w, hit_h)
            .motion(k.motion.control)
            .child(track)
            .child(fill)
            .child(low)
            .child(high);
        if let Some(l) = &self.label {
            control = control.label(l.clone());
        }
        control = k.disabled_dim(control, disabled);

        match (self.label, self.hide_label) {
            (Some(l), false) => col()
                .key(format!("{}-field", self.key))
                .gap(4.0)
                .items_start()
                .child(
                    text(l)
                        .key("label")
                        .font(TextStyle { line_height: 16.0, ..k.ty.small })
                        .color(if disabled { c.text_muted } else { c.text_base })
                        .a11y_hidden(),
                )
                .child(control),
            _ => control,
        }
    }
}

#[cfg(test)]
#[path = "range_slider_tests.rs"]
mod tests;
