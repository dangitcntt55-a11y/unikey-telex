//! `cargo test`. The recordings of the C++ version are replayed in core/tests.
use super::*;

/// Types the keys in an imaginary program. \x08 is Backspace, \n is Enter.
fn typed_with(keys: &str, spell: bool) -> String {
    let mut e = Engine::default();
    let mut text: Vec<u16> = Vec::new();
    for c in keys.bytes() {
        let out = match c {
            8 => {
                e.backspace();
                text.pop();
                continue;
            }
            b'\n' => e.end_word(spell, &mut ()),
            _ => e.key(c, spell, &mut ()),
        };
        assert!(out.backs <= text.len(), "too many characters deleted in {keys}");
        text.truncate(text.len() - out.backs);
        text.extend_from_slice(&out.text);
        if !out.handled || out.resend {
            text.push(c as u16);
        }
    }
    String::from_utf16(&text).unwrap()
}

fn typed(keys: &str) -> String {
    typed_with(keys, true)
}

#[test]
fn words() {
    for (keys, want) in [
        ("tieengs Vieetj", "tiếng Việt"),
        ("DDAF NAWNGX", "ĐÀ NẴNG"),
        ("nguwowif dduwowngf", "người đường"),
        ("nguoiwf dangd", "người đang"),
        ("toans tosan toasn", "toán toán toán"),
        ("thuowr huow", "thuở huơ"),
        ("quaan giuowngf gif", "quân giường gì"),
        ("hoaf thuyr", "hòa thủy"),
        ("ddc ddt NDD", "đc đt NĐ"),
        ("zaajy Krongo DDawks", "zậy Krông Đắk"),
        ("w ] [ W", "ư ư ơ Ư"),
    ] {
        assert_eq!(typed(keys), want, "{keys}");
    }
}

#[test]
fn undo() {
    for (keys, want) in [("ass", "as"), ("eee", "ee"), ("ddd", "dd"), ("ww", "w"), ("aww", "aw"), ("xooong", "xoong")] {
        assert_eq!(typed(keys), want, "{keys}");
    }
}

#[test]
fn english_is_restored() {
    for word in [
        "window ", "server ", "text ", "email ", "github ", "expect\n", "a[1] ", "1w ", "Error ", "PASSWORD\n",
        "office. ", "coffee, ", "tests ", "uses ", "corridor ", "tomorrow ", "worry ", "keep ", "more ", "does ",
        "down ", "her ", "or ", "www.", "data ",
    ] {
        assert_eq!(typed(word), word);
    }
}

#[test]
fn a_mark_undone_on_purpose() {
    for (keys, want) in [
        ("tesst ", "test "), ("off ", "of "), ("ass ", "as "), ("carr ", "car "), ("terrm ", "term "),
        ("xooong ", "xoong "), ("seee ", "see "), ("buss\n", "bus\n"),
    ] {
        assert_eq!(typed(keys), want);
    }
}

/// Twice the same letter in a word that nobody would write with a mark, and tones before c, p, t.
#[test]
fn english_with_double_letters_and_plurals() {
    for word in [
        "passcode ", "offload ", "tariff ", "errorCode ", "parts ", "charts ", "texts ", "lifts ", "quartz ", "hertz ",
        "ddns ", "isn't ", "won't ", "arr[0] ", "browser ",
    ] {
        assert_eq!(typed(word), word);
    }
    assert_eq!(typed("brow"), "brow", "no mark on the way either");
    assert_eq!(typed("loops roots isn won "), "lốp rốt ín ươn ");
}

/// There is no "ic" with a tone, but it is the way to "ich" and "êch".
#[test]
fn a_tone_before_the_last_h() {
    for (keys, want) in [
        ("thicsh licjh leecjh ", "thích lịch lệch "), ("thichs lichj leechj ", "thích lịch lệch "),
        ("DDICSH ", "ĐÍCH "), ("thicssh ", "thicsh "),
        // Without the h it was no Vietnamese word
        ("pics ", "pics "), ("khics ", "khics "), ("topics comics ", "topics comics "), ("csharp ", "csharp "),
    ] {
        assert_eq!(typed(keys), want, "{keys}");
    }
}

/// The i belongs to the consonant: one w is enough, like in "thuwa".
#[test]
fn one_w_after_gi() {
    for (keys, want) in [("giwax ", "giữa "), ("giwowngf ", "giường "), ("giwa ", "giưa "), ("Giwax ", "Giữa ")] {
        assert_eq!(typed(keys), want, "{keys}");
    }
}

#[test]
fn abbreviations_and_names() {
    for (keys, want) in [
        ("ddkm bdds vddv hddqt HDDND ", "đkm bđs vđv hđqt HĐND "), ("Braau Hree Mnoong ", "Brâu Hrê Mnông "),
        ("bafcj dduwocwj thuwor huwo ", "bạc được thuở huơ "), ("uoww thuoww ", "uow thuow "),
    ] {
        assert_eq!(typed(keys), want);
    }
}

/// Mistakes, chats and names are not turned into raw keys.
#[test]
fn vietnamese_that_is_in_no_dictionary() {
    for (keys, want) in [
        ("sawrn chawxng hawxn giuwr ", "sẳn chẵng hẵn giử "),
        ("bieet dduwowc ddeets ", "biêt đươc đết "),
        ("zaayj dzoo ruif nhiuf hoongr ", "zậy dzô rùi nhìu hổng "),
        ("uwfm myf Hoongf Koong ", "ừm mỳ Hồng Kông "),
        ("kaan puwf ddeejp ddoes ", "kân pừ đệp đóe "),
        ("ddeso ddeejt vax ", "đéo đệt vã "),
        ("DDawsk Lawsk Kroong Kreest ", "Đắk Lắk Krông Krết "),
    ] {
        assert_eq!(typed(keys), want);
    }
}

/// Every syllable of the list, with every tone, typed in three ways.
#[test]
fn vietnamese_syllables_stay() {
    let mut count = 0;
    let mut bad = Vec::new();
    for line in syllable::REAL.lines() {
        let (rime, initials) = line.split_once(' ').unwrap();
        for initial in initials.split(' ') {
            let syllable = format!("{}{rime}", initial.trim_matches('_'));
            for tone in ["", "s", "f", "r", "x", "j"] {
                if rime.ends_with(['c', 'k', 'p', 't']) || rime.ends_with("ch") {
                    if matches!(tone, "f" | "r" | "x") {
                        continue;
                    }
                }
                let (mut plain, mut full, mut marks) = (String::new(), String::new(), String::new());
                for c in syllable.chars() {
                    let (base, mark) = match c {
                        'ă' => ('a', "w"), 'â' => ('a', "a"), 'ê' => ('e', "e"), 'ô' => ('o', "o"),
                        'ơ' => ('o', "w"), 'ư' => ('u', "w"), 'đ' => ('d', "d"), _ => (c, ""),
                    };
                    plain.push(base);
                    full.push(base);
                    full += mark;
                    if !marks.contains(mark) {
                        marks += mark;
                    }
                }
                let end = plain.rfind(['a', 'e', 'i', 'o', 'u', 'y']).unwrap() + 1;
                let early = format!("{}{marks}{tone}{}", &plain[..end], &plain[end..]);
                for keys in [format!("{full}{tone}"), early, format!("{plain}{marks}{tone}")] {
                    let (shown, finished) = (typed(&keys), typed(&format!("{keys} ")));
                    count += 1;
                    if finished.trim_end() != shown && !english::is_word(keys.as_bytes()) {
                        bad.push(format!("{syllable}:{keys}:{shown}>{finished}"));
                    }
                }
            }
        }
    }
    assert!(count > 40_000, "{count}");
    assert!(bad.is_empty(), "{} {}", bad.len(), bad.join(" "));
}

/// 442 common words of English and of computers. Those that are left are Vietnamese too: "test"
/// is "tét". There were 103 before version 4.2.0.
#[test]
fn common_english_words() {
    let words = include_str!("common.txt").split_whitespace();
    let bad: Vec<_> = words.filter(|w| typed(&format!("{w} ")).trim_end() != *w).collect();
    assert!(bad.len() <= 59, "{} {bad:?}", bad.len());
}

#[test]
fn the_lists() {
    for w in english::WORDS.split_whitespace() {
        assert!(w.bytes().all(|c| c.is_ascii_lowercase()), "{w}");
        assert_eq!(typed(&format!("{w} ")).trim_end(), w);
        assert_eq!(typed(&format!("{} ", w.to_uppercase())).trim_end(), w.to_uppercase());
    }
    assert_eq!(pack(b"Test"), pack(b"test"));
    assert_eq!(unpack(pack(b"abcdefghijyz").unwrap()), "abcdefghijyz");
    assert!(pack(b"a").is_none() && pack(b"abcdefghijklm").is_none() && pack(b"a1").is_none());
}

#[test]
fn without_spell_check() {
    assert_eq!(typed_with("text ", false), "tẽt ");
}

#[test]
fn backspace_forgets_one_character() {
    assert_eq!(typed("toans\x08\x08i"), "toi");
    assert_eq!(typed("ee\x08e"), "e");
    assert_eq!(typed("ab cd\x08\x08\x08c"), "abc");
    // The key of the mark twice by accident, or a wrong letter inside ươ
    assert_eq!(typed("tieengss\x08s tooiss\x08f diss\x08play "), "tiếng tồi diplay ");
    assert_eq!(typed("nguwop\x08wif thuowm\x08 dduwowcj, \x08\x08 "), "người thuơ được ");
    assert_eq!(typed("offer\x08 toans\x08 tex\x08ext windo\x08ow "), "ofe toá text window ");
}

const VOWEL_LETTERS: &str = "áàảãạâấầẩẫậăắằẳẵặéèẻẽẹêếềểễệíìỉĩịóòỏõọôốồổỗộơớờởỡợúùủũụưứừửữựýỳỷỹỵ";

/// The caret is put back after a word, or the word is there already.
#[test]
fn a_word_in_the_program() {
    let go_on = |word: &str, keys: &str| {
        let mut text: Vec<u16> = word.encode_utf16().collect();
        let mut e = Engine::resume(&text)?;
        for c in keys.bytes() {
            let out = e.key(c, true, &mut ());
            text.truncate(text.len() - out.backs);
            text.extend_from_slice(&out.text);
            if !out.handled || out.resend {
                text.push(c as u16);
            }
        }
        Some(String::from_utf16(&text).unwrap())
    };
    for (word, keys, want) in [
        ("tiêng", "s ", "tiếng "), ("TIÊNG", "s", "TIẾNG"), ("dang", "d", "đang"), ("Nguyên", "x ", "Nguyễn "),
        ("tiên", "gs", "tiếng"), ("mo", "re ", "more "), ("tiếng", "f", "tiềng"), ("nguoi", "wf", "người"),
        ("đương", "f", "đường"), ("tiếng", "s", "tiêngs"), ("tiếng", "z", "tiêng"),
    ] {
        assert_eq!(go_on(word, keys).as_deref(), Some(want), "{word} {keys}");
    }
    assert!(go_on("ab1", "s").is_none() && go_on("", "s").is_none() && go_on("abcdefghijk", "s").is_none());
}

#[test]
fn capitals_are_single_characters() {
    for s in "aZđĐ".encode_utf16().chain(VOWEL_LETTERS.encode_utf16()) {
        assert_eq!(Sym::read(s).unwrap().to_utf16(), s);
        let up = char::from_u32(s as u32).unwrap().to_uppercase().next().unwrap() as u16;
        assert_eq!(Sym::read(up).unwrap().to_utf16(), up);
    }
    assert!("1 .ñçßдı_".encode_utf16().all(|c| Sym::read(c).is_none()));
    for base in *b"aeiouyd" {
        for mark in [Mark::None, Mark::Circumflex, Mark::Horn, Mark::Breve, Mark::Dbar] {
            for tone in 0..6 {
                let s = Sym { base, mark, tone, upper: false };
                let lower = char::from_u32(s.to_utf16() as u32).unwrap();
                let upper = char::from_u32(Sym { upper: true, ..s }.to_utf16() as u32).unwrap();
                assert_eq!(lower.to_uppercase().collect::<Vec<_>>(), [upper]);
            }
        }
    }
}

/// Whatever is typed, the engine never panics and knows what is on the screen.
#[test]
fn any_keys() {
    let mut seed = 12345u32;
    let mut next = move || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (seed >> 16) as usize
    };
    let usual = b"aaaeeiooouuuyywwddssfrxjznnghtcm[]{} \x08.\n";
    for round in 0..200 {
        // some rounds have no space at all: very long words
        let set = if round % 5 == 0 { &usual[..32] } else { &usual[..] };
        let keys: String = (0..2000)
            .map(|_| if next() % 20 == 0 { (32 + next() % 95) as u8 } else { set[next() % set.len()] } as char)
            .collect();
        typed_with(&keys, round % 4 != 0);
    }
}

#[test]
fn thousands_of_tones_in_one_word() {
    let keys = "a".to_string() + &"sf".repeat(5000);
    assert!(!typed(&keys).is_empty());
}
