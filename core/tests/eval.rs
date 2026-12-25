//! Laws that typing must obey whatever is typed, on every syllable of the language and on random
//! keyboards. No list of answers: a law compares two ways of typing the same thing. The cases
//! that are known one by one are in engine/src/tests.rs and in the recordings, not here.
//!
//! A failure prints the keys. Random tests print their seed; UK_SEED=n runs that one again.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use ukcore::composer::Composer;
use ukcore::hook::*;
use ukcore::vk;

//------------------------------------------------------------------------------
// The two typists

/// With the text service. \x08 is Backspace inside the word, \n is Enter.
fn service(keys: &str) -> String {
    let (mut c, mut text) = (Composer::new(true), Vec::<u16>::new());
    for k in keys.bytes() {
        let inside = match k {
            8 => {
                if !c.backspace() {
                    text.pop();
                }
                true
            }
            b'\n' => {
                c.end(None);
                false
            }
            _ => c.key(k, None),
        };
        if !inside {
            text.extend(c.text());
            c.reset();
            text.push(k as u16);
        }
    }
    text.extend(c.text());
    String::from_utf16(&text).unwrap()
}

/// A program, and what Windows does between it and the hook.
#[derive(Default)]
struct Screen {
    text: Vec<u16>,
    /// The character of the key that is treated
    ch: u8,
    sent: usize,
    notices: Vec<Notice>,
    /// Keys that the program believes to be held
    held: BTreeSet<u8>,
    late: bool,
    fail: bool,
    converted: usize,
}

impl Env for Screen {
    fn translate(&mut self, _: &KeyEvent) -> Char {
        Char { ascii: self.ch, remapped: false }
    }
    fn send(&mut self, e: &Edit) -> bool {
        if self.fail {
            return false;
        }
        self.sent += 1;
        self.text.extend((e.filler != 0).then_some(e.filler));
        assert!(e.backs <= self.text.len(), "more is deleted than there is");
        self.text.truncate(self.text.len() - e.backs);
        self.text.extend(e.text);
        if let Some(k) = e.resend {
            self.receive(k.vk);
        }
        true
    }
    fn late(&mut self, _: &KeyEvent) -> bool {
        self.late
    }
    fn ask_service(&mut self, _: &KeyEvent, _: bool, _: bool) -> Service {
        Service::No
    }
    fn notify(&mut self, n: Notice) {
        self.notices.push(n);
    }
    fn convert(&mut self, _: Option<usize>) -> bool {
        self.converted += 1;
        true
    }
}

impl Screen {
    fn receive(&mut self, key: u8) {
        self.held.insert(key);
        match key {
            vk::BACK => drop(self.text.pop()),
            _ if self.ch != 0 => self.text.push(self.ch as u16),
            _ => {}
        }
    }

    fn string(&self) -> String {
        String::from_utf16(&self.text).unwrap()
    }
}

/// Key and Shift of a character of the US keyboard, and the character that the hook sees.
fn key_of(c: u8) -> (u8, bool) {
    const PAIRS: [(u8, &[u8; 2]); 11] = [
        (0xBA, b";:"), (0xBB, b"=+"), (0xBC, b",<"), (0xBD, b"-_"), (0xBE, b".>"), (0xBF, b"/?"), (0xC0, b"`~"),
        (0xDB, b"[{"), (0xDC, b"\\|"), (0xDD, b"]}"), (0xDE, b"'\""),
    ];
    match c {
        b'a'..=b'z' => (c - 32, false),
        b'A'..=b'Z' => (c, true),
        b'0'..=b'9' | b' ' | 8 => (c, false),
        b'\n' => (vk::RETURN, false),
        _ => match b")!@#$%^&*(".iter().position(|&s| s == c) {
            Some(i) => (b'0' + i as u8, true),
            None => PAIRS.iter().find_map(|p| Some((p.0, p.1.iter().position(|&x| x == c)? == 1))).unwrap(),
        },
    }
}

/// A key goes down or up; the program receives what the hook lets through.
fn event(core: &mut HookCore, screen: &mut Screen, e: KeyEvent, ch: u8) -> bool {
    screen.ch = if e.down { ch } else { 0 };
    let blocked = core.on_key(&e, screen);
    if !blocked && e.down {
        screen.receive(e.vk);
    } else if !blocked {
        screen.held.remove(&e.vk);
    }
    blocked
}

fn hook(keys: &str) -> String {
    let (mut core, mut screen) = (HookCore::default(), Screen::default());
    for c in keys.bytes() {
        let (vk, shift) = key_of(c);
        let e = KeyEvent { vk, shift, down: true, ..KeyEvent::default() };
        event(&mut core, &mut screen, e, if c == 8 { 0 } else { c });
        event(&mut core, &mut screen, KeyEvent { down: false, ..e }, 0);
    }
    screen.string()
}

//------------------------------------------------------------------------------
// Every syllable

struct Syllable {
    /// Without its tone
    text: String,
    letters: Vec<char>,
    /// After how many letters the key of a mark may come, and the key
    marks: Vec<(usize, char)>,
    tone: Option<char>,
}

/// The letter, and the key of its mark.
fn letter(c: char) -> (char, Option<char>) {
    match c {
        'ă' => ('a', Some('w')),
        'â' => ('a', Some('a')),
        'ê' => ('e', Some('e')),
        'ô' => ('o', Some('o')),
        'ơ' => ('o', Some('w')),
        'ư' => ('u', Some('w')),
        'đ' => ('d', Some('d')),
        _ => (c, None),
    }
}

/// á -> a and s, ậ -> â and j.
fn tone(c: char) -> (char, Option<char>) {
    const ALL: [&str; 12] = [
        "aáàảãạ", "âấầẩẫậ", "ăắằẳẵặ", "eéèẻẽẹ", "êếềểễệ", "iíìỉĩị", "oóòỏõọ", "ôốồổỗộ", "ơớờởỡợ", "uúùủũụ", "ưứừửữự", "yýỳỷỹỵ",
    ];
    for group in ALL {
        if let Some(i) = group.chars().position(|x| x == c) {
            return (group.chars().next().unwrap(), [None, Some('s'), Some('f'), Some('r'), Some('x'), Some('j')][i]);
        }
    }
    (c, None)
}

fn without_tone(s: &str) -> String {
    s.chars().map(|c| tone(c).0).collect()
}

/// Not here: "oo" needs a third o; "uơng" is a mistake that the engine corrects; "br" and "đr" get
/// no mark later, or "browser" and "driver" would (see `syllable::is_plausible`).
fn syllables() -> Vec<Syllable> {
    let mut all = Vec::new();
    for line in include_str!("../../engine/src/real.txt").lines() {
        let (rime, initials) = line.split_once(' ').unwrap();
        if rime.starts_with("oo") || matches!(rime, "uơng" | "uơn") {
            continue;
        }
        for initial in initials.split(' ').filter(|&i| i != "br" && i != "đr") {
            let text = format!("{}{rime}", initial.trim_matches('_'));
            let (mut letters, mut marks) = (Vec::new(), Vec::new());
            for (c, mark) in text.chars().map(letter) {
                letters.push(c);
                marks.extend(mark.map(|m| (letters.len(), m)));
            }
            if text.contains("ươ") {
                let first = marks.iter().position(|m| m.1 == 'w').unwrap();
                marks.remove(first); // one w is enough
            }
            let stop = rime.ends_with(['c', 'k', 'p', 't']) || rime.ends_with("ch");
            let tones = if stop { &[Some('s'), Some('j')][..] } else { &[None, Some('s'), Some('f'), Some('r'), Some('x'), Some('j')] };
            for &tone in tones {
                all.push(Syllable { text: text.clone(), letters: letters.clone(), marks: marks.clone(), tone });
            }
        }
    }
    assert!(all.len() > 12_000);
    all
}

impl Syllable {
    /// Every mark after its letter, the tone at the end.
    fn keys(&self) -> String {
        let mut keys = String::new();
        for (i, c) in self.letters.iter().enumerate() {
            keys.push(*c);
            keys.extend(self.marks.iter().filter(|m| m.0 == i + 1).map(|m| m.1));
        }
        keys.extend(self.tone);
        keys
    }

    fn first_vowel(&self) -> usize {
        let skip = if self.text.starts_with("qu") { 2 } else { 0 };
        skip + self.letters[skip..].iter().position(|c| "aeiouy".contains(*c)).unwrap()
    }

    fn is(&self, shown: &str) -> bool {
        without_tone(shown) == self.text && shown.chars().find_map(|c| tone(c).1) == self.tone
    }
}

/// Runs the law on all the items with several threads, and tells the first failures.
fn law<T: Sync>(name: &str, items: &[T], at_least: usize, check: impl Fn(&T, &mut dyn FnMut(bool, &dyn Fn() -> String)) + Sync) {
    let (count, bad) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 6);
    std::thread::scope(|s| {
        for part in items.chunks(items.len().div_ceil(threads)) {
            let (check, count, bad) = (&check, &count, &bad);
            s.spawn(move || {
                let mut n = 0;
                for item in part {
                    check(item, &mut |ok, what| {
                        n += 1;
                        if !ok {
                            bad.lock().unwrap().push(what());
                        }
                    });
                }
                count.fetch_add(n, Relaxed);
            });
        }
    });
    let (count, bad) = (count.into_inner(), bad.into_inner().unwrap());
    println!("{name}: {count} cases, {} wrong", bad.len());
    assert!(bad.is_empty(), "{name}: {} of {count} are wrong\n{}", bad.len(), bad[..bad.len().min(25)].join("\n"));
    assert!(count >= at_least, "only {count} cases");
}

/// "Gõ dấu ở đâu trong từ cũng được": the keys of the marks and of the tone at every place after
/// their letters, in both orders.
#[test]
fn a_mark_may_come_anywhere_after_its_letter() {
    law("places of marks", &syllables(), 90_000, |s, check| {
        let n = s.letters.len();
        let mut ways: Vec<Vec<(usize, char)>> = vec![vec![]];
        let first = s.first_vowel() + 1;
        for (from, key) in s.marks.iter().copied().chain(s.tone.map(|t| (first, t))) {
            ways = ways.iter().flat_map(|w| (from..=n).map(move |at| [&w[..], &[(at, key)]].concat())).collect();
        }
        for way in ways {
            // The e of "êch" after its c looks like "recent"
            if s.text.ends_with("êch") && way.iter().any(|k| k.1 == 'e' && k.0 >= n - 1) {
                continue;
            }
            // The d of đ between c and h
            if s.text.ends_with("ch") && way.contains(&(n - 1, 'd')) {
                continue;
            }
            for tone_first in [false, true] {
                let mut keys = String::new();
                for i in 0..=n {
                    keys.extend(i.checked_sub(1).map(|i| s.letters[i]));
                    let here = way.iter().filter(|k| k.0 == i).map(|k| k.1);
                    if tone_first { keys.extend(here.rev()) } else { keys.extend(here) }
                }
                let shown = service(&keys);
                check(s.is(&shown), &|| format!("{keys} gives {shown}, not {} with {:?}", s.text, s.tone));
            }
        }
    });
}

/// ư and ơ with a single key, and ươ with one w.
#[test]
fn short_ways_to_write_the_horn() {
    law("one key for ư and ơ", &syllables(), 5_500, |s, check| {
        let mut full: String = s.text.chars().map(letter).flat_map(|(c, m)| [Some(c), m]).flatten().collect();
        full.extend(s.tone);
        for (long, short) in [("uw", "w"), ("uw", "]"), ("ow", "["), ("uwow", "]["), ("uwow", "uwo"), ("uwow", "uow"), ("uwow", "wow")] {
            if full.contains(long) {
                let keys = full.replacen(long, short, 1);
                let shown = service(&keys);
                check(s.is(&shown), &|| format!("{keys} gives {shown}, not {} with {:?}", s.text, s.tone));
            }
        }
    });
}

/// A wrong letter at any place, then Backspace: as if nothing had happened, also for the end of
/// the word, where English is restored. With the hook too.
#[test]
fn a_wrong_letter_that_is_deleted_leaves_no_trace() {
    law("wrong letters", &syllables(), 1_000_000, |s, check| {
        let keys = s.keys();
        let (want, finished) = (service(&keys), service(&format!("{keys} ")));
        for i in 0..=keys.len() {
            let before = service(&keys[..i]);
            for wrong in "abcdeghiklmnopqrstuvxyzwfj".chars() {
                // Only a key that adds a letter: one Backspace takes it away
                let after = service(&format!("{}{wrong}", &keys[..i]));
                if after.strip_prefix(&before).is_none_or(|rest| rest.chars().count() != 1) {
                    continue;
                }
                let all = format!("{}{wrong}\x08{}", &keys[..i], &keys[i..]);
                check(service(&all) == want && service(&format!("{all} ")) == finished, &|| {
                    format!("{}<{wrong}>{} gives {}, not {want}", &keys[..i], &keys[i..], service(&all))
                });
                if i % 3 == 1 && wrong as u8 % 5 == 0 {
                    check(hook(&format!("{all} ")) == finished, &|| format!("the hook: {all:?} gives {}", hook(&format!("{all} "))));
                }
            }
        }
    });
}

/// The end of the word is deleted, however long, and written again.
#[test]
fn the_end_of_a_word_written_again() {
    law("written again", &syllables(), 100_000, |s, check| {
        let keys = s.keys();
        let shown: Vec<char> = service(&keys).chars().collect();
        for cut in 1..=shown.len() {
            let rest = shown[shown.len() - cut..].iter().map(|&c| letter(tone(c).0)).flat_map(|(c, m)| [Some(c), m]).flatten();
            let all: String = keys.chars().chain(std::iter::repeat_n('\x08', cut)).chain(rest).collect();
            let got = service(&all);
            check(without_tone(&got) == s.text, &|| format!("{all:?} gives {got}, not {}", s.text));
            for end in ["", " ", "\n"] {
                let all = format!("{all}{end}");
                check(hook(&all) == service(&all), &|| format!("{all:?}: hook {}, service {}", hook(&all), service(&all)));
            }
        }
    });
}

#[test]
fn tones_changed_taken_away_and_undone() {
    law("tones", &syllables(), 30_000, |s, check| {
        let Some(tone) = s.tone else { return };
        let (keys, stop) = (s.keys(), s.text.ends_with(['c', 'k', 'p', 't']) || s.text.ends_with("ch"));
        let plain = &keys[..keys.len() - 1];
        for other in "sfrxj".chars().filter(|&o| o != tone && (!stop || o == 's' || o == 'j')) {
            let (got, want) = (service(&format!("{keys}{other}")), service(&format!("{plain}{other}")));
            check(got == want, &|| format!("{keys}{other} gives {got}, not {want}"));
        }
        let got = service(&format!("{keys}z"));
        check(got == s.text, &|| format!("{keys}z gives {got}, not {}", s.text));
        let got = service(&format!("{keys}{tone}"));
        check(got == format!("{}{tone}", s.text), &|| format!("{keys}{tone} gives {got}, not {}{tone}", s.text));
    });
}

/// Any mixture of capitals gives the same letters, and only capitals give only capitals.
#[test]
fn capitals_change_nothing_else() {
    law("capitals", &syllables(), 400_000, |s, check| {
        let keys = format!("{} ", s.keys());
        let want = service(&keys);
        for bits in 0..1u32 << (keys.len() - 1).min(8) {
            let mixed: String = keys.char_indices().map(|(i, c)| if bits >> i & 1 == 1 { c.to_ascii_uppercase() } else { c }).collect();
            let got = service(&mixed);
            check(got.to_lowercase() == want, &|| format!("{mixed} gives {got}"));
        }
        let up = service(&keys.to_uppercase());
        check(up == want.to_uppercase(), &|| format!("{} gives {up}", keys.to_uppercase()));
    });
}

/// What was typed before must not change a word, whatever is between them.
#[test]
fn a_word_does_not_depend_on_the_one_before() {
    let mut words: Vec<String> = include_str!("../../engine/src/common.txt").split_whitespace().map(String::from).collect();
    words.extend(syllables().iter().step_by(41).map(Syllable::keys));
    let words = &words;
    law("two words", words, 800_000, |a, check| {
        for sep in [" ", ", ", ".", "-", "/", "\"", "(", "_", "@", "'", ":", "\n", "  "] {
            let (first, end) = (sep.as_bytes()[0] as char, sep);
            let mut left = service(&format!("{a}{first}"));
            left.pop();
            for b in words.iter().step_by(9) {
                let (got, want) = (service(&format!("{a}{end}{b} ")), format!("{left}{sep}{}", service(&format!("{b} "))));
                check(got == want, &|| format!("{a}{sep}{b} gives {got}, not {want}"));
            }
        }
    });
}

//------------------------------------------------------------------------------
// Whole texts

const TEXTS: &str = include_str!("eval.txt");

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % n
    }
}

/// 0: every mark at once, the tone at the end. 1: the tone after its vowel. 2: marks, then tone
/// at the end. 3: tone, then marks. 4: w for ư. 5: at random.
fn keys_of_word(word: &str, style: usize, r: &mut Random) -> String {
    let (mut letters, mut marks, mut the_tone) = (Vec::new(), Vec::new(), None);
    for c in word.chars() {
        let low = c.to_lowercase().next().unwrap();
        let (plain, t) = tone(low);
        let (base, mark) = letter(plain);
        letters.push(if low == c { base } else { base.to_ascii_uppercase() });
        the_tone = the_tone.or(t.map(|t| (letters.len(), t)));
        marks.extend(mark.map(|m| (letters.len(), m)));
    }
    let n = letters.len();
    let horns = marks.windows(2).position(|m| m[0].1 == 'w' && m[1].1 == 'w' && m[0].0 + 1 == m[1].0);
    if let Some(i) = horns.filter(|_| style > 0) {
        marks.remove(i);
    }
    let mut out = String::new();
    let mut keys: Vec<(usize, char)> = marks.iter().map(|&(at, m)| (if matches!(style, 2 | 3) && m != 'd' { n } else { at }, m)).collect();
    if let Some((at, t)) = the_tone {
        let at = match style { 1 => at, 5 => at + r.below(n - at + 1), _ => n };
        if style == 3 { keys.insert(0, (at, t)) } else { keys.push((at, t)) }
    }
    for (i, c) in letters.iter().enumerate() {
        let after = keys.iter().filter(|k| k.0 == i + 1);
        if style == 4 && c.eq_ignore_ascii_case(&'u') && horns.is_none() && after.clone().any(|k| k.1 == 'w') {
            out.push(if c.is_uppercase() { 'W' } else { 'w' });
            out.extend(after.filter(|k| k.1 != 'w').map(|k| k.1));
            continue;
        }
        out.push(*c);
        out.extend(after.map(|k| k.1));
    }
    out
}

/// Vietnamese as it is written, with names, numbers and English in it.
#[test]
fn whole_texts_in_every_way_of_typing() {
    let lines: Vec<&str> = TEXTS.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    law("texts", &lines, 900, |line, check| {
        for round in 0..24 {
            let mut r = Random(round as u64 * 7919 + line.len() as u64 + 1);
            let mut keys = String::new();
            for word in line.split_inclusive(|c: char| !c.is_alphabetic()) {
                let end = word.char_indices().next_back().filter(|c| !c.1.is_alphabetic()).map_or(word.len(), |c| c.0);
                keys += &keys_of_word(&word[..end], if round < 6 { round } else { r.below(6) }, &mut r);
                keys += &word[end..];
            }
            keys.push('\n');
            for (who, got) in [("service", service(&keys)), ("hook", hook(&keys))] {
                check(got.trim_end() == *line, &|| format!("{who}: {keys:?}\n  gives {got:?}\n  not   {line:?}"));
            }
        }
    });
}

//------------------------------------------------------------------------------
// The keyboard itself

fn seeds(n: u64) -> Vec<u64> {
    match std::env::var("UK_SEED").ok().and_then(|s| s.parse().ok()) {
        Some(one) => vec![one],
        None => (1..=n).collect(),
    }
}

const SAMPLES: &str = "Tieengs Vieetj ddawcj bieetj Nguyeenx window server HOOF CHIS Minh nguwowif dduwowngf text khoong thicsh giwax quas DDAF error";

/// Fast typing: the next key goes down before the last one is released, and Shift is released
/// late or early. The order of the keys that go down is all that counts.
#[test]
fn keys_that_overlap() {
    law("overlapping keys", &seeds(6_000), 6_000, |&seed, check| {
        let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let words: Vec<&str> = SAMPLES.split(' ').collect();
        let text: String = (0..6).map(|_| format!("{} ", words[r.below(words.len())])).collect();
        let (mut core, mut screen) = (HookCore::default(), Screen::default());
        let mut held: Vec<u8> = Vec::new();
        let mut time = 1000;
        let shift_key = [vk::LSHIFT, vk::RSHIFT][r.below(2)];
        let mut step = |core: &mut HookCore, screen: &mut Screen, vk: u8, down: bool, shift: bool, ch: u8| {
            time += 7;
            event(core, screen, KeyEvent { vk, down, shift, time, ..KeyEvent::default() }, ch)
        };
        for c in text.bytes() {
            let (key, shift) = key_of(c);
            // The same key, or Shift, must have been released
            while held.len() > r.below(4) || held.contains(&key) {
                let up = held.remove(if held.contains(&key) { held.iter().position(|&h| h == key).unwrap() } else { r.below(held.len()) });
                step(&mut core, &mut screen, up, false, shift, 0);
            }
            let is_held = held.contains(&shift_key);
            if shift != is_held {
                held.retain(|&h| h != shift_key);
                step(&mut core, &mut screen, shift_key, shift, is_held, 0);
                if shift {
                    held.push(shift_key);
                }
            }
            step(&mut core, &mut screen, key, true, shift, c);
            held.push(key);
        }
        for up in held.drain(..) {
            step(&mut core, &mut screen, up, false, false, 0);
        }
        let want = service(&text);
        check(screen.string() == want && screen.held.is_empty(), &|| {
            format!("seed {seed}: {text:?} gives {:?}, not {want:?}; still held {:?}", screen.string(), screen.held)
        });
    });
}

/// Anything at all is done with the keyboard, in programs and in games. When every key is
/// released none is held in the program, a combination with Ctrl, Alt or Win is never changed,
/// and only what was typed since the word began can be deleted.
#[test]
fn whatever_is_pressed() {
    const KEYS: &[u8] = b"AAEEOOUUWWDDSFRXJZNGHTCIY  \x08\x08\r\t\x1B\x25\x27\x2E123\x74\x75\x76\x77\x78\xDB\xDD\xBC\xBE\x60\x65";
    const MODIFIERS: [u8; 8] = [vk::LSHIFT, vk::RSHIFT, vk::LCONTROL, vk::RCONTROL, vk::LMENU, vk::RMENU, vk::LWIN, vk::CAPITAL];
    law("random keyboards", &seeds(4_000), 1_500_000, |&seed, check| {
        let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut core, mut screen) = (HookCore::default(), Screen::default());
        core.settings.switch_key = if r.below(2) == 0 { SwitchKey::CtrlShift } else { SwitchKey::AltZ };
        core.settings.spell_check = r.below(4) > 0;
        let is_game = r.below(4) == 0;
        core.set_app(App { hwnd: 1, is_game, fix_autocomplete: r.below(2) == 0, chat_keys: [vk::RETURN, b'Y', 0, 0, 0, 0, 0, 0], ..App::default() });
        // It was there before
        let old: Vec<u16> = "đã có sẵn: tiêng".encode_utf16().collect();
        screen.text = old.clone();
        let (mut held, mut time): (Vec<u8>, u32) = (Vec::new(), u32::MAX - 20_000);
        let mut last = (0, 0);
        for _ in 0..400 {
            time = time.wrapping_add([5, 30, 90, 700][r.below(4)]);
            let on = |keys: &[u8], list: &[u8]| keys.iter().any(|k| list.contains(k));
            let (key, down) = match r.below(10) {
                0..=3 if !held.is_empty() => (held.remove(r.below(held.len())), false),
                // Windows repeats only the key pressed last, and waits 1 s at most
                4 if held.contains(&last.0) && time.wrapping_sub(last.1) <= 1000 => (last.0, true),
                5 => (MODIFIERS[r.below(8)], true),
                _ => (KEYS[r.below(KEYS.len())], true),
            };
            if down {
                if !held.contains(&key) {
                    held.push(key);
                } else if last.0 != key || time.wrapping_sub(last.1) > 1000 {
                    continue;
                }
                last = (key, time);
            }
            // The keys as they were before this event, like GetAsyncKeyState in the hook
            let others: Vec<u8> = held.iter().copied().filter(|&k| k != key).collect();
            let e = KeyEvent {
                vk: key,
                down,
                time,
                shift: on(&others, &[vk::LSHIFT, vk::RSHIFT]),
                ctrl: on(&others, &[vk::LCONTROL, vk::RCONTROL]),
                alt: on(&others, &[vk::LMENU, vk::RMENU]),
                win: on(&others, &[vk::LWIN]),
                ..KeyEvent::default()
            };
            let combination = e.win || e.ctrl != e.alt;
            let ch = match key {
                b'A'..=b'Z' if e.shift => key,
                b'A'..=b'Z' => key + 32,
                b' ' | b'1'..=b'3' => key,
                0xDB => b'[',
                0xDD => b']',
                0xBC => b',',
                0xBE => b'.',
                0x60 | 0x65 => key - 0x30,
                _ => 0,
            };
            // Enter ends the line, and nothing below it may be touched
            let (sent, length) = (screen.sent, screen.text.len());
            let blocked = event(&mut core, &mut screen, e, if combination || !down { 0 } else { ch });
            if key != vk::BACK {
                check(screen.text.starts_with(&old[..old.len().min(length)]), &|| {
                    format!("seed {seed}: key {key:#x} has changed the text before: {:?}", screen.string())
                });
            } else if screen.text.len() < old.len() {
                screen.text = old.clone(); // the user deletes it himself
                core.reset_word();
            }
            let ours = down && e.ctrl && e.shift && (vk::F5..=vk::F9).contains(&key);
            check(!combination || !down || screen.sent == sent && (!blocked || ours || (vk::F5..=vk::F9).contains(&key)), &|| {
                format!("seed {seed}: a combination with {key:#x} was changed")
            });
            if r.below(60) == 0 {
                core.reset_word(); // a click
            }
            if r.below(150) == 0 {
                // Another desktop is shown: the program and the hook see no release of the keys
                held.clear();
                screen.held.clear();
                core.reset_word();
            }
            if held.is_empty() {
                check(screen.held.is_empty(), &|| format!("seed {seed}: {:x?} is stuck in the program", screen.held));
            }
        }
    });
}

/// A shortcut works once, however long it is held, and whichever key is released first.
#[test]
fn a_shortcut_that_is_held() {
    for key in vk::F5..=vk::F9 {
        for is_game in [false, true] {
            for ctrl_first in [false, true] {
                let (mut core, mut screen) = (HookCore::default(), Screen::default());
                core.settings.vietnamese = false;
                core.set_app(App { hwnd: 1, is_game, text_service: true, ..App::default() });
                let mut e = KeyEvent { vk: key, ctrl: true, shift: true, down: true, time: 5000, ..KeyEvent::default() };
                let first = event(&mut core, &mut screen, e, 0);
                let after = (screen.notices.clone(), screen.converted, core.settings.vietnamese, core.chat_open());
                for i in 0..90 {
                    e.time += if i == 0 { 1000 } else { 33 };
                    if ctrl_first && i == 60 {
                        (e.ctrl, e.shift) = (false, false);
                    }
                    assert_eq!(event(&mut core, &mut screen, e, 0), first, "F{} repeated", key - vk::F5 + 5);
                }
                let now = (screen.notices.clone(), screen.converted, core.settings.vietnamese, core.chat_open());
                assert!(after == now, "F{} works {} times when it is held", key - vk::F5 + 5, screen.notices.len());
                event(&mut core, &mut screen, KeyEvent { down: false, ..e }, 0);
                assert!(screen.held.is_empty() || !first);
                // It works again when it is pressed again
                e = KeyEvent { ctrl: true, shift: true, time: e.time + 400, ..e };
                event(&mut core, &mut screen, e, 0);
                assert!(!first || screen.notices.len() + screen.converted > after.0.len() + after.1);
            }
        }
    }
}

/// Ctrl+Shift+F8 opens something on another desktop (UAC, Ctrl+Alt+Del), which gets the release.
/// The next F8 is for the program, and must not stay down there.
#[test]
fn a_release_that_was_never_seen() {
    for pause in [2_000, 60_000] {
        let (mut core, mut screen) = (HookCore::default(), Screen::default());
        let e = KeyEvent { vk: vk::F8, ctrl: true, shift: true, down: true, time: 100, ..KeyEvent::default() };
        assert!(event(&mut core, &mut screen, e, 0));
        let e = KeyEvent { ctrl: false, shift: false, time: 100 + pause, ..e };
        assert!(!event(&mut core, &mut screen, e, 0), "the key of the program");
        event(&mut core, &mut screen, KeyEvent { down: false, ..e }, 0);
        assert!(screen.held.is_empty(), "F8 is stuck");
    }
}

/// Windows refuses to send, or has not waited for the hook. The letter then comes from the key
/// itself: never twice, never lost.
#[test]
fn when_windows_does_not_help() {
    law("failures", &seeds(6_000), 100_000, |&seed, check| {
        let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let (mut core, mut screen) = (HookCore::default(), Screen::default());
        let words: Vec<&str> = SAMPLES.split(' ').collect();
        let text: String = (0..4).map(|_| format!("{} ", words[r.below(words.len())])).collect();
        for c in text.bytes() {
            let (vk, shift) = key_of(c);
            (screen.fail, screen.late) = (r.below(6) == 0, r.below(12) == 0);
            let trouble = screen.fail || screen.late;
            let before = screen.text.clone();
            let e = KeyEvent { vk, shift, down: true, ..KeyEvent::default() };
            let blocked = event(&mut core, &mut screen, e, c);
            if trouble && !blocked {
                let ok = screen.text.strip_prefix(&before[..]) == Some(&[c as u16][..]);
                check(ok, &|| format!("seed {seed}: after {:?} the key {:?} gives {:?}", String::from_utf16_lossy(&before), c as char, screen.string()));
            }
            check(!(trouble && blocked && screen.late), &|| format!("seed {seed}: the program had the key {:?} already", c as char));
            event(&mut core, &mut screen, KeyEvent { down: false, ..e }, 0);
        }
        // Everything works again
        (screen.fail, screen.late) = (false, false);
        let length = screen.text.len();
        for c in " tieengs ".bytes() {
            let e = KeyEvent { vk: key_of(c).0, down: true, ..KeyEvent::default() };
            event(&mut core, &mut screen, e, c);
        }
        let end = String::from_utf16(&screen.text[length..]).unwrap();
        check(end == " tiếng ", &|| format!("seed {seed}: later {end:?}"));
    });
}

/// The hook delays the keyboard of the whole system. Also in the worst case: a very long word.
#[test]
fn no_key_waits() {
    let mut core = HookCore::default();
    let mut screen = Screen::default();
    let mut times: Vec<Duration> = Vec::new();
    let words = SAMPLES.repeat(40) + &"nguwowif".repeat(500) + &"a".repeat(3000) + &"as".repeat(2000) + " ";
    for c in words.bytes() {
        let (vk, shift) = key_of(c);
        let e = KeyEvent { vk, shift, down: true, ..KeyEvent::default() };
        let start = Instant::now();
        event(&mut core, &mut screen, e, c);
        times.push(start.elapsed());
    }
    times.sort();
    let (middle, most) = (times[times.len() / 2], times[times.len() * 999 / 1000]);
    println!("one key: {middle:?} usually, {most:?} for the slowest of a thousand");
    assert!(most < Duration::from_millis(10), "{most:?}"); // usually far less, but this computer may be busy
}
