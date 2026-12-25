//! The C++ version was recorded before it was removed; the Rust version must do the same.
//! The recordings are in tests/recordings. With UK_RECORDINGS=folder others are replayed too.
//!
//! If a behaviour is changed on purpose, the lines that differ must be edited or removed there.
//! With UK_DIFF=folder they are written there, as they were and as they are.
//!
//! Changed since then: a finished word that is no Vietnamese one is shown as typed (4.2.0). After
//! 4.8.0: "passcode", what Backspace leaves behind, and the character before a word (100w).
//! After 4.9.1: "khics" shows "khíc" on the way to "khích", and is "khics" again when it is finished.

use std::fmt::Write;
use std::path::PathBuf;
use ukcore::composer::Composer;
use ukcore::games::{self, AppInfo, GameRule};
use ukcore::hook::*;
use ukcore::link::{owner_id, Answer, LinkView};

fn files(kind: &str) -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/recordings")];
    folders.extend(std::env::var_os("UK_RECORDINGS").map(PathBuf::from));
    let mut found = Vec::new();
    for f in folders {
        for e in std::fs::read_dir(&f).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().unwrap().to_string_lossy().starts_with(kind) {
                found.push(p);
            }
        }
    }
    assert!(!found.is_empty(), "no recording of {kind}");
    found
}

/// Replays each file in its own thread. `check` returns what the Rust version does for a line,
/// written like the recording.
fn replay<S: Default>(kind: &str, check: impl Fn(&mut S, &str) -> String + Sync) {
    let total = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for path in files(kind) {
            let (check, total) = (&check, &total);
            scope.spawn(move || {
                let data = std::fs::read_to_string(&path).unwrap();
                let mut state = S::default();
                let mut bad = 0;
                let mut diff = String::new();
                for (n, line) in data.lines().enumerate() {
                    let got = check(&mut state, line);
                    if got != line {
                        bad += 1;
                        write!(diff, "{n}\n{line}\n{got}\n").unwrap();
                        if bad <= 5 {
                            println!("{}:{}\n  C++  {line}\n  Rust {got}", path.display(), n + 1);
                        }
                    }
                }
                total.fetch_add(data.lines().count(), std::sync::atomic::Ordering::Relaxed);
                if let Some(folder) = std::env::var_os("UK_DIFF") {
                    std::fs::write(PathBuf::from(folder).join(path.file_name().unwrap()), diff).unwrap();
                }
                assert_eq!(bad, 0, "lines that differ in {}", path.display());
            });
        }
    });
    println!("{kind}: {} lines", total.into_inner());
}

fn hex(text: &[u16]) -> String {
    if text.is_empty() {
        return "-".into();
    }
    text.iter().fold(String::new(), |mut s, c| {
        write!(s, "{c:04x}").unwrap();
        s
    })
}

fn bytes(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
}

fn keys(k: &[u8]) -> String {
    k.iter().map(|b| format!("{b:02x}")).collect()
}

//------------------------------------------------------------------------------
#[derive(Default)]
struct Recorder {
    ch: Char,
    late: bool,
    service: u8,
    log: String,
}

impl Env for Recorder {
    fn translate(&mut self, _: &KeyEvent) -> Char {
        self.ch
    }
    fn send(&mut self, e: &Edit) -> bool {
        let text: String = e.text.iter().map(|c| format!("{c:04x}")).collect();
        write!(self.log, " s{:x},{},{},{}", e.filler, e.backs, text, e.resend.is_some() as u8).unwrap();
        true
    }
    fn late(&mut self, _: &KeyEvent) -> bool {
        self.late
    }
    fn ask_service(&mut self, _: &KeyEvent, wanted: bool, may_start: bool) -> Service {
        write!(self.log, " q{}{}", wanted as u8, may_start as u8).unwrap();
        match (wanted, self.service) {
            (true, 1) => Service::LetThrough,
            (true, 2) => Service::SentAgain,
            _ => Service::No,
        }
    }
    fn notify(&mut self, n: Notice) {
        let (code, param) = match n {
            Notice::ShowPanel => (103, 0),
            Notice::ModeChanged => (106, 0),
            Notice::ToggleGame => (107, 0),
            Notice::ChatToggled(open) => (108, open as u8),
            Notice::Report => (109, 0), // not in the version in C++
            Notice::NotConverted => (110, 0), // the same
        };
        write!(self.log, " n{code},{param}").unwrap();
    }
}

#[test]
fn hook() {
    replay("hook", |(core, env): &mut (HookCore, Recorder), line| {
        let f: Vec<&str> = line.split([' ', '>']).filter(|s| !s.is_empty()).collect();
        let num = |i: usize| f[i].parse::<u32>().unwrap();
        let on = |i: usize| f[i] == "1";
        match f[0] {
            "K" => {
                let mods = num(5);
                let vk = u8::from_str_radix(f[1], 16).unwrap();
                env.ch = Char { ascii: num(3) as u8, remapped: on(4) };
                env.late = on(7);
                env.service = num(8) as u8;
                env.log.clear();
                let e = KeyEvent {
                    vk,
                    scan: vk as u32 ^ 0x55,
                    time: num(6),
                    down: on(2),
                    shift: mods & 1 != 0,
                    ctrl: mods & 2 != 0,
                    alt: mods & 4 != 0,
                    win: mods & 8 != 0,
                    ..KeyEvent::default()
                };
                let blocked = core.on_key(&e, env) as u8;
                let head = &line[..=line.find('>').unwrap()];
                format!("{head}{blocked} {} {}{}", core.settings.vietnamese as u8, core.chat_open() as u8, env.log)
            }
            "A" => {
                let mut app = App {
                    hwnd: num(1) as isize,
                    is_game: on(2),
                    fix_autocomplete: on(3),
                    text_service: on(4),
                    ..App::default()
                };
                let k = bytes(f[5]);
                app.chat_keys[..k.len()].copy_from_slice(&k);
                core.set_app(app);
                line.into()
            }
            "R" => {
                core.reset_word();
                line.into()
            }
            "O" => {
                core.settings = Settings {
                    vietnamese: on(1),
                    spell_check: on(2),
                    game_mode: on(3),
                    switch_key: if on(4) { SwitchKey::AltZ } else { SwitchKey::CtrlShift },
                };
                line.into()
            }
            _ => panic!("{line}"),
        }
    });
}

#[test]
fn words() {
    replay("words", |_: &mut (), line| {
        let mut parts = line.split(' ');
        let (head, spell) = (parts.next().unwrap(), parts.next().unwrap());
        let mut c = Composer::new(spell == "1");
        let mut out = format!("{head} {spell}");
        for item in parts {
            let key = bytes(&item[..2])[0];
            let mut inside = true;
            match key {
                8 => {
                    c.backspace();
                }
                13 => c.end(None),
                _ => inside = c.key(key, None),
            }
            let sep = if inside { ':' } else { '!' };
            write!(out, " {key:02x}{sep}{}", hex(c.text())).unwrap();
            if !inside {
                c.reset();
            }
        }
        out
    });
}

/// "syl keys shown finished"
#[test]
fn syllables() {
    replay("syl", |_: &mut (), line| {
        let k = line.split(' ').nth(1).unwrap();
        let mut c = Composer::new(true);
        k.bytes().for_each(|b| {
            c.key(b, None);
        });
        let shown = hex(c.text());
        c.key(b' ', None);
        format!("Y {k} {shown} {}", hex(c.text()))
    });
}

#[test]
fn link() {
    let owners = [0, owner_id(10, 1), owner_id(20, 2), owner_id(10, 3)];
    replay("link", |v: &mut LinkView, line| {
        use std::sync::atomic::Ordering::SeqCst;
        let f: Vec<&str> = line.split([' ', '>']).filter(|s| !s.is_empty()).collect();
        let n = |i: usize| f[i].parse::<usize>().unwrap();
        let head = match f[0] {
            "C" => {
                if n(1) > 0 {
                    v.claim(owners[n(1)]);
                }
                format!("C {}", n(1))
            }
            "D" => {
                if n(1) > 0 {
                    v.release(owners[n(1)]);
                }
                format!("D {}", n(1))
            }
            "M" => {
                v.answered.store(v.turn.load(SeqCst), SeqCst);
                "M 0".into()
            }
            _ => {
                let answer = match v.give_key(n(1) == 1, n(2) as u32, n(3) == 1, 0) {
                    Answer::Hook | Answer::Silent => 0,
                    Answer::Service => 1,
                    Answer::Start(turn) => {
                        assert_eq!(turn as i32, v.turn.load(SeqCst));
                        2
                    }
                };
                format!("G {} {} {} {answer}", n(1), n(2), n(3))
            }
        };
        let (o, d) = (v.owner.load(SeqCst), v.driver.load(SeqCst));
        format!("{head} >{o} {d} {} {}", v.turn.load(SeqCst), v.answered.load(SeqCst))
    });
}

#[test]
fn games() {
    replay("games", |_: &mut (), line| {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "P" {
            let text: Vec<u16> = if f[1] == "-" {
                vec![]
            } else {
                bytes(f[1]).chunks(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect()
            };
            return match games::parse_rule(&String::from_utf16(&text).unwrap()) {
                Some(r) => format!("P\t{}\t1\t{}\t{}\t{}", f[1], r.is_game as u8, r.exe, keys(&r.keys)),
                None => format!("P\t{}\t0\t", f[1]),
            };
        }
        let flags: u8 = f[4].parse().unwrap();
        let info = AppInfo {
            path: f[1].into(),
            exe: f[2].into(),
            window_class: f[3].into(),
            fullscreen: flags & 1 != 0,
            d3d_fullscreen: flags & 2 != 0,
            known_by_windows: flags & 4 != 0,
        };
        let rules: Vec<GameRule> = f[5]
            .split(';')
            .filter(|s| !s.is_empty())
            .map(|s| {
                let (exe, k) = s.split_once('=').unwrap();
                GameRule {
                    exe: exe.trim_start_matches('!').into(),
                    is_game: !exe.starts_with('!'),
                    keys: bytes(k),
                    slow: false,
                }
            })
            .collect();
        let d = games::decide_game(&info, &rules);
        format!(
            "{}\t{}\t{}\t{}\t{}",
            f[..6].join("\t"),
            d.is_game as u8,
            keys(&d.keys),
            games::needs_autocomplete_fix(f[2]) as u8,
            games::is_game_by_name(f[2], &rules) as u8
        )
    });
}
