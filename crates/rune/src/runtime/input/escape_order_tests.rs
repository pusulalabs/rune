//! Escape's order between open surfaces (`El::on_escape`), the open modal and the window's
//! `on_key`, with nothing focused, a control focused outside them and a field focused.
use super::*;
use crate::{Cx, El, Env, Key, KeyEvent, Mods, TextEdit, TextStyle, col, el, text_input};

#[derive(Default)]
struct Canvas {
    menu: bool,
    submenu: bool,
    modal: bool,
    trap: bool,
    in_modal: bool,
    field: TextEdit,
    heard: Vec<&'static str>,
}

/// A canvas window: a toolbar button and a field, a menu with a submenu over them, a modal
/// with a popover inside it, each closing itself on Escape and saying so.
fn view(s: &Canvas, _: &mut Cx<Canvas>) -> El {
    let mut page = col()
        .size(400.0, 300.0)
        .child(
            el().key("tool")
                .size(40.0, 20.0)
                .focusable(true)
                .role("button"),
        )
        .child(
            text_input(&s.field, TextStyle::new(14.0, 400.0))
                .single_line()
                .key("field")
                .size(160.0, 24.0)
                .on_edit(|s: &mut Canvas| &mut s.field),
        );
    if s.menu {
        page = page.child(col().key("menu").role("menu").size(80.0, 60.0).on_escape(
            |s: &mut Canvas, _: &mut Tx| {
                s.menu = false;
                s.heard.push("menu")
            },
        ));
    }
    if s.submenu {
        page = page.child(
            col()
                .key("submenu")
                .role("menu")
                .size(80.0, 60.0)
                .on_escape(|s: &mut Canvas, _: &mut Tx| {
                    s.submenu = false;
                    s.heard.push("submenu")
                }),
        );
    }
    if s.modal || s.trap {
        let mut dialog = col().key("dialog").size(200.0, 120.0);
        dialog = if s.trap {
            dialog.modal_trap()
        } else {
            dialog.modal(false, |s: &mut Canvas| {
                s.modal = false;
                s.heard.push("modal")
            })
        };
        if s.in_modal {
            dialog = dialog.child(
                col()
                    .key("in-modal")
                    .role("dialog")
                    .size(60.0, 40.0)
                    .on_escape(|s: &mut Canvas, _: &mut Tx| {
                        s.in_modal = false;
                        s.heard.push("in-modal")
                    }),
            );
        }
        page = page.child(dialog);
    }
    page
}

/// The window's `on_key` cancels the drawing's tool on Escape, as a canvas app's does.
fn runtime(canvas: Canvas) -> Runtime<Canvas> {
    let mut rt = Runtime::new(canvas, view, (400.0, 300.0), Env::new(true, 1.0));
    rt.on_key = Some(|s, ev, _| {
        if ev.key != Key::Escape {
            return false;
        }
        s.heard.push("window");
        true
    });
    rt.frame(0.0);
    rt
}

fn escape(rt: &mut Runtime<Canvas>, mods: Mods) -> Vec<&'static str> {
    rt.key(KeyEvent {
        key: Key::Escape,
        mods,
    });
    rt.frame(0.0);
    std::mem::take(&mut rt.state.heard)
}

fn escapes(rt: &mut Runtime<Canvas>, n: usize) -> Vec<&'static str> {
    (0..n).flat_map(|_| escape(rt, Mods::default())).collect()
}

#[test]
fn with_nothing_focused_escape_closes_the_topmost_surface_before_the_window_hears_it() {
    let mut rt = runtime(Canvas {
        menu: true,
        submenu: true,
        ..Canvas::default()
    });
    assert_eq!(rt.focused_key(), None);
    assert_eq!(
        escapes(&mut rt, 3),
        ["submenu", "menu", "window"],
        "topmost first, the window last"
    );
}

#[test]
fn an_open_modal_holds_focus_so_its_surfaces_and_itself_close_before_the_window() {
    let mut rt = runtime(Canvas {
        menu: true,
        modal: true,
        in_modal: true,
        ..Canvas::default()
    });
    rt.update(|_, tx| tx.blur());
    rt.frame(0.0);
    assert_eq!(
        rt.focused_key().as_deref(),
        Some("dialog"),
        "a modal takes focus back"
    );
    assert_eq!(
        escapes(&mut rt, 3),
        ["in-modal", "modal", "menu"],
        "the menu behind the modal waits for it"
    );
    assert_eq!(escapes(&mut rt, 1), ["window"]);
}

#[test]
fn a_modal_that_only_its_own_controls_close_keeps_escape_from_the_window() {
    let mut rt = runtime(Canvas {
        trap: true,
        ..Canvas::default()
    });
    assert_eq!(
        escapes(&mut rt, 1),
        Vec::<&str>::new(),
        "Escape goes no further than the modal"
    );
    assert!(rt.state.trap);
}

#[test]
fn escape_reaches_the_surfaces_before_the_window_wherever_focus_is() {
    for focus in ["tool", "field"] {
        let mut rt = runtime(Canvas {
            menu: true,
            submenu: true,
            ..Canvas::default()
        });
        rt.update(move |_, tx| tx.focus(focus, true));
        rt.frame(0.0);
        assert_eq!(rt.focused_key().as_deref(), Some(focus));
        assert_eq!(escapes(&mut rt, 2), ["submenu", "menu"], "focus on {focus}");
    }
}

#[test]
fn a_keymap_and_a_modified_escape_keep_their_order() {
    let mut rt = runtime(Canvas {
        menu: true,
        ..Canvas::default()
    });
    rt.hooks.on_key_capture = Some(|s, ev, _| {
        if ev.key != Key::Escape || !s.heard.is_empty() {
            return false;
        }
        s.heard.push("capture");
        true
    });
    assert_eq!(
        escapes(&mut rt, 1),
        ["capture"],
        "`on_key_capture` still has the first look"
    );
    rt.hooks.on_key_capture = None;
    assert_eq!(
        escape(
            &mut rt,
            Mods {
                shift: true,
                ..Mods::default()
            }
        ),
        ["window"],
        "Shift+Escape is the window's"
    );
    assert!(rt.state.menu);
}
