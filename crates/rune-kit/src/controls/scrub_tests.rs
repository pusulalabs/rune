use rune::accesskit::Role;
use rune::{Cursor, Cx, Env, Key, KeyEvent, Mods, Runtime, TextStyle, col, text_input};

use super::*;

struct Form {
    height: ScrubState,
    other: TextEdit,
    changes: Vec<(f64, bool)>,
}

fn view(s: &Form, _: &mut Cx<Form>) -> El {
    let field = text_input(s.height.edit(), TextStyle::new(13.0, 400.0)).single_line().key("height").w_full().h(24.0);
    col()
        .padding(20.0)
        .gap(10.0)
        .child(
            Scrub::new(&s.height, 0.5)
                .range(0.0..=10.0)
                .format(|v| format!("{v:.1}").replace('.', ","))
                .parse(|t| t.trim().replace(',', ".").parse().ok())
                .on_edit(|s: &mut Form| &mut s.height)
                .on_change(|s: &mut Form, v, done| s.changes.push((v, done)))
                .build(field)
                .w(120.0),
        )
        .child(
            text_input(&s.other, TextStyle::new(13.0, 400.0))
                .single_line()
                .key("other")
                .w(120.0)
                .h(24.0)
                .on_edit(|s: &mut Form| &mut s.other),
        )
}

fn mount() -> Runtime<Form> {
    let form = Form { height: ScrubState::new("2,0"), other: TextEdit::new(""), changes: Vec::new() };
    let mut rt = Runtime::new(form, view, (300.0, 140.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn has(rt: &Runtime<Form>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key))
}

#[test]
fn a_drag_scrubs_from_the_pressed_number_in_steps_and_ends_once() {
    let mut rt = mount();
    let (x, y) = rt.find("scrub").expect("the scrub cover over an unfocused field");
    rt.pointer_move(x, y);
    rt.frame(0.0);
    assert_eq!(rt.cursor(), Cursor::ResizeEw, "a resize cursor over the field");
    rt.pointer_down(x, y);
    rt.pointer_move(x + 3.0, y);
    rt.frame(0.0);
    assert!(rt.state.changes.is_empty(), "travel inside the click slop doesn't scrub");
    rt.pointer_move(x + 10.0, y + 6.0);
    rt.frame(0.0);
    assert_eq!(rt.state.height.edit().text, "7,0", "2 + 10 pt × 0.5, written by the app's formatter");
    rt.pointer_move(x - 1.0, y);
    rt.frame(0.0);
    rt.pointer_move(x + 40.0, y);
    rt.frame(0.0);
    assert_eq!(rt.state.height.edit().text, "10,0", "held to the range");
    rt.pointer_up(x + 40.0, y);
    rt.frame(0.0);
    assert_eq!(rt.state.changes, [(7.0, false), (1.5, false), (10.0, false), (10.0, true)]);
    assert!(!rt.state.height.edit().focused, "a scrub leaves the field unfocused");
    assert!(!rt.state.height.is_pressed());
}

#[test]
fn a_click_edits_the_text_and_escape_puts_a_scrub_back() {
    let mut rt = mount();
    let (x, y) = rt.find("scrub").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 2.0, y);
    rt.pointer_up(x + 2.0, y);
    rt.frame(0.0);
    let edit = rt.state.height.edit();
    assert!(edit.focused, "a click puts the field into text editing");
    assert_eq!((edit.anchor, edit.focus), (0, 3), "with its text selected");
    assert!(!has(&rt, "scrub"), "a focused field drags to select, as any field");
    rt.key(KeyEvent { key: Key::Text("4".into()), mods: Mods::default() });
    rt.frame(0.0);
    assert_eq!(rt.state.height.edit().text, "4", "typing replaces the selection");
    assert!(rt.state.changes.is_empty(), "typed text is the app's to apply");

    // Tab moves on; the scrub cover is back, and Escape mid-drag restores the pressed number.
    rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
    rt.frame(0.0);
    assert!(rt.state.other.focused);
    let (x, y) = rt.find("scrub").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_move(x + 8.0, y);
    rt.frame(0.0);
    assert_eq!(rt.state.height.edit().text, "8,0");
    rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
    rt.frame(0.0);
    assert_eq!(rt.state.height.edit().text, "4,0");
    assert_eq!(rt.state.changes, [(8.0, false), (4.0, true)]);
}

#[test]
fn the_field_stays_a_tab_stop_and_a_spin_button() {
    let mut rt = mount();
    rt.key(KeyEvent { key: Key::Tab, mods: Mods::default() });
    rt.frame(0.0);
    assert!(rt.state.height.edit().focused, "Tab reaches the field, not the cover");
    let tree = rt.accessibility_tree();
    let spins: Vec<_> = tree.nodes.iter().filter(|(_, n)| n.role() == Role::SpinButton).collect();
    assert_eq!(spins.len(), 1);
    let spin = &spins[0].1;
    assert_eq!(
        (spin.numeric_value(), spin.min_numeric_value(), spin.max_numeric_value()),
        (Some(2.0), Some(0.0), Some(10.0))
    );
}
