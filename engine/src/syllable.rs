//! What a Vietnamese syllable can be: its parts, its spelling, the place of its tone.

use crate::buf::Buf;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Mark {
    #[default]
    None,
    /// â ê ô
    Circumflex,
    /// ơ ư
    Horn,
    /// ă
    Breve,
    /// đ
    Dbar,
}

/// One character on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Sym {
    /// Lower case letter, or any other character as typed
    pub base: u8,
    pub mark: Mark,
    /// 0: none, 1: sắc, 2: huyền, 3: hỏi, 4: ngã, 5: nặng
    pub tone: u8,
    pub upper: bool,
}

impl Sym {
    pub fn typed(c: u8) -> Sym {
        Sym { base: c.to_ascii_lowercase(), upper: c.is_ascii_uppercase(), ..Sym::default() }
    }

    /// ư or ơ.
    pub fn is_horn(&self, base: u8) -> bool {
        self.base == base && self.mark == Mark::Horn
    }

    /// The key of the letter, without its marks.
    pub fn key(&self) -> u8 {
        if self.upper { self.base.to_ascii_uppercase() } else { self.base }
    }

    /// The opposite of `to_utf16`. None: not a letter of Vietnamese or English.
    pub fn read(c: u16) -> Option<Sym> {
        if let Some(s) = u8::try_from(c).ok().filter(u8::is_ascii_alphabetic) {
            return Some(Sym::typed(s));
        }
        let c = char::from_u32(c as u32)?;
        let lower = c.to_lowercase().next()?;
        let upper = lower != c;
        if lower == 'đ' {
            return Some(Sym { base: b'd', mark: Mark::Dbar, tone: 0, upper });
        }
        let (code, tone) = VOWELS.iter().find_map(|v| Some((v.0, v.1.iter().position(|&x| x == lower)?)))?;
        let (base, mark) = match code {
            b'A' => (b'a', Mark::Circumflex),
            b'W' => (b'a', Mark::Breve),
            b'E' => (b'e', Mark::Circumflex),
            b'O' => (b'o', Mark::Circumflex),
            b'P' => (b'o', Mark::Horn),
            b'U' => (b'u', Mark::Horn),
            base => (base, Mark::None),
        };
        Some(Sym { base, mark, tone: tone as u8, upper })
    }

    pub fn is_letter(&self) -> bool {
        self.base.is_ascii_lowercase()
    }

    pub fn is_vowel(&self) -> bool {
        matches!(self.base, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
    }

    /// Vowels are coded with one letter each:
    /// A: â   W: ă   E: ê   O: ô   P: ơ   U: ư
    fn vowel_code(&self) -> u8 {
        match (self.base, self.mark) {
            (b'a', Mark::Circumflex) => b'A',
            (b'a', Mark::Breve) => b'W',
            (b'e', Mark::Circumflex) => b'E',
            (b'o', Mark::Circumflex) => b'O',
            (b'o', Mark::Horn) => b'P',
            (b'u', Mark::Horn) => b'U',
            (base, _) => base,
        }
    }

    /// The Unicode character.
    pub fn to_utf16(self) -> u16 {
        let found = if self.mark == Mark::Dbar {
            Some('đ')
        } else {
            let code = self.vowel_code();
            VOWELS.iter().find(|v| v.0 == code).map(|v| v.1[self.tone as usize])
        };
        match (found, self.upper) {
            (None, false) => self.base as u16,
            (None, true) => self.base.to_ascii_uppercase() as u16,
            (Some(c), false) => c as u16,
            // Every capital is a single character too
            (Some(c), true) => c.to_uppercase().next().unwrap_or(c) as u16,
        }
    }
}

const VOWELS: [(u8, [char; 6]); 12] = [
    (b'a', ['a', 'á', 'à', 'ả', 'ã', 'ạ']),
    (b'A', ['â', 'ấ', 'ầ', 'ẩ', 'ẫ', 'ậ']),
    (b'W', ['ă', 'ắ', 'ằ', 'ẳ', 'ẵ', 'ặ']),
    (b'e', ['e', 'é', 'è', 'ẻ', 'ẽ', 'ẹ']),
    (b'E', ['ê', 'ế', 'ề', 'ể', 'ễ', 'ệ']),
    (b'i', ['i', 'í', 'ì', 'ỉ', 'ĩ', 'ị']),
    (b'o', ['o', 'ó', 'ò', 'ỏ', 'õ', 'ọ']),
    (b'O', ['ô', 'ố', 'ồ', 'ổ', 'ỗ', 'ộ']),
    (b'P', ['ơ', 'ớ', 'ờ', 'ở', 'ỡ', 'ợ']),
    (b'u', ['u', 'ú', 'ù', 'ủ', 'ũ', 'ụ']),
    (b'U', ['ư', 'ứ', 'ừ', 'ử', 'ữ', 'ự']),
    (b'y', ['y', 'ý', 'ỳ', 'ỷ', 'ỹ', 'ỵ']),
];

/// Room for everything on screen that the engine remembers, and for a word put back as typed.
pub const MAX_WORD: usize = 208;
pub type Word = Buf<Sym, MAX_WORD>;

/// The vowels of a word are `v0..v1`. What comes before is the initial consonant (the u of
/// "qu" and the i of "gi" belong to it), what comes after is the final one.
#[derive(Clone, Copy)]
pub struct Parts {
    pub v0: usize,
    pub v1: usize,
}

impl Parts {
    pub fn has_vowel(&self) -> bool {
        self.v1 > self.v0
    }
}

pub fn split(w: &[Sym]) -> Parts {
    let v0 = match w {
        [q, u, ..] if q.base == b'q' && u.base == b'u' => 2,
        [g, i, v, ..] if g.base == b'g' && i.base == b'i' && v.is_vowel() => 2,
        _ => w.iter().position(Sym::is_vowel).unwrap_or(w.len()),
    };
    let vowels = w[v0..].iter().take_while(|s| s.is_vowel()).count();
    Parts { v0, v1: v0 + vowels }
}

pub fn tone_of(w: &[Sym]) -> u8 {
    w.iter().map(|s| s.tone).find(|&t| t != 0).unwrap_or(0)
}

/// Where the tone goes, as an index in the word.
fn tone_position(w: &[Sym], p: Parts) -> usize {
    if let Some(i) = (p.v0..p.v1).rev().find(|&i| w[i].mark != Mark::None) {
        return i;
    }
    let has_final = p.v1 < w.len();
    match p.v1 - p.v0 {
        1 => p.v0,
        2 if has_final => p.v0 + 1,
        2 => p.v0, // òa, úy
        _ if has_final => p.v1 - 1,
        _ => p.v0 + 1,
    }
}

pub fn set_tone(w: &mut [Sym], tone: u8) {
    for s in w.iter_mut() {
        s.tone = 0;
    }
    let p = split(w);
    if tone != 0 && p.has_vowel() {
        w[tone_position(w, p)].tone = tone;
    }
}

/// Is a final consonant forbidden, possible, or required after these vowels?
#[derive(Clone, Copy, PartialEq)]
enum End {
    Open,
    Any,
    Closed,
}
use End::*;

const VOWEL_GROUPS: &[(&[u8], End)] = &[
    (b"a", Any), (b"A", Any), (b"W", Any), (b"e", Any), (b"E", Any), (b"i", Any),
    (b"o", Any), (b"O", Any), (b"P", Any), (b"u", Any), (b"U", Any), (b"y", Any),
    (b"ai", Open), (b"ao", Open), (b"au", Open), (b"ay", Open), (b"Au", Open), (b"Ay", Open),
    (b"eo", Open), (b"Eu", Open), (b"ia", Open), (b"iE", Closed), (b"iu", Open),
    (b"oa", Any), (b"oW", Closed), (b"oe", Any), (b"oi", Open), (b"oo", Closed),
    (b"Oi", Open), (b"Pi", Open),
    (b"ua", Open), (b"uA", Closed), (b"uE", Any), (b"ui", Open), (b"uO", Closed), (b"uP", Open),
    (b"Ua", Open), (b"Ui", Open), (b"UP", Closed), (b"Uu", Open), (b"uy", Any), (b"yE", Closed),
    (b"oai", Open), (b"oao", Open), (b"oau", Open), (b"oay", Open), (b"oeo", Open),
    (b"iEu", Open), (b"yEu", Open), (b"uAy", Open), (b"uEu", Open), (b"uOi", Open),
    (b"UPi", Open), (b"UPu", Open), (b"uya", Open), (b"uyE", Closed), (b"uyu", Open),
];

const INITIALS: &[&[u8]] = &[
    b"", b"b", b"c", b"ch", b"d", b"D", b"g", b"gh", b"gi", b"h", b"k", b"kh", b"l", b"m", b"n",
    b"ng", b"ngh", b"nh", b"p", b"ph", b"qu", b"r", b"s", b"t", b"th", b"tr", b"v", b"x",
    b"z", b"dz", // commonly used in chats: zậy, dzô
    b"kr", b"Dr", // place names: Krông, Đray
    b"br", b"hr", b"mn", // ethnic groups: Brâu, Hrê, Mnông
];

/// A vowel typed without its mark may still receive it later.
fn vowel_matches(typed: u8, wanted: u8) -> bool {
    typed == wanted
        || matches!(
            (typed, wanted),
            (b'a', b'A' | b'W') | (b'e', b'E') | (b'o', b'O' | b'P') | (b'u', b'U')
        )
}

/// Can the word be a Vietnamese syllable? While it is being typed, the vowels may still be
/// waiting for their marks; when it is `complete` they may not.
pub fn is_plausible(w: &[Sym], complete: bool) -> bool {
    let p = split(w);
    let (initial_syms, vowel_syms, final_syms) = (&w[..p.v0], &w[p.v0..p.v1], &w[p.v1..]);

    if !initial_syms.iter().all(Sym::is_letter) {
        return false;
    }
    if final_syms.iter().any(|s| !s.is_letter() || s.is_vowel() || s.mark != Mark::None) {
        return false;
    }
    if vowel_syms.is_empty() {
        return true; // abbreviations: đc, bđs, NĐ
    }

    // The longest ones have 3 letters
    if initial_syms.len() > 3 || vowel_syms.len() > 3 || final_syms.len() > 2 {
        return false;
    }
    let mut initial = Buf::<u8, 3>::new();
    let mut vowels = Buf::<u8, 3>::new();
    let mut ending = Buf::<u8, 2>::new();
    initial_syms.iter().for_each(|s| {
        initial.push(if s.mark == Mark::Dbar { b'D' } else { s.base });
    });
    vowel_syms.iter().for_each(|s| {
        vowels.push(s.vowel_code());
    });
    final_syms.iter().for_each(|s| {
        ending.push(s.base);
    });
    let (initial, vowels, ending) = (&initial[..], &vowels[..], &ending[..]);

    if !INITIALS.contains(&initial) {
        return false;
    }
    let front = matches!(vowels[0], b'e' | b'E' | b'i' | b'y');
    match initial {
        b"c" if front => return false,
        b"gh" | b"ngh" if !front => return false,
        // Only these names. "browser" and "brown" must not get any mark on the way
        b"br" if !matches!(vowels[0], b'a' | b'A') || tone_of(w) != 0 && vowels[0] == b'a' => return false,
        b"hr" if !matches!(vowels, b"e" | b"E") => return false,
        b"mn" if !matches!(vowels, b"o" | b"O") => return false,
        _ => {}
    }

    let group_ok = VOWEL_GROUPS.iter().any(|&(code, end)| {
        if code.len() != vowels.len() || (!ending.is_empty() && end == Open) {
            return false;
        }
        if complete {
            return vowels == code && !(ending.is_empty() && end == Closed);
        }
        vowels.iter().zip(code).all(|(&t, &c)| vowel_matches(t, c))
    });
    if !group_ok {
        return false;
    }

    let last = vowels[vowels.len() - 1];
    let narrow = matches!(last, b'i' | b'y' | b'E');
    let final_ok = match ending {
        b"" => return true,
        b"nh" | b"ch" => narrow || last == b'a' || last == b'e',
        // iêng, iêc, uyêc... are fine, but not ing, ic, êng
        b"ng" | b"c" => !narrow || (last == b'E' && (vowels.len() > 1 || initial == b"gi")),
        b"k" => last == b'a' || last == b'W', // Đắk Lắk
        b"p" => last != b'U',
        b"m" | b"n" | b"t" => true,
        _ => false,
    };
    // c, ch, k, p, t only go with sắc and nặng
    final_ok && !(matches!(ending, b"c" | b"ch" | b"k" | b"p" | b"t") && matches!(tone_of(w), 2..=4))
}

/// Without any mark or tone.
pub fn is_plain(w: &[Sym]) -> bool {
    w.iter().all(|s| s.mark == Mark::None && s.tone == 0)
}

/// The syllables of the dictionaries, and some of daily life, whatever their tone: a wrong tone
/// is a mistake of somebody who writes Vietnamese. A line has the vowels with the final
/// consonant, then the initial ones, with _ for none.
pub const REAL: &str = include_str!("real.txt");

/// `is_plausible` accepts "mỏe" and "dêp", but there is no such word.
pub fn is_real(w: &[Sym]) -> bool {
    let (initial, rime) = w.split_at(split(w).v0);
    if is_plain(w) || rime.is_empty() || matches!(initial, [k, r] if r.base == b'r' && (k.base == b'k' || k.mark == Mark::Dbar)) {
        return true; // abbreviations, and place names: Krông, Đray
    }
    let is = |text: &str, part: &[Sym]| {
        text.encode_utf16().eq(part.iter().map(|s| Sym { tone: 0, upper: false, ..*s }.to_utf16()))
    };
    let mut lines = REAL.lines().filter_map(|l| l.split_once(' '));
    lines.find(|l| is(l.0, rime)).is_some_and(|l| l.1.split(' ').any(|i| is(i.trim_matches('_'), initial)))
}
