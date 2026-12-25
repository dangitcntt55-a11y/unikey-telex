//! Works with the text that is already in the program, before the caret. Only the text service
//! can read it.

use crate::composer::Composer;
use crate::learned::{Known, Words};
use ukengine::{Engine, LONGEST};

/// Characters that are read to find the last word: one more tells where it begins.
pub const READ: usize = LONGEST + 1;
/// Web pages use it in place of a space.
const NBSP: u16 = 0xA0;
/// Longest text that is converted.
pub const MAX_PLAIN: usize = 300;

/// Letters, digits, and the marks that some programs write as characters of their own.
pub fn in_word(c: u16) -> bool {
    (0x300..0x370).contains(&c) || char::from_u32(c as u32).is_some_and(char::is_alphanumeric)
}

fn word_length(before: &[u16]) -> usize {
    before.iter().rev().take_while(|&&c| in_word(c)).count()
}

/// Can this key be a mark for letters that are already there? Only letters: they can always be
/// taken, and shown as they are if they are no marks after all.
pub fn is_mark(c: u8) -> bool {
    b"sfrxjzaeodw".contains(&c.to_ascii_lowercase())
}

/// The caret is at the end of a word, and `c` is typed. If it changes the word: how many
/// letters of the program are replaced, and the new word, that goes on.
pub fn resume(before: &[u16], after: Option<u16>, c: u8, spell: bool) -> Option<(usize, Composer)> {
    let n = word_length(before);
    if !is_mark(c) || after.is_some_and(in_word) {
        return None;
    }
    let word = &before[before.len() - n..];
    let composer = Composer::resume(Engine::resume(word)?, word, c, spell)?;
    Some((n, composer))
}

/// The letters before the caret are one word, and `c` is only another letter of it.
pub fn is_letter_of(before: &[u16], c: u8, spell: bool) -> bool {
    let word = Engine::resume(&before[before.len() - word_length(before)..]);
    word.is_some_and(|mut e| !e.key(c, spell, &mut ()).handled || e.undone())
}

/// What is before `c`, see `Composer::comes_after`. After letters it must go with them: "t[" is
/// "tơ", but "arr[" and "windoww" stay as they are, like after a digit.
pub fn context(before: &[u16], c: u8, spell: bool) -> u8 {
    match before.last() {
        Some(&NBSP) => b' ',
        Some(&l) if in_word(l) => {
            let word = Engine::resume(&before[before.len() - word_length(before)..]);
            let goes = word.is_some_and(|mut e| e.key(c, spell, &mut ()).handled && !e.undone());
            if goes { 0 } else { b'0' }
        }
        Some(&c @ 0x20..=0x7E) => c as u8,
        Some(0x80..) => b'_',
        _ => 0,
    }
}

/// What the program has received before the key that is typed now. The text that a program shows
/// to the text service can be late, or be something else than what is on the screen (terminals
/// in a browser). So a word is only continued if its text agrees with what the last key did.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Last {
    /// The mouse was used, or the focus has changed
    #[default]
    Moved,
    /// Something that says nothing about the text
    Unknown,
    /// This character
    Char(u8),
    /// Backspace, after this text
    Back(Vec<u16>),
    /// Any other key, after this text
    Key(Vec<u16>),
}

impl Last {
    pub fn allows(&self, before: &[u16]) -> bool {
        match self {
            Last::Moved => true,
            Last::Unknown => false,
            Last::Char(c) => before.last() == Some(&(*c as u16)),
            Last::Back(old) => old != before && old.split_last().is_some_and(|(_, rest)| before.ends_with(rest)),
            Last::Key(old) => old != before,
        }
    }

    /// A space was typed, but a letter is there: this is not the text on the screen.
    pub fn denies(&self, before: &[u16]) -> bool {
        matches!(self, Last::Char(c) if !in_word(*c as u16)) && before.last().is_some_and(|&c| in_word(c))
    }
}

/// What replaces the last characters: how many, and the text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub old: Vec<u16>,
    pub new: Vec<u16>,
}

/// `typed` characters before the caret were typed in English mode by mistake. None if there is
/// nothing to change. The program may have less text: a word that was cut is left alone.
pub fn convert(before: &[u16], typed: usize, spell: bool, words: Option<&Words>) -> Option<Change> {
    let begin = before.len().saturating_sub(typed.min(MAX_PLAIN));
    // Something else is in between: only what comes after it
    let begin = before[begin..].iter().rposition(|c| !(0x20..0x7F).contains(c) && *c != NBSP).map_or(begin, |i| begin + i + 1);
    let cut = begin > 0 && in_word(before[begin - 1]) || begin == 0 && before.len() < typed;
    let begin = if cut { begin + before[begin..].iter().take_while(|&&c| in_word(c)).count() } else { begin };
    let old = &before[begin..];

    let mut c = Composer::new(spell);
    let mut new = Vec::new();
    for &k in old {
        let key = if k == NBSP { b' ' } else { k as u8 };
        if !c.key_with(key, &mut Known(words)) {
            new.extend_from_slice(c.text());
            new.push(k);
            c.reset();
        }
    }
    c.end_with(&mut Known(words));
    new.extend_from_slice(c.text());

    // Whole words that stay the same are not touched
    let same = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    if same == old.len() && same == new.len() {
        return None;
    }
    let same = same - word_length(&old[..same]);
    Some(Change { old: old[same..].to_vec(), new: new[same..].to_vec() })
}

/// The programs may change the kind of a space.
pub fn same(a: &[u16], b: &[u16]) -> bool {
    let plain = |c: &u16| if *c == NBSP { b' ' as u16 } else { *c };
    a.iter().map(plain).eq(b.iter().map(plain))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn a_mark_for_the_word_before_the_caret() {
        let go = |before: &str, after: &str, c: u8| {
            let (n, w) = resume(&u(before), u(after).first().copied(), c, true)?;
            Some(format!("{n} {}", String::from_utf16_lossy(w.text())))
        };
        assert_eq!(go("một tiêng", " Việt", b's').as_deref(), Some("5 tiếng"));
        assert_eq!(go("(toi", "", b's').as_deref(), Some("3 tói"));
        assert_eq!(go("dang", "", b'd').as_deref(), Some("4 đang"));
        let (_, mut w) = resume(&u("tiêng"), None, b's', true).unwrap();
        assert!(w.key(b's', None));
        assert_eq!(String::from_utf16_lossy(w.text()), "tiêngs", "twice: the letter itself");
        // Another letter, inside a word, a tone that is there already, no word, not Vietnamese
        for (before, after, c) in [
            ("tiên", "", b'g'), ("tiên", "g", b's'), ("tiếng", "", b's'), ("tiêng ", "", b's'), ("", "", b's'),
            ("window", "", b's'), ("a1tiêng", "", b's'), ("1", "", b's'), ("tie\u{302}ng", "", b's'), ("xin", "", b'1'),
            ("chao", "", b'n'), ("hóa", "", b'n'), ("tr", "", b'w'), ("nghiêngnghiêng", "", b's'), ("khongcodau", "", b's'),
        ] {
            assert_eq!(go(before, after, c), None, "{before}|{after}");
        }
    }

    #[test]
    fn what_is_before_a_word() {
        for (before, c, want) in [
            ("", b'w', 0), ("a\r", b'w', 0), ("a ", b'w', b' '), ("a\u{A0}", b'w', b' '), ("a1", b'w', b'0'), ("a[", b']', b'['),
            ("“", b'[', b'_'), ("t", b'[', 0), ("đ", b'w', 0), ("arr", b'[', b'0'), ("windo", b'w', b'0'), ("ư", b'w', b'0'),
        ] {
            assert_eq!(context(&u(before), c, true), want, "{before}");
        }
        for (before, c, want) in [
            ("windo", b'w', true), ("tiếng", b's', true), ("tiên", b'g', true), ("thuo", b'w', false), ("th", b'w', false), ("a1o", b'w', false),
        ] {
            assert_eq!(is_letter_of(&u(before), c, true), want, "{before}");
        }
    }

    #[test]
    fn typed_in_the_wrong_mode() {
        let go = |before: &str, typed: usize| {
            let c = convert(&u(before), typed, true, None)?;
            Some((String::from_utf16_lossy(&c.old), String::from_utf16_lossy(&c.new)))
        };
        let both = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(go("tieengs vieetj", 14), both("tieengs vieetj", "tiếng việt"));
        assert_eq!(go("hello tieengs", 7), both("tieengs", "tiếng"));
        assert_eq!(go("xin chaof cacs banj, window error", 33), both("chaof cacs banj, window error", "chào các bạn, window error"));
        assert_eq!(go("tooi dungf windows", 18), both("tooi dungf windows", "tôi dùng windows"));
        assert_eq!(go("đã gõ tieengs vieetj", 20), both("tieengs vieetj", "tiếng việt"));
        assert_eq!(go("cacs\u{A0}banj ", 10), both("cacs\u{A0}banj ", "các\u{A0}bạn "));
        assert!(same(&u("các bạn\u{A0}"), &u("các\u{A0}bạn ")) && !same(&u("các"), &u("cá")));
        assert_eq!(go("window server", 13), None);
        assert_eq!(go("tieengs", 0), None);
        assert_eq!(go("", 5), None);
        // The program gives less text than was typed, or a word was begun before
        assert_eq!(go("eengs vieetj", 14), both("vieetj", "việt"));
        assert_eq!(go("tieengs vieetj", 12), both("vieetj", "việt"));
        assert_eq!(go("ooi vieetj", 14), both("vieetj", "việt"));
        assert_eq!(go("tooi vieetj", 10), both("vieetj", "việt"));
        assert_eq!(go("error\u{A0}banj", 10), both("banj", "bạn"));
        assert_eq!(go(&"cacs ".repeat(100), 500).unwrap().1, "các ".repeat(60));
    }

    #[test]
    fn the_text_must_agree_with_the_last_key() {
        let ok = |l: Last, before: &str| l.allows(&u(before));
        assert!(ok(Last::Moved, "hai") && !ok(Last::Unknown, "hai"));
        assert!(ok(Last::Char(b'i'), "hai") && !ok(Last::Char(b' '), "hai") && !ok(Last::Char(b'i'), ""));
        assert!(ok(Last::Back(u("hai ")), "hai"));
        // It has not been deleted (yet), or there is another text
        assert!(!ok(Last::Back(u("hai")), "hai") && !ok(Last::Back(u("aaa")), "aaa"));
        assert!(!ok(Last::Back(u("")), "") && !ok(Last::Back(u("mot ")), "hai"));
        assert!(ok(Last::Key(u("ha")), "hai") && !ok(Last::Key(u("hai")), "hai"));
        assert!(Last::Char(b' ').denies(&u("hai")));
        assert!(!Last::Char(b' ').denies(&u("hai ")) && !Last::Char(b'1').denies(&u("a1")) && !Last::Moved.denies(&u("a")));
    }

    #[test]
    fn the_words_of_the_user() {
        let words = Words::default();
        for _ in 0..9 {
            convert(&u("tesst tesst"), 11, true, Some(&words));
        }
        assert!(words.learned().is_empty(), "nothing is learned from it");
        words.replace(&[ukengine::pack(b"test").unwrap()]);
        let c = convert(&u("banr test"), 9, true, Some(&words)).unwrap();
        assert_eq!(String::from_utf16_lossy(&c.new), "bản test");
    }
}
