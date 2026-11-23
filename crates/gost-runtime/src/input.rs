//! Live text state for editable fields.
//!
//! The retained tree says *what a field contains at describe time*; the user's
//! keystrokes happen between describes. Keeping only the app's copy made text
//! input structurally broken: the widget registered `on_input`, nothing called
//! it, and the caret had no home. So the runtime owns the editing state and the
//! declared value becomes a *seed*: a description that repeats the same seed
//! leaves the live state alone, a description that changes it is the app
//! setting text programmatically.
//!
//! Caret and selection positions are **char indices**, not byte offsets and not
//! cluster indices. Byte offsets would panic on multi-byte input; clusters need
//! the shaper (package A5), and until then this module says so rather than
//! pretending. Movement is therefore grapheme-unaware for combining sequences
//! and complex scripts, which is recorded in docs/RENDERING.md.

/// Editing state of one editable node.
#[derive(Clone, Debug, PartialEq)]
pub struct InputState {
    /// The text the user sees while typing (excludes preedit).
    pub text: String,
    /// Char index of the caret.
    pub caret: usize,
    /// Char index of the selection anchor; equal to `caret` when nothing is
    /// selected.
    pub anchor: usize,
    /// Composing text from an input method, shown until committed.
    pub preedit: String,
    /// The seed this state was last synced against.
    pub declared: String,
}

impl InputState {
    #[must_use]
    pub fn new(text: String) -> Self {
        let caret = text.chars().count();
        Self {
            text,
            caret,
            anchor: caret,
            preedit: String::new(),
            declared: String::new(),
        }
    }

    /// Re-adopts a value the app set programmatically; the caret goes to the
    /// end, which is what "put my email in the field" means to a user.
    pub fn set_declared(&mut self, text: String) {
        let caret = text.chars().count();
        self.text = text;
        self.caret = caret;
        self.anchor = caret;
        self.preedit.clear();
        self.declared = self.text.clone();
    }

    #[must_use]
    pub fn has_selection(&self) -> bool {
        self.caret != self.anchor
    }

    /// The selection as an ordered (start, end) char range.
    #[must_use]
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    fn clamp(&mut self) {
        let len = self.text.chars().count();
        self.caret = self.caret.min(len);
        self.anchor = self.anchor.min(len);
    }

    /// Deletes the selection and returns whether anything was removed.
    fn delete_selection(&mut self) -> bool {
        if !self.has_selection() {
            return false;
        }
        let (start, end) = self.selection();
        let kept: String = self
            .text
            .chars()
            .enumerate()
            .filter(|(index, _)| *index < start || *index >= end)
            .map(|(_, ch)| ch)
            .collect();
        self.text = kept;
        self.caret = start;
        self.anchor = start;
        true
    }

    /// Inserts committed text, replacing the selection first.
    pub fn insert(&mut self, inserted: &str) -> bool {
        if inserted.is_empty() {
            return false;
        }
        self.delete_selection();
        let prefix: String = self.text.chars().take(self.caret).collect();
        let suffix: String = self.text.chars().skip(self.caret).collect();
        self.text = format!("{prefix}{inserted}{suffix}");
        self.caret = prefix.chars().count() + inserted.chars().count();
        self.anchor = self.caret;
        self.clamp();
        true
    }

    /// Backspace deletes before the caret; Delete after it. With a selection
    /// both remove the selection instead.
    pub fn delete_backwards(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.caret == 0 {
            return false;
        }
        let head: String = self.text.chars().take(self.caret - 1).collect();
        let tail: String = self.text.chars().skip(self.caret).collect();
        self.text = format!("{head}{tail}");
        self.caret -= 1;
        self.anchor = self.caret;
        true
    }

    pub fn delete_forwards(&mut self) -> bool {
        if self.delete_selection() {
            return true;
        }
        let len = self.text.chars().count();
        if self.caret >= len {
            return false;
        }
        let head: String = self.text.chars().take(self.caret).collect();
        let tail: String = self.text.chars().skip(self.caret + 1).collect();
        self.text = format!("{head}{tail}");
        self.anchor = self.caret;
        true
    }

    /// Moves the caret; `extend` grows the selection instead of resetting it.
    pub fn move_caret(&mut self, to: CaretMotion, extend: bool) -> bool {
        let len = self.text.chars().count();
        let target = match to {
            CaretMotion::Left => self.caret.saturating_sub(1),
            CaretMotion::Right => (self.caret + 1).min(len),
            CaretMotion::Home => 0,
            CaretMotion::End => len,
            CaretMotion::WordLeft => prev_word_boundary(&self.text, self.caret),
            CaretMotion::WordRight => next_word_boundary(&self.text, self.caret, len),
        };
        if target == self.caret {
            return false;
        }
        self.caret = target;
        if !extend {
            self.anchor = target;
        }
        true
    }

    pub fn select_all(&mut self) -> bool {
        let len = self.text.chars().count();
        if self.caret == 0 && self.anchor == len && len > 0 {
            return false;
        }
        self.caret = 0;
        self.anchor = len;
        true
    }

    /// Text including the in-flight IME composition, i.e. what must be laid
    /// out and painted.
    #[must_use]
    pub fn displayed(&self) -> String {
        if self.preedit.is_empty() {
            return self.text.clone();
        }
        let prefix: String = self.text.chars().take(self.caret).collect();
        let suffix: String = self.text.chars().skip(self.caret).collect();
        format!("{prefix}{}{suffix}", self.preedit)
    }

    /// Char index where the caret sits inside `displayed()`, so the painted
    /// caret does not jump when composition text appears.
    #[must_use]
    pub fn displayed_caret(&self) -> usize {
        self.caret + self.preedit.chars().count()
    }

    /// Replaces or clears the composition text.
    pub fn set_preedit(&mut self, preedit: &str) -> bool {
        if self.preedit == preedit {
            return false;
        }
        self.preedit = preedit.to_string();
        true
    }

    /// Commits composition text into the value at the caret.
    pub fn commit_preedit(&mut self) -> bool {
        if self.preedit.is_empty() {
            return false;
        }
        let committed = std::mem::take(&mut self.preedit);
        self.insert(&committed)
    }

    /// The part of the value before the caret — what the painted caret's x
    /// position is measured from.
    #[must_use]
    pub fn prefix(&self) -> String {
        self.text.chars().take(self.caret).collect()
    }

    /// Whether this state currently matches the tree's declared value.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.text == self.declared && self.preedit.is_empty()
    }
}

/// Caret motions the runtime understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaretMotion {
    Left,
    Right,
    Home,
    End,
    WordLeft,
    WordRight,
}

fn prev_word_boundary(text: &str, from: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut index = from.min(chars.len());
    // Skip whitespace, then skip the word.
    while index > 0 && chars[index - 1].is_whitespace() {
        index -= 1;
    }
    while index > 0 && !chars[index - 1].is_whitespace() {
        index -= 1;
    }
    index
}

fn next_word_boundary(text: &str, from: usize, len: usize) -> usize {
    let chars: Vec<char> = text.chars().collect();
    let mut index = from.min(len);
    while index < len && chars[index].is_whitespace() {
        index += 1;
    }
    while index < len && !chars[index].is_whitespace() {
        index += 1;
    }
    index
}
