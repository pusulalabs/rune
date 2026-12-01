//! Modal surface; focus, dismissal and background inertness belong to Rune. Whether it's open is
//! the app's; its focus lifecycle is Rune's modal stack (`runtime/input/modal_focus.rs`), as
//! Desktop's dialog stack has it (`ui/src/context/dialog-machine.ts`): the top dialog holds the
//! trap, opens on its content and hands focus back to where it was before it opened.
use std::cell::RefCell;

use rune::{Color, Drag, El, Phase, TextStyle, Tx, col, el, row, text};
use super::overlay::scrim_key;
use crate::{ControlSize, IconButton, IconButtonVariant, Kit};

thread_local! {
    /// Where each dialog being dragged by its header was when the press began, by key, so a
    /// drag that ends without a drop puts it back. An entry lives for one gesture.
    static DRAG_STARTS: RefCell<Vec<(String, [f32; 2])>> = const { RefCell::new(Vec::new()) };
}

/// Makes a header (given the dialog's key and its offset) move the dialog.
type HeaderDrag = Box<dyn FnOnce(El, String, [f32; 2]) -> El>;

/// Where the dialog keyed `key` was when its header's press began; `end` forgets it.
fn drag_start(key: &str, end: bool) -> Option<[f32; 2]> {
    DRAG_STARTS.with_borrow_mut(|starts| {
        let i = starts.iter().position(|(k, _)| k == key)?;
        Some(if end { starts.swap_remove(i).1 } else { starts[i].1 })
    })
}

pub struct Dialog {
    key: String,
    title: String,
    description: Option<String>,
    body: Vec<El>,
    open: bool,
    outside: bool,
    width: f32,
    fit: bool,
    close_label: Option<String>,
    close_disabled: bool,
    close: Option<Box<dyn FnOnce(El) -> El>>,
    escape: Option<Box<dyn FnOnce(El) -> El>>,
    button: Option<Box<dyn FnOnce(El) -> El>>,
    close_button: bool,
    close_variant: IconButtonVariant,
    footer: Option<El>,
    footer_fill: Option<Color>,
    modal: bool,
    offset: [f32; 2],
    drag: Option<HeaderDrag>,
}
impl Dialog {
    pub fn new(key: impl Into<String>, title: impl Into<String>) -> Self {
        Self { key: key.into(), title: title.into(), description: None, body: Vec::new(), open: false,
            outside: true, width: 480.0, fit: false, close_label: None, close_disabled: false, close: None, escape: None, button: None,
            close_button: true, close_variant: IconButtonVariant::Ghost, footer: None, footer_fill: None, modal: true, offset: [0.0; 2],
            drag: None }
    }
    pub fn open(mut self, open: bool) -> Self { self.open = open; self }
    pub fn description(mut self, description: impl Into<String>) -> Self { self.description = Some(description.into()); self }
    pub fn child(mut self, body: El) -> Self { self.body.push(body); self }
    pub fn width(mut self, width: f32) -> Self { self.width = width; self }
    /// Sizes the panel to its header and body instead of the standard 368 point height, for
    /// short dialogs such as a confirmation. The panel is capped at the window's height less its
    /// 16 point margin and its body shrinks; give a growing child a scroll view with
    /// `.shrink().min_h(0.0)` so it takes what is left and scrolls.
    pub fn fit(mut self) -> Self { self.fit = true; self }
    pub fn click_outside(mut self, close: bool) -> Self { self.outside = close; self }
    /// The accessible name for the header's close button (the web's `aria-label`), `"Close"` by
    /// default. Accessibility-only (not drawn); blank values fall back to `"Close"`.
    ///
    /// ```
    /// # use rune_kit::{Dialog, Kit};
    /// # struct App { open: bool }
    /// # let s = App { open: true };
    /// # let kit = Kit::neutral(true);
    /// # let mut layer = Vec::new();
    /// Dialog::new("confirm", "Confirmer")
    ///     .open(s.open)
    ///     .close_label("Fermer")
    ///     .on_close(|s: &mut App| s.open = false)
    ///     .build(&kit, &mut layer);
    /// ```
    pub fn close_label(mut self, label: impl Into<String>) -> Self { self.close_label = Some(label.into()); self }
    /// Disables dismissal while an action is in flight (such as saving): when `true` and
    /// [`Self::on_close`] is set, the header's close button stays visible in its disabled state
    /// and Escape and outside clicks are ignored. Without [`Self::on_close`], the close button
    /// stays omitted and dismissal remains disabled.
    ///
    /// ```
    /// # use rune_kit::{Dialog, Kit};
    /// # struct App { open: bool, saving: bool }
    /// # let s = App { open: true, saving: true };
    /// # let kit = Kit::neutral(true);
    /// # let mut layer = Vec::new();
    /// Dialog::new("save", "Saving changes")
    ///     .open(s.open)
    ///     .close_disabled(s.saving)
    ///     .on_close(|s: &mut App| s.open = false)
    ///     .build(&kit, &mut layer);
    /// ```
    pub fn close_disabled(mut self, disabled: bool) -> Self { self.close_disabled = disabled; self }
    /// Shows the header's close button (the default). `false` leaves it out while Escape and
    /// outside clicks still request dismissal through [`Self::on_close`]: for a dialog whose own
    /// Cancel already says no, so there aren't two ways to.
    pub fn close_button(mut self, shown: bool) -> Self { self.close_button = shown; self }
    /// How the header's close button paints, [`IconButtonVariant::Ghost`] by default:
    /// [`IconButtonVariant::Danger`] draws it as a window's red close button.
    pub fn close_variant(mut self, variant: IconButtonVariant) -> Self { self.close_variant = variant; self }
    /// A band under the body for the dialog's actions (Cancel, OK), set apart from it by a
    /// divider in `c.border_base` and padded as the header is, with `footer` at its end. It keeps
    /// its height: the body above it shrinks when the window is short, and a dialog of the
    /// standard height keeps it at the bottom.
    ///
    /// ```
    /// # use rune_kit::{Button, ButtonVariant, Dialog, Kit};
    /// # struct App { open: bool }
    /// # let s = App { open: true };
    /// # let kit = Kit::neutral(true);
    /// # let mut layer = Vec::new();
    /// Dialog::new("rename", "Rename layer")
    ///     .open(s.open)
    ///     .on_close(|s: &mut App| s.open = false)
    ///     .footer(rune::row().gap(8.0)
    ///         .child(Button::new("Cancel").on_press(|s: &mut App| s.open = false).build(&kit))
    ///         .child(Button::new("Rename").variant(ButtonVariant::Submit).build(&kit).default_button()))
    ///     .build(&kit, &mut layer);
    /// ```
    pub fn footer(mut self, footer: El) -> Self { self.footer = Some(footer); self }
    /// Fills the [`Self::footer`] band, out to the panel's rounded bottom corners. Without it the
    /// band shows the panel's own fill.
    pub fn footer_fill(mut self, fill: Color) -> Self { self.footer_fill = Some(fill); self }
    /// `false` opens the dialog over the window without a scrim, trapping no focus and leaving
    /// the window behind it working, for a panel such as a find bar or a list of problems the
    /// user works through. Escape closes it through [`Self::on_close`] while focus is outside a
    /// field that takes Escape itself (`El::on_escape`); a press outside leaves it open. `true`,
    /// the default, is the modal dialog.
    pub fn modal(mut self, modal: bool) -> Self { self.modal = modal; self }
    /// Lets the header move the panel. It is drawn `offset` points from its centred place, and a
    /// drag of the header calls `on_move` with the offset that keeps the panel under the
    /// pointer, landing at once; a drag that ends without a drop (Escape, the window losing
    /// focus) calls it with the offset it began at. The app keeps the offset (and may clamp it,
    /// to keep the header in the window) and gives it back on the next build.
    ///
    /// ```
    /// # use rune_kit::{Dialog, Kit};
    /// # struct App { open: bool, at: [f32; 2] }
    /// # let s = App { open: true, at: [0.0; 2] };
    /// # let kit = Kit::neutral(true);
    /// # let mut layer = Vec::new();
    /// Dialog::new("issues", "Import issues")
    ///     .open(s.open)
    ///     .modal(false)
    ///     .movable(s.at, |s: &mut App, at| s.at = at)
    ///     .on_close(|s: &mut App| s.open = false)
    ///     .build(&kit, &mut layer);
    /// ```
    pub fn movable<S: 'static>(mut self, offset: [f32; 2], on_move: impl Fn(&mut S, [f32; 2]) + 'static) -> Self {
        let finite = |v: f32| if v.is_finite() { v } else { 0.0 };
        self.offset = offset.map(finite);
        self.drag = Some(Box::new(move |header: El, key: String, at: [f32; 2]| {
            header.cursor(rune::Cursor::Grab).on_drag(move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
                tx.instant();
                let moved = |start: [f32; 2]| [start[0] + d.dx, start[1] + d.dy];
                let to = match d.phase {
                    Phase::Down => {
                        DRAG_STARTS.with_borrow_mut(|starts| {
                            starts.retain(|(k, _)| *k != key);
                            starts.push((key.clone(), at));
                        });
                        return;
                    }
                    Phase::Move => drag_start(&key, false).map(moved),
                    Phase::Up => drag_start(&key, true).map(|start| if d.cancelled() { start } else { moved(start) }),
                };
                if let Some(to) = to { on_move(s, to) }
            })
        }));
        self
    }
    /// Requests to dismiss the dialog: the header's close button, Escape, and outside clicks
    /// (when [`Self::click_outside`] is true). Without it the dialog still opens as a modal,
    /// leaves out the close button, and closes only from its own controls.
    pub fn on_close<S: 'static>(mut self, f: impl Fn(&mut S) + Clone + 'static) -> Self {
        let (button, escape) = (f.clone(), f.clone());
        self.button = Some(Box::new(move |e| e.on_press(button)));
        self.escape = Some(Box::new(move |e| e.on_escape(move |s: &mut S, _: &mut Tx| escape(s))));
        // The policy is applied at build time, regardless of builder call order.
        self.close = Some(Box::new(move |e| e.modal(true, f)));
        self
    }
    pub fn build(self, k: &Kit, layer: &mut Vec<El>) {
        if !self.open { return; }
        let dm = k.dialog_metrics();
        let title_font = dm.title.unwrap_or_else(|| {
            if self.description.is_some() { TextStyle { size: 15.0, tracking: -0.13, ..k.ty.ui_medium }.lh(20.0) }
            else { k.ty.ui_medium.lh(16.0) }
        });
        // The title wraps, as the description does: a long one (a translation, a file's name) takes
        // a second line instead of running under the close button beside it.
        let mut title = col().grow(1.0).shrink().gap(4.0).child(text(self.title.clone())
            .font(title_font).color(k.c.text_base).wrap().w_full());
        if let Some(description) = self.description.clone() {
            title = title.child(text(description).font(k.ty.ui.lh(20.0)).color(k.c.text_muted).wrap().w_full());
        }
        let mut header = row().key("header").w_full().padding(dm.padding).items_start().child(title);
        if let Some(button) = self.button.filter(|_| self.close_button) {
            let close_label = self.close_label
                .filter(|l| !l.trim().is_empty())
                .unwrap_or_else(|| rune::labels::label(rune::Label::Close));
            let dismiss = IconButton::new(k.glyph.close).variant(self.close_variant)
                .control_size(ControlSize::Regular).label(close_label).disabled(self.close_disabled)
                .build(k).key("close");
            let dismiss = if self.close_disabled { dismiss } else { button(dismiss) }
                .size(20.0, 20.0).mt(-2.0).mr(-2.0);
            header = header.child(dismiss);
        }
        if let Some(drag) = self.drag {
            header = drag(header, self.key.clone(), self.offset);
        }
        let body = col().key("body").w_full().shrink().min_h(0.0).children(self.body);
        let (panel, body) = if self.fit { (col(), body) } else { (col().h(368.0), body.grow(1.0)) };
        let panel = panel.description(self.description.unwrap_or_default());
        let mut panel = panel.key(format!("{}-dialog", self.key)).role("dialog").label(self.title.clone())
            .w_full().max_w(self.width).shrink().min_h(0.0).radius(dm.radius).fill(k.c.layer_01)
            .child(header)
            .child(body);
        if let Some(footer) = self.footer {
            let mut band = row().key("footer").w_full().padding(dm.padding).items_center().justify_end()
                .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_base).child(footer);
            if let Some(fill) = self.footer_fill {
                band = band.fill(fill).corners([0.0, 0.0, dm.radius, dm.radius]);
            }
            panel = panel.child(band);
        }
        let panel = k.elevate(panel.token_motion(k.motion.overlay), &k.elevation.overlay);
        let panel = if self.offset == [0.0; 2] { panel } else { panel.offset(self.offset[0], self.offset[1]) };
        let layer_key = format!("{}-layer", self.key);
        if !self.modal {
            let panel = match (self.escape, self.close_disabled) {
                (Some(escape), false) => escape(panel),
                _ => panel,
            };
            layer.push(col().key(layer_key).absolute(0.0, 0.0).w_full().h_full().padding(16.0).center().child(panel));
            return;
        }
        let panel = match (self.close, self.close_disabled) {
            (Some(close), false) => close(panel).modal_click_outside(self.outside),
            _ => panel.modal_trap(),
        };
        layer.push(el().key(scrim_key(&self.key)).absolute(0.0, 0.0).w_full().h_full()
            .fill(k.c.scrim).token_motion(k.motion.overlay).a11y_hidden());
        layer.push(col().key(layer_key).absolute(0.0, 0.0).w_full().h_full().padding(16.0).center().child(panel));
    }
}

#[cfg(test)]
#[path = "dialog_tests.rs"]
mod tests;
