//! Whether a mouse press is the one that brought its window to the front
//! ([`Tx::press_activation`](crate::Tx::press_activation)). The runtime classifies each press that
//! starts a gesture (`runtime/input/activation.rs`) and stamps the actions that gesture queues
//! with it, as `input::time` stamps them with their arrival, so each handler sees its own press's.

use std::cell::Cell;

/// Whether a mouse press is the one that brought its window to the front, so a canvas can
/// let the click that only meant to focus the window place nothing
/// ([`Tx::press_activation`](crate::Tx::press_activation)). Each variant is what the platform or
/// the order of the window's own events shows, never a guess from timing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PressActivation {
    /// The window was already in front: it had focus before the press and either took a press
    /// since it took focus, or the platform says this press didn't bring it forward (Windows).
    Ordinary,
    /// The press brought the window forward: it reached the window while the window didn't
    /// have focus, as X11 can deliver a click before the window manager focuses the window; or
    /// the window had just taken focus and the platform says this press gave it (Windows'
    /// `WM_MOUSEACTIVATE`, macOS's `acceptsFirstMouse:`).
    Activating,
    /// The window took focus just before the press with no press between, and the platform
    /// doesn't say whether this press is what focused it. X11 and Wayland report the focus a
    /// click gives before the click itself, as they report focus given from the keyboard, and
    /// macOS lands here when the press isn't AppKit's first mouse (the app was activated some
    /// other way, or a view of the app's own took the click). Also a press the platform says
    /// brought the window forward though the window kept its focus and took a press since.
    Unknown,
}

thread_local! {
    static CURRENT: Cell<Option<PressActivation>> = const { Cell::new(None) };
}

/// The press whose input is being queued or whose handlers are running on this thread, if any.
pub(crate) fn current() -> Option<PressActivation> {
    CURRENT.with(Cell::get)
}

/// Holds a press's classification until dropped, then restores the one before it.
#[must_use]
pub(crate) struct Scope(Option<PressActivation>);

/// Queue and run with `press` as the press the input belongs to (`None` for input no mouse
/// press caused).
pub(crate) fn scope(press: Option<PressActivation>) -> Scope {
    Scope(CURRENT.with(|c| c.replace(press)))
}

impl Drop for Scope {
    fn drop(&mut self) {
        CURRENT.with(|c| c.set(self.0));
    }
}

/// What the platform says of the mouse-down the window is handling now: whether it is the
/// click that brought the window forward. Windows always says (`WM_MOUSEACTIVATE`, through
/// `platform::win32::press_point`), unless winit hands the press over after its message; macOS
/// says so for AppKit's first mouse (`acceptsFirstMouse:`, through the vendored winit) and
/// nothing otherwise; X11 and Wayland say nothing.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn platform_says(window: &winit::window::Window) -> Option<bool> {
    #[cfg(target_os = "windows")]
    {
        crate::platform::win32::press_point::activating(window)
    }
    #[cfg(target_os = "macos")]
    {
        let _ = window;
        winit::platform::macos::current_event_is_first_mouse().then_some(true)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = window;
        None
    }
}
