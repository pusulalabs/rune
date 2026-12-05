use super::*;

fn typed(e: &mut TextEdit, s: &str) {
    e.key(
        &KeyEvent {
            key: Key::Text(s.into()),
            mods: Mods::default(),
        },
        None,
    );
}

/// Types `s` and upper-cases the field, as an app's change handler would.
fn typed_upper(e: &mut TextEdit, s: &str) {
    typed(e, s);
    let shaped = e.text.to_uppercase();
    e.amend_text(shaped);
}

#[test]
fn shaping_every_keystroke_keeps_the_fields_undo_steps() {
    // A plain field undoes a typing run in one step, shaped or not.
    let mut e = TextEdit::new("");
    for s in ["a", "b"] {
        typed_upper(&mut e, s);
    }
    assert_eq!((e.text.as_str(), e.anchor, e.focus), ("AB", 2, 2));
    e.key(
        &KeyEvent {
            key: Key::Left,
            mods: Mods::default(),
        },
        None,
    );
    e.key(
        &KeyEvent {
            key: Key::Right,
            mods: Mods::default(),
        },
        None,
    );
    typed_upper(&mut e, "c");
    e.undo();
    assert_eq!(
        (e.text.as_str(), e.focus),
        ("AB", 2),
        "a caret move ended the first run"
    );
    e.undo();
    assert_eq!(e.text, "");
    e.redo();
    e.redo();
    assert_eq!(
        (e.text.as_str(), e.focus),
        ("ABC", 3),
        "redo gives the shaped text back"
    );

    // A rich field keeps the first character typed into it as a step of its own.
    let mut rich = TextEdit::new("").rich();
    for s in ["a", "b"] {
        typed_upper(&mut rich, s);
    }
    rich.undo();
    assert_eq!((rich.text.as_str(), rich.focus), ("A", 1));
    rich.undo();
    assert_eq!(rich.text, "");
}

#[test]
fn a_keystroke_inside_the_text_keeps_the_caret_after_it() {
    let mut e = TextEdit::new("AC");
    e.set_caret(1);
    typed_upper(&mut e, "b");
    assert_eq!((e.text.as_str(), e.focus), ("ABC", 2));
    // A shaping that changes a character's length keeps the caret after the same character.
    let mut t = TextEdit::new("");
    typed(&mut t, "i");
    t.amend_text("İ");
    assert_eq!((t.text.as_str(), t.focus), ("İ", 2));
}

#[test]
fn a_filter_that_drops_the_keystroke_leaves_no_step_and_the_caret_where_it_was() {
    let mut e = TextEdit::new("");
    e.paste("12");
    e.set_caret(1);
    typed(&mut e, "x");
    let digits: String = e.text.chars().filter(char::is_ascii_digit).collect();
    e.amend_text(digits);
    assert_eq!((e.text.as_str(), e.focus), ("12", 1));
    assert_eq!(e.history_len(), (1, 0), "only the paste is a step");
    typed(&mut e, "3");
    assert_eq!(e.text, "132");
    e.undo();
    assert_eq!((e.text.as_str(), e.focus), ("12", 1));
    e.undo();
    assert_eq!(e.text, "");
}

#[test]
fn an_amend_with_no_edit_to_join_is_its_own_step() {
    let mut e = TextEdit::new("");
    e.paste("a");
    typed(&mut e, "b");
    e.undo();
    assert_eq!(e.text, "a");
    e.amend_text("A");
    assert_eq!(
        e.history_len(),
        (2, 0),
        "the amend is a step and drops the redo branch"
    );
    e.undo();
    assert_eq!(e.text, "a");

    let mut fresh = TextEdit::new("x");
    fresh.amend_text("X");
    fresh.undo();
    assert_eq!(
        fresh.text, "x",
        "the app's own text, amended, undoes to itself"
    );
}

#[test]
fn a_composition_is_shaped_only_once_it_commits() {
    let mut e = TextEdit::new("");
    typed_upper(&mut e, "a");
    e.ime(&Ime::Preedit("ü".into(), None, Vec::new()));
    let shaped = e.text.to_uppercase();
    e.amend_text(shaped);
    assert_eq!(
        e.preedit().map(|p| p.0),
        Some("ü"),
        "the preedit isn't text yet, so shaping leaves it"
    );
    e.amend_text("Ä");
    assert!(e.is_composing(), "an amend keeps the composition going");
    assert_eq!(e.focus, 2, "at the caret, after the amended text");
    e.ime(&Ime::Commit("ü".into()));
    assert_eq!(e.text, "Äü");
    let shaped = e.text.to_uppercase();
    e.amend_text(shaped);
    assert_eq!((e.text.as_str(), e.focus), ("ÄÜ", 4));
    e.undo();
    assert_eq!(
        e.text, "",
        "the commit joined the typing run, its shaping with it"
    );
    e.redo();
    assert_eq!(e.text, "ÄÜ");
}

#[test]
fn marks_and_secure_fields_follow_the_amend() {
    let mut e = TextEdit::new("ab cd").rich();
    e.set_marks(vec![MarkRange {
        start: 3,
        end: 5,
        mark: Mark::Bold,
    }]);
    e.set_caret(0);
    typed(&mut e, "x");
    e.amend_text("XXab cd");
    assert_eq!(
        e.marks(),
        [MarkRange {
            start: 5,
            end: 7,
            mark: Mark::Bold
        }]
    );

    let mut pin = TextEdit::new("").secure();
    typed(&mut pin, "1");
    typed(&mut pin, "a");
    pin.amend_text("1");
    assert_eq!((pin.text.as_str(), pin.focus), ("1", 1));
    assert_eq!(pin.history_len(), (0, 0), "a secure field records nothing");
}

#[test]
fn every_caret_keeps_its_place_through_an_amend_and_its_undo() {
    // Two carets type at once, and the app's shaping inserts before both of them.
    let mut e = TextEdit::new("ab cd");
    e.set_carets(Caret::caret(2), [Caret::caret(5)]);
    typed(&mut e, "!");
    assert_eq!(e.text, "ab! cd!");
    e.amend_text("#ab! cd!");
    assert_eq!(
        e.carets(),
        [Caret::caret(4), Caret::caret(8)],
        "each caret moves by what went in before it"
    );
    e.undo();
    assert_eq!(e.text, "ab cd");
    assert_eq!(
        e.carets(),
        [Caret::caret(2), Caret::caret(5)],
        "one undo puts both back"
    );
}

#[test]
fn undo_moves_concealed_text_by_each_edit_an_amend_joined() {
    // Two carets type on either side of a concealed range and the app reshapes one keystroke:
    // the joined step's undo and redo move the range by the edits, not by one span over it.
    let mut e = TextEdit::new("xZy").with_concealed([1..2]);
    e.set_carets(Caret::caret(0), [Caret::caret(3)]);
    typed(&mut e, "-");
    assert_eq!((e.text.as_str(), e.concealed()), ("-xZy-", &[2..3][..]));
    e.amend_text("-xZy_");
    assert_eq!(
        e.history_len(),
        (1, 0),
        "the amend joined the keystroke's step"
    );
    e.undo();
    assert_eq!((e.text.as_str(), e.concealed()), ("xZy", &[1..2][..]));
    e.redo();
    assert_eq!((e.text.as_str(), e.concealed()), ("-xZy_", &[2..3][..]));
}
