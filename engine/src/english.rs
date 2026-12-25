//! English words that Telex would change.

/// What the user has taught, see `Engine::key`. A word is given as its plain keys, see `pack`.
pub trait Vocabulary {
    /// These keys gave a Vietnamese word. Is it the English one that the user wants?
    fn is_english(&mut self, _keys: u64) -> bool {
        false
    }
    /// The user undid a mark to write this word, which would have been a Vietnamese one.
    fn corrected(&mut self, _keys: u64) {}
}

/// Nothing is learned.
impl Vocabulary for () {}

/// A word of 2 to 12 letters in the 60 low bits: 5 bits for each letter, the last one lowest.
pub fn pack(keys: &[u8]) -> Option<u64> {
    if !(2..=12).contains(&keys.len()) || !keys.iter().all(u8::is_ascii_alphabetic) {
        return None;
    }
    Some(keys.iter().fold(0, |n, c| n << 5 | (c.to_ascii_lowercase() - b'a' + 1) as u64))
}

pub fn unpack(keys: u64) -> String {
    let letters = (0..12).rev().map(|i| (keys >> (5 * i) & 31) as u8).filter(|&n| n != 0);
    letters.map(|n| char::from(b'a' - 1 + n)).collect()
}

/// Common words that Telex would change into something that is no Vietnamese word: "error" into
/// "eror", "keep" into "kêp". It must be a list, no rule can tell: "tesst" is how "test" is
/// typed, and "sẳn" is a common mistake. So "off" and "ass" are not there, they are needed for
/// "of" and "as".
pub const WORDS: &str = include_str!("english.txt");

pub fn is_word(keys: &[u8]) -> bool {
    WORDS.split_ascii_whitespace().any(|w| w.as_bytes().eq_ignore_ascii_case(keys))
}

/// Before an apostrophe: "won't", "isn't". Alone they are Vietnamese: ươn, ín, hán, đin.
pub fn is_contracted(keys: &[u8]) -> bool {
    ["won", "isn", "hasn", "didn", "wasn", "weren", "aren", "doesn"].iter().any(|s| s.as_bytes().eq_ignore_ascii_case(keys))
}

/// Keys that are found in Telex, and not in English.
pub fn is_telex(keys: &[u8]) -> bool {
    let has = |slice: &[u8], part: &[u8]| slice.windows(part.len()).any(|w| w.eq_ignore_ascii_case(part));
    // The u of "qu" is no vowel
    let after_qu = if keys.len() > 1 && keys[..2].eq_ignore_ascii_case(b"qu") { &keys[2..] } else { keys };
    keys.len() > 1 && keys[..2].eq_ignore_ascii_case(b"dd")
        || has(after_qu, b"uw")
        || [&b"aa"[..], b"iee", b"yee", b"uoo"].into_iter().any(|p| has(keys, p))
}
