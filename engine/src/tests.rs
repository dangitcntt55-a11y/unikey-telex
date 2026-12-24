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
            b'\n' => e.end_word(spell),
            _ => e.key(c, spell),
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
    for word in ["window ", "server ", "text ", "email ", "github ", "expect\n", "a[1] ", "1w "] {
        assert_eq!(typed(word), word);
    }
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
}

#[test]
fn capitals_are_single_characters() {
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
