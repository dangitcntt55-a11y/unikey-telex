//! The edit controls that programs really use, with the hook and the text service together: the
//! old ones without TSF (the name of a file in Explorer, "Run", "File name", WinForms), and a
//! RichEdit next to them. What counts is the text that the program sees when it treats a key.
//!
//! Each group runs in a program of its own, all at the same time. UK_SEED=n repeats a run.

mod bench;
use bench::*;
use std::sync::atomic::{AtomicBool, AtomicUsize};
use windows::Win32::Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT};
use windows::Win32::System::ApplicationInstallationAndServicing::*;
use windows::Win32::System::StationsAndDesktops::{GetThreadDesktop, HDESK};
use windows::Win32::System::Threading::GetCurrentThreadId;

type Group = fn(&mut Joint, &mut Program);
const GROUPS: [(&str, Group); 6] = [
    ("which", which_controls),
    ("names", names_of_files),
    ("suggestions", suggestions),
    ("anywhere", anywhere),
    ("moving", moving),
    ("refusing", refusing),
];

const RETURN: char = '\n';

//------------------------------------------------------------------------------
// The controls

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Of user32
    Edit,
    /// Of comctl32 version 6, like in Explorer
    Themed,
    /// The same with a class of the program, like WinForms, Delphi, MFC
    Own,
    OwnThemed,
    /// Inside of a combo box, like "Run" and "File name"
    Combo,
    ComboThemed,
    Rich,
}
use Kind::*;
const OLD: [Kind; 6] = [Edit, Themed, Own, OwnThemed, Combo, ComboThemed];

/// What the program saw when it received Enter, Tab or Esc.
static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
/// The control shows a suggestion after each letter, and selects it.
static SUGGESTS: AtomicBool = AtomicBool::new(false);
static CONTROLS: AtomicUsize = AtomicUsize::new(0);
const SUGGESTIONS: [&str; 6] = ["thư viện ảnh", "tiếng việt.docx", "đà nẵng 2026", "thuong hieu", "window", "ngườ"];

fn text_of(w: HWND) -> String {
    let mut b = [0u16; 8000];
    let n = unsafe { GetWindowTextW(w, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n]).replace("\r\n", "\n").replace('\r', "\n")
}

/// The program around the control: it treats a key before the control does.
unsafe extern "system" fn program(w: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_KEYDOWN && matches!(a.0 as u8, vk::RETURN | vk::TAB | vk::ESCAPE) {
        SEEN.lock().unwrap().push(text_of(w));
    }
    let old: WNDPROC = std::mem::transmute(GetWindowLongPtrW(w, GWLP_USERDATA));
    let r = CallWindowProcW(old, w, m, a, l);
    if m == WM_CHAR && a.0 > 32 && SUGGESTS.load(SeqCst) {
        let typed = text_of(w);
        let n = typed.encode_utf16().count();
        let at_end = SendMessageW(w, 0xB0, None, None).0 as u32 >> 16 == n as u32; // EM_GETSEL
        if let Some(rest) = SUGGESTIONS.iter().find_map(|s| s.strip_prefix(&typed)).filter(|r| at_end && !r.is_empty()) {
            SetWindowTextW(w, &HSTRING::from(format!("{typed}{rest}"))).unwrap();
            SendMessageW(w, 0xB1, Some(WPARAM(n)), Some(LPARAM(-1))); // EM_SETSEL
        }
    }
    r
}

/// The controls of version 6 are used while this exists.
struct Theme(usize);

impl Theme {
    fn new() -> Theme {
        let file = std::env::temp_dir().join(format!("uktsf{}.manifest", std::process::id()));
        let text = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><dependency><dependentAssembly>
<assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
</dependentAssembly></dependency></assembly>"#;
        std::fs::write(&file, text).unwrap();
        let name = HSTRING::from(file.as_path());
        let c = ACTCTXW { cbSize: size_of::<ACTCTXW>() as u32, lpSource: PCWSTR(name.as_ptr()), ..Default::default() };
        let mut cookie = 0;
        unsafe {
            let context = CreateActCtxW(&c).unwrap();
            ActivateActCtx(Some(context), &mut cookie).unwrap();
            let _ = LoadLibraryW(w!("comctl32.dll"));
        }
        let _ = std::fs::remove_file(file);
        Theme(cookie)
    }
}

impl Drop for Theme {
    fn drop(&mut self) {
        unsafe { DeactivateActCtx(0, self.0).unwrap() };
    }
}

/// A place to type, and what TSF knows of it.
#[derive(Clone)]
struct Field {
    kind: Kind,
    window: HWND,
    doc: ITfDocumentMgr,
}

struct Program {
    b: Bench,
    tip: ITfTextInputProcessor,
    /// The document that Windows pretends to have for the old controls
    pretended: ITfDocumentMgr,
}

impl Program {
    unsafe fn start() -> Program {
        let b = Bench::start(ES_AUTOHSCROLL);
        let (tip, _) = b.service(&service_dll());
        let rich = b.context().GetDocumentMgr().unwrap();
        let e = CreateWindowExW(Default::default(), w!("Edit"), w!(""), WS_CHILD | WS_VISIBLE, 0, 260, 90, 25, Some(b.win), None, None, None);
        let e = e.unwrap();
        SetFocus(Some(e)).unwrap();
        SendMessageW(e, WM_IME_SETCONTEXT, Some(WPARAM(1)), Some(LPARAM(0xC000_000F)));
        pump();
        let all = b.manager.real.EnumDocumentMgrs().unwrap();
        let (mut one, mut n, mut pretended) = ([None], 0, None);
        while all.Next(&mut one, &mut n).is_ok() && n == 1 {
            let d = one[0].take().unwrap();
            if d != rich && d.GetTop().is_ok() {
                pretended = Some(d);
            }
        }
        // Without it the text service would never be asked, which is not what happens in Windows
        let pretended = pretended.unwrap_or_else(|| {
            println!("  Windows has no document for an old edit control here: another one is used");
            rich.clone()
        });
        Program { b, tip, pretended }
    }

    /// `style`: more of it.
    fn field(&mut self, kind: Kind, style: i32) -> Field {
        let _theme = matches!(kind, Themed | OwnThemed | ComboThemed).then(Theme::new);
        let style = WINDOW_STYLE((style | ES_AUTOHSCROLL) as u32) | WS_CHILD | WS_VISIBLE;
        let create = |class: PCWSTR, style, height| unsafe {
            CreateWindowExW(Default::default(), class, w!(""), style, 0, 0, 580, height, Some(self.b.win), None, None, None).unwrap()
        };
        let window = match kind {
            Rich => {
                let old = self.b.edit;
                let e = self.b.new_edit(style.0 as i32 & 0xFFFF);
                self.b.edit = old;
                e
            }
            Edit | Themed => create(w!("Edit"), style, 25),
            Combo | ComboThemed => {
                let c = create(w!("ComboBox"), WS_CHILD | WS_VISIBLE | WINDOW_STYLE((CBS_DROPDOWN | CBS_AUTOHSCROLL) as u32), 200);
                unsafe { FindWindowExW(Some(c), None, w!("Edit"), None).unwrap() }
            }
            Own | OwnThemed => unsafe {
                let mut c = WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, ..Default::default() };
                GetClassInfoExW(None, w!("Edit"), &mut c).unwrap();
                let name = HSTRING::from(format!("WindowsForms10.EDIT.app.0.{}", CONTROLS.fetch_add(1, SeqCst)));
                c.lpszClassName = PCWSTR(name.as_ptr());
                c.style &= !CS_GLOBALCLASS;
                assert!(RegisterClassExW(&c) != 0);
                create(c.lpszClassName, style, 25)
            },
        };
        unsafe {
            let old = GetWindowLongPtrW(window, GWLP_WNDPROC);
            SetWindowLongPtrW(window, GWLP_USERDATA, old);
            SetWindowLongPtrW(window, GWLP_WNDPROC, program as *const () as isize);
            // Nobody looks at it, and the usual font has no Vietnamese letters: both cost much time
            SendMessageW(window, WM_SETFONT, Some(WPARAM(GetStockObject(DEFAULT_GUI_FONT).0 as usize)), None);
            SendMessageW(window, WM_SETREDRAW, Some(WPARAM(0)), None);
        }
        let doc = if kind == Rich { unsafe { self.b.manager.real.GetFocus().unwrap() } } else { self.pretended.clone() };
        let f = Field { kind, window, doc };
        self.enter(&f);
        f
    }

    /// The focus goes there. `told`: the text service hears of it.
    fn enter_and(&mut self, f: &Field, told: bool) {
        self.b.edit = f.window;
        unsafe {
            let _ = SetFocus(Some(f.window)); // an error if nothing had the focus
            pump();
            self.b.manager.real.SetFocus(&f.doc).unwrap();
            if told {
                self.tip.cast::<ITfThreadMgrEventSink>().unwrap().OnSetFocus(&f.doc, None).unwrap();
            }
        }
        pump();
    }

    fn enter(&mut self, f: &Field) {
        self.enter_and(f, true);
    }

    fn close(&mut self, f: Field) {
        let w = if matches!(f.kind, Combo | ComboThemed) { unsafe { GetParent(f.window).unwrap() } } else { f.window };
        unsafe { DestroyWindow(w).unwrap() };
        pump();
    }
}

impl Joint {
    /// The user clicks, or selects something with the mouse.
    fn select(&mut self, b: &mut Bench, from: usize, to: usize) {
        self.read(b, usize::MAX);
        b.message(0xB1, from, to as isize); // EM_SETSEL
        self.wire.link.clicks.fetch_add(1, SeqCst);
        self.core.reset_word();
    }

    /// The program shows this text, with a part of it selected.
    fn shows(&mut self, b: &mut Bench, text: &str, from: usize, to: usize) {
        self.read(b, usize::MAX);
        self.core.reset_word();
        b.set_text(text);
        self.select(b, from, to);
    }

    /// Another key, which is not a character.
    fn key(&mut self, b: &mut Bench, key: u8) {
        self.wire.ch = 0;
        for down in [true, false] {
            let blocked = self.core.on_key(&KeyEvent { vk: key, down, ..KeyEvent::default() }, &mut self.wire);
            if down && !blocked {
                self.wire.queue.push_back(Item::Key(key, false));
            }
        }
        self.read(b, usize::MAX);
    }
}

/// What the program saw since the last call.
fn seen() -> String {
    std::mem::take(&mut *SEEN.lock().unwrap()).join("|")
}

fn in_units(text: &str, part: &str) -> (usize, usize) {
    let at = text.find(part).unwrap();
    let from = text[..at].encode_utf16().count();
    (from, from + part.encode_utf16().count())
}

struct Random(u64);

impl Random {
    fn new() -> Random {
        let now = || std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_nanos() as u64;
        let seed = std::env::var("UK_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or_else(now);
        println!("  UK_SEED={seed}");
        Random(seed)
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n
    }
    fn of<'a, T: ?Sized>(&mut self, list: &[&'a T]) -> &'a T {
        list[self.below(list.len())]
    }
}

//------------------------------------------------------------------------------
/// Which controls are old, whatever the program has made of them.
fn which_controls(_: &mut Joint, p: &mut Program) {
    let win = p.b.win;
    for kind in OLD {
        let f = p.field(kind, 0);
        let mut real = [0u16; 99];
        let n = unsafe { RealGetWindowClassW(f.window, &mut real) } as usize;
        println!("  {kind:?}: {}", String::from_utf16_lossy(&real[..n]));
        check(in_old_edit(win), &format!("{kind:?} is an old edit control"));
        p.close(f);
        if matches!(kind, Combo | ComboThemed) {
            continue;
        }
        for (style, what) in [(ES_PASSWORD, "password"), (ES_READONLY, "read only"), (ES_NUMBER, "digits")] {
            let f = p.field(kind, style);
            check(!in_old_edit(win), &format!("{kind:?}, {what}"));
            p.close(f);
        }
        let f = p.field(kind, 0);
        p.b.message(0xCC, '*' as usize, 0); // EM_SETPASSWORDCHAR
        check(!in_old_edit(win), &format!("{kind:?} becomes a password"));
        p.b.message(0xCC, 0, 0);
        check(in_old_edit(win), &format!("{kind:?}: the password is shown"));
        p.b.message(0xCF, 1, 0); // EM_SETREADONLY
        check(!in_old_edit(win), &format!("{kind:?} becomes read only"));
        p.close(f);
    }
    let f = p.field(Rich, 0);
    check(!in_old_edit(win), "RichEdit has its own TSF");
    p.close(f);
    unsafe {
        let _ = SetFocus(Some(win));
        check(!in_old_edit(win), "a window that is no edit control");
        let _ = SetFocus(None);
        check(!in_old_edit(win), "no focus");
        check(!in_old_edit(HWND::default()) && !in_old_edit(HWND(0x7FFF_FFF0 as _)), "no window");
    }
    check(in_another_thread(win), "an old edit control of another thread");
    // It is asked for each key
    let f = p.field(Themed, 0);
    let mut times: Vec<u128> = (0..2000)
        .map(|_| {
            let start = std::time::Instant::now();
            assert!(in_old_edit(win));
            start.elapsed().as_nanos()
        })
        .collect();
    times.sort();
    println!("  it takes {} ns, {} ns at worst in 100", times[1000], times[1980]);
    check(times[1000] < 200_000, "nobody notices it");
    p.close(f);
}

/// Each tab of Explorer has a thread of its own, inside of the same window.
fn in_another_thread(win: HWND) -> bool {
    use std::sync::mpsc::channel;
    let (ready, is_ready) = channel();
    let (stop, stopped) = channel::<()>();
    let (parent, desk) = (win.0 as isize, unsafe { GetThreadDesktop(GetCurrentThreadId()).unwrap().0 as isize });
    let thread = std::thread::spawn(move || unsafe {
        SetThreadDesktop(HDESK(desk as _)).unwrap();
        let create = |class, parent| {
            CreateWindowExW(Default::default(), class, w!(""), WS_CHILD | WS_VISIBLE, 0, 0, 90, 25, Some(parent), None, None, None).unwrap()
        };
        let tab = create(w!("STATIC"), HWND(parent as _));
        let e = create(w!("Edit"), tab);
        let _ = SetFocus(Some(e));
        ready.send(GetFocus() == e).unwrap();
        while stopped.try_recv().is_err() {
            pump();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        DestroyWindow(tab).unwrap();
    });
    // The windows of both threads talk to each other
    let wait = |done: &mut dyn FnMut() -> bool| {
        while !done() {
            pump();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    };
    let mut focused = None;
    wait(&mut || {
        focused = is_ready.try_recv().ok();
        focused.is_some()
    });
    let found = in_old_edit(win);
    stop.send(()).unwrap();
    wait(&mut || thread.is_finished());
    focused == Some(true) && found
}

const OLD_NAME: &str = "New folder";

/// What is typed over the selected part of a name, and the name that must come out.
const NAMES: &[(&str, &str, &str, &str)] = &[
    (OLD_NAME, OLD_NAME, "thuw mucj mowis", "thư mục mới"),
    (OLD_NAME, OLD_NAME, "Thuw", "Thư"),
    (OLD_NAME, OLD_NAME, "DDAF NAWNGX", "ĐÀ NẴNG"),
    (OLD_NAME, OLD_NAME, "fafaspoi", "fafaspoi"),
    (OLD_NAME, OLD_NAME, "window", "window"),
    (OLD_NAME, OLD_NAME, "text", "text"),
    (OLD_NAME, OLD_NAME, "asn 2026-12", "án 2026-12"),
    (OLD_NAME, OLD_NAME, "a", "a"),
    (OLD_NAME, OLD_NAME, "w", "ư"),
    (OLD_NAME, OLD_NAME, "[r", "ở"),
    (OLD_NAME, OLD_NAME, "dd", "đ"),
    (OLD_NAME, OLD_NAME, "dd\x08ab", "ab"),
    (OLD_NAME, OLD_NAME, "toans\x08\x08i", "toi"),
    (OLD_NAME, OLD_NAME, "nguoiwf", "người"),
    (OLD_NAME, OLD_NAME, "thicsh", "thích"),
    (OLD_NAME, OLD_NAME, "giwax", "giữa"),
    (OLD_NAME, "folder", "thuw", "New thư"),
    (OLD_NAME, "New", "Thuw mucj", "Thư mục folder"),
    ("Ảnh cũ.txt", "Ảnh cũ", "anhr mowis", "ảnh mới.txt"),
    ("báo cáo.docx", "cáo", "caos", "báo cáo.docx"),
    ("(1) tệp.zip", "(1) tệp", "(2) teepj", "(2) tệp.zip"),
    ("a", "a", "ddaay laf mootj teen raats daif ddeer thuwr xem cos ddungs khoong", "đây là một tên rất dài để thử xem có đúng không"),
];

/// The name of a file: it was selected, and Enter must find the new one.
fn names_of_files(j: &mut Joint, p: &mut Program) {
    for kind in OLD.into_iter().chain([Rich]) {
        for way in ["at once", "late"] {
            for &(old, part, keys, want) in NAMES {
                let f = p.field(kind, 0);
                let (from, to) = in_units(old, part);
                j.shows(&mut p.b, old, from, to);
                seen();
                for c in keys.chars() {
                    j.hit(c);
                    if way == "at once" {
                        j.read(&mut p.b, usize::MAX);
                    }
                }
                j.hit(RETURN);
                j.read(&mut p.b, usize::MAX);
                eq(seen(), want, &format!("{kind:?}, {way}: {keys} over {part:?}, with Enter"));

                // And with a click somewhere else: no key ends the word
                j.shows(&mut p.b, old, from, to);
                j.enter(&mut p.b, keys);
                let now = p.b.text();
                // An English word is given back by the key that ends it only
                if !matches!(keys, "text" | "window" | "fafaspoi") {
                    eq(now, want, &format!("{kind:?}: {keys} over {part:?}, without Enter"));
                }
                check(!p.b.composing() || kind == Rich, &format!("{kind:?}: nothing is drawn over the control"));
                p.close(f);
            }
        }
    }
    // The control changes the letters itself
    for (style, keys, want) in [
        (ES_UPPERCASE, "tieengs vieetj text", "TIẾNG VIỆT TEXT"),
        (ES_LOWERCASE, "TIEENGS VIEETJ", "tiếng việt"),
        (ES_MULTILINE, "tieengs vieetj", "tiếng việt"),
        (ES_CENTER, "tieengs vieetj", "tiếng việt"),
        (ES_NOHIDESEL, "tieengs vieetj", "tiếng việt"),
    ] {
        for kind in [Edit, Themed, Own, OwnThemed] {
            let f = p.field(kind, style);
            j.shows(&mut p.b, OLD_NAME, 0, 10);
            seen();
            j.enter(&mut p.b, &format!("{keys}{RETURN}"));
            eq(seen(), want, &format!("{kind:?} with style {style:#x}"));
            p.close(f);
        }
    }
    // Even if the hook does not see it, the text service gives the keys back
    j.wire.looks = false;
    for kind in OLD {
        let f = p.field(kind, 0);
        j.shows(&mut p.b, OLD_NAME, 0, 10);
        seen();
        j.enter(&mut p.b, "thuw muc teen\n");
        eq(seen(), "thư muc tên", &format!("{kind:?}: the text service refuses"));
        p.close(f);
    }
    j.wire.looks = true;
}

//------------------------------------------------------------------------------
/// The control completes what is typed and selects the rest, like "Run" and "File name". The
/// Backspaces of the hook must not be lost in it.
fn suggestions(j: &mut Joint, p: &mut Program) {
    for kind in OLD {
        for fix_autocomplete in [false, true] {
            j.core.set_app(App { fix_autocomplete, ..*j.core.app() });
            for (keys, want) in [
                ("thuw vieenj", "thư viện"),
                ("tieengs vieetj", "tiếng việt"),
                ("ddaf nawngx 2", "đà nẵng 2"),
                ("nguwowif", "người"),
                ("nguowif quen", "người quen"),
                ("thuwowng", "thương"),
                ("window ", "window "),
                ("thuw\x08\x08\x08u", "tu"),
            ] {
                let f = p.field(kind, 0);
                j.shows(&mut p.b, OLD_NAME, 0, 10);
                SUGGESTS.store(true, SeqCst);
                j.enter(&mut p.b, keys);
                SUGGESTS.store(false, SeqCst);
                j.key(&mut p.b, 0x2E); // Delete: without the suggestion
                eq(p.b.text(), want, &format!("{kind:?}: {keys} with suggestions"));
                p.close(f);
            }
        }
    }
}

//------------------------------------------------------------------------------
/// Keys, and what they write.
const WORDS: &[(&str, &str)] = &[
    ("tieengs", "tiếng"), ("vieetj", "việt"), ("dduwowngf", "đường"), ("nguwowif", "người"), ("window", "window"),
    ("text", "text"), ("hoaf", "hòa"), ("quaan", "quân"), ("ddi", "đi"), ("a", "a"), ("ee", "ê"), ("khoong", "không"),
    ("chuyeenr", "chuyển"), ("tieesng", "tiếng"), ("ddax", "đã"), ("giwax", "giữa"), ("thichs", "thích"),
    ("thicsh", "thích"), ("w", "ư"), ("[r", "ở"), ("DDAF", "ĐÀ"), ("Nuwowcs", "Nước"), ("100", "100"), ("a1", "a1"),
    ("toans\x08\x08i", "toi"), ("vieetj\x08\x08eetj", "việt"), ("dd\x08ddi", "đi"), ("asz", "a"), ("ass", "as"),
    ("ruwowuj", "rượu"), ("khuyur", "khuỷu"), ("nghieengsz", "nghiêng"), ("server", "server"), ("email", "email"),
];

/// Random typing at random places of a text, compared with what a text is. The program is late
/// at random.
fn anywhere(j: &mut Joint, p: &mut Program) {
    let mut r = Random::new();
    j.wire.link.words.replace(&[]);
    // (control, the text service may be used)
    let places = [(Edit, true), (Themed, true), (OwnThemed, true), (ComboThemed, true), (Rich, true), (Rich, false)];
    let fields: Vec<(Field, bool)> = places.map(|(kind, service)| (p.field(kind, 0), service)).into();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(25);
    let (mut wrong, mut texts, mut words) = (0, 0, 0);
    while std::time::Instant::now() < end && texts < 20_000 {
        let (f, service) = &fields[r.below(fields.len())];
        p.enter(f);
        j.service(*service);
        let mut want: Vec<u16> = r.of(&["", OLD_NAME, "một hai ba", "đã có, sẵn (rồi)"]).encode_utf16().collect();
        j.shows(&mut p.b, &String::from_utf16_lossy(&want), want.len(), want.len());
        let (mut from, mut to, mut story) = (want.len(), want.len(), String::new());
        for _ in 0..r.below(12) + 1 {
            match r.below(9) {
                0..=4 => {
                    let (keys, word) = WORDS[r.below(WORDS.len())];
                    // A mark could belong to the word before
                    let space = if from == 0 || want[from - 1] == b' ' as u16 { "" } else { " " };
                    let end = r.of(&[" ", ", ", ". "]);
                    for c in format!("{space}{keys}{end}").chars() {
                        j.hit(c);
                        if r.below(3) == 0 {
                            let n = r.below(6);
                            j.read(&mut p.b, n);
                        }
                    }
                    let new: Vec<u16> = format!("{space}{word}{end}").encode_utf16().collect();
                    want.splice(from..to, new.iter().copied());
                    from += new.len();
                    to = from;
                    story += &format!("{space}{keys}{end}");
                    words += 1;
                }
                5 | 6 => {
                    let (a, b) = (r.below(want.len() + 1), r.below(want.len() + 1));
                    (from, to) = if r.below(2) == 0 { (a, a) } else { (a.min(b), a.max(b)) };
                    j.select(&mut p.b, from, to);
                    story += &format!("<{from}-{to}>");
                }
                7 => {
                    for _ in 0..r.below(3) + 1 {
                        j.key(&mut p.b, vk::BACK);
                        if from == to {
                            from = from.saturating_sub(1);
                        }
                        want.drain(from..to);
                        to = from;
                        story += "<Back>";
                    }
                }
                _ => {
                    j.key(&mut p.b, 0x2E);
                    want.drain(from..if from == to { (to + 1).min(want.len()) } else { to });
                    to = from;
                    story += "<Del>";
                }
            }
        }
        j.hit(RETURN);
        j.read(&mut p.b, usize::MAX);
        texts += 1;
        let (got, want) = (seen(), String::from_utf16_lossy(&want));
        if got != want {
            wrong += 1;
            if wrong <= 5 {
                println!("  text {texts}, {:?}, service {service}: {story:?}\n    -> {got:?}\n       {want:?}", f.kind);
            }
        }
    }
    println!("  {texts} texts, {words} words");
    check(wrong == 0, &format!("random typing: {wrong} of {texts} texts are wrong"));
    check(texts > 50, "enough of them");
}

//------------------------------------------------------------------------------
/// The focus goes to and fro between an old control and a new one. The text service may hear of
/// it late, or never.
fn moving(j: &mut Joint, p: &mut Program) {
    let mut r = Random::new();
    let fields = [Themed, Rich, Edit, Rich].map(|k| p.field(k, 0));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    let (mut wrong, mut texts, mut moves) = (0, 0, 0);
    let mut typed_by = [0; 2];
    while std::time::Instant::now() < end && texts < 8_000 {
        texts += 1;
        for f in &fields {
            p.enter(f);
            p.b.set_text("");
        }
        let mut want = vec![String::new(); fields.len()];
        let mut story = String::new();
        for _ in 0..r.below(8) + 2 {
            let n = r.below(fields.len());
            let told = r.below(3) > 0 || fields[n].kind == Rich; // the document is another one
            j.read(&mut p.b, usize::MAX);
            p.enter_and(&fields[n], told);
            j.select(&mut p.b, 7000, 7000);
            moves += 1;
            story += &format!("<{:?}{n}{}>", fields[n].kind, if told { "" } else { ", secretly" });
            (j.wire.by_hook, j.wire.by_service) = (0, 0);
            for _ in 0..r.below(3) + 1 {
                let (keys, word) = WORDS[r.below(WORDS.len())];
                for c in keys.chars().chain([' ']) {
                    j.hit(c);
                    if r.below(4) > 0 {
                        j.read(&mut p.b, usize::MAX);
                    }
                }
                want[n] += &format!("{word} ");
                story += &format!("{keys} ");
            }
            j.read(&mut p.b, usize::MAX);
            if fields[n].kind != Rich {
                check(j.who() == "hook", &format!("{} types in an old control", j.who()));
            } else {
                typed_by[(j.who() == "service") as usize] += 1;
            }
        }
        let got = fields.each_ref().map(|f| text_of(f.window));
        if got[..] != want[..] {
            wrong += 1;
            if wrong <= 5 {
                println!("  {story:?}\n    -> {got:?}\n       {want:?}");
            }
        }
    }
    println!("  {texts} texts, {moves} moves, RichEdit: service {}, hook {}", typed_by[1], typed_by[0]);
    check(wrong == 0, &format!("moving between controls: {wrong} of {texts} texts are wrong"));
    // Digits do not begin a word
    check(typed_by[1] > 10 * typed_by[0], "the text service still types in the new controls");

    // The box appears after the first letter was given to the text service
    let mut lost = 0;
    for &(keys, word) in WORDS {
        let old = &fields[0];
        p.enter(old);
        j.shows(&mut p.b, OLD_NAME, 0, 10);
        let mut all = keys.chars();
        j.wire.looks = false;
        j.hit(all.next().unwrap());
        j.wire.looks = true;
        j.read(&mut p.b, usize::MAX);
        for c in all {
            j.hit(c);
            j.read(&mut p.b, usize::MAX);
        }
        j.hit(RETURN);
        j.read(&mut p.b, usize::MAX);
        // The first letter is there, but a mark cannot change it any more
        let first = keys.chars().next().unwrap();
        let got = seen();
        check(got.starts_with(first), &format!("the box appears during {keys}: {got:?} has lost a letter"));
        lost += (got != word) as i32;
    }
    println!("  the box appears during a word: {} of {} words are right", WORDS.len() as i32 - lost, WORDS.len());
}

//------------------------------------------------------------------------------
/// Where nothing must be changed.
fn refusing(j: &mut Joint, p: &mut Program) {
    // What Windows gives to a password: a document where the keyboard is switched off
    let off = unsafe {
        let doc = p.b.manager.real.CreateDocumentMgr().unwrap();
        let (mut ctx, mut cookie) = (None, 0);
        doc.CreateContext(p.b.other_client, 0, None, &mut ctx, &mut cookie).unwrap();
        let ctx = ctx.unwrap();
        for which in [&GUID_COMPARTMENT_KEYBOARD_DISABLED, &GUID_COMPARTMENT_EMPTYCONTEXT] {
            let c = ctx.cast::<ITfCompartmentMgr>().unwrap().GetCompartment(which).unwrap();
            c.SetValue(p.b.other_client, &VARIANT::from(1i32)).unwrap();
        }
        doc.Push(&ctx).unwrap();
        doc
    };
    for kind in [Edit, Themed, Own, OwnThemed] {
        for (style, keys, want) in [(ES_PASSWORD, "ddaay laf mootj", "ddaay laf mootj"), (ES_NUMBER, "12dd3", "123"), (ES_READONLY, "ddaay", OLD_NAME)] {
            let mut f = p.field(kind, style);
            f.doc = off.clone();
            p.enter(&f);
            j.shows(&mut p.b, if style == ES_READONLY { OLD_NAME } else { "" }, 0, 0);
            seen();
            for c in keys.chars() {
                j.hit(c);
                j.read(&mut p.b, usize::MAX);
            }
            j.hit(RETURN);
            j.read(&mut p.b, usize::MAX);
            eq(seen(), want, &format!("{kind:?} with style {style:#x}"));
            p.close(f);
        }
    }
    // The next place is as before
    for kind in [Themed, Rich] {
        let f = p.field(kind, 0);
        j.shows(&mut p.b, "", 0, 0);
        j.enter(&mut p.b, "tieengs vieetj ");
        eq(p.b.text(), "tiếng việt ", &format!("{kind:?} after a password"));
        p.close(f);
    }
}

//------------------------------------------------------------------------------
fn main() {
    let group = std::env::args().nth(1).and_then(|a| GROUPS.iter().find(|g| g.0 == a));
    if let Some((name, test)) = group {
        println!("{name}");
        let mut p = unsafe { Program::start() };
        let mut j = Joint::new(&p.b);
        let f = p.field(Edit, 0);
        test(&mut j, &mut p);
        p.close(f);
        check(LOST.load(SeqCst) == 0, "every key was treated as announced");
        println!("{} passed, {} failed", PASSED.load(SeqCst), FAILED.load(SeqCst));
        exit((FAILED.load(SeqCst) > 0) as i32);
    }
    let exe = std::env::current_exe().unwrap();
    let run = |g: &(&str, Group)| Command::new(&exe).arg(g.0).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut failed = 0;
    for child in GROUPS.each_ref().map(run) {
        let out = child.wait_with_output().unwrap();
        print!("{}", String::from_utf8_lossy(&out.stdout));
        failed += !out.status.success() as i32;
    }
    println!("{} groups passed, {failed} failed", GROUPS.len() as i32 - failed);
    exit((failed > 0) as i32);
}
