//! The word being typed, for the text service. Nothing here depends on TSF.

use crate::learned::{Learner, Words};
use ukengine::{Engine, Output};

#[derive(Clone, Default)]
pub struct Composer {
    engine: Engine,
    text: Vec<u16>,
    /// It remembers the word before this one
    pub learner: Learner,
    /// Spelling check, see `Engine::key`. Not to be changed during a word.
    pub spell: bool,
}

impl Composer {
    pub fn new(spell: bool) -> Self {
        Composer { spell, ..Composer::default() }
    }

    pub fn reset(&mut self) {
        self.engine.reset();
        self.text.clear();
    }

    pub fn active(&self) -> bool {
        !self.text.is_empty()
    }

    pub fn text(&self) -> &[u16] {
        &self.text
    }

    /// Returns true if the key belongs to the word: `text` is then the new word. Otherwise the
    /// word is finished: `text` is its final form, to be committed before the program receives
    /// the key.
    pub fn key(&mut self, c: u8, words: Option<&Words>) -> bool {
        let letter = c.is_ascii_alphabetic();
        if !self.active() && !letter && !b"[]{}".contains(&c) {
            return false;
        }
        let out = self.engine.key(c, self.spell, &mut self.learner.with(words));
        let mut literal = !out.handled || out.resend;
        self.apply(&out);
        if !literal && !letter && self.text.last() == Some(&(c as u16)) {
            literal = true; // the key itself was among the characters to send
            self.text.pop();
        }
        if literal && letter {
            self.text.push(c as u16);
        }
        !literal || letter
    }

    /// Returns false if there is no word.
    pub fn backspace(&mut self) -> bool {
        self.learner.backspace(false);
        if !self.active() {
            return false;
        }
        self.engine.backspace();
        self.text.pop();
        if self.text.is_empty() {
            self.reset();
        }
        true
    }

    /// Enter and Tab: restores a word that is not Vietnamese.
    pub fn end(&mut self, words: Option<&Words>) {
        if self.active() {
            let out = self.engine.end_word(self.spell, &mut self.learner.with(words));
            self.apply(&out);
        }
    }

    fn apply(&mut self, out: &Output) {
        if out.handled {
            self.text.truncate(self.text.len().saturating_sub(out.backs));
            self.text.extend_from_slice(&out.text);
        }
    }
}
