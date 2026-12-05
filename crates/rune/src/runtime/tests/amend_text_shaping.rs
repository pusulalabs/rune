//! An app shaping typed text from `on_input_change` with `TextEdit::amend_text`: one undo
//! history through the runtime's keys and input method, and the caret after what was typed.

use crate::{Cx, El, Env, Ime, Key, KeyEvent, Mods, Runtime, TextEdit, TextStyle, col, text_input};

struct Form {
    name: TextEdit,
    changes: Vec<String>,
}

fn view(s: &Form, _: &mut Cx<Form>) -> El {
    col().child(
        text_input(&s.name, TextStyle::new(14.0, 400.0))
            .single_line()
            .key("name")
            .w(200.0)
            .h(24.0)
            .on_edit(|s: &mut Form| &mut s.name)
            .on_input_change(|s: &mut Form, _| {
                s.changes.push(s.name.text.clone());
                let shaped = s.name.text.to_uppercase();
                s.name.amend_text(shaped);
            }),
    )
}

fn mount() -> Runtime<Form> {
    let mut rt = Runtime::new(
        Form {
            name: TextEdit::new(""),
            changes: Vec::new(),
        },
        view,
        (240.0, 60.0),
        Env::new(true, 1.0),
    );
    rt.frame(0.0);
    rt.update(|_, tx| tx.focus("name", true));
    rt.frame(0.0);
    rt
}

fn key(rt: &mut Runtime<Form>, key: Key) {
    let mods = Mods {
        cmd: matches!(key, Key::Command(_)),
        ..Mods::default()
    };
    rt.key(KeyEvent { key, mods });
    rt.frame(0.0);
}

#[test]
fn shaped_typing_keeps_its_undo_history_and_caret() {
    let mut rt = mount();
    key(&mut rt, Key::Text("a".into()));
    key(&mut rt, Key::Text("b".into()));
    assert_eq!(
        (rt.state.name.text.as_str(), rt.state.name.focus),
        ("AB", 2)
    );
    key(&mut rt, Key::Left);
    key(&mut rt, Key::Text("x".into()));
    assert_eq!(
        (rt.state.name.text.as_str(), rt.state.name.focus),
        ("AXB", 2),
        "the caret stays after the typed letter"
    );
    key(&mut rt, Key::Command('z'));
    assert_eq!(
        (rt.state.name.text.as_str(), rt.state.name.focus),
        ("AB", 1)
    );
    key(&mut rt, Key::Command('z'));
    assert_eq!(
        rt.state.name.text, "",
        "the first typing run, shaped, is the step before"
    );
    assert_eq!(
        rt.state.changes,
        ["a", "Ab", "AxB", "AB", ""],
        "undo hands the handler text it leaves as it is"
    );
}

#[test]
fn a_composition_reaches_the_shaping_only_when_it_commits() {
    let mut rt = mount();
    key(&mut rt, Key::Text("a".into()));
    rt.ime(Ime::Preedit("ü".into(), Some((2, 2)), Vec::new()));
    rt.frame(0.0);
    assert_eq!(rt.state.changes, ["a"], "a preedit changes no text");
    assert_eq!(rt.state.name.preedit().map(|p| p.0), Some("ü"));
    rt.ime(Ime::Commit("ü".into()));
    rt.frame(0.0);
    assert_eq!(rt.state.changes, ["a", "Aü"]);
    assert_eq!(
        (rt.state.name.text.as_str(), rt.state.name.focus),
        ("AÜ", 3)
    );
    assert!(!rt.state.name.is_composing());
    key(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.name.text, "");
}
