//! Scrubbing a numeric text field by dragging across it, as a design or CAD app's number boxes
//! do: a horizontal drag changes the number, a click edits it as text.

use std::any::Any;
use std::ops::RangeInclusive;
use std::rc::Rc;

use rune::{Cursor, Drag, El, Phase, TextEdit, Tx, el};

/// How far (points) a press travels across the field before it scrubs rather than clicks, unless
/// [`Scrub::threshold`] says otherwise: egui's `max_click_dist`, so a press that egui's drag value
/// counted as a click counts as one here.
const THRESHOLD: f32 = 6.0;

/// State for a [`Scrub`] field: the text it shows and edits, and the number a drag started from.
#[derive(Clone, Debug, Default)]
pub struct ScrubState {
    edit: TextEdit,
    from: Option<f64>,
}

impl ScrubState {
    /// A field showing `text`.
    pub fn new(text: impl Into<String>) -> ScrubState {
        ScrubState { edit: TextEdit::new(text), from: None }
    }

    /// The text field's buffer, to build the field from with [`rune::text_input`].
    pub fn edit(&self) -> &TextEdit {
        &self.edit
    }

    /// The buffer, to change its text while the field isn't being typed in or scrubbed.
    pub fn edit_mut(&mut self) -> &mut TextEdit {
        &mut self.edit
    }

    /// Whether a press on the field is under way: it may turn into a drag that scrubs, or end
    /// as a click.
    pub fn is_pressed(&self) -> bool {
        self.from.is_some()
    }
}

type Erased = dyn Any;
type LensFn = Rc<dyn for<'a> Fn(&'a mut Erased) -> &'a mut ScrubState>;
type ChangeFn = Rc<dyn Fn(&mut Erased, f64, bool, &mut Tx)>;
type DragFn = Rc<dyn Fn(&mut Erased, &mut Drag, &mut Tx)>;
type FormatFn = Rc<dyn Fn(f64) -> String>;
type ParseFn = Rc<dyn Fn(&str) -> Option<f64>>;
/// Wires the field's edits and the cover's drags for the app's state type.
type AttachFn = Rc<dyn Fn(El, El, LensFn, DragFn) -> (El, El)>;

#[allow(clippy::expect_used)]
fn state<S: 'static>(s: &mut Erased) -> &mut S {
    s.downcast_mut::<S>().expect("Scrub: on_edit and on_change must take the same state type")
}

fn lens_fn<F: for<'a> Fn(&'a mut Erased) -> &'a mut ScrubState + 'static>(f: F) -> F {
    f
}

/// A numeric text field the user can scrub: dragging across it changes the number by `speed`
/// per point of horizontal travel, while a press that doesn't move past [`Self::threshold`] puts it
/// into text editing with its text selected. The pointer shows a resize cursor over it until it
/// has focus; then it is a plain text field, which Tab also reaches directly.
///
/// The app builds the field with [`rune::text_input`] from [`ScrubState::edit`] and styles it as
/// it likes; [`Self::build`] wires its edits to the state, makes it a `spinbutton` (with its
/// number between the bounds for assistive technology, given [`Self::range`]), and returns it
/// in a box to place where the field would go. The app's [`Self::format`] and [`Self::parse`]
/// read the number from the text and write it back, so units, precision and decimal commas are
/// the app's. A drag scrubs from the number the text held at the press, counting its travel from
/// where it crossed the threshold, so the number doesn't jump by the threshold as the drag
/// starts; its steps write the
/// formatted number into the text and call [`Self::on_change`] with `done == false`, and the
/// release calls it once with `done == true`. Escape or a lost pointer puts the starting number
/// back and reports it as done. Typed text and Enter are the app's to apply, as for any field.
///
/// ```
/// # use rune::{TextStyle, text_input};
/// # use rune_kit::{Scrub, ScrubState};
/// struct App { height: ScrubState, height_mm: f64, applied: Vec<f64> }
/// # let s = App { height: ScrubState::new("2.50"), height_mm: 2.5, applied: Vec::new() };
/// let field = text_input(s.height.edit(), TextStyle::new(13.0, 400.0)).single_line();
/// let el = Scrub::new(&s.height, 0.05)
///     .range(0.1..=100.0)
///     .format(|v| format!("{v:.2}"))
///     .parse(|t| t.trim().replace(',', ".").parse().ok())
///     .on_edit(|s: &mut App| &mut s.height)
///     .on_change(|s: &mut App, mm, done| {
///         s.height_mm = mm;
///         if done { s.applied.push(mm); }
///     })
///     .build(field);
/// # let _ = el;
/// ```
pub struct Scrub {
    focused: bool,
    text: String,
    speed: f64,
    threshold: f32,
    range: Option<(f64, f64)>,
    format: FormatFn,
    parse: ParseFn,
    lens: Option<LensFn>,
    attach: Option<AttachFn>,
    on_change: Option<ChangeFn>,
}

impl Scrub {
    /// A field showing `state`, whose number changes by `speed` per point dragged (to the right
    /// adds). Formats with `{}` and parses Rust's float syntax until [`Self::format`] and
    /// [`Self::parse`] say otherwise.
    pub fn new(state: &ScrubState, speed: f64) -> Scrub {
        Scrub {
            focused: state.edit.focused,
            text: state.edit.text.clone(),
            speed: if speed.is_finite() { speed } else { 1.0 },
            threshold: THRESHOLD,
            range: None,
            format: Rc::new(|v| format!("{v}")),
            parse: Rc::new(|t| t.trim().parse().ok().filter(|v: &f64| v.is_finite())),
            lens: None,
            attach: None,
            on_change: None,
        }
    }

    /// How far (points) a press travels across the field before it scrubs; a press that ends
    /// within it is a click that edits the text. The number counts travel from this point on, as
    /// egui's drag value does. 6 points unless set; 0 scrubs from the first point of travel.
    pub fn threshold(mut self, points: f32) -> Self {
        self.threshold = if points.is_finite() { points.max(0.0) } else { THRESHOLD };
        self
    }

    /// Keeps a drag's number within `range`. Typed text is the app's to check.
    pub fn range(mut self, range: RangeInclusive<f64>) -> Self {
        let (min, max) = (*range.start(), *range.end());
        self.range = (min.is_finite() && max.is_finite() && min <= max).then_some((min, max));
        self
    }

    /// Writes a number as the field's text.
    pub fn format(mut self, f: impl Fn(f64) -> String + 'static) -> Self {
        self.format = Rc::new(f);
        self
    }

    /// Reads the field's text as a number; `None` for text that isn't one, which a press then
    /// can't scrub (a click still edits it).
    pub fn parse(mut self, f: impl Fn(&str) -> Option<f64> + 'static) -> Self {
        self.parse = Rc::new(f);
        self
    }

    /// Binds the field to its [`ScrubState`] in the app's state.
    pub fn on_edit<S: 'static>(mut self, f: impl for<'a> Fn(&'a mut S) -> &'a mut ScrubState + 'static) -> Self {
        self.lens = Some(Rc::new(lens_fn(move |s| f(state::<S>(s)))));
        self.attach = Some(Rc::new(|field: El, cover: El, lens: LensFn, drag: DragFn| {
            let field = field.on_edit(move |s: &mut S| &mut lens(s).edit);
            let cover = cover.on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| drag(s, d, tx));
            (field, cover)
        }));
        self
    }

    /// Called with the number on every step of a drag (`done == false`) and once as it ends
    /// (`done == true`), so a drag is one change to apply or undo. Use the state type of
    /// [`Self::on_edit`].
    pub fn on_change<S: 'static>(self, f: impl Fn(&mut S, f64, bool) + 'static) -> Self {
        self.on_change_tx(move |s: &mut S, value, done, _| f(s, value, done))
    }

    /// [`Self::on_change`] with the transaction.
    pub fn on_change_tx<S: 'static>(mut self, f: impl Fn(&mut S, f64, bool, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(move |s, value, done, tx| f(state::<S>(s), value, done, tx)));
        self
    }

    /// Wires `field`, a [`rune::text_input`] built from [`ScrubState::edit`] without its own
    /// `on_edit`, and returns it in a box that takes its place. Size the box (`.w_full()`) where
    /// the field was sized by its parent. Without [`Self::on_edit`] the field only shows.
    pub fn build(self, field: El) -> El {
        let mut field = field.role("spinbutton");
        if let (Some((min, max)), Some(value)) = (self.range, (self.parse)(&self.text)) {
            field = field.range_value(value, min, max);
        }
        let (Some(lens), Some(attach)) = (self.lens, self.attach) else { return el().child(field) };
        // A focused field is being typed in: drags select its text, as in any field.
        let cover = (!self.focused).then(|| {
            el().key("scrub")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .cursor(Cursor::ResizeEw)
                .focusable(false)
                .a11y_hidden()
        });
        let Some(cover) = cover else { return el().child(attach(field, el(), lens, Rc::new(|_, _, _| {})).0) };
        let gesture = Gesture {
            speed: self.speed,
            threshold: self.threshold,
            range: self.range,
            format: self.format,
            parse: self.parse,
            on_change: self.on_change,
        };
        let drag_lens = Rc::clone(&lens);
        let drag: DragFn = Rc::new(move |s, d, tx| gesture.drag(s, &drag_lens, d, tx));
        let (field, cover) = attach(field, cover, lens, drag);
        el().child(field).child(cover)
    }
}

/// One press on the cover: a scrub once it travels past the threshold, else a click.
struct Gesture {
    speed: f64,
    threshold: f32,
    range: Option<(f64, f64)>,
    format: FormatFn,
    parse: ParseFn,
    on_change: Option<ChangeFn>,
}

impl Gesture {
    /// `Drag::data` holds 0 until the press crosses the threshold, then the side it crossed on
    /// (1 right, -1 left): the travel the number counts is measured from that crossing.
    fn drag(&self, s: &mut Erased, lens: &LensFn, d: &mut Drag, tx: &mut Tx) {
        let scrubbing = d.data != 0.0;
        match d.phase {
            Phase::Down => {
                d.data = 0.0;
                let st = lens(s);
                st.from = Some((self.parse)(&st.edit.text).unwrap_or(f64::NAN));
            }
            Phase::Move => {
                if !scrubbing {
                    if d.dx.abs() < self.threshold.max(f32::MIN_POSITIVE) {
                        return;
                    }
                    d.data = d.dx.signum();
                }
                tx.instant();
                let travel = self.travel(d);
                let st = lens(s);
                if let Some(from) = st.from.filter(|v| v.is_finite())
                    && let Some(value) = self.show(st, from, travel)
                {
                    self.emit(s, value, false, tx);
                }
            }
            Phase::Up => {
                let st = lens(s);
                let from = st.from.take().filter(|v| v.is_finite());
                match (scrubbing, from) {
                    (false, _) if d.cancelled() => {}
                    (false, _) => {
                        st.edit.focused = true;
                        st.edit.set_selection(0, st.edit.text.len());
                    }
                    (true, None) => {}
                    (true, Some(from)) => {
                        let value = if d.cancelled() {
                            st.edit.replace_text((self.format)(from));
                            from
                        } else {
                            self.show(st, from, self.travel(d))
                                .unwrap_or_else(|| (self.parse)(&st.edit.text).unwrap_or(from))
                        };
                        self.emit(s, value, true, tx);
                    }
                }
            }
        }
    }

    /// The horizontal travel since the drag crossed the threshold.
    fn travel(&self, d: &Drag) -> f32 {
        d.dx - d.data * self.threshold
    }

    /// Writes the number `dx` points of travel make from `from` into the text, and returns it
    /// as the text reads, when the text changed.
    fn show(&self, st: &mut ScrubState, from: f64, dx: f32) -> Option<f64> {
        let mut value = from + f64::from(dx) * self.speed;
        if let Some((min, max)) = self.range {
            value = value.clamp(min, max);
        }
        let text = (self.format)(value);
        if st.edit.text == text {
            return None;
        }
        let shown = (self.parse)(&text).unwrap_or(value);
        st.edit.replace_text(text);
        Some(shown)
    }

    fn emit(&self, s: &mut Erased, value: f64, done: bool, tx: &mut Tx) {
        if let Some(f) = &self.on_change {
            f(s, value, done, tx);
        }
    }
}

#[cfg(test)]
#[path = "scrub_tests.rs"]
mod tests;
