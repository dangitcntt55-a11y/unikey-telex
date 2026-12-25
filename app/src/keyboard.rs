//! The keyboard hook.
//!
//! It has its own thread, which does nothing else: a low-level hook delays the keyboard of the
//! whole system while it is working, so it must never wait for the windows, the disk or the
//! shell. Everything it uses belongs to this thread. The others send it commands.

use crate::prefs::foreground;
use crate::trace::{kind_of, Item, Trace};
use std::cell::{Cell, RefCell};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use ukcore::focus::in_old_edit;
use ukcore::hook::*;
use ukcore::learned::Words;
use ukcore::link::{self, Answer, LinkView};
use ukcore::vk;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Marks our own keys.
const SENT_BY_UNIKEY: usize = 0x554B4731;
const WM_COMMANDS: u32 = WM_APP + 1;

/// Sent to the main window. wParam is one of the values below, lParam is a window or 0.
pub const WM_NOTICE: u32 = WM_APP + 2;
pub const MODE_CHANGED: usize = 0;
/// Same, but not with the keyboard
pub const MODE_CHANGED_SILENTLY: usize = 1;
pub const SHOW_PANEL: usize = 2;
pub const TOGGLE_GAME: usize = 3;
pub const CHAT_OPENED: usize = 4;
pub const CHAT_CLOSED: usize = 5;
/// The text service does not answer in the active program
pub const NO_ANSWER: usize = 6;
/// Who types in the window lParam: the text service, or the hook
pub const SERVICE_TYPES: usize = 7;
pub const HOOK_TYPES: usize = 8;
pub const REPORTED: usize = 9;
/// The mode of the program that has become active was set
pub const MODE_APPLIED: usize = 10;
/// Ctrl+Shift+F6 cannot work here
pub const NOT_CONVERTED: usize = 11;
/// The text service was asked to do it, see `Keyboard::converted`
pub const CONVERTING: usize = 12;
/// Like HOOK_TYPES, but only because of the edit control, see `focus::in_old_edit`
pub const EDIT_TYPES: usize = 13;

/// Written by the thread of the hook only.
static VIETNAMESE: AtomicBool = AtomicBool::new(false);

pub fn vietnamese() -> bool {
    VIETNAMESE.load(SeqCst)
}

pub enum Command {
    App(App),
    /// Vietnamese or not, in this window
    Mode(isize, bool),
    /// `vietnamese` is ignored
    Settings { hook: Settings, service: bool },
    SwitchMode,
    /// Windows may have removed the hook
    Reinstall,
}

/// The last things done, when the user reports an error.
static REPORT: Mutex<String> = Mutex::new(String::new());

pub fn take_report() -> String {
    std::mem::take(&mut *REPORT.lock().unwrap_or_else(|e| e.into_inner()))
}

//------------------------------------------------------------------------------
/// Characters of the US keyboard. Used with the Vietnamese layout of Windows, whose number row
/// gives ă, â... instead of the digits.
fn us_char(key: u8, shift: bool, caps: bool) -> u8 {
    let pair = |plain: u8, shifted: u8| if shift { shifted } else { plain };
    match key {
        b'A'..=b'Z' if shift != caps => key,
        b'A'..=b'Z' => key + 32,
        b'0'..=b'9' => pair(key, b")!@#$%^&*("[(key - b'0') as usize]),
        vk::SPACE => b' ',
        0xBA => pair(b';', b':'),
        0xBB => pair(b'=', b'+'),
        0xBC => pair(b',', b'<'),
        0xBD => pair(b'-', b'_'),
        0xBE => pair(b'.', b'>'),
        vk::OEM_2 => pair(b'/', b'?'),
        vk::OEM_3 => pair(b'`', b'~'),
        vk::OEM_4 => pair(b'[', b'{'),
        0xDC => pair(b'\\', b'|'),
        vk::OEM_6 => pair(b']', b'}'),
        0xDE => pair(b'\'', b'"'),
        _ => 0,
    }
}

fn input(key: u8, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(key as u16), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: SENT_BY_UNIKEY };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// Pressed again. The user will release it.
fn again(e: &KeyEvent) -> INPUT {
    input(e.vk, e.scan as u16, if e.extended { KEYEVENTF_EXTENDEDKEY } else { Default::default() })
}

fn character(c: u16) -> [INPUT; 2] {
    [input(0, c, KEYEVENTF_UNICODE), input(0, c, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)]
}

#[cfg(not(test))]
fn send(inputs: &[INPUT]) -> bool {
    inputs.is_empty() || unsafe { SendInput(inputs, size_of::<INPUT>() as i32) } != 0
}

#[cfg(not(test))]
fn pause(ms: u32) {
    std::thread::sleep(Duration::from_millis(ms as u64));
}

#[cfg(test)]
use tests::{pause, send};

/// ms. After this time Windows stops waiting for the hook.
fn hook_timeout() -> u32 {
    let (mut value, mut size) = (0u32, 4u32);
    let out = Some((&mut value as *mut u32).cast());
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, w!("Control Panel\\Desktop"), w!("LowLevelHooksTimeout"), RRF_RT_REG_DWORD, None, out, Some(&mut size))
    };
    if r == ERROR_SUCCESS && (100..=1000).contains(&value) { value } else { 300 }
}

fn process_of(w: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(w, Some(&mut pid)) };
    pid
}

//------------------------------------------------------------------------------
struct WinEnv {
    window: isize,
    link: Option<&'static LinkView>,
    service: bool,
    /// The active window, and whether it is a game
    active: isize,
    in_game: bool,
    back_scan: u16,
    timeout: u32,
    trace: Trace,
    /// Known by the main window: who types, and where
    typist: (isize, usize),
    /// Counters of the text service, see LinkView
    troubles: (i32, i32),
}

impl WinEnv {
    fn post(&self, notice: usize) {
        self.post_about(notice, 0);
    }

    fn post_about(&self, notice: usize, window: isize) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.window as *mut _)), WM_NOTICE, WPARAM(notice), LPARAM(window));
        }
    }

    fn note(&mut self, item: Item) {
        self.trace.add(unsafe { GetTickCount() }, item);
    }

    fn typed_by(&mut self, window: HWND, who: usize) {
        let new = (window.0 as isize, who);
        if std::mem::replace(&mut self.typist, new) != new {
            self.post_about(who, new.0);
        }
    }

    fn type_edit(&self, edit: &Edit) -> bool {
        let back = [input(vk::BACK, self.back_scan, Default::default()), input(vk::BACK, self.back_scan, KEYEVENTF_KEYUP)];
        let filler = if edit.filler != 0 { character(edit.filler).to_vec() } else { Vec::new() };
        let mut text: Vec<INPUT> = edit.text.iter().flat_map(|&c| character(c)).collect();
        text.extend(edit.resend.map(again));

        // While this function works, Windows keeps back what the user types
        let ms = match edit.pace {
            Pace::Split if self.in_game => 15,
            Pace::Split => 6,
            Pace::Frames => (self.timeout / 2 / (2 * edit.backs as u32).max(1)).min(20),
            Pace::Fast => 0,
        };
        if edit.backs == 0 || edit.pace == Pace::Fast {
            return send(&[filler, back.repeat(edit.backs), text].concat());
        }
        if !filler.is_empty() {
            if !send(&filler) {
                return false;
            }
            pause(ms);
        }
        if edit.pace == Pace::Split {
            if !send(&back.repeat(edit.backs)) {
                return false;
            }
            pause(ms);
        } else {
            for step in back.repeat(edit.backs) {
                if !send(&[step]) {
                    return false;
                }
                pause(ms);
            }
        }
        // The Backspaces cannot be taken back: the key is ours even if this fails
        send(&text);
        true
    }
}

impl Env for WinEnv {
    fn translate(&mut self, e: &KeyEvent) -> Char {
        let mut state = [0u8; 256];
        let mut buf = [0u16; 8];
        unsafe {
            let layout = GetKeyboardLayout(GetWindowThreadProcessId(foreground(), None));
            let layout = if layout.is_invalid() { GetKeyboardLayout(0) } else { layout };
            let caps = GetKeyState(vk::CAPITAL as i32) & 1 != 0;
            for (on, keys) in [(e.shift, [vk::SHIFT, vk::LSHIFT]), (e.ctrl, [vk::CONTROL, vk::LCONTROL]), (e.alt, [vk::MENU, vk::RMENU])] {
                if on {
                    keys.into_iter().for_each(|k| state[k as usize] = 0x80);
                }
            }
            state[vk::CAPITAL as usize] = caps as u8;
            state[vk::NUMLOCK as usize] = (GetKeyState(vk::NUMLOCK as i32) & 1) as u8;
            // 4: do not disturb the dead keys of the program (Windows 10 1607)
            let n = ToUnicodeEx(e.vk as u32, e.scan, &state, &mut buf, 4, Some(layout));
            let ascii = if n == 1 && buf[0] < 0x80 { buf[0] as u8 } else { 0 };
            if layout.0 as usize & 0xFFFF == 0x042A && !e.ctrl {
                let us = us_char(e.vk, e.shift, caps);
                if us != 0 && us != ascii {
                    return Char { ascii: us, remapped: true };
                }
            }
            Char { ascii, remapped: false }
        }
    }

    fn send(&mut self, edit: &Edit) -> bool {
        let start = Instant::now();
        let ok = self.type_edit(edit);
        self.note(Item::Sent {
            filler: edit.filler != 0,
            backs: edit.backs,
            letters: edit.text.len(),
            again: edit.resend.is_some(),
            pace: edit.pace,
            took: start.elapsed().as_millis() as u32,
            ok,
        });
        ok
    }

    fn words(&self) -> Option<&'static Words> {
        self.link.map(|l| &l.words)
    }

    fn late(&mut self, e: &KeyEvent) -> bool {
        // Keys sent by other programs can have any time
        !e.injected && unsafe { GetTickCount() }.wrapping_sub(e.time) as i32 > (self.timeout * 2 / 3) as i32
    }

    fn ask_service(&mut self, e: &KeyEvent, wanted: bool, may_start: bool) -> Service {
        let Some(link) = self.link else { return Service::No };
        let window = foreground();
        let troubles = (link.ended_by_program.load(SeqCst), link.failed.load(SeqCst));
        let old = std::mem::replace(&mut self.troubles, troubles);
        if old != troubles {
            self.note(Item::Trouble { ended: troubles.0.wrapping_sub(old.0), failed: troubles.1.wrapping_sub(old.1) });
        }
        let program = process_of(window);
        let wanted = wanted && self.service;
        let old_edit = wanted && in_old_edit(window);
        match link.give_key(wanted && !old_edit, program, may_start, unsafe { GetTickCount() }) {
            Answer::Service => {
                self.note(Item::Service { ready: link.answered.load(SeqCst) == link.turn.load(SeqCst) });
                return Service::LetThrough;
            }
            Answer::Start(turn) => {
                let marker = |flags| input(link::MARKER, turn, flags);
                if send(&[marker(Default::default()), marker(KEYEVENTF_KEYUP), again(e)]) {
                    self.note(Item::Service { ready: false });
                    self.typed_by(window, SERVICE_TYPES);
                    return Service::SentAgain;
                }
                link.take_back();
            }
            Answer::Silent => {
                self.note(Item::Silent);
                self.post(NO_ANSWER);
            }
            Answer::Hook => {}
        }
        if may_start {
            if old_edit {
                self.note(Item::OldEdit);
            }
            self.typed_by(window, if old_edit { EDIT_TYPES } else { HOOK_TYPES });
        }
        if old_edit { Service::OldEdit } else { Service::No }
    }

    fn convert(&mut self, typed: Option<usize>) -> bool {
        let Some(link) = self.link.filter(|_| self.service) else { return false };
        let window = foreground();
        let program = process_of(window);
        let marker = |flags| input(link::MARKER, link::COMMAND, flags);
        // An old edit control does not let the service read its text
        let done = !in_old_edit(window)
            && link.give_command(program, typed.map_or(link::REVERT, |n| n as i32))
            && send(&[marker(Default::default()), marker(KEYEVENTF_KEYUP)]);
        self.note(Item::Convert { back: typed.is_none(), ok: done });
        if done {
            self.post(CONVERTING);
        }
        done
    }

    fn notify(&mut self, n: Notice) {
        if n == Notice::Report {
            let text = self.trace.text(unsafe { GetTickCount() });
            *REPORT.lock().unwrap_or_else(|e| e.into_inner()) = text;
        }
        let what = match n {
            Notice::Report => REPORTED,
            Notice::ModeChanged => MODE_CHANGED,
            Notice::NotConverted => NOT_CONVERTED,
            Notice::ShowPanel => SHOW_PANEL,
            Notice::ToggleGame => TOGGLE_GAME,
            Notice::ChatToggled(true) => CHAT_OPENED,
            Notice::ChatToggled(false) => CHAT_CLOSED,
        };
        self.post_about(what, self.active);
    }
}

//------------------------------------------------------------------------------
struct Hook {
    core: HookCore,
    env: WinEnv,
    commands: Receiver<Command>,
    /// The last program identified by the main thread
    current: App,
    /// The mode of a window that is not active yet
    mode: Option<(isize, bool)>,
}

thread_local! {
    static HOOK: RefCell<Option<Hook>> = const { RefCell::new(None) };
    static KEYBOARD: Cell<HHOOK> = Cell::new(HHOOK::default());
    static MOUSE: Cell<HHOOK> = Cell::new(HHOOK::default());
    /// The mouse was used: the next letter begins a word
    static CLICKED: Cell<bool> = const { Cell::new(false) };
}

impl Hook {
    /// Returns true if the hook must be installed again.
    fn commands(&mut self) -> bool {
        let mut reinstall = false;
        while let Ok(c) = self.commands.try_recv() {
            match c {
                Command::App(app) => {
                    self.current = app;
                    if app.hwnd == foreground().0 as isize {
                        self.core.set_app(app);
                    }
                }
                Command::Mode(window, vietnamese) => {
                    self.mode = Some((window, vietnamese));
                    self.apply_mode(foreground().0 as isize);
                }
                Command::Settings { hook, service } => {
                    self.core.settings = Settings { vietnamese: self.core.settings.vietnamese, ..hook };
                    self.env.service = service;
                }
                Command::SwitchMode => {
                    self.core.settings.vietnamese = !self.core.settings.vietnamese;
                    self.core.reset_word();
                    self.publish();
                    self.env.post(MODE_CHANGED_SILENTLY);
                }
                Command::Reinstall => reinstall = true,
            }
        }
        self.publish();
        reinstall
    }

    fn apply_mode(&mut self, active: isize) {
        if let Some((_, vietnamese)) = self.mode.take_if(|m| m.0 == active) {
            if vietnamese != self.core.settings.vietnamese {
                self.core.set_mode(vietnamese);
                self.publish();
                self.env.post(MODE_APPLIED);
            }
        }
    }

    /// The text service must know the settings before it receives the key.
    fn publish(&self) {
        let s = &self.core.settings;
        VIETNAMESE.store(s.vietnamese, SeqCst);
        if let Some(l) = self.env.link {
            let flag = |on: bool, bit: i32| if on { bit } else { 0 };
            let state = flag(self.env.service, link::ENABLED)
                | flag(s.vietnamese, link::VIETNAMESE)
                | flag(s.spell_check, link::SPELL_CHECK);
            if l.state.load(SeqCst) != state {
                l.state.store(state, SeqCst);
            }
        }
    }

    fn key(&mut self, k: &KBDLLHOOKSTRUCT) -> bool {
        self.commands();
        if CLICKED.take() {
            self.core.reset_word();
            if let Some(l) = self.env.link {
                l.clicks.fetch_add(1, SeqCst);
            }
            self.env.note(Item::Click);
        }
        let window = foreground().0 as isize;
        if window != self.core.app().hwnd {
            // the main thread may not have identified this window yet
            let app = if window == self.current.hwnd { self.current } else { App { hwnd: window, ..App::default() } };
            self.core.set_app(app);
            self.env.note(Item::Window { is_game: app.is_game, pace: app.pace, service: app.text_service });
        }
        self.apply_mode(window);
        self.env.active = window;
        self.env.in_game = self.core.app().is_game;
        let pressed = |key: u8| unsafe { GetAsyncKeyState(key as i32) < 0 };
        let e = KeyEvent {
            vk: k.vkCode as u8,
            scan: k.scanCode,
            time: k.time,
            extended: k.flags.contains(LLKHF_EXTENDED),
            down: !k.flags.contains(LLKHF_UP),
            injected: k.flags.contains(LLKHF_INJECTED),
            shift: pressed(vk::SHIFT),
            ctrl: pressed(vk::CONTROL),
            alt: pressed(vk::MENU),
            win: pressed(vk::LWIN) || pressed(vk::RWIN),
        };
        let waited = unsafe { GetTickCount() }.wrapping_sub(e.time) as i32;
        let late = self.env.late(&e);
        if e.down {
            self.env.note(Item::Key { kind: kind_of(e.vk), waited, late });
        }
        let blocked = self.core.on_key(&e, &mut self.env);
        self.publish();
        blocked
    }
}

/// SendInput calls the hook again before it returns, and the hooks of other programs may run
/// in between: a key that arrives then is left alone.
fn with_hook(f: impl FnOnce(&mut Hook) -> bool) -> bool {
    HOOK.with(|h| match h.try_borrow_mut().as_deref_mut() {
        Ok(Some(h)) => catch_unwind(AssertUnwindSafe(|| f(&mut *h))).unwrap_or_else(|_| {
            // A mistake in the program: this word is lost, but not the keyboard
            h.core.reset_word();
            false
        }),
        _ => false,
    })
}

unsafe extern "system" fn keyboard(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        let ours = k.dwExtraInfo == SENT_BY_UNIKEY || k.vkCode == vk::PACKET as u32 || k.vkCode > 255;
        if !ours && with_hook(|h| h.key(k)) {
            return LRESULT(1);
        }
    }
    CallNextHookEx(None, code, w, l)
}

/// A click moves the caret. This hook is removed in games: it would be called for every
/// movement of the mouse.
unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN) {
        CLICKED.set(true);
    }
    CallNextHookEx(None, code, w, l)
}

fn install(which: WINDOWS_HOOK_ID, procedure: HOOKPROC) -> HHOOK {
    unsafe {
        let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
        SetWindowsHookExW(which, procedure, module, 0).unwrap_or_default()
    }
}

fn remove(hook: &'static std::thread::LocalKey<Cell<HHOOK>>) {
    let old = hook.replace(HHOOK::default());
    if !old.is_invalid() {
        let _ = unsafe { UnhookWindowsHookEx(old) };
    }
}

fn update_hooks(reinstall: bool) {
    if reinstall {
        let new = install(WH_KEYBOARD_LL, Some(keyboard));
        if !new.is_invalid() {
            remove(&KEYBOARD);
            KEYBOARD.set(new);
        }
        remove(&MOUSE);
    }
    let want = with_hook(|h| !(h.current.is_game && h.core.settings.game_mode));
    if !want {
        remove(&MOUSE);
    } else if MOUSE.get().is_invalid() {
        MOUSE.set(install(WH_MOUSE_LL, Some(mouse)));
    }
}

fn run(hook: Hook, ready: Sender<Option<u32>>) {
    let mut m = MSG::default();
    unsafe {
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE); // creates the message queue
        // The hook must answer even if a game takes all the processors
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        hook.publish();
        HOOK.set(Some(hook));
        KEYBOARD.set(install(WH_KEYBOARD_LL, Some(keyboard)));
        let ok = !KEYBOARD.get().is_invalid();
        let _ = ready.send(ok.then(|| GetCurrentThreadId()));
        if !ok {
            return;
        }
        update_hooks(false);
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if m.message == WM_COMMANDS {
                let reinstall = Cell::new(false);
                with_hook(|h| {
                    reinstall.set(h.commands());
                    false
                });
                update_hooks(reinstall.get());
            }
        }
    }
    remove(&KEYBOARD);
    remove(&MOUSE);
}

//------------------------------------------------------------------------------
/// Side of the main thread.
pub struct Keyboard {
    commands: Sender<Command>,
    thread: Option<JoinHandle<()>>,
    id: u32,
    link: Option<&'static LinkView>,
}

impl Keyboard {
    pub fn start(window: HWND, settings: Settings, service: bool) -> Option<Keyboard> {
        let link = ukcore::mapping::open(true); // None: the hook types everywhere
        if let Some(l) = link {
            l.serve(window.0 as isize as i32);
        }
        let env = WinEnv {
            window: window.0 as isize,
            link,
            service,
            active: 0,
            in_game: false,
            back_scan: unsafe { MapVirtualKeyW(vk::BACK as u32, MAPVK_VK_TO_VSC) } as u16,
            timeout: hook_timeout(),
            trace: Trace::default(),
            typist: (0, 0),
            troubles: (0, 0),
        };
        let (commands, receiver) = channel();
        let mut core = HookCore::default();
        core.settings = settings;
        let hook = Hook { core, env, commands: receiver, current: App::default(), mode: None };
        let (ready, answer) = channel();
        let thread = std::thread::Builder::new().spawn(move || run(hook, ready)).ok()?;
        let id = answer.recv_timeout(Duration::from_secs(5)).ok()??;
        Some(Keyboard { commands, thread: Some(thread), id, link })
    }

    pub fn has_link(&self) -> bool {
        self.link.is_some()
    }

    pub fn words(&self) -> Option<&'static Words> {
        self.link.map(|l| &l.words)
    }

    /// Has the text service done what Ctrl+Shift+F6 asked? If not it must not do it any more.
    pub fn converted(&self) -> bool {
        self.link.is_some_and(|l| l.command.swap(link::DONE, SeqCst) == link::DONE)
    }

    pub fn tell(&self, c: Command) {
        let _ = self.commands.send(c);
        let _ = unsafe { PostThreadMessageW(self.id, WM_COMMANDS, WPARAM(0), LPARAM(0)) };
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Some(l) = self.link {
            l.serve(0);
        }
    }
}

//------------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Sent {
        Key(u8, bool),
        Char(u16, bool),
        Pause(u32),
    }

    thread_local! {
        static SENT: RefCell<Vec<Sent>> = const { RefCell::new(Vec::new()) };
        static FAIL: Cell<bool> = const { Cell::new(false) };
    }

    /// In place of Windows.
    pub fn send(inputs: &[INPUT]) -> bool {
        for i in inputs {
            let k = unsafe { i.Anonymous.ki };
            assert_eq!(k.dwExtraInfo, SENT_BY_UNIKEY);
            let down = !k.dwFlags.contains(KEYEVENTF_KEYUP);
            let unicode = k.dwFlags.contains(KEYEVENTF_UNICODE);
            let sent = if unicode { Sent::Char(k.wScan, down) } else { Sent::Key(k.wVk.0 as u8, down) };
            SENT.with_borrow_mut(|s| s.push(sent));
        }
        !FAIL.get()
    }

    pub fn pause(ms: u32) {
        SENT.with_borrow_mut(|s| s.push(Sent::Pause(ms)));
    }

    fn start(app: App) -> Sender<Command> {
        let (tell, commands) = channel();
        let env = test_env();
        // The window that is really active while the test runs
        let app = App { hwnd: unsafe { GetForegroundWindow() }.0 as isize, ..app };
        HOOK.set(Some(Hook { core: HookCore::default(), env, commands, current: App::default(), mode: None }));
        tell.send(Command::App(app)).unwrap();
        tell
    }

    fn test_env() -> WinEnv {
        WinEnv {
            window: 0,
            link: None,
            service: false,
            active: 0,
            in_game: false,
            back_scan: 14,
            timeout: 300,
            trace: Trace::default(),
            typist: (0, 0),
            troubles: (0, 0),
        }
    }

    /// Types, and returns what a program would show.
    fn typed(keys: &str) -> String {
        let mut text = Vec::new();
        for c in keys.chars() {
            let key = if c == ' ' { vk::SPACE } else { c.to_ascii_uppercase() as u8 };
            for flags in [KBDLLHOOKSTRUCT_FLAGS(0), LLKHF_UP] {
                let time = unsafe { GetTickCount() };
                let k = KBDLLHOOKSTRUCT { vkCode: key as u32, scanCode: 0, flags, time, dwExtraInfo: 0 };
                let blocked = unsafe { keyboard(HC_ACTION as i32, WPARAM(0), LPARAM(&k as *const _ as isize)) } == LRESULT(1);
                for s in SENT.take() {
                    match s {
                        Sent::Key(vk::BACK, true) => drop(text.pop()),
                        Sent::Key(k, true) => text.push(k.to_ascii_lowercase() as u16),
                        Sent::Char(c, true) => text.push(c),
                        _ => {}
                    }
                }
                if !blocked && flags.0 == 0 {
                    text.push(c as u16);
                }
            }
        }
        String::from_utf16_lossy(&text)
    }

    const KEYS: &str = "tieengs vieetj text window dduwowcj ";
    const TEXT: &str = "tiếng việt text window được ";

    #[test]
    fn every_pace_types_the_same() {
        for pace in [Pace::Fast, Pace::Split, Pace::Frames] {
            for fix_autocomplete in [false, true] {
                let _tell = start(App { pace, fix_autocomplete, ..App::default() });
                assert_eq!(typed(KEYS), TEXT, "{pace:?} {fix_autocomplete}");
            }
        }
    }

    #[test]
    fn order_and_pauses() {
        let press = |k| [Sent::Key(k, true), Sent::Key(k, false)];
        let text = |c: char| [Sent::Char(c as u16, true), Sent::Char(c as u16, false)];
        let mut env = test_env();
        let ee = ['ê' as u16];
        let mut edit = Edit { filler: 0x202F, backs: 2, text: &ee, resend: None, pace: Pace::Split };
        assert!(env.send(&edit));
        let backs = press(vk::BACK).repeat(2);
        let filler = text('\u{202F}').to_vec();
        let wait = vec![Sent::Pause(6)];
        assert_eq!(SENT.take(), [filler, wait.clone(), backs.clone(), wait, text('ê').to_vec()].concat());

        // Windows must not give up waiting, however long the word is
        edit = Edit { filler: 0, backs: 9, pace: Pace::Frames, ..edit };
        assert!(env.send(&edit));
        let total: u32 = SENT.take().iter().map(|s| if let Sent::Pause(ms) = s { *ms } else { 0 }).sum();
        assert!((100..=150).contains(&total), "{total} ms");

        // Nothing was sent: the hook must know it
        FAIL.set(true);
        for pace in [Pace::Fast, Pace::Split, Pace::Frames] {
            assert!(!env.send(&Edit { pace, ..edit }));
        }
        FAIL.set(false);
    }

    #[test]
    fn commands_and_clicks() {
        let tell = start(App::default());
        assert_eq!(typed("as"), "á");
        CLICKED.set(true);
        assert_eq!(typed("s"), "s", "the click has ended the word");
        tell.send(Command::SwitchMode).unwrap();
        assert_eq!(typed(" as"), " as");
        tell.send(Command::SwitchMode).unwrap();
        let hook = Settings { spell_check: false, vietnamese: false, ..Settings::default() };
        tell.send(Command::Settings { hook, service: false }).unwrap();
        assert_eq!(typed(" text "), " tẽt ", "the settings of the window do not change the mode");
        // the mode of a window waits until it is active
        let hook = Settings::default();
        tell.send(Command::Settings { hook, service: false }).unwrap();
        let active = unsafe { GetForegroundWindow() }.0 as isize;
        tell.send(Command::Mode(active + 1, false)).unwrap();
        assert_eq!(typed(" as"), " á");
        tell.send(Command::Mode(active, false)).unwrap();
        assert_eq!(typed(" as"), " as");
        tell.send(Command::Mode(active, true)).unwrap();
        assert_eq!(typed(" as"), " á");
        // playing, and chatting
        let app = App { is_game: true, ..App { chat_keys: [b'Y', 0, 0, 0, 0, 0, 0, 0], ..App::default() } };
        let _tell = start(app);
        assert_eq!(typed("aas"), "aas");
        assert_eq!(typed("yaas"), "yấ");
    }

    #[test]
    fn a_report_does_not_contain_the_letters() {
        let _tell = start(App { pace: Pace::Split, ..App::default() });
        typed("tieengs ");
        with_hook(|h| {
            h.env.notify(Notice::Report);
            false
        });
        let text = take_report();
        assert_eq!(text.matches("phím chữ").count(), 7, "{text}");
        assert!(text.contains("gửi 1 lần xoá, 1 chữ, Split") && text.contains("phím cách"), "{text}");
        assert!(!text.contains('ê') && !text.contains('ế'), "{text}");
        assert!(take_report().is_empty());
    }

    #[test]
    fn a_mistake_does_not_stop_the_keyboard() {
        let _tell = start(App::default());
        typed("a");
        assert!(!with_hook(|_| panic!("planted")));
        assert_eq!(typed("as"), "á");
        // What UniKey sends itself must not be treated again
        typed(" a");
        let k = KBDLLHOOKSTRUCT { vkCode: b'S' as u32, dwExtraInfo: SENT_BY_UNIKEY, ..Default::default() };
        let blocked = unsafe { keyboard(HC_ACTION as i32, WPARAM(0), LPARAM(&k as *const _ as isize)) }.0 == 1;
        assert!(!blocked && SENT.take().is_empty());
        // The hook calls itself while it is working
        let k = KBDLLHOOKSTRUCT { vkCode: b'S' as u32, ..Default::default() };
        let inside = |_: &mut Hook| unsafe { keyboard(HC_ACTION as i32, WPARAM(0), LPARAM(&k as *const _ as isize)) }.0 == 1;
        assert!(!with_hook(inside));
    }

    #[test]
    fn us_keyboard() {
        let all: Vec<u8> = (0..=255).filter(|&k| us_char(k, false, false) != 0).collect();
        assert_eq!(all.len(), 48);
        assert_eq!([us_char(b'A', true, false), us_char(b'A', true, true), us_char(b'2', true, false)], *b"Aa@");
    }
}
