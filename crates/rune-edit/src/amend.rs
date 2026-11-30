//! Shaping what the user typed: an app that upper-cases a field, limits its length or keeps only
//! digits replaces the text the edit left, as part of that edit, keeping the undo history and
//! the caret.

use super::*;

impl TextEdit {
    /// Replaces the text with `text` as part of the edit just made, for an app that shapes typed
    /// text (upper case, a length limit, digits only) from the field's `on_input_change`. The
    /// newest undo step ends at `text`, so one undo takes back the keystroke and its shaping
    /// together and typing runs still join; an amend that takes the edit back entirely (a
    /// keystroke refused at a length limit) leaves no step. The selection, every extra caret and
    /// the inline marks keep their place: before the replaced bytes they stay, after them they
    /// move by the change in length, and inside them they keep their count of characters from
    /// its start.
    ///
    /// When the newest step isn't the edit that led here (nothing was recorded, or an undo just
    /// ran), the amend is an undo step of its own. A composition in progress stays: the input
    /// method's preedit is not in `text` until it commits, so shaping never sees it. Unlike
    /// [`Self::replace_text`], the history, the composition and the pristine state stay.
    ///
    /// ```
    /// # use rune_edit::{Key, KeyEvent, Mods, TextEdit};
    /// let mut name = TextEdit::new("");
    /// for typed in ["a", "b"] {
    ///     name.key(&KeyEvent { key: Key::Text(typed.into()), mods: Mods::default() }, None);
    ///     let shaped = name.text.to_uppercase();
    ///     name.amend_text(shaped);
    /// }
    /// assert_eq!((name.text.as_str(), name.focus), ("AB", 2));
    /// // One typing run, one step, as the same typing unshaped.
    /// name.undo();
    /// assert_eq!(name.text, "");
    /// name.redo();
    /// assert_eq!(name.text, "AB");
    /// ```
    pub fn amend_text(&mut self, text: impl Into<String>) {
        let text = text.into();
        if text == self.text {
            return;
        }
        self.sync_invariants();
        let before = self.snapshot();
        let span = history::diff(&self.text, &text);
        let place = |p: usize| moved(&self.text, &text, span, p);
        let (anchor, focus) = (place(self.anchor), place(self.focus));
        let mut secondary = std::mem::take(&mut self.secondary);
        for caret in &mut secondary {
            (caret.anchor, caret.focus) = (place(caret.anchor), place(caret.focus));
        }
        let mut marks = std::mem::take(&mut self.marks);
        for m in &mut marks {
            (m.start, m.end) = (place(m.start), place(m.end));
        }
        marks.retain(|m| m.start < m.end);
        wipe(&mut self.text);
        self.text = text;
        (self.anchor, self.focus, self.secondary, self.marks) = (anchor, focus, secondary, marks);
        self.sync_invariants();
        if let Some(before) = before
            && !self.fold_into_newest(&before)
        {
            self.record_change(Some(before), EditKind::Other);
        }
    }
}

/// Where byte `p` of `old` lands in `new`, given the span `(at, removed, inserted)` where they
/// differ: unmoved before it, shifted by the change in length after it, and inside it at the
/// same count of characters from its start (or its end, when `new`'s span is shorter).
fn moved(old: &str, new: &str, (at, removed, inserted): (usize, usize, usize), p: usize) -> usize {
    if p <= at {
        p
    } else if p >= at + removed {
        p - removed + inserted
    } else {
        let chars = old[at..p].chars().count();
        at + new[at..at + inserted]
            .char_indices()
            .nth(chars)
            .map_or(inserted, |(i, _)| i)
    }
}

#[cfg(test)]
#[path = "amend_tests.rs"]
mod tests;
