//! English words that the user wants, although they are Vietnamese ones too: "test" is "tét".
//!
//! Nobody can guess, so the user teaches them, by typing as always: "tesst" gives "test". After
//! three times "test" is enough. If "tét" is used in between it takes longer, and for a word
//! like "cả" (car) it never happens.
//!
//! The words are in the shared memory of link.rs, because both the hook and the text service
//! inside the other programs type. UniKeyGame keeps those that are learned in a file. Nothing
//! else that is typed is ever written there.

use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
pub use ukengine::{pack, unpack};
use ukengine::Vocabulary;

const SLOTS: usize = 256;
/// The others are left for new words.
pub const MAX_LEARNED: usize = 200;

/// A slot is a packed word, see `ukengine::pack`, with its score above. 0: free.
const WORD: u64 = (1 << 60) - 1;
const CORRECTED: i32 = 2;
const KEPT: i32 = -1;
const ENOUGH: i32 = 6;
const LEARNED: u64 = 15;
/// The user wanted the Vietnamese word after all: a few corrections bring the other back.
const DOUBTFUL: u64 = 4;

pub struct Words([AtomicU64; SLOTS]);

impl Default for Words {
    fn default() -> Self {
        Words(std::array::from_fn(|_| AtomicU64::new(0)))
    }
}

impl Words {
    fn find(&self, word: u64) -> Option<(&AtomicU64, u64)> {
        self.0.iter().map(|s| (s, s.load(SeqCst))).find(|s| s.1 & WORD == word)
    }

    pub fn is_learned(&self, word: u64) -> bool {
        self.find(word).is_some_and(|s| s.1 >> 60 == LEARNED)
    }

    /// Several programs may write: if the slot has just been changed, this time is not counted.
    fn count(&self, word: u64, by: i32) {
        let (slot, old) = match self.find(word) {
            Some(found) => found,
            None if by < 0 => return,
            None => {
                // never a learned one, see MAX_LEARNED
                let all = self.0.iter().map(|s| (s, s.load(SeqCst)));
                let Some(worst) = all.min_by_key(|s| s.1 >> 60) else { return };
                worst
            }
        };
        let score = if old & WORD == word { old >> 60 } else { 0 };
        let new = match score as i32 + by {
            n if n >= ENOUGH && self.learned().len() < MAX_LEARNED => LEARNED << 60 | word,
            n if n >= ENOUGH => old, // it is learned already, or there are too many
            n if n > 0 => (n as u64) << 60 | word,
            _ => 0,
        };
        let _ = slot.compare_exchange(old, new, SeqCst, SeqCst);
    }

    fn doubt(&self, word: u64) {
        if let Some((slot, old)) = self.find(word) {
            let _ = slot.compare_exchange(old, DOUBTFUL << 60 | word, SeqCst, SeqCst);
        }
    }

    /// Sorted.
    pub fn learned(&self) -> Vec<u64> {
        let all = self.0.iter().map(|s| s.load(SeqCst));
        let mut found: Vec<u64> = all.filter(|s| s >> 60 == LEARNED).map(|s| s & WORD).collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// From the file: these words, and no others.
    pub fn replace(&self, words: &[u64]) {
        for (i, slot) in self.0.iter().enumerate() {
            slot.store(words.get(i).filter(|_| i < MAX_LEARNED).map_or(0, |w| LEARNED << 60 | w), SeqCst);
        }
    }
}

//------------------------------------------------------------------------------
/// What happened to the last word that has a Vietnamese and an English form.
#[derive(Clone, Copy, Default)]
pub struct Learner {
    /// 0: none
    last: u64,
    /// It was shown in English
    english: bool,
    /// Characters deleted since then
    deleted: usize,
}

impl Learner {
    /// A key that the program receives, or that the engine takes back.
    pub fn backspace(&mut self, whole_word: bool) {
        self.deleted += if whole_word { usize::MAX / 2 } else { 1 };
        self.deleted = self.deleted.min(1000);
    }

    /// The user goes on typing. If nothing was deleted the last word was the right one.
    pub fn letter(&mut self, words: Option<&Words>) {
        if self.deleted == 0 {
            if let (Some(w), true) = (words, self.last != 0) {
                w.count(self.last, KEPT);
            }
            self.last = 0;
        }
    }

    pub fn with<'a>(&'a mut self, words: Option<&'a Words>) -> Teacher<'a> {
        Teacher { learner: self, words }
    }
}

/// For the engine, without learning anything.
pub struct Known<'a>(pub Option<&'a Words>);

impl Vocabulary for Known<'_> {
    fn is_english(&mut self, keys: u64) -> bool {
        self.0.is_some_and(|w| w.is_learned(keys))
    }
    fn corrected(&mut self, _: u64) {}
}

/// For the engine.
pub struct Teacher<'a> {
    learner: &'a mut Learner,
    words: Option<&'a Words>,
}

impl Vocabulary for Teacher<'_> {
    fn is_english(&mut self, keys: u64) -> bool {
        let Some(words) = self.words else { return false };
        let old = std::mem::take(self.learner);
        if old.english && old.last == keys && old.deleted >= ukengine::unpack(keys).len() {
            words.doubt(keys); // deleted, and typed in the same way again
        }
        *self.learner = Learner { last: keys, english: words.is_learned(keys), deleted: 0 };
        self.learner.english
    }

    fn corrected(&mut self, keys: u64) {
        let old = std::mem::take(self.learner);
        // If only the end of a word was deleted, the text service sees "est" instead of "test"
        let whole = old.last == 0 || old.last == keys || old.deleted == 0 || old.deleted >= ukengine::unpack(old.last).len();
        if let (Some(words), true) = (self.words, whole) {
            words.count(keys, CORRECTED);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composer::Composer;

    /// Types in an imaginary program with the text service. < is Backspace.
    fn typed(c: &mut Composer, words: &Words, keys: &str) -> String {
        let mut text = String::new();
        for k in keys.bytes() {
            if k == b'<' {
                if !c.backspace() {
                    text.pop();
                }
                continue;
            }
            if k.is_ascii_alphabetic() {
                c.learner.letter(Some(words));
            }
            if !c.key(k, Some(words)) {
                text += &String::from_utf16_lossy(c.text());
                text.push(k as char);
                c.reset();
            }
        }
        text
    }

    fn list(w: &Words) -> Vec<String> {
        w.learned().into_iter().map(ukengine::unpack).collect()
    }

    #[test]
    fn a_word_is_learned_after_three_corrections() {
        let (mut c, w) = (Composer::new(true), Words::default());
        assert_eq!(typed(&mut c, &w, "tesst tesst test "), "test test tét ");
        assert_eq!(typed(&mut c, &w, "<<<<tesst test Test TEST "), "test test Test TEST ");
        assert_eq!(list(&w), ["test"]);
        assert_eq!(typed(&mut c, &w, "tets tesst "), "tét test ", "the other order still works");
    }

    #[test]
    fn a_wrong_word_that_is_corrected_each_time() {
        let (mut c, w) = (Composer::new(true), Words::default());
        for _ in 0..3 {
            assert_eq!(typed(&mut c, &w, "test <<<<tesst toi "), "test toi ");
        }
        assert_eq!(typed(&mut c, &w, "test "), "test ");
    }

    #[test]
    fn common_vietnamese_words_are_never_learned() {
        let (mut c, w) = (Composer::new(true), Words::default());
        for _ in 0..50 {
            assert_eq!(typed(&mut c, &w, "car hai car ba carr mua car "), "cả hai cả ba car mua cả ");
        }
        assert!(list(&w).is_empty());
    }

    #[test]
    fn the_vietnamese_word_comes_back() {
        let (mut c, w) = (Composer::new(true), Words::default());
        w.replace(&[ukengine::pack(b"car").unwrap()]);
        assert_eq!(typed(&mut c, &w, "car car <<<<car hai car "), "car cả hai cả ");
        assert_eq!(typed(&mut c, &w, "carr carr car "), "car car car ");
        // Another word was deleted, or only a part
        assert_eq!(typed(&mut c, &w, "ba <<<car "), "car ");
        assert_eq!(typed(&mut c, &w, "<r car "), "r car ");
    }

    #[test]
    fn what_is_not_learned() {
        let (mut c, w) = (Composer::new(true), Words::default());
        // Before a full stop or Enter; Vietnamese in both ways
        for keys in ["tesst. ", "xooong ", "tesst\n"] {
            typed(&mut c, &w, &keys.repeat(9));
        }
        assert!(w.0.iter().all(|s| s.load(SeqCst) == 0));
        for _ in 0..9 {
            typed(&mut c, &w, "test <<<<test <<<esst ");
        }
        assert!(list(&w).is_empty());
        // Typing the Vietnamese word twice is no correction
        let w = Words::default();
        typed(&mut c, &w, "tesst test <<<<test toi tesst tesst ");
        assert!(list(&w).is_empty());
    }

    #[test]
    fn a_full_table() {
        let w = Words::default();
        let word = |i: usize| ukengine::pack(&[b'b', b'a' + (i / 26) as u8, b'a' + (i % 26) as u8]).unwrap();
        for i in 0..600 {
            w.count(word(i), CORRECTED);
        }
        for _ in 0..3 {
            w.count(word(599), CORRECTED);
        }
        assert!(w.is_learned(word(599)));
        let many: Vec<u64> = (0..600).map(word).collect();
        w.replace(&many);
        assert_eq!(w.learned().len(), MAX_LEARNED);
        assert!(!w.is_learned(word(599)));
        for i in [599; 9] {
            w.count(word(i), CORRECTED);
        }
        assert_eq!(w.learned(), many[..MAX_LEARNED], "full");
    }
}
