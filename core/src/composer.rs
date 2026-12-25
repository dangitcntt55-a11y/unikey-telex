//! The word being typed, for the text service. Nothing here depends on TSF.

use crate::learned::{Learner, Words};
use ukengine::{Engine, Output, Vocabulary};

#[derive(Clone, Default)]
pub struct Composer {
    engine: Engine,
    text: Vec<u16>,
    /// The character before the word, 0 if it is not known: in "100w" and "a[1]" the keys are
    /// no letters
    before: u8,
    /// It remembers the word before this one
    pub learner: Learner,
    /// Spelling check, see `Engine::key`. Not to be changed during a word.
    pub spell: bool,
}

impl Composer {
    pub fn new(spell: bool) -> Self {
        Composer { spell, ..Composer::default() }
    }

    /// Goes on with a word of the program. None if the key does not put a mark on it.
    pub fn resume(engine: Engine, word: &[u16], key: u8, spell: bool) -> Option<Composer> {
        let mut c = Composer { engine, text: word.to_vec(), ..Composer::new(spell) };
        let out = c.engine.key(key, spell, &mut ());
        c.apply(&out);
        (out.handled && out.backs > 0 && !c.engine.undone()).then_some(c)
    }

    pub fn reset(&mut self) {
        self.engine.reset();
        self.text.clear();
    }

    /// What is before the next word, 0 if it is not known.
    pub fn comes_after(&mut self, c: u8) {
        self.before = c;
    }

    /// Would `c` begin a word in one place, and be itself in another one?
    pub fn must_know_before(&self, c: u8) -> bool {
        !self.active() && self.before == 0 && b"wW[]{}".contains(&c)
    }

    /// See `Engine::leave_alone`.
    pub fn leave_alone(&mut self) {
        self.engine.leave_alone();
    }

    /// No marks yet.
    pub fn is_plain(&self) -> bool {
        self.text.iter().all(|&c| c < 0x80)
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
        let mut learner = self.learner;
        let taken = self.key_with(c, &mut learner.with(words));
        self.learner = learner;
        taken
    }

    pub fn key_with(&mut self, c: u8, words: &mut dyn Vocabulary) -> bool {
        let letter = c.is_ascii_alphabetic();
        if !self.active() {
            if !letter && !b"[]{}".contains(&c) {
                self.before = c;
                return false;
            }
            self.engine.reset();
            if self.before != 0 {
                self.engine.put_char(self.before);
            }
        }
        let out = self.engine.key(c, self.spell, words);
        let mut literal = !out.handled || out.resend;
        self.apply(&out);
        if !literal && !letter && self.text.last() == Some(&(c as u16)) {
            literal = true; // the key itself was among the characters to send
            self.text.pop();
        }
        if literal && letter {
            self.text.push(c as u16);
        }
        let taken = !literal || letter;
        if !taken {
            self.before = c;
        }
        taken
    }

    /// Returns false if there is no word.
    pub fn backspace(&mut self) -> bool {
        self.learner.backspace(false);
        if !self.active() {
            self.before = 0;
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
        let mut learner = self.learner;
        self.end_with(&mut learner.with(words));
        self.learner = learner;
    }

    pub fn end_with(&mut self, words: &mut dyn Vocabulary) {
        self.before = 0;
        if self.active() {
            let out = self.engine.end_word(self.spell, words);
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
