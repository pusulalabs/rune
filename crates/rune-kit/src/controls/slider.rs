//! Accessible range slider control (`role="slider"`) with pointer drag, track jump,
//! Escape/cancel restore, keyboard stepping, and assistive technology actions.

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use rune::{Direction, Drag, El, GridTrack, Phase, TextStyle, Tx, col, el, text};

use crate::{ControlSize, Kit, State};

/// Normalized range, step and geometry values shared by the slider's input handlers (and
/// [`RangeSlider`](super::range_slider::RangeSlider)'s).
#[derive(Clone, Copy, Debug)]
pub(super) struct Binding {
    pub(super) value: f32,
    pub(super) min: f32,
    pub(super) max: f32,
    explicit_step: Option<f64>,
    pub(super) kbd_step: f64,
    pub(super) knob: f32,
    /// The slider shows no value ([`Slider::mixed`]).
    mixed: bool,
}

impl Binding {
    pub(super) fn new(value: f32, range: RangeInclusive<f32>, step: f32, knob: f32) -> Binding {
        let (raw_min, raw_max) = (*range.start(), *range.end());
        let (min, max) = if !raw_min.is_finite() || !raw_max.is_finite() {
            (0.0, 1.0)
        } else if raw_min <= raw_max {
            (raw_min, raw_max)
        } else {
            (raw_min, raw_min)
        };
        let span = f64::from(max) - f64::from(min);
        let current = if value.is_nan() { min } else { value.clamp(min, max) };
        let explicit_step = (step > 0.0 && step.is_finite()).then(|| f64::from(step));
        let kbd_step = explicit_step.unwrap_or_else(|| if span > 0.0 { span / 20.0 } else { 0.0 });
        Binding { value: current, min, max, explicit_step, kbd_step, knob, mixed: false }
    }

    pub(super) fn min64(self) -> f64 {
        f64::from(self.min)
    }

    pub(super) fn max64(self) -> f64 {
        f64::from(self.max)
    }

    fn span64(self) -> f64 {
        self.max64() - self.min64()
    }

    pub(super) fn frac(self, v: f32) -> f32 {
        let span = self.span64();
        if span > 0.0 && span.is_finite() && !v.is_nan() {
            ((f64::from(v) - self.min64()) / span).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    fn snap(self, target: f64) -> f32 {
        let (min64, max64) = (self.min64(), self.max64());
        let clamped = target.clamp(min64, max64);
        let snapped = match self.explicit_step {
            Some(step) if step > 0.0 => {
                let n = ((clamped - min64) / step).round();
                (min64 + n * step).clamp(min64, max64)
            }
            _ => clamped,
        };
        (snapped as f32).clamp(self.min, self.max)
    }

    pub(super) fn value_from_frac(self, frac: f32) -> f32 {
        let f = f64::from(frac.clamp(0.0, 1.0));
        self.snap(self.min64() + f * self.span64())
    }

    pub(super) fn step_by(self, current: f32, delta: i32) -> f32 {
        if self.span64() <= 0.0 || self.kbd_step <= 0.0 {
            return self.min;
        }
        self.snap(f64::from(current) + f64::from(delta) * self.kbd_step)
    }

    pub(super) fn value_from_a11y(self, current: f32, target: f64) -> f32 {
        if !target.is_finite() {
            return current;
        }
        self.snap(target)
    }
}

fn handle_drag(
    b: Binding,
    live: &Cell<f32>,
    d: &mut Drag,
    tx: &mut Tx,
    mut emit: impl FnMut(f32, bool, &mut Tx),
) {
    let rtl = d.direction() == Direction::Rtl;
    let logical = |x: f32| if rtl { d.w - x } else { x };
    let w = d.w.max(b.knob);
    let travel = (w - b.knob).max(0.0);
    let to_value = |lx: f32| {
        let frac = if travel > 0.0 { ((lx - b.knob * 0.5) / travel).clamp(0.0, 1.0) } else { 0.0 };
        b.value_from_frac(frac)
    };
    let grab_offset = |pre_value: f32| {
        // A press on a mixed slider has no knob to grab: it holds the pointer's value.
        if pre_value.is_nan() {
            return 0.0;
        }
        let knob_center = b.knob * 0.5 + b.frac(pre_value) * travel;
        let start_lx = logical(d.start_x);
        if (start_lx - knob_center).abs() <= b.knob * 0.5 + 2.0 {
            start_lx - knob_center
        } else {
            0.0
        }
    };
    match d.phase {
        Phase::Down => {
            let pre = live.get();
            // A mixed slider's press keeps no value to return to: NaN marks it for the phases
            // that follow, which see the slider unmixed once the app holds the dragged value.
            d.data = if b.mixed { f32::NAN } else { pre };
            let knob_center = b.knob * 0.5 + b.frac(pre) * travel;
            let lx = logical(d.x);
            if b.mixed || (lx - knob_center).abs() > b.knob * 0.5 + 2.0 {
                // Clicked the track: jump to the press point and let the knob spring there.
                let next = to_value(lx);
                live.set(next);
                emit(next, false, tx);
            }
        }
        Phase::Move => {
            let grab = grab_offset(d.data);
            let next = to_value(logical(d.x) - grab);
            live.set(next);
            tx.instant();
            emit(next, false, tx);
        }
        Phase::Up => {
            if d.cancelled() {
                live.set(if d.data.is_nan() { b.value } else { d.data });
                emit(d.data, true, tx);
            } else {
                let grab = grab_offset(d.data);
                let next = to_value(logical(d.x) - grab);
                live.set(next);
                emit(next, true, tx);
            }
        }
    }
}

type BindFn = Box<dyn FnOnce(El, Binding) -> El>;

/// How a [`Slider`]'s and a [`RangeSlider`](crate::RangeSlider)'s knobs look, which a theme
/// picks with [`SliderMetrics`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SliderKnob {
    /// A raised disc in `c.knob` with a hairline border: the kit's look.
    #[default]
    Filled,
    /// A flat ring `width` points wide in `c.bg_accent` around a disc of the rail's colour
    /// (`c.layer_03`), which reads as hollow at rest; hover and a press tint the disc with
    /// `c.hover` and `c.pressed`.
    Ring { width: f32 },
}

/// A theme's slider look, for [`Slider`] and [`RangeSlider`](crate::RangeSlider) alike: the
/// knob and the rail's thickness.
///
/// ```
/// # use rune_kit::{Kit, SliderKnob, SliderMetrics};
/// let mut k = Kit::neutral(true);
/// k.metrics.slider = Some(SliderMetrics { knob: SliderKnob::Ring { width: 2.0 }, rail: Some(3.0) });
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SliderMetrics {
    pub knob: SliderKnob,
    /// The rail's thickness in points; `None` keeps the one for the slider's [`ControlSize`].
    pub rail: Option<f32>,
}

impl SliderMetrics {
    /// The built-in look: a filled knob on the rail of the slider's [`ControlSize`].
    pub fn kit(_k: &Kit) -> SliderMetrics {
        SliderMetrics::default()
    }
}

/// A slider's hit height, knob diameter and rail thickness at `size`, with the theme's rail.
pub(super) fn metrics(k: &Kit, size: ControlSize) -> (f32, f32, f32) {
    let (hit_h, knob_d, bar_h) = match size {
        ControlSize::Mini => (16.0, 12.0, 3.0),
        ControlSize::Small => (20.0, 14.0, 4.0),
        ControlSize::Regular => (24.0, 18.0, 4.0),
        ControlSize::Large => (28.0, 20.0, 5.0),
        ControlSize::ExtraLarge => (36.0, 24.0, 6.0),
    };
    let rail = k.slider_metrics().rail.filter(|r| r.is_finite()).map_or(bar_h, |r| r.clamp(0.0, hit_h));
    (hit_h, knob_d, rail)
}

/// A slider knob `d` points across in the theme's [`SliderKnob`] look, with the focus ring the
/// slider shows on it.
pub(super) fn knob(k: &Kit, d: f32, state: State) -> El {
    let c = &k.c;
    let enabled = state != State::Disabled;
    let knob = el().key("knob").size(d, d).radius(d * 0.5);
    let knob = match k.slider_metrics().knob {
        SliderKnob::Filled => {
            let knob = k.surface_state(knob.border(1.0, c.border_base), state, c.knob, c.hover, c.pressed, enabled);
            k.elevate(knob, &k.elevation.knob)
        }
        SliderKnob::Ring { width } => {
            let width = if width.is_finite() { width.clamp(0.0, d * 0.5) } else { 0.0 };
            k.surface_state(knob.border(width, c.bg_accent), state, c.layer_03, c.hover, c.pressed, enabled)
        }
    };
    k.focus_ring_state(knob, 2.0, 2.0, state == State::Focus).a11y_hidden()
}

/// An accessible range slider control following the WAI-ARIA Slider pattern.
///
/// Supports track click jump, smooth knob drag with grab offset, Escape or cancelled-drag
/// value restore, keyboard stepping (Arrows by one step, PageUp/PageDown by ten steps,
/// Home/End to bounds, mirrored in `Direction::Rtl`), AccessKit `Increment`/`Decrement`/`SetValue`,
/// and disabled state.
///
/// ```
/// # use rune_kit::{Kit, Slider};
/// # struct App { size: f32 }
/// # let s = App { size: 240.0 };
/// # let k = &Kit::neutral(true);
/// let el = Slider::new("thumb-size", s.size)
///     .range(160.0..=420.0)
///     .step(20.0)
///     .label("Thumbnail size")
///     .value_text(format!("{:.0} px", s.size))
///     .on_change(|app: &mut App, value, done| {
///         app.size = value;
///         let _ = done;
///     })
///     .build(k);
/// # let _ = el;
/// ```
pub struct Slider {
    key: String,
    value: f32,
    range: RangeInclusive<f32>,
    step: f32,
    label: Option<String>,
    hide_label: bool,
    value_text: Option<String>,
    size: ControlSize,
    width: f32,
    fill: bool,
    state: State,
    mixed: bool,
    bind: Option<BindFn>,
}

impl Slider {
    /// Creates a slider with element key `key` and current numeric `value`.
    ///
    /// Defaults to range `0.0..=1.0`, continuous drag (`step = 0.0`, 1/20th keyboard step),
    /// `ControlSize::Regular`, and width `180.0` points.
    pub fn new(key: impl Into<String>, value: f32) -> Slider {
        Slider {
            key: key.into(),
            value,
            range: 0.0..=1.0,
            step: 0.0,
            label: None,
            hide_label: false,
            value_text: None,
            size: ControlSize::Regular,
            width: 180.0,
            fill: false,
            state: State::Rest,
            mixed: false,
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

    /// Sets the slider's visible and accessible label.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Keeps [`Self::label`] for assistive technology without drawing visible label text.
    pub fn hide_label(mut self) -> Self {
        self.hide_label = true;
        self
    }

    /// Sets the human-readable value text exposed to assistive technology (`aria-valuetext`),
    /// such as `"50%"` or `"1.00×"`.
    pub fn value_text(mut self, text: impl Into<String>) -> Self {
        self.value_text = Some(text.into());
        self
    }

    /// Sets the slider's track and knob scale (default [`ControlSize::Regular`]).
    pub fn control_size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// Sets the slider track width in points (default `180.0`). Ignored when [`Self::fill`] is set.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Fills the parent's width instead of using [`Self::width`] (taking precedence regardless of
    /// call order), shrinking inside a horizontal row beside a label down to the knob diameter.
    ///
    /// ```
    /// # use rune_kit::{Kit, Slider};
    /// # let k = &Kit::neutral(true);
    /// let el = Slider::new("volume", 0.5).label("Volume").fill().build(k);
    /// # let _ = el;
    /// ```
    pub fn fill(mut self) -> Self {
        self.fill = true;
        self
    }

    crate::controls::state_setters!(
        state;
        /// Forces a visual state for galleries and stories (`State::Rest` uses live interaction).
        ;
        /// Disables the slider, dimming it and stripping all pointer, keyboard, and assistive
        /// handlers.
    );

    /// Shows that the items the slider sets hold different values: a rail with no knob and no
    /// fill until the user acts. A press or drag starts from the pointer, the first Arrow key
    /// steps from the value given to [`Self::new`] (Home and End go to the bounds), and
    /// assistive technology hears the bounds and [`Self::value_text`] (such as `"Mixed"`) with
    /// no number. A cancelled drag reports `f32::NAN` with `done == true`: nothing was chosen,
    /// so each item keeps its value. Pass `false` while the app shows the value being dragged,
    /// and once every item holds the chosen value.
    pub fn mixed(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }

    /// Called when the slider's value changes: `done` is `false` during live pointer drags
    /// and `true` on pointer release, cancelled-drag restore, keyboard steps, and assistive
    /// `SetValue`/`Increment`/`Decrement` actions. The value is `f32::NAN` only when a drag
    /// that started on a [`Self::mixed`] slider is cancelled.
    pub fn on_change<S: 'static>(self, f: impl Fn(&mut S, f32, bool) + 'static) -> Self {
        self.on_change_tx(move |s: &mut S, value, done, _| f(s, value, done))
    }

    /// [`Self::on_change`] with access to the commit transaction [`Tx`].
    pub fn on_change_tx<S: 'static>(mut self, f: impl Fn(&mut S, f32, bool, &mut Tx) + 'static) -> Self {
        let f = Rc::new(f);
        self.bind = Some(Box::new(move |el: El, b: Binding| {
            let live = Rc::new(Cell::new(b.value));
            let (f_drag, live_drag) = (Rc::clone(&f), Rc::clone(&live));
            let el = el.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                handle_drag(b, &live_drag, d, tx, |v, done, tx| f_drag(s, v, done, tx));
            });
            let (f_step, live_step) = (Rc::clone(&f), Rc::clone(&live));
            let el = el.on_step(move |s: &mut S, delta: i32, tx: &mut Tx| {
                let next = b.step_by(live_step.get(), delta);
                live_step.set(next);
                f_step(s, next, true, tx);
            });
            let (f_limit, live_limit) = (Rc::clone(&f), Rc::clone(&live));
            let el = el.on_step_limit(move |s: &mut S, to_max: bool, tx: &mut Tx| {
                let next = if to_max { b.max } else { b.min };
                live_limit.set(next);
                f_limit(s, next, true, tx);
            });
            let (f_set, live_set) = (Rc::clone(&f), Rc::clone(&live));
            el.on_set_value(move |s: &mut S, target: f64, tx: &mut Tx| {
                let next = b.value_from_a11y(live_set.get(), target);
                live_set.set(next);
                f_set(s, next, true, tx);
            })
        }));
        self
    }

    /// Builds the slider element using semantic tokens from `k`.
    pub fn build(self, k: &Kit) -> El {
        let c = &k.c;
        let disabled = self.state == State::Disabled;
        let (hit_h, knob_d, bar_h) = metrics(k, self.size);
        let w = if self.width.is_finite() { self.width.max(knob_d) } else { 180.0 };
        let b = Binding { mixed: self.mixed, ..Binding::new(self.value, self.range, self.step, knob_d) };
        let frac = b.frac(b.value);
        // Scale fractional shares above 1.0 so CSS Grid always distributes 100% of the
        // travel width even under f32 rounding of `frac + (1.0 - frac)`.
        let lead_share = frac * 2.0;
        let trail_share = (1.0 - frac).max(0.0) * 2.0;
        let track_y = (hit_h - bar_h) * 0.5;
        let knob_y = (hit_h - knob_d) * 0.5;

        let track = el()
            .key("track")
            .grid_place(0, 3, 0, 1)
            .h(bar_h)
            .mt(track_y)
            .radius(bar_h * 0.5)
            .fill(c.layer_03)
            .a11y_hidden();
        // A mixed slider has no knob to carry the focus ring, so its rail does.
        let track = if b.mixed { k.focus_ring_state(track, 2.0, 2.0, self.state == State::Focus) } else { track };
        let fill = el()
            .key("fill")
            .grid_place(0, 2, 0, 1)
            .h(bar_h)
            .mt(track_y)
            .mr(knob_d * 0.5)
            .radius(bar_h * 0.5)
            .fill(c.bg_accent)
            .a11y_hidden();
        let knob = knob(k, knob_d, self.state).grid_place(1, 1, 0, 1).mt(knob_y);

        let shown = if b.mixed { f64::NAN } else { f64::from(b.value) };
        let mut control = el()
            .key(self.key.clone())
            .role("slider")
            .range_value(shown, b.min64(), b.max64())
            .grid_columns(&[
                GridTrack::new(0.0, lead_share),
                GridTrack::fixed(knob_d),
                GridTrack::new(0.0, trail_share),
            ])
            .min_w(knob_d)
            .h(hit_h)
            .motion(k.motion.control)
            .child(track);
        if !b.mixed {
            control = control.child(fill).child(knob);
        }
        control = if self.fill { control.w_full().shrink() } else { control.w(w) };
        if b.kbd_step > 0.0 {
            control = control.range_step(b.kbd_step);
        }
        if let Some(l) = &self.label {
            control = control.label(l.clone());
        }
        if let Some(vt) = self.value_text {
            control = control.a11y_value(vt);
        }
        control = k.disabled_dim(control, disabled);
        if disabled {
            control = control.focusable(false).disabled(true);
        } else {
            control = control.focusable(true).disabled(false);
            if let Some(bind) = self.bind {
                control = bind(control, b);
            }
        }

        match (self.label, self.hide_label) {
            (Some(l), false) => {
                let mut field = col()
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
                    .child(control);
                if self.fill {
                    field = field.w_full().min_w(knob_d).shrink();
                }
                field
            }
            _ => control,
        }
    }
}

#[cfg(test)]
#[path = "slider_tests.rs"]
mod tests;
