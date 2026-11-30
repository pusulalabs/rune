//! Which mouse press brought the window to the front ([`PressActivation`]), from the order of
//! the window's focus reports and presses, and the platform's word where it gives one.
//!
//! A press that reaches a window without focus is one that brings it forward (or would, under a
//! window manager that focuses on click). A press after the window took focus with no press
//! between may or may not be what focused it: X11 and Wayland report a click's focus before the
//! click, as they report focus given from the keyboard. Only the platform can settle that, and
//! the host passes its word with the press: Windows sees `WM_MOUSEACTIVATE` before every click
//! that activates a window, and AppKit asks `acceptsFirstMouse:` about one. Both activate the
//! window before its click arrives, so their word counts only for the first press after a focus
//! report.
use super::*;
use crate::input::activation::{self as stamp, PressActivation};
use crate::machine::Effects;

/// Where the window stands for its next press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::runtime) enum State {
    /// In front: it has taken a press since it took focus (or never reported focus, as a
    /// headless runtime doesn't).
    #[default]
    Settled,
    /// It reported losing focus and hasn't reported it back.
    Background,
    /// It took focus and has taken no press since.
    Focused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Event {
    /// The window took or lost focus; `pressing`: while a press it took is still held, which
    /// was classified already.
    Focus { focused: bool, pressing: bool },
    /// A mouse button-down that starts a gesture, and what the platform says of it: `Some(true)`
    /// that it brought the window forward, `Some(false)` that it didn't, `None` nothing.
    Press { platform: Option<bool> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::runtime) enum Effect {
    /// The press just stepped is this.
    Classified(PressActivation),
}

pub(in crate::runtime) fn step(state: &mut State, event: Event) -> Effects<Effect> {
    match event {
        Event::Focus { focused: false, .. } => {
            *state = State::Background;
            Effects::none()
        }
        Event::Focus {
            focused: true,
            pressing,
        } => {
            *state = if pressing {
                State::Settled
            } else {
                State::Focused
            };
            Effects::none()
        }
        Event::Press { platform } => {
            let press = match (*state, platform) {
                (State::Background, _) | (State::Focused, Some(true)) => {
                    PressActivation::Activating
                }
                (State::Focused, Some(false)) | (State::Settled, None | Some(false)) => {
                    PressActivation::Ordinary
                }
                (State::Focused, None) => PressActivation::Unknown,
                // Both platforms that say activate a window before its click, so a window that
                // took a press since its focus came and lost none can't be brought forward by
                // this one; where they disagree, neither is taken as fact.
                (State::Settled, Some(true)) => PressActivation::Unknown,
            };
            // Without focus, every press reaches the window in the background until it reports
            // focus; with it, the next press follows this one.
            if *state != State::Background {
                *state = State::Settled;
            }
            Effects::one(Effect::Classified(press))
        }
    }
}

/// The window's [`State`], the platform's word on the press the host is about to hand over, and
/// the classification of the gesture a held button belongs to.
#[derive(Debug, Default)]
pub(in crate::runtime) struct Activation {
    state: State,
    platform: Option<bool>,
    gesture: Option<PressActivation>,
}

impl RuntimeCore {
    /// What the platform says of the button-down the host hands over next (`Some(true)`: it
    /// brought the window forward; `Some(false)`: it didn't; `None`: nothing). The next
    /// button-down takes it, whether or not it starts a gesture.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn press_activation_hint(&mut self, platform: Option<bool>) {
        self.pointer.activation.platform = platform;
    }

    /// The window took or lost focus. Hosts report a window that opens without focus here, as
    /// it reports no blur.
    pub(crate) fn press_activation_focus(&mut self, focused: bool) {
        let pressing = self.pointer.any_button_down();
        let _ = step(
            &mut self.pointer.activation.state,
            Event::Focus { focused, pressing },
        );
    }

    /// A mouse button-down arrives: classifies it when it starts a gesture, and stamps what it
    /// queues with its gesture's classification until the returned scope drops.
    pub(in crate::runtime) fn press_activation_down(&mut self) -> stamp::Scope {
        let platform = self.pointer.activation.platform.take();
        if !self.pointer.any_button_down() && !self.pointer.captured() {
            let activation = &mut self.pointer.activation;
            activation.gesture = None;
            for effect in step(&mut activation.state, Event::Press { platform }) {
                match effect {
                    Effect::Classified(press) => activation.gesture = Some(press),
                }
            }
        }
        stamp::scope(self.pointer.activation.gesture)
    }

    /// A move or release arrives: what it queues belongs to the held gesture's press, if a
    /// button is held.
    pub(in crate::runtime) fn press_activation_held(&self) -> stamp::Scope {
        stamp::scope(
            self.pointer
                .activation
                .gesture
                .filter(|_| self.pointer.any_button_down()),
        )
    }
}

#[cfg(test)]
#[path = "activation_tests.rs"]
mod tests;
