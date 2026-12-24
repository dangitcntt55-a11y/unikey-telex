//! Decides what the keyboard hook does with each key.
//!
//! The hook cannot change what is already in the program. It sends Backspace, then the new
//! letters. Where the text service works (see link.rs) it leaves the keys to it instead.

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
            if vk::is_letter(e.vk) {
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
    pending_switch: bool,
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
            pending_switch: false,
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
    }

    /// Another program is active, or more is known about this one.
    pub fn set_app(&mut self, app: App) {
        if app.hwnd != self.app.hwnd || app.is_game != self.app.is_game {
            self.engine.reset();
            self.chat.reset();
            self.pending_switch = false;
        }
        self.app = app;
    }

    /// Returns true if the key must be blocked.
    pub fn on_key(&mut self, e: &KeyEvent, env: &mut dyn Env) -> bool {
        let key = e.vk as usize;
        let repeated = e.down && self.down[key];
        self.down[key] = e.down;
        let in_game = self.app.is_game && self.settings.game_mode;

        if !e.down && self.block_up != 0 && self.block_up == e.vk {
            self.block_up = 0;
            return true;
        }
        if e.down && e.ctrl && e.shift && self.shortcut(e, in_game, env) {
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
        if !self.settings.vietnamese || vk::is_modifier(e.vk) {
            return false;
        }
        let late = env.late(e);
        let begins_word = vk::is_letter(e.vk) || matches!(e.vk, vk::OEM_4 | vk::OEM_6);
        let may_start = begins_word && !self.engine.in_word() && !late && !e.ctrl && !e.alt && !e.win;
        let service = env.ask_service(e, self.app.text_service && !self.app.is_game, may_start);
        if service != Service::No {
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
        if (vk::NUMPAD0..=vk::NUMPAD9).contains(&e.vk) {
            self.engine.put_char(c);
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
        if backs > 0 && self.app.fix_autocomplete && !self.app.is_game {
            // The address bar of the browsers selects its suggestion, and the first Backspace
            // would only delete that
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
            // the event of a key arrives before its state changes
            let key1 = is_key1 || if ctrl_shift { e.ctrl } else { e.alt };
            let key2 = is_key2 || if ctrl_shift { e.shift } else { self.down[b'Z' as usize] };
            self.pending_switch = key1 && key2 && !other;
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
