//! Decides what the keyboard hook does with each key.
//!
//! The hook cannot change what is already in the program. It sends Backspace, then the new
//! letters. Where the text service works (see link.rs) it leaves the keys to it instead.

use crate::around::MAX_PLAIN;
use crate::learned::{Learner, Words};
use crate::vk;
use ukengine::{Engine, Output};

pub const MAX_CHAT_KEYS: usize = 8;

#[derive(Clone, Copy, Debug, Default)]
pub struct KeyEvent {
    pub vk: u8,
    pub scan: u32,
    /// ms
    pub time: u32,
    pub extended: bool,
    pub down: bool,
    /// Sent by a program
    pub injected: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
}

/// What the hook needs to know about the program in the foreground.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct App {
    pub hwnd: isize,
    pub is_game: bool,
    /// It selects a suggestion after the caret while the user types
    pub fix_autocomplete: bool,
    /// The text service may be used here
    pub text_service: bool,
    pub pace: Pace,
    /// Keys that open the chat box, 0 where there is none
    pub chat_keys: [u8; MAX_CHAT_KEYS],
}

/// How fast the program can take corrections.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Pace {
    /// Everything at once
    #[default]
    Fast,
    /// It treats Backspace and text in two different ways: Backspace must be finished first
    Split,
    /// It looks at the keyboard once per picture: each Backspace must last that long
    Frames,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum SwitchKey {
    #[default]
    CtrlShift,
    AltZ,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub vietnamese: bool,
    /// Refuse impossible syllables, restore the words that are not Vietnamese
    pub spell_check: bool,
    /// Leave the keys alone in games, except when chatting
    pub game_mode: bool,
    pub switch_key: SwitchKey,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { vietnamese: true, spell_check: true, game_mode: true, switch_key: SwitchKey::CtrlShift }
    }
}

//------------------------------------------------------------------------------
/// Follows the chat box of a game. While playing, every key goes straight to the game. The box
/// is opened with one of the chat keys, and closed with Enter or Esc.
#[derive(Default)]
pub struct ChatTracker {
    open: bool,
    repeats: u32,
    last: u32,
}

#[derive(PartialEq)]
pub enum ChatAction {
    /// Playing: do not touch this key
    Pass,
    /// Chatting: process as text
    Type,
    /// Same, and this key also closes the box
    TypeAndClose,
}

/// ms. Nobody types: the box was probably closed with the mouse
const IDLE_TIMEOUT: i32 = 30000;
/// ms. A key that is held is repeated after one second at most, then faster
const LONGEST_REPEAT: u32 = 1500;
/// A letter is held down: the player is moving, not typing
const HELD_REPEATS: u32 = 8;

impl ChatTracker {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set(&mut self, open: bool, time: u32) {
        *self = ChatTracker { open, repeats: 0, last: time };
    }

    fn reset(&mut self) {
        *self = ChatTracker::default();
    }

    fn key_down(&mut self, e: &KeyEvent, repeated: bool, app: &App) -> ChatAction {
        if self.open && e.time.wrapping_sub(self.last) > IDLE_TIMEOUT as u32 {
            self.reset();
        }
        if !self.open {
            // Shift is allowed: Shift+Enter talks to everybody in some games
            let free = !repeated && !e.ctrl && !e.alt && !e.win;
            if free && app.chat_keys.iter().take_while(|&&k| k != 0).any(|&k| k == e.vk) {
                self.set(true, e.time);
            }
            return ChatAction::Pass; // the key that opens the box is not part of the message
        }
        self.last = e.time;
        if repeated {
            // Only movement keys (WASD) indicate walking in a game; holding h/k/o/... is laughing in chat
            if matches!(e.vk, b'W' | b'A' | b'S' | b'D') {
                self.repeats += 1;
                if self.repeats >= HELD_REPEATS {
                    self.reset();
                    return ChatAction::Pass;
                }
            }
            return ChatAction::Type;
        }
        self.repeats = 0;
        if e.vk == vk::ESCAPE || (e.vk == vk::RETURN && !e.alt) {
            self.reset();
            return ChatAction::TypeAndClose;
        }
        ChatAction::Type
    }
}

//------------------------------------------------------------------------------
/// The character of a key.
#[derive(Clone, Copy, Default)]
pub struct Char {
    /// ASCII, 0 if there is none
    pub ascii: u8,
    /// The program would receive another one (Vietnamese keyboard layout of Windows)
    pub remapped: bool,
}

/// What to send to the program.
pub struct Edit<'a> {
    /// Typed first if not 0: it takes the place of a suggestion, and is then deleted
    pub filler: u16,
    pub backs: usize,
    pub text: &'a [u16],
    /// Then this key
    pub resend: Option<&'a KeyEvent>,
    pub pace: Pace,
}

/// Does the text service handle this key?
#[derive(Clone, Copy, PartialEq)]
pub enum Service {
    No,
    /// No, because it would type badly in this edit control. It may show suggestions, in any
    /// program
    OldEdit,
    /// Yes: let the key through
    LetThrough,
    /// Yes, and the key was sent again: block this one
    SentAgain,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    ModeChanged,
    /// Ctrl+Shift+F5
    ShowPanel,
    /// Ctrl+Shift+F8
    ToggleGame,
    ChatToggled(bool),
    /// Ctrl+Shift+F9: something was typed wrong
    Report,
    /// Ctrl+Shift+F6, but there is nothing to convert, or it is not possible here
    NotConverted,
}

/// What the hook needs from Windows.
pub trait Env {
    fn translate(&mut self, e: &KeyEvent) -> Char;
    /// Nothing typed by the user may come in between. False if nothing was sent.
    fn send(&mut self, edit: &Edit) -> bool;
    /// Windows has probably given up waiting for the hook. The program then has the key
    /// already, and sending the result too would double the character.
    fn late(&mut self, e: &KeyEvent) -> bool;
    /// `may_start` is false in the middle of a word. Must be asked for each key before the hook
    /// changes anything: a refusal (`wanted` is false) also stops the text service.
    fn ask_service(&mut self, e: &KeyEvent, wanted: bool, may_start: bool) -> Service;
    fn notify(&mut self, n: Notice);
    /// The last `typed` characters before the caret were typed in English mode by mistake: the
    /// text service puts the marks. None: it takes them away again. False if it cannot.
    fn convert(&mut self, _typed: Option<usize>) -> bool {
        false
    }
    /// The English words that the user has taught.
    fn words(&self) -> Option<&'static Words> {
        None
    }
}

//------------------------------------------------------------------------------
pub struct HookCore {
    pub settings: Settings,
    engine: Engine,
    learner: Learner,
    chat: ChatTracker,
    app: App,
    down: [bool; 256],
    /// The release of this key must be blocked too
    block_up: u8,
    /// The last key that went down, and when (ms)
    last_down: (u8, u32),
    /// The last answer was Service::OldEdit
    old_edit: bool,
    pending_switch: bool,
    /// Characters typed in English mode, all together before the caret. The letters are not kept
    plain: usize,
    /// They have just been converted
    converted: bool,
}

impl Default for HookCore {
    fn default() -> Self {
        HookCore {
            settings: Settings::default(),
            engine: Engine::default(),
            learner: Learner::default(),
            chat: ChatTracker::default(),
            app: App::default(),
            down: [false; 256],
            block_up: 0,
            last_down: (0, 0),
            old_edit: false,
            pending_switch: false,
            plain: 0,
            converted: false,
        }
    }
}

impl HookCore {
    pub fn app(&self) -> &App {
        &self.app
    }

    pub fn chat_open(&self) -> bool {
        self.chat.is_open()
    }

    pub fn reset_word(&mut self) {
        self.engine.reset();
        self.forget_plain();
        self.pending_switch = false;
    }

    /// The mode of this program.
    pub fn set_mode(&mut self, vietnamese: bool) {
        if self.settings.vietnamese != vietnamese {
            self.settings.vietnamese = vietnamese;
            self.engine.reset();
        }
    }

    fn forget_plain(&mut self) {
        self.plain = 0;
        self.converted = false;
    }

    /// Another key: what was typed in English mode has changed.
    fn follow_plain(&mut self, e: &KeyEvent) {
        self.converted = false;
        self.plain = match e.vk {
            _ if self.settings.vietnamese || e.ctrl || e.alt || e.win => 0,
            vk::BACK => self.plain.saturating_sub(1),
            _ if vk::is_character(e.vk) => (self.plain + 1).min(MAX_PLAIN),
            _ => 0,
        };
    }

    /// Ctrl+Shift+F6
    fn convert(&mut self, env: &mut dyn Env) {
        let what = (!self.converted).then_some(self.plain);
        let done = what != Some(0) && self.app.text_service && env.convert(what);
        // The user forgot to switch, so this is done in any case
        let vietnamese = !self.converted;
        self.converted = vietnamese && done;
        if self.settings.vietnamese != vietnamese {
            self.settings.vietnamese = vietnamese;
            env.notify(Notice::ModeChanged);
        }
        self.engine.reset();
        if !done {
            env.notify(Notice::NotConverted);
        }
    }

    /// Another program is active, or more is known about this one.
    pub fn set_app(&mut self, app: App) {
        if app.hwnd != self.app.hwnd || app.is_game != self.app.is_game {
            self.engine.reset();
            self.chat.reset();
            self.pending_switch = false;
            self.forget_plain();
        }
        self.app = app;
    }

    /// Returns true if the key must be blocked.
    pub fn on_key(&mut self, e: &KeyEvent, env: &mut dyn Env) -> bool {
        let key = e.vk as usize;
        let repeated = e.down && self.down[key];
        self.down[key] = e.down;
        let in_game = self.app.is_game && self.settings.game_mode;

        // Not `repeated`: the release may have gone to another desktop, like the one of UAC
        let held = repeated && self.last_down.0 == e.vk && e.time.wrapping_sub(self.last_down.1) < LONGEST_REPEAT;
        if e.down {
            self.last_down = (e.vk, e.time);
        }
        if self.block_up != 0 && self.block_up == e.vk {
            if !e.down {
                self.block_up = 0;
                return true;
            }
            // Once is enough, even if Ctrl and Shift are released before it
            if held {
                return true;
            }
            // The next release must reach the program, or the key would be stuck there
            self.block_up = 0;
        }
        // A key that the program has already does not become a shortcut when Alt is released
        if e.down && !held && e.ctrl && e.shift && self.shortcut(e, in_game, env) {
            self.block_up = e.vk;
            return true;
        }
        if !in_game {
            self.check_switch_key(e, env);
            return e.down && self.type_key(e, env);
        }

        // Ctrl, Shift and Alt are game controls: they never switch the mode here
        if !e.down {
            return false;
        }
        let was_open = self.chat.is_open();
        let action = self.chat.key_down(e, repeated, &self.app);
        if action == ChatAction::Pass {
            if was_open || self.chat.is_open() {
                self.engine.reset();
            }
            return false;
        }
        let blocked = self.type_key(e, env);
        if action == ChatAction::TypeAndClose {
            self.engine.reset();
        }
        blocked
    }

    fn type_key(&mut self, e: &KeyEvent, env: &mut dyn Env) -> bool {
        if vk::is_modifier(e.vk) {
            return false;
        }
        self.follow_plain(e);
        if !self.settings.vietnamese {
            return false;
        }
        let late = env.late(e);
        let begins_word = vk::is_letter(e.vk) || matches!(e.vk, vk::OEM_4 | vk::OEM_6);
        let may_start = begins_word && !self.engine.in_word() && !late && !e.ctrl && !e.alt && !e.win;
        let service = env.ask_service(e, self.app.text_service && !self.app.is_game, may_start);
        self.old_edit = service == Service::OldEdit;
        if matches!(service, Service::LetThrough | Service::SentAgain) {
            self.engine.reset();
            return service == Service::SentAgain;
        }
        // Ctrl+Alt is AltGr
        if late || e.win || e.ctrl != e.alt {
            self.engine.reset();
            if e.vk == vk::BACK && e.ctrl {
                self.learner.backspace(true);
            }
            return false;
        }

        let words = env.words();
        let spell = self.settings.spell_check;
        match e.vk {
            vk::BACK if e.ctrl => {
                self.engine.reset();
                return false;
            }
            vk::BACK => {
                self.learner.backspace(false);
                self.engine.backspace();
                return false;
            }
            vk::RETURN | vk::TAB => {
                let out = self.engine.end_word(spell, &mut self.learner.with(words));
                return self.flush(e, &out, env);
            }
            _ => {}
        }

        let ch = env.translate(e);
        let c = ch.ascii;
        if !(0x20..0x7F).contains(&c) {
            self.engine.reset();
            return false;
        }
        if c.is_ascii_alphabetic() {
            self.learner.letter(words);
        }
        let mut out = self.engine.key(c, spell, &mut self.learner.with(words));
        if ch.remapped {
            // the original key would give another character
            if !out.handled || out.resend {
                out.text.push(c as u16);
            }
            out.handled = true;
            out.resend = false;
        }
        self.flush(e, &out, env)
    }

    fn flush(&mut self, e: &KeyEvent, out: &Output, env: &mut dyn Env) -> bool {
        if !out.handled {
            return false;
        }
        if out.backs == 0 && out.text.is_empty() && !out.resend {
            return true;
        }
        let mut backs = out.backs;
        let mut filler = 0;
        if backs > 0 && (self.app.fix_autocomplete || self.old_edit) && !self.app.is_game {
            // The address bar of the browsers selects its suggestion, like "File name" and "Run",
            // and the first Backspace would only delete that
            filler = 0x202F;
            backs += 1;
        }
        let edit = Edit { filler, backs, text: &out.text, resend: out.resend.then_some(e), pace: self.app.pace };
        if env.late(e) || !env.send(&edit) {
            self.engine.reset();
            return false; // let the key through rather than losing it
        }
        true
    }

    /// The release of Ctrl and Shift is never blocked: the program would believe that they are
    /// still held down.
    fn check_switch_key(&mut self, e: &KeyEvent, env: &mut dyn Env) {
        let ctrl_shift = self.settings.switch_key == SwitchKey::CtrlShift;
        let (is_key1, is_key2, other) = if ctrl_shift {
            (vk::is_ctrl(e.vk), vk::is_shift(e.vk), e.alt || e.win)
        } else {
            (vk::is_alt(e.vk), e.vk == b'Z', e.ctrl || e.shift || e.win)
        };
        if !is_key1 && !is_key2 {
            self.pending_switch = false;
            return;
        }
        if e.down {
            // the event of a key arrives before its state changes.
            // For Alt+Z, Alt must already be held before Z is pressed (Z then Alt+Tab must not switch)
            self.pending_switch = if ctrl_shift {
                (is_key1 || e.ctrl) && (is_key2 || e.shift) && !other
            } else {
                is_key2 && e.alt && !other
            };
        } else if self.pending_switch {
            self.pending_switch = false;
            self.settings.vietnamese = !self.settings.vietnamese;
            self.engine.reset();
            env.notify(Notice::ModeChanged);
        }
    }

    /// Ctrl+Shift+Fx
    fn shortcut(&mut self, e: &KeyEvent, in_game: bool, env: &mut dyn Env) -> bool {
        if e.alt || e.win {
            return false;
        }
        let notice = match e.vk {
            vk::F7 if in_game => {
                let open = !self.chat.is_open();
                self.chat.set(open, e.time);
                self.engine.reset();
                Notice::ChatToggled(open)
            }
            vk::F6 if !in_game => {
                self.pending_switch = false;
                self.convert(env);
                return true;
            }
            vk::F8 => Notice::ToggleGame,
            vk::F9 => Notice::Report,
            vk::F5 if !in_game => Notice::ShowPanel,
            _ => return false,
        };
        if !matches!(notice, Notice::ChatToggled(_)) {
            self.pending_switch = false;
        }
        env.notify(notice);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        asked: Vec<Option<usize>>,
        refuse: bool,
        notices: Vec<Notice>,
    }

    impl Env for Fake {
        fn translate(&mut self, e: &KeyEvent) -> Char {
            Char { ascii: e.vk.to_ascii_lowercase(), remapped: false }
        }
        fn send(&mut self, _: &Edit) -> bool {
            true
        }
        fn late(&mut self, _: &KeyEvent) -> bool {
            false
        }
        fn ask_service(&mut self, _: &KeyEvent, _: bool, _: bool) -> Service {
            Service::No
        }
        fn notify(&mut self, n: Notice) {
            self.notices.push(n);
        }
        fn convert(&mut self, typed: Option<usize>) -> bool {
            self.asked.push(typed);
            !self.refuse
        }
    }

    fn press(core: &mut HookCore, env: &mut Fake, vk: u8, ctrl: bool, shift: bool) -> bool {
        let e = KeyEvent { vk, ctrl, shift, down: true, ..KeyEvent::default() };
        let blocked = core.on_key(&e, env);
        assert_eq!(core.on_key(&KeyEvent { down: false, ..e }, env), blocked && vk == vk::F6);
        blocked
    }

    fn typed(core: &mut HookCore, env: &mut Fake, keys: &[u8]) {
        for &k in keys {
            press(core, env, k, false, false);
        }
    }

    fn english() -> HookCore {
        let mut core = HookCore::default();
        core.settings.vietnamese = false;
        core.set_app(App { hwnd: 1, text_service: true, ..App::default() });
        core
    }

    #[test]
    fn convert_and_back() {
        let (mut core, mut env) = (english(), Fake::default());
        typed(&mut core, &mut env, b"TIEENGS X");
        press(&mut core, &mut env, vk::SHIFT, false, true);
        typed(&mut core, &mut env, &[vk::BACK, 0xBC]);
        for wanted in [Some(9), None, Some(9)] {
            assert!(press(&mut core, &mut env, vk::F6, true, true));
            assert_eq!(env.asked.pop(), Some(wanted));
            assert_eq!(core.settings.vietnamese, wanted.is_some());
            assert_eq!(std::mem::take(&mut env.notices), [Notice::ModeChanged]);
        }
        // Another letter: there is nothing to take back
        typed(&mut core, &mut env, b"A");
        press(&mut core, &mut env, vk::F6, true, true);
        assert!(env.asked.is_empty() && core.settings.vietnamese);
        assert_eq!(env.notices, [Notice::NotConverted]);
    }

    #[test]
    fn only_what_was_just_typed() {
        type Step = fn(&mut HookCore, &mut Fake);
        let steps: [(Step, Option<usize>); 9] = [
            (|_, _| {}, Some(2)),
            (|c, e| assert!(!press(c, e, vk::RETURN, false, false)), None),
            (|c, e| assert!(!press(c, e, 0x25, false, false)), None),
            (|c, e| assert!(!press(c, e, b'V', true, false)), None),
            (|c, _| c.reset_word(), None),
            (|c, _| c.set_app(App { hwnd: 2, text_service: true, ..App::default() }), None),
            (|c, _| c.set_app(App { text_service: false, ..*c.app() }), None),
            // The mode of the program is known a little later, or the user has switched
            (|c, _| c.set_mode(true), Some(2)),
            (|c, e| typed(c, e, &[vk::BACK; 5]), None),
        ];
        for (i, (step, wanted)) in steps.into_iter().enumerate() {
            let (mut core, mut env) = (english(), Fake::default());
            typed(&mut core, &mut env, b"AA");
            step(&mut core, &mut env);
            press(&mut core, &mut env, vk::F6, true, true);
            assert_eq!(env.asked, wanted.map(Some).into_iter().collect::<Vec<_>>(), "step {i}");
            assert!(core.settings.vietnamese, "in any case");
            assert_eq!(env.notices.contains(&Notice::NotConverted), wanted.is_none());
        }
        let (mut core, mut env) = (english(), Fake::default());
        typed(&mut core, &mut env, &[b'A'; 500]);
        press(&mut core, &mut env, vk::F6, true, true);
        assert_eq!(env.asked, [Some(MAX_PLAIN)]);
    }

    #[test]
    fn a_program_that_refuses_and_a_game() {
        let (mut core, mut env) = (english(), Fake { refuse: true, ..Fake::default() });
        typed(&mut core, &mut env, b"AA");
        press(&mut core, &mut env, vk::F6, true, true);
        press(&mut core, &mut env, vk::F6, true, true);
        assert_eq!(env.asked, [Some(2), Some(2)], "tried again, and nothing to take back");
        core.set_app(App { is_game: true, ..*core.app() });
        assert!(!press(&mut core, &mut env, vk::F6, true, true), "the key belongs to the game");
    }
}
