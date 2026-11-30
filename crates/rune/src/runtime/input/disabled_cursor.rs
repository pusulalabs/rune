//! The not-allowed cursor over a disabled control.
//!
//! A disabled control usually has no press handler (rune-kit drops its handlers), so nothing
//! made it a hit target and the pointer took the shape of whatever lay under it, which reads
//! as a control that is broken rather than unavailable. A disabled control is a hit target of
//! its own instead, as a disabled `<button>` still is on a web page: it takes no press, but the
//! cursor, hover and the wheel stop at it as they stop at an enabled one.
use super::*;

/// Roles of the controls a pointer presses, toggles, picks from, drags or types into. A
/// disabled group, list or form around them isn't one of them, so its gaps keep their cursor.
const CONTROL_ROLES: [&str; 17] = [
    "button",
    "checkbox",
    "combobox",
    "gridcell",
    "link",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "option",
    "radio",
    "searchbox",
    "slider",
    "spinbutton",
    "switch",
    "tab",
    "textbox",
    "treeitem",
];

/// Whether `n` is a control: a role above, a primary press or drag handler, or a text field.
fn is_control(n: &Node) -> bool {
    CONTROL_ROLES.contains(&n.role) || n.has_primary_handler() || n.input.is_some()
}

/// Whether node `n` is a hit target for its cursor alone: a control marked disabled itself
/// ([`El::disabled`](crate::El::disabled), [`El::aria_disabled`](crate::El::aria_disabled))
/// that keeps the not-allowed cursor (no [`El::no_disabled_cursor`](crate::El::no_disabled_cursor)).
/// Only the node's own fields decide it, so a subtree whose paint is reused keeps its hits right.
pub(in crate::runtime) fn takes_disabled_hit(n: &Node) -> bool {
    n.a11y.disabled && !n.focus.no_disabled_cursor && is_control(n)
}

impl RuntimeCore {
    /// Whether the pointer over node `i` shows [`Cursor::NotAllowed`](crate::el::Cursor::NotAllowed):
    /// a control disabled itself or inside a disabled element, or a text box whose fields are all
    /// disabled, that hasn't opted out with [`El::no_disabled_cursor`](crate::El::no_disabled_cursor).
    pub(in crate::runtime) fn shows_disabled_cursor(&self, i: usize) -> bool {
        let n = &self.tree.nodes[i];
        !n.focus.no_disabled_cursor && is_control(n) && self.disabled_textbox(i)
    }
}
