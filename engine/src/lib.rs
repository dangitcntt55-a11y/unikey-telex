//! Typing engine of UniKey: Telex to Unicode.
//!
//! UniKey - Vietnamese Keyboard for Windows
//! Copyright (C) 1998-2002 Pham Kim Long
//!
//! This program is free software; you can redistribute it and/or modify it under the terms
//! of the GNU General Public License as published by the Free Software Foundation; either
//! version 2 of the License, or (at your option) any later version. It is distributed in the
//! hope that it will be useful, but WITHOUT ANY WARRANTY. See the GNU General Public License
//! for more details.
//!
//! Rewritten in Rust in 2026, for Telex and Unicode only.
//!
//! The engine knows the characters that are on screen. Every key changes a copy of the current
//! word, the word is normalized (place of the tone, uơ -> ươ), and the difference with the
//! previous content gives the characters to delete and to type. A mark is only accepted if the
//! result can be a Vietnamese syllable, so most English words are left alone. When the word is
//! finished it is compared with the real syllables, and shown as it was typed if it is none.

#![forbid(unsafe_code)]

mod buf;
mod english;
mod syllable;

use buf::Buf;
pub use english::{pack, unpack, Vocabulary};
use syllable::{is_plain, is_plausible, is_real, set_tone, split, tone_of, Mark, Sym, Word, MAX_WORD};

/// Above this number of characters the engine forgets the oldest ones...
const MAX_SYMS: usize = 64;
/// ...and keeps these.
const KEEP_SYMS: usize = 32;
/// Keys remembered for a word. Only somebody who plays with the tone keys reaches this.
const MAX_RAW: usize = 128;

/// Letters of the longest word that can be continued. The longest syllable has 7: nghiêng.
pub const LONGEST: usize = 10;

/// What the program must do with the key.
#[derive(Clone, Copy)]
pub struct Output {
    /// The program must not receive the key itself
    pub handled: bool,
    /// ...except after the changes below
    pub resend: bool,
    /// Characters to delete
    pub backs: usize,
    /// Characters to type, UTF-16
    pub text: Buf<u16, MAX_WORD>,
}

impl Output {
    fn nothing() -> Output {
        Output { handled: false, resend: false, backs: 0, text: Buf::new() }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Undo {
    No,
    /// The key of the mark was typed twice: what is shown is what the user wants
    Wanted,
    /// Typed again, but later: "tests", "uses". A letter was lost
    Accident,
}

#[derive(Clone, Copy)]
pub struct Engine {
    /// What is on screen since the engine was reset
    syms: Word,
    /// Keys typed for the current word
    raw: Buf<u8, MAX_RAW>,
    raw_valid: bool,
    /// The user undid a mark: leave the rest of the word alone
    off: bool,
    undo: Undo,
    /// The last character is a ư typed with a single w (or a bracket)
    short_w: bool,
    /// The last o was turned into ơ because it follows ư
    auto_horn: bool,
}

impl Default for Engine {
    fn default() -> Self {
        Engine {
            syms: Buf::new(),
            raw: Buf::new(),
            raw_valid: true,
            off: false,
            undo: Undo::No,
            short_w: false,
            auto_horn: false,
        }
    }
}

impl Engine {
    pub fn reset(&mut self) {
        *self = Engine::default();
    }

    /// Goes on with a word that is already in the program. None if it has other characters.
    pub fn resume(word: &[u16]) -> Option<Engine> {
        let mut e = Engine::default();
        if word.is_empty() || word.len() > LONGEST {
            return None;
        }
        for &c in word {
            e.syms.push(Sym::read(c)?);
        }
        // Without marks it may have been typed like this: "mo", then "re"
        e.raw_valid = is_plain(&e.syms);
        for &c in word.iter().filter(|_| e.raw_valid) {
            e.raw.push(c as u8);
        }
        Some(e)
    }

    /// The last mark was typed twice, and taken away.
    pub fn undone(&self) -> bool {
        self.undo != Undo::No
    }

    pub fn in_word(&self) -> bool {
        self.word_start() < self.syms.len()
    }

    /// `c`: ASCII character produced by the key. `spell`: refuse impossible syllables, and
    /// restore the words that are not Vietnamese. `words`: `&mut ()` if nothing is learned.
    pub fn key(&mut self, c: u8, spell: bool, words: &mut dyn Vocabulary) -> Output {
        self.begin();
        let before = self.syms;

        if !self.off {
            let mut w = self.word();
            if self.apply_mark(c, &mut w, spell) {
                self.replace_word(&w);
                self.remember(c);
                return self.changes(&before, false);
            }
        }

        if !c.is_ascii_alphabetic() && self.restore_word(c, spell, words) {
            let out = self.changes(&before, true);
            self.syms.push(Sym::typed(c));
            return out;
        }

        // An ordinary character
        let s = Sym::typed(c);
        self.short_w = false;
        self.auto_horn = false;
        self.syms.push(s);
        if s.is_letter() {
            self.remember(c);
            if !self.off {
                let mut w = self.word();
                let auto_horn = normalize(&mut w);
                if is_plausible(&w, false) {
                    self.replace_word(&w);
                    self.auto_horn = auto_horn;
                }
            }
        }

        let out = self.changes(&before, false);
        // Let the program receive the original key if nothing else has to change
        if out.backs == 0 && out.text[..] == [c as u16] {
            return Output::nothing();
        }
        out
    }

    /// Enter and Tab: finishes the word, then forgets it.
    pub fn end_word(&mut self, spell: bool, words: &mut dyn Vocabulary) -> Output {
        self.begin();
        let before = self.syms;
        let out = if self.restore_word(b'\n', spell, words) { self.changes(&before, true) } else { Output::nothing() };
        self.reset();
        out
    }

    /// The program deletes the character itself: every character is a single one in Unicode.
    pub fn backspace(&mut self) {
        self.begin();
        self.short_w = false;
        self.auto_horn = false;
        let Some(&last) = self.syms.last() else { return };

        // As long as the word is exactly what was typed, `raw` can follow
        let w = self.word();
        let untouched = last.is_letter()
            && self.raw_valid
            && w.len() == self.raw.len()
            && w.iter().zip(self.raw.iter()).all(|(s, &c)| *s == Sym::typed(c));

        self.syms.truncate(self.syms.len() - 1);
        if untouched {
            self.raw.truncate(self.raw.len() - 1);
        } else {
            self.raw_valid = false;
            if !last.is_letter() {
                // back into the previous word
                self.off = false;
                self.undo = Undo::No;
            }
        }
    }

    /// Remembers a character without processing it (numeric keypad).
    pub fn put_char(&mut self, c: u8) {
        self.begin();
        self.syms.push(Sym::typed(c));
    }

    //--------------------------------------------------------------------------
    fn begin(&mut self) {
        if self.syms.len() >= MAX_SYMS {
            self.syms.keep_last(KEEP_SYMS);
            if self.word_start() == 0 {
                self.raw_valid = false; // the beginning of the word is lost
            }
        }
        if !self.in_word() {
            // a new word begins
            self.raw.clear();
            self.raw_valid = true;
            self.off = false;
            self.undo = Undo::No;
            self.short_w = false;
            self.auto_horn = false;
        }
    }

    fn remember(&mut self, c: u8) {
        if !self.raw.push(c) {
            self.raw_valid = false;
        }
    }

    fn word_start(&self) -> usize {
        self.syms.iter().rposition(|s| !s.is_letter()).map_or(0, |i| i + 1)
    }

    fn word(&self) -> Word {
        let mut w = Word::new();
        w.extend(&self.syms[self.word_start()..]);
        w
    }

    fn replace_word(&mut self, w: &[Sym]) {
        self.syms.truncate(self.word_start());
        self.syms.extend(w);
    }

    fn changes(&self, before: &[Sym], resend: bool) -> Output {
        let same = before.iter().zip(self.syms.iter()).take_while(|(a, b)| a == b).count();
        let mut out = Output { handled: true, resend, backs: before.len() - same, text: Buf::new() };
        for s in &self.syms[same..] {
            out.text.push(s.to_utf16());
        }
        out
    }

    /// A finished word that is not Vietnamese is shown as it was typed. `end`: the key after it.
    fn restore_word(&mut self, end: u8, spell: bool, words: &mut dyn Vocabulary) -> bool {
        let w = self.word();
        if !spell || w.is_empty() {
            return false;
        }
        let mut typed = Word::new();
        for &c in self.raw.iter() {
            typed.push(Sym::typed(c));
        }
        let same = typed[..] == w[..];
        let restore = match self.undo {
            _ if same => false,
            _ if self.raw_valid && english::is_word(&self.raw) => true,
            // "tômrow", "ươry"
            Undo::Wanted if self.raw_valid && !is_plain(&w) && !is_plausible(&w, true) => true,
            Undo::Wanted => {
                // Passwords usually end with Enter or Tab: nothing is learned from them
                // "xoong" is Vietnamese too
                if end == b' ' && is_plain(&w) && !is_plausible(&w, true) {
                    learn(&w, words);
                }
                false
            }
            _ if !self.raw_valid => false,
            _ if !is_plausible(&w, true) => true,
            // Nobody types English like this: a mistake, or a word that is not in the list
            _ if !is_real(&w) => !english::is_telex(&self.raw),
            _ => pack(&self.raw).is_some_and(|k| words.is_english(k)),
        };
        if restore {
            self.replace_word(&typed);
        }
        restore
    }

    //--------------------------------------------------------------------------
    // Telex. These functions change the word and return true if the key is a mark.
    //--------------------------------------------------------------------------
    fn apply_mark(&mut self, c: u8, w: &mut Word, spell: bool) -> bool {
        // Not Vietnamese: the key is a letter. Without this test the second r of "server"
        // would be taken for a request to remove the tone
        if spell && !is_plausible(w, false) {
            return false;
        }
        match c.to_ascii_lowercase() {
            b's' => self.apply_tone(1, c, w, spell),
            b'f' => self.apply_tone(2, c, w, spell),
            b'r' => self.apply_tone(3, c, w, spell),
            b'x' => self.apply_tone(4, c, w, spell),
            b'j' => self.apply_tone(5, c, w, spell),
            b'z' => self.apply_tone(0, c, w, spell),
            base @ (b'a' | b'e' | b'o') => self.apply_circumflex(base, c, w, spell),
            b'd' => self.apply_dbar(c, w, spell),
            b'w' => self.apply_w(c, w, spell) || self.apply_shortcut(b'u', c == b'W', c, w),
            b'[' => self.apply_shortcut(b'o', false, c, w),
            b']' => self.apply_shortcut(b'u', false, c, w),
            b'{' => self.apply_shortcut(b'o', true, c, w),
            b'}' => self.apply_shortcut(b'u', true, c, w),
            _ => false,
        }
    }

    fn accepted(&mut self, w: &mut Word, new: Word) -> bool {
        *w = new;
        self.short_w = false;
        self.auto_horn = false;
        true
    }

    /// The mark was typed twice: it has been removed, now show the key itself.
    fn undo_with(&mut self, c: u8, w: &mut Word) -> bool {
        let tone = tone_of(w);
        set_tone(w, tone);
        w.push(Sym::typed(c));
        self.off = true;
        let twice = !self.raw_valid || self.raw.last().is_some_and(|k| k.eq_ignore_ascii_case(&c));
        self.undo = if twice { Undo::Wanted } else { Undo::Accident };
        self.short_w = false;
        self.auto_horn = false;
        true
    }

    fn apply_tone(&mut self, tone: u8, c: u8, w: &mut Word, spell: bool) -> bool {
        let p = split(w);
        if !p.has_vowel() {
            return false;
        }
        let current = tone_of(w);
        if tone == 0 && current == 0 {
            return false;
        }
        if tone == current {
            w.iter_mut().for_each(|s| s.tone = 0);
            return self.undo_with(c, w);
        }
        let mut t = *w;
        set_tone(&mut t, tone);
        accept(&mut t, spell) && self.accepted(w, t)
    }

    fn apply_circumflex(&mut self, base: u8, c: u8, w: &mut Word, spell: bool) -> bool {
        let p = split(w);
        for i in (p.v0..p.v1).rev() {
            if w[i].base != base {
                continue;
            }
            if w[i].mark == Mark::Circumflex {
                w[i].mark = Mark::None;
                self.undo_with(c, w);
                if is_plausible(w, false) {
                    self.off = false; // xooong, sooocs: "oo" exists, it may still get a tone
                }
                return true;
            }
            let mut t = *w;
            t[i].mark = Mark::Circumflex;
            // uơ -> uô, ươ -> uô
            if base == b'o' && i > p.v0 && t[i - 1].base == b'u' {
                t[i - 1].mark = Mark::None;
            }
            if accept(&mut t, spell) {
                return self.accepted(w, t);
            }
        }
        false
    }

    /// w after a vowel: ơ, ư and ă.
    fn apply_w(&mut self, c: u8, w: &mut Word, spell: bool) -> bool {
        let p = split(w);
        if !p.has_vowel() {
            return false;
        }
        if self.short_w && matches!(w.last(), Some(s) if s.base == b'u' && s.mark == Mark::Horn) {
            // ww: the user wants w
            w.truncate(w.len() - 1);
            return self.undo_with(c, w);
        }
        if self.auto_horn {
            // uwow: the second w was already done by normalize()
            self.auto_horn = false;
            return true;
        }
        let is_marked = |s: &Sym| matches!(s.mark, Mark::Horn | Mark::Breve);
        let marked = w[p.v0..p.v1].iter().any(is_marked);

        // uo is a group of its own
        for i in p.v0..p.v1 - 1 {
            if w[i].base == b'u' && w[i + 1].base == b'o' && w[i + 1].mark != Mark::Horn {
                let mut t = *w;
                t[i + 1].mark = Mark::Horn; // normalize() will take care of u
                if accept(&mut t, spell) {
                    *w = t;
                    self.short_w = false;
                    return true;
                }
            }
        }

        // From right to left, the first one that makes a real syllable
        let mut fallback = None;
        for i in (p.v0..p.v1).rev() {
            let mark = match w[i].base {
                b'a' => Mark::Breve,
                b'o' | b'u' => Mark::Horn,
                _ => continue,
            };
            if w[i].mark == mark {
                continue;
            }
            fallback = fallback.or(Some((i, mark)));
            let mut t = *w;
            t[i].mark = mark;
            normalize(&mut t);
            if is_plausible(&t, false) {
                *w = t;
                self.short_w = false;
                return true;
            }
        }

        if marked {
            for s in w[p.v0..p.v1].iter_mut().filter(|s| is_marked(s)) {
                s.mark = Mark::None;
            }
            return self.undo_with(c, w);
        }
        match fallback {
            Some((i, mark)) if !spell => {
                w[i].mark = mark;
                normalize(w);
                true
            }
            _ => false,
        }
    }

    fn apply_dbar(&mut self, c: u8, w: &mut Word, spell: bool) -> bool {
        let Some(last) = w.last() else { return false };
        let has_vowel = split(w).has_vowel();
        let i = if !has_vowel && last.base == b'd' {
            w.len() - 1 // dd, and abbreviations: QĐ, NĐ
        } else if has_vowel && w[0].base == b'd' {
            0 // dangd
        } else {
            return false;
        };
        if w[i].mark == Mark::Dbar {
            w[i].mark = Mark::None;
            return self.undo_with(c, w);
        }
        let mut t = *w;
        t[i].mark = Mark::Dbar;
        accept(&mut t, spell) && self.accepted(w, t)
    }

    /// a[1], x[i]: brackets are only letters inside a word or after a space.
    fn shortcut_allowed(&self, c: u8) -> bool {
        match self.syms.last() {
            None => true,
            Some(s) if s.is_letter() || s.base == b' ' => true,
            Some(s) => c.is_ascii_alphabetic() && !s.base.is_ascii_digit(),
        }
    }

    /// w, ] -> ư   [ -> ơ
    fn apply_shortcut(&mut self, base: u8, upper: bool, c: u8, w: &mut Word) -> bool {
        if !self.shortcut_allowed(c) {
            return false;
        }
        if self.short_w && matches!(w.last(), Some(s) if s.base == base && s.mark == Mark::Horn) {
            w.truncate(w.len() - 1);
            return self.undo_with(c, w);
        }
        if c.eq_ignore_ascii_case(&b'w') && split(w).has_vowel() {
            return false;
        }
        let mut t = *w;
        t.push(Sym { base, upper, mark: Mark::Horn, tone: 0 });
        normalize(&mut t);
        if !is_plausible(&t, false) {
            return false;
        }
        *w = t;
        self.short_w = true;
        self.auto_horn = false;
        true
    }
}

/// The user undid a mark to write `w`. This is only of interest if typing it plainly would give
/// a Vietnamese word.
fn learn(w: &[Sym], words: &mut dyn Vocabulary) {
    let mut keys = Buf::<u8, 12>::new();
    if !w.iter().all(|s| keys.push(s.base)) {
        return;
    }
    let mut e = Engine::default();
    for &c in keys.iter() {
        e.key(c, true, &mut ());
    }
    let shown = e.word();
    if is_plausible(&shown, true) && is_real(&shown) {
        if let Some(k) = pack(&keys) {
            words.corrected(k);
        }
    }
}

/// Puts the tone in its place and completes ươ. Returns true if an o became ơ because it
/// follows ư.
fn normalize(w: &mut [Sym]) -> bool {
    let p = split(w);
    let len = w.len();
    let mut auto_horn = false;
    for i in p.v0..p.v1.saturating_sub(1) {
        if w[i].base != b'u' || w[i + 1].base != b'o' {
            continue;
        }
        match (w[i].mark, w[i + 1].mark) {
            (Mark::Horn, Mark::None) => {
                w[i + 1].mark = Mark::Horn;
                auto_horn = true;
            }
            // uơng -> ương, but not thuở, huơ
            (Mark::None, Mark::Horn) if i + 2 < len => w[i].mark = Mark::Horn,
            _ => {}
        }
    }
    let tone = tone_of(w);
    set_tone(w, tone);
    auto_horn
}

/// Normalizes the word. Returns false if the result cannot be Vietnamese.
fn accept(w: &mut [Sym], spell: bool) -> bool {
    normalize(w);
    !spell || is_plausible(w, false)
}

#[cfg(test)]
mod tests;
