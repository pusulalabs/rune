//! Where the mouse button message being handled says the button went down or up. winit drops
//! the point a button message carries and reports only that the button changed, so the press
//! lands wherever the last move left the pointer. Input that isn't the real mouse (window
//! messages posted by an automation driver) has no real cursor over the window: Windows' leave
//! tracking ends the pointer between the move and the press, and the system cursor is
//! elsewhere, or unreadable on a desktop no one sees. The message's own point is the truth.
//!
//! The same subclass says whether a button-down is the click that activated the window
//! (`Tx::press_activation`): Windows sends `WM_MOUSEACTIVATE` to an inactive window before the
//! button message of the click that activates it, and to no active one.

#![allow(unsafe_code)]

use std::cell::Cell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HTCLIENT, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEWHEEL,
    WM_NCDESTROY, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN, WM_XBUTTONDBLCLK, WM_XBUTTONDOWN,
};

const SUBCLASS: usize = 0x5255_4e50;

thread_local! {
    /// The window and client point of the button message this thread is handling.
    static CURRENT: Cell<Option<(usize, i32, i32)>> = const { Cell::new(None) };
    /// The click `WM_MOUSEACTIVATE` announced in a window's client area: the window and the
    /// button message that follows it, until the next button message arrives.
    static ANNOUNCED: Cell<Option<(usize, u32)>> = const { Cell::new(None) };
    /// The window of the button-down message this thread is handling, and whether
    /// `WM_MOUSEACTIVATE` announced it.
    static DOWN: Cell<Option<(usize, bool)>> = const { Cell::new(None) };
}

/// Records the point of each button message `window` receives while its handlers run.
pub(crate) fn install(window: &winit::window::Window) {
    let Some(hwnd) = super::hwnd(window) else { return };
    // SAFETY: the subclass reads no data, and goes at WM_NCDESTROY.
    unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS, 0); }
}

/// The client point, in physical pixels, of the button message `window` is handling now.
pub(crate) fn current(window: &winit::window::Window) -> Option<(i32, i32)> {
    let hwnd = super::hwnd(window)? as usize;
    CURRENT.get().filter(|c| c.0 == hwnd).map(|c| (c.1, c.2))
}

/// Whether the button-down message `window` is handling now is the click that activated it:
/// `None` while it handles none, as when winit hands the press over later than its message.
pub(crate) fn activating(window: &winit::window::Window) -> Option<bool> {
    let hwnd = super::hwnd(window)? as usize;
    DOWN.get().filter(|down| down.0 == hwnd).map(|down| down.1)
}

fn button_down_message(message: u32) -> bool {
    matches!(message, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_RBUTTONDBLCLK
        | WM_MBUTTONDOWN | WM_MBUTTONDBLCLK | WM_XBUTTONDOWN | WM_XBUTTONDBLCLK)
}

fn button_message(message: u32) -> bool {
    (WM_LBUTTONDOWN..=WM_XBUTTONDBLCLK).contains(&message) && message != WM_MOUSEWHEEL
}

unsafe extern "system" fn subclass(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
    if message == WM_MOUSEACTIVATE {
        // The low word is the hit test, the high word the button message to come; a click on the
        // frame brings no client button message.
        let (hit, follows) = (lparam as u32 & 0xffff, (lparam as u32) >> 16);
        ANNOUNCED.set((hit == HTCLIENT).then_some((hwnd as usize, follows)));
    }
    if button_message(message) {
        let (x, y) = (i32::from(lparam as u16 as i16), i32::from((lparam >> 16) as u16 as i16));
        let outer = CURRENT.replace(Some((hwnd as usize, x, y)));
        // The announced click's button message comes next; any button message ends the wait, so
        // an announcement whose click never came matches no later one.
        let announced = ANNOUNCED.take() == Some((hwnd as usize, message));
        let outer_down = button_down_message(message).then(|| DOWN.replace(Some((hwnd as usize, announced))));
        // SAFETY: forwards to the next window procedure.
        let result = unsafe { DefSubclassProc(hwnd, message, wparam, lparam) };
        CURRENT.set(outer);
        if let Some(outer_down) = outer_down { DOWN.set(outer_down); }
        return result;
    }
    if message == WM_NCDESTROY {
        // SAFETY: removes this subclass from the window it's on.
        unsafe { RemoveWindowSubclass(hwnd, Some(subclass), SUBCLASS); }
    }
    // SAFETY: forwards to the next window procedure.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

#[cfg(test)]
#[path = "press_point_tests.rs"]
mod tests;