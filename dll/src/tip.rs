//! The text service itself. Windows calls it in the thread of the window that has the focus.
//!
//! While it changes the text, the program calls it back (OnEndEdit, OnCompositionTerminated).
//! So nothing may stay borrowed while something else is called: interfaces are cloned first.

use crate::attribute::{List, Plain, PLAIN};
use crate::{guard, Alive};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::Ordering::SeqCst;
use ukcore::around::{self, Change, Last};
use ukcore::composer::Composer;
use ukcore::learned::Words;
use ukcore::link::{self, LinkView};
use ukcore::vk;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER};
use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, GetKeyboardLayout, ToUnicodeEx};
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::IsWindow;

/// The word in the program.
#[derive(Clone)]
struct Shown {
    comp: ITfComposition,
    ctx: ITfContext,
}

/// Next to the caret.
#[derive(Default)]
struct Around {
    before: Vec<u16>,
    after: Option<u16>,
}

#[implement(
    ITfTextInputProcessor,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink,
    ITfTextEditSink,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfDisplayAttributeProvider
)]
pub struct Tip {
    mgr: RefCell<Option<ITfThreadMgr>>,
    id: Cell<u32>,
    mgr_cookie: Cell<u32>,
    focus_cookie: Cell<u32>,
    edit_cookie: Cell<u32>,
    /// The context whose edits are watched
    watched: RefCell<Option<ITfContext>>,
    /// None: no word is being typed
    shown: RefCell<Option<Shown>>,
    shown_text: RefCell<Vec<u16>>,
    word: RefCell<Composer>,
    /// The program has already asked about this Backspace
    backspace_seen: Cell<bool>,
    attribute: Cell<Option<u32>>,
    /// Inside one of our own edit sessions
    busy: Cell<u32>,
    /// None: UniKeyGame was never started
    link: Cell<Option<&'static LinkView>>,
    me: Cell<i64>,
    /// Last marker received, see ukcore::link
    turn: Cell<i32>,
    /// This thread has the focus...
    focused: Cell<bool>,
    /// ...and a place to type
    has_text: Cell<bool>,
    /// The last key was for an old edit control, where the hook must type. It knows this too, but
    /// the control may have appeared after a word was given to this service
    old_edit: Cell<bool>,
    last: RefCell<Last>,
    /// Counter of the hook, see LinkView
    clicks: Cell<i32>,
    /// The text that can be read is not the one on the screen
    strange: Cell<bool>,
    /// The word that is typed goes on with letters of the program
    attached: Cell<bool>,
    /// The last conversion, to take it back
    changed: RefCell<Option<Change>>,
    _alive: Alive,
}

#[implement(ITfEditSession)]
struct Session {
    work: Box<dyn Fn(u32) -> Result<()>>,
    _alive: Alive,
}

impl ITfEditSession_Impl for Session_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        guard(|| (self.work)(ec))
    }
}

fn session(work: impl Fn(u32) -> Result<()> + 'static) -> ITfEditSession {
    Session { work: Box::new(work), _alive: Alive::new() }.into()
}

//------------------------------------------------------------------------------
fn down(key: u8) -> bool {
    unsafe { GetKeyState(key as i32) < 0 }
}

/// The ASCII character of the key, 0 if there is none.
fn char_of(key: u8, lp: LPARAM) -> u8 {
    let mut state = [0u8; 256];
    if down(vk::SHIFT) {
        state[vk::SHIFT as usize] = 0x80;
    }
    let mut buf = [0u16; 8];
    let n = unsafe {
        if GetKeyState(vk::CAPITAL as i32) & 1 != 0 {
            state[vk::CAPITAL as usize] = 1;
        }
        if GetKeyState(vk::NUMLOCK as i32) & 1 != 0 {
            state[vk::NUMLOCK as usize] = 1;
        }
        // 4: do not disturb the dead keys
        ToUnicodeEx(key as u32, (lp.0 >> 16) as u32 & 0xFF, &state, &mut buf, 4, Some(GetKeyboardLayout(0)))
    };
    if n == 1 && (0x20..0x7F).contains(&buf[0]) { buf[0] as u8 } else { 0 }
}

fn compartment_set(owner: &impl Interface, which: &GUID) -> bool {
    let value = || unsafe { owner.cast::<ITfCompartmentMgr>()?.GetCompartment(which)?.GetValue() };
    value().ok().and_then(|v| i32::try_from(&v).ok()).is_some_and(|v| v != 0)
}

fn selection(ctx: &ITfContext, ec: u32) -> Option<ITfRange> {
    let mut sel = [TF_SELECTION::default()];
    let mut n = 0;
    unsafe { ctx.GetSelection(ec, TF_DEFAULT_SELECTION, &mut sel, &mut n).ok()? };
    let [sel] = sel;
    std::mem::ManuallyDrop::into_inner(sel.range).filter(|_| n > 0)
}

fn is_password(ctx: &ITfContext, ec: u32, range: &ITfRange) -> bool {
    let scopes = || -> Result<bool> {
        unsafe {
            let value = ctx.GetAppProperty(&GUID_PROP_INPUTSCOPE)?.GetValue(ec, range)?;
            let scope: ITfInputScope = IUnknown::try_from(&value)?.cast()?;
            let (mut list, mut n) = (std::ptr::null_mut(), 0);
            scope.GetInputScopes(&mut list, &mut n)?;
            if list.is_null() {
                return Ok(false);
            }
            let found = std::slice::from_raw_parts(list, n as usize).contains(&IS_PASSWORD);
            CoTaskMemFree(Some(list.cast()));
            Ok(found)
        }
    };
    scopes().unwrap_or(false)
}

/// None if something is selected, or if it is a password.
fn read_around(ctx: &ITfContext, ec: u32, length: usize) -> Option<Around> {
    let caret = selection(ctx, ec)?;
    unsafe {
        if !caret.IsEmpty(ec).ok()?.as_bool() || is_password(ctx, ec, &caret) {
            return None;
        }
        let read = |start: i32, end: i32| -> Option<Vec<u16>> {
            let range = caret.Clone().ok()?;
            let (mut moved, mut n) = (0, 0);
            range.ShiftStart(ec, start, &mut moved, std::ptr::null()).ok()?;
            range.ShiftEnd(ec, end, &mut moved, std::ptr::null()).ok()?;
            let mut text = vec![0; (end - start) as usize];
            range.GetText(ec, 0, &mut text, &mut n).ok()?;
            text.truncate(n as usize);
            Some(text)
        };
        Some(Around { before: read(-(length as i32), 0)?, after: read(0, 1)?.first().copied() })
    }
}

fn served(link: Option<&LinkView>) -> bool {
    link.is_some_and(|l| match l.window.load(SeqCst) {
        0 => false,
        w => unsafe { IsWindow(Some(HWND(w as isize as *mut _))).as_bool() },
    })
}

//------------------------------------------------------------------------------
impl Tip {
    pub fn new() -> Tip {
        Tip {
            mgr: RefCell::new(None),
            id: Cell::new(0),
            mgr_cookie: Cell::new(TF_INVALID_COOKIE),
            focus_cookie: Cell::new(TF_INVALID_COOKIE),
            edit_cookie: Cell::new(TF_INVALID_COOKIE),
            watched: RefCell::new(None),
            shown: RefCell::new(None),
            shown_text: RefCell::new(Vec::new()),
            word: RefCell::new(Composer::new(true)),
            backspace_seen: Cell::new(false),
            attribute: Cell::new(None),
            busy: Cell::new(0),
            link: Cell::new(None),
            me: Cell::new(0),
            turn: Cell::new(0),
            focused: Cell::new(false),
            has_text: Cell::new(false),
            old_edit: Cell::new(false),
            last: RefCell::default(),
            clicks: Cell::new(0),
            strange: Cell::new(false),
            attached: Cell::new(false),
            changed: RefCell::default(),
            _alive: Alive::new(),
        }
    }

    fn mgr(&self) -> Option<ITfThreadMgr> {
        self.mgr.borrow().clone()
    }

    fn shown(&self) -> Option<Shown> {
        self.shown.borrow().clone()
    }

    fn word_active(&self) -> bool {
        self.word.borrow().active()
    }

    /// Tells the hook of UniKeyGame whether the keys can be left to this service. Fields where
    /// TSF is switched off (passwords, web games) count too: nothing must be changed there.
    fn claim(&self) {
        if self.link.get().is_none() {
            self.link.set(ukcore::mapping::open(false));
        }
        if let Some(l) = self.link.get() {
            if self.focused.get() && self.has_text.get() && !self.old_edit.get() {
                l.claim(self.me.get());
            } else {
                l.release(self.me.get());
            }
        }
    }

    fn words(&self) -> Option<&'static Words> {
        self.link.get().map(|l| &l.words)
    }

    /// A Backspace for the program. It usually asks first, but not always.
    fn deleted(&self, whole_word: bool, test: bool) {
        if test || !self.backspace_seen.get() {
            self.word.borrow_mut().learner.backspace(whole_word);
        }
        self.backspace_seen.set(test);
    }

    fn count(&self, what: impl Fn(&LinkView) -> &std::sync::atomic::AtomicI32) {
        if let Some(l) = self.link.get() {
            what(l).fetch_add(1, SeqCst);
        }
    }

    fn forget(&self) {
        self.word.borrow_mut().reset();
        let old = self.shown.borrow_mut().take();
        drop(old); // may call the program
    }

    /// May the text be changed now?
    fn writable(&self, ctx: &ITfContext) -> bool {
        // UniKeyGame may be started at any time
        if self.link.get().is_none() {
            self.claim();
        }
        let Some(l) = self.link.get().filter(|l| served(Some(l))) else { return false };
        if l.state.load(SeqCst) & link::ENABLED == 0 || self.old_edit.get() {
            return false;
        }
        let status = unsafe { ctx.GetStatus() }.map_or(0, |s| s.dwDynamicFlags);
        status & (TF_SD_READONLY | TF_SD_LOADING) == 0
            && !compartment_set(ctx, &GUID_COMPARTMENT_KEYBOARD_DISABLED)
            && !compartment_set(ctx, &GUID_COMPARTMENT_EMPTYCONTEXT)
            && !self.mgr().is_some_and(|m| compartment_set(&m, &GUID_COMPARTMENT_KEYBOARD_DISABLED))
    }

    fn state(&self, flag: i32) -> bool {
        self.link.get().is_some_and(|l| l.state.load(SeqCst) & flag != 0)
    }

    /// May the keys be used now?
    fn usable(&self, ctx: &ITfContext) -> bool {
        let ours = self.writable(ctx)
            && self.state(link::VIETNAMESE)
            && self.link.get().is_some_and(|l| {
                l.driver.load(SeqCst) == self.me.get() && l.turn.load(SeqCst) == self.turn.get()
            });
        if ours && !self.word_active() {
            self.word.borrow_mut().spell = self.state(link::SPELL_CHECK);
        }
        ours
    }

    /// The text next to the caret.
    fn look(&self, ctx: &ITfContext, length: usize) -> Option<Around> {
        let found = Rc::new(RefCell::new(None));
        let (out, context) = (found.clone(), ctx.clone());
        let s = session(move |ec| {
            *out.borrow_mut() = read_around(&context, ec, length);
            Ok(())
        });
        let _ = unsafe { ctx.RequestEditSession(self.id.get(), &s, TF_ES_SYNC | TF_ES_READ) }; // never runs later
        let found = found.borrow_mut().take();
        found
    }

    fn unwatch(&self) {
        let old = self.watched.borrow_mut().take();
        let cookie = self.edit_cookie.replace(TF_INVALID_COOKIE);
        if let (Some(ctx), true) = (old, cookie != TF_INVALID_COOKIE) {
            let _ = ctx.cast::<ITfSource>().and_then(|s| unsafe { s.UnadviseSink(cookie) });
        }
    }

    /// Shows the text in the composition, with the caret after it.
    fn set_text(&self, ec: u32, text: &[u16]) -> Result<()> {
        let Shown { comp, ctx } = self.shown().ok_or(E_FAIL)?;
        unsafe {
            let range = comp.GetRange()?;
            range.SetText(ec, 0, text)?;
            *self.shown_text.borrow_mut() = text.to_vec();
            if let (Some(a), Ok(prop)) = (self.attribute.get(), ctx.GetProperty(&GUID_PROP_ATTRIBUTE)) {
                let _ = prop.SetValue(ec, &range, &VARIANT::from(a as i32));
            }
            if let Ok(end) = range.Clone() {
                let _ = end.Collapse(ec, TF_ANCHOR_END);
                let style = TF_SELECTIONSTYLE { ase: TF_AE_NONE, fInterimChar: false.into() };
                let sel = [TF_SELECTION { range: std::mem::ManuallyDrop::new(Some(end)), style }];
                let _ = ctx.SetSelection(ec, &sel);
                let [sel] = sel;
                drop(std::mem::ManuallyDrop::into_inner(sel.range));
            }
        }
        Ok(())
    }

    fn end_composition(&self, ec: u32) {
        let old = self.shown.borrow_mut().take();
        if let Some(Shown { comp, ctx }) = old {
            unsafe {
                if let (Ok(range), Ok(prop)) = (comp.GetRange(), ctx.GetProperty(&GUID_PROP_ATTRIBUTE)) {
                    let _ = prop.Clear(ec, &range);
                }
                let _ = comp.EndComposition(ec);
            }
        }
        self.word.borrow_mut().reset();
    }
}

impl Tip_Impl {
    fn watch(&self, doc: Option<&ITfDocumentMgr>) {
        self.unwatch();
        let Some(ctx) = doc.and_then(|d| unsafe { d.GetTop() }.ok()) else { return };
        *self.watched.borrow_mut() = Some(ctx.clone());
        let sink: ITfTextEditSink = self.to_interface();
        let cookie = ctx.cast::<ITfSource>().and_then(|s| unsafe { s.AdviseSink(&ITfTextEditSink::IID, &sink) });
        self.edit_cookie.set(cookie.unwrap_or(TF_INVALID_COOKIE));
    }

    fn activate(&self, mgr: &ITfThreadMgr, id: u32) -> Result<()> {
        *self.mgr.borrow_mut() = Some(mgr.clone());
        self.id.set(id);
        self.me.set(unsafe { link::owner_id(GetCurrentProcessId(), GetCurrentThreadId()) });
        unsafe {
            if let Ok(source) = mgr.cast::<ITfSource>() {
                let sink: ITfThreadMgrEventSink = self.to_interface();
                self.mgr_cookie.set(source.AdviseSink(&ITfThreadMgrEventSink::IID, &sink).unwrap_or(TF_INVALID_COOKIE));
                let sink: ITfThreadFocusSink = self.to_interface();
                self.focus_cookie.set(source.AdviseSink(&ITfThreadFocusSink::IID, &sink).unwrap_or(TF_INVALID_COOKIE));
            }
            self.focused.set(mgr.IsThreadFocus().is_ok_and(|f| f.as_bool()));
            let sink: ITfKeyEventSink = self.to_interface();
            mgr.cast::<ITfKeystrokeMgr>()?.AdviseKeyEventSink(id, &sink, true)?;
            let categories: Result<ITfCategoryMgr> = CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER);
            self.attribute.set(categories.and_then(|c| c.RegisterGUID(&PLAIN)).ok());
            self.watch(mgr.GetFocus().ok().as_ref());
        }
        self.has_text.set(self.watched.borrow().is_some());
        self.claim();
        Ok(())
    }

    fn deactivate(&self) {
        let Some(mgr) = self.mgr() else { return };
        self.finish(false);
        self.focused.set(false);
        self.claim();
        self.unwatch();
        unsafe {
            if let Ok(source) = mgr.cast::<ITfSource>() {
                for cookie in [self.mgr_cookie.replace(TF_INVALID_COOKIE), self.focus_cookie.replace(TF_INVALID_COOKIE)] {
                    if cookie != TF_INVALID_COOKIE {
                        let _ = source.UnadviseSink(cookie);
                    }
                }
            }
            let _ = mgr.cast::<ITfKeystrokeMgr>().and_then(|k| k.UnadviseKeyEventSink(self.id.get()));
        }
        self.forget();
        *self.mgr.borrow_mut() = None;
        self.id.set(0);
    }

    //--------------------------------------------------------------------------
    fn on_key(&self, ctx: Option<&ITfContext>, key: WPARAM, lp: LPARAM, test: bool) -> bool {
        let old_edit = ukcore::focus::is_old_edit(unsafe { GetFocus() });
        if self.old_edit.replace(old_edit) != old_edit {
            self.claim();
        }
        let clicks = self.link.get().map_or(0, |l| l.clicks.load(SeqCst));
        if self.clicks.replace(clicks) != clicks {
            *self.last.borrow_mut() = Last::Moved;
            self.word.borrow_mut().comes_after(0);
        }
        let taken = self.treat_key(ctx, key, lp, test);
        let key = key.0 as u8;
        if vk::is_modifier(key) || key == link::MARKER || (taken && test) {
            return taken;
        }
        // The program has not used the key yet
        let shortcut = [vk::CONTROL, vk::MENU, vk::LWIN, vk::RWIN].into_iter().any(down);
        let last = match if shortcut { 0 } else { char_of(key, lp) } {
            _ if taken => Last::Unknown,
            0 => {
                let text = ctx
                    .filter(|c| self.state(link::VIETNAMESE) && self.writable(c))
                    .and_then(|c| self.look(c, around::READ));
                match text {
                    Some(t) if key == vk::BACK && !shortcut => Last::Back(t.before),
                    Some(t) => Last::Key(t.before),
                    None => Last::Unknown,
                }
            }
            c => Last::Char(c),
        };
        *self.last.borrow_mut() = last;
        taken
    }

    /// With `test` the program only asks. A key that is not part of the word ends it, and this
    /// must be done before the program receives the key. Returns true if the key is taken.
    fn treat_key(&self, ctx: Option<&ITfContext>, key: WPARAM, lp: LPARAM, test: bool) -> bool {
        let key = key.0 as u8;
        match key {
            link::MARKER if (lp.0 >> 16) as u16 & 0xFF == link::COMMAND => {
                if !test {
                    self.command(ctx);
                }
                return served(self.link.get());
            }
            _ if vk::is_modifier(key) => return false,
            link::MARKER => {
                // the keys after this one are for us
                if let (Some(l), false) = (self.link.get(), test) {
                    self.turn.set((lp.0 >> 16) as i32 & 0xFF);
                    l.answered.store(self.turn.get(), SeqCst);
                }
                return served(self.link.get());
            }
            vk::PACKET => {
                // text sent by a program, maybe by the hook just before the hand-over
                self.finish(false);
                self.word.borrow_mut().comes_after(0);
                return false;
            }
            _ => {}
        }
        if !self.focused.replace(true) {
            self.claim(); // a key is a proof
        }
        let Some(ctx) = ctx.filter(|c| self.usable(c)) else {
            self.finish(false); // switched off during a word
            self.word.borrow_mut().comes_after(0);
            return false;
        };
        if self.shown().is_some_and(|s| s.ctx != *ctx) {
            self.finish(false);
            self.word.borrow_mut().comes_after(0);
        }
        if [vk::CONTROL, vk::MENU, vk::LWIN, vk::RWIN].into_iter().any(down) {
            self.finish(false);
            self.word.borrow_mut().comes_after(0);
            if key == vk::BACK && down(vk::CONTROL) {
                self.deleted(true, test);
            }
            return false;
        }
        match key {
            vk::BACK => {
                if !self.word_active() {
                    self.deleted(false, test);
                    self.word.borrow_mut().comes_after(0);
                    return false;
                }
                if !test {
                    self.word.borrow_mut().backspace();
                    self.update(ctx);
                }
                return true;
            }
            vk::RETURN | vk::TAB => {
                self.finish(true);
                self.word.borrow_mut().comes_after(0);
                return false;
            }
            _ => {}
        }
        let c = char_of(key, lp);
        if c == 0 {
            self.finish(false);
            self.word.borrow_mut().comes_after(0);
            return false;
        }
        let first = !self.word_active();
        if self.word.borrow().must_know_before(c) {
            if let Some(text) = self.look(ctx, around::READ).filter(|t| !self.strange.get() && self.last.borrow().allows(&t.before)) {
                self.word.borrow_mut().comes_after(around::context(&text.before, c, self.state(link::SPELL_CHECK)));
            }
        }
        let mut next = self.word.borrow().clone();
        if next.key(c, self.words()) {
            // Passwords: decided before taking the key, it could not be given back safely
            if first && self.at_password(ctx) {
                return false;
            }
            if !test {
                if first {
                    if self.go_on(ctx, c) {
                        return true;
                    }
                } else if self.attached.get() && self.word.borrow().is_plain() && around::is_mark(c) {
                    if self.go_on_with_both(ctx, c) {
                        return true;
                    }
                    // It is finished, or its marks have been switched off
                    next = self.word.borrow().clone();
                    next.key(c, self.words());
                }
                next.learner.letter(self.words());
                *self.word.borrow_mut() = next;
                if !self.update(ctx) && first {
                    self.forget(); // nothing was changed: the program can have the key
                    return false;
                }
            }
            return true;
        }
        if !first {
            *self.word.borrow_mut() = next; // maybe restored: "text " and not "tẽt "
            self.commit();
        } else {
            *self.word.borrow_mut() = next; // often the program only asks about such a key
        }
        false
    }

    /// The caret is after a word of the program, and `c` puts a mark on it.
    fn go_on(&self, ctx: &ITfContext, c: u8) -> bool {
        self.attached.set(false);
        let Some(text) = self.look(ctx, around::READ) else { return false };
        let last = self.last.borrow().clone();
        if last.denies(&text.before) {
            self.strange.set(true);
        } else if matches!(last, Last::Char(_)) {
            self.strange.set(false);
        }
        if self.strange.get() || !last.allows(&text.before) {
            return false;
        }
        match around::resume(&text.before, text.after, c, self.state(link::SPELL_CHECK)) {
            Some((n, word)) => self.replace(ctx, n, word),
            None => {
                self.attached.set(text.before.last().is_some_and(|&b| around::in_word(b)));
                false
            }
        }
    }

    /// The same for "q" of the program and "ua" that was typed after it, when f comes.
    fn go_on_with_both(&self, ctx: &ITfContext, c: u8) -> bool {
        let typed = self.word.borrow().text().to_vec();
        let Some(text) = self.look(ctx, around::READ).filter(|t| t.before.ends_with(&typed)) else { return false };
        let spell = self.state(link::SPELL_CHECK);
        match around::resume(&text.before, text.after, c, spell) {
            Some((n, word)) if n > typed.len() => {
                self.attached.set(false);
                self.commit();
                self.replace(ctx, n, word)
            }
            _ => {
                if text.after.is_none_or(|a| !around::in_word(a)) && around::is_letter_of(&text.before, c, spell) {
                    self.word.borrow_mut().leave_alone(); // "win" and "do", then w
                }
                false
            }
        }
    }

    /// The last `n` characters before the caret become `word`, that goes on.
    fn replace(&self, ctx: &ITfContext, n: usize, word: Composer) -> bool {
        let new = word.text().to_vec();
        if !self.take_over(ctx, n) {
            return false;
        }
        *self.word.borrow_mut() = word;
        self.run_now(ctx, move |me, ec| me.set_text(ec, &new)) || {
            self.give_up(ctx);
            false
        }
    }

    /// The last `n` characters before the caret become the word that is shown. Browsers want
    /// this in a session of its own, before the text is changed.
    fn take_over(&self, ctx: &ITfContext, n: usize) -> bool {
        let context = ctx.clone();
        let ok = self.run_now(ctx, move |me, ec| {
            let range = selection(&context, ec).ok_or(E_FAIL)?;
            unsafe { range.ShiftStart(ec, -(n as i32), &mut 0, std::ptr::null())? };
            me.compose(&context, ec, &range)
        });
        if ok && self.shown().is_some() {
            return true;
        }
        self.give_up(ctx);
        false
    }

    /// Nothing was changed.
    fn give_up(&self, ctx: &ITfContext) {
        self.run(ctx, |me, ec| {
            me.end_composition(ec);
            Ok(())
        });
        self.forget();
    }

    /// Ctrl+Shift+F6, see LinkView::command.
    fn command(&self, ctx: Option<&ITfContext>) {
        self.finish(false);
        let old = self.changed.take();
        let (Some(l), Some(ctx)) = (self.link.get(), ctx.filter(|c| self.writable(c))) else { return };
        let what = l.command.load(SeqCst);
        let length = match &old {
            Some(o) if what == link::REVERT => o.new.len(),
            _ => what.clamp(0, around::MAX_PLAIN as i32) as usize + 1,
        };
        let Some(text) = self.look(ctx, length) else { return };
        let change = if what == link::REVERT {
            old.map(|o| Change { old: o.new, new: o.old }).filter(|c| around::same(&text.before, &c.old))
        } else {
            around::convert(&text.before, what.max(0) as usize, self.state(link::SPELL_CHECK), self.words())
        };
        let Some(change) = change.filter(|_| !self.strange.get()) else { return };
        if !self.take_over(ctx, change.old.len()) {
            return;
        }
        let new = change.new.clone();
        let done = self.run_now(ctx, move |me, ec| {
            me.set_text(ec, &new)?;
            me.end_composition(ec);
            Ok(())
        });
        if !done {
            self.give_up(ctx);
            return;
        }
        l.command.store(link::DONE, SeqCst);
        *self.last.borrow_mut() = Last::Moved; // the last word may not be finished
        if what != link::REVERT {
            *self.changed.borrow_mut() = Some(change);
        }
    }

    fn run(&self, ctx: &ITfContext, work: impl Fn(&Tip_Impl, u32) -> Result<()> + 'static) -> bool {
        self.run_with(ctx, true, work)
    }

    /// Now or never.
    fn run_now(&self, ctx: &ITfContext, work: impl Fn(&Tip_Impl, u32) -> Result<()> + 'static) -> bool {
        self.run_with(ctx, false, work)
    }

    fn run_with(&self, ctx: &ITfContext, or_later: bool, work: impl Fn(&Tip_Impl, u32) -> Result<()> + 'static) -> bool {
        let me = self.to_object();
        let s = session(move |ec| {
            me.busy.set(me.busy.get() + 1);
            let r = guard(|| work(&me, ec));
            me.busy.set(me.busy.get() - 1);
            r
        });
        let request = |flags| unsafe { ctx.RequestEditSession(self.id.get(), &s, flags | TF_ES_READWRITE) };
        let mut r = request(TF_ES_SYNC);
        if or_later && r == Ok(TF_E_SYNCHRONOUS) {
            r = request(TF_ES_ASYNC);
        }
        let ok = r.is_ok_and(|hr| hr.is_ok());
        if !ok {
            self.count(|l| &l.failed);
        }
        ok
    }

    /// Shows the word in the program.
    fn update(&self, ctx: &ITfContext) -> bool {
        let context = ctx.clone();
        self.run(ctx, move |me, ec| {
            if me.shown().is_none() {
                me.start(&context, ec)?;
            }
            let text = me.word.borrow().text().to_vec();
            let r = me.set_text(ec, &text);
            if text.is_empty() {
                me.end_composition(ec);
            }
            r
        })
    }

    /// The word is finished. `restore`: put back a word that is not Vietnamese.
    fn finish(&self, restore: bool) {
        if restore && self.shown().is_some() {
            self.word.borrow_mut().end(self.words());
        }
        self.commit();
    }

    fn commit(&self) {
        if let Some(Shown { comp, ctx }) = self.shown() {
            let text = self.word.borrow().text().to_vec();
            self.run(&ctx, move |me, ec| {
                if me.shown().is_some_and(|s| s.comp == comp) {
                    if *me.shown_text.borrow() != text {
                        let _ = me.set_text(ec, &text);
                    }
                    me.end_composition(ec);
                }
                Ok(())
            });
        }
        self.word.borrow_mut().reset();
    }

    fn at_password(&self, ctx: &ITfContext) -> bool {
        let found = Rc::new(Cell::new(false));
        let (out, context) = (found.clone(), ctx.clone());
        let s = session(move |ec| {
            out.set(selection(&context, ec).is_some_and(|r| is_password(&context, ec, &r)));
            Ok(())
        });
        let _ = unsafe { ctx.RequestEditSession(self.id.get(), &s, TF_ES_SYNC | TF_ES_READ) }; // never runs later
        found.get()
    }

    fn start(&self, ctx: &ITfContext, ec: u32) -> Result<()> {
        let range = unsafe { ctx.cast::<ITfInsertAtSelection>()?.InsertTextAtSelection(ec, TF_IAS_QUERYONLY, &[])? };
        self.compose(ctx, ec, &range)
    }

    fn compose(&self, ctx: &ITfContext, ec: u32, range: &ITfRange) -> Result<()> {
        if is_password(ctx, ec, range) {
            return Err(E_ACCESSDENIED.into());
        }
        let sink: ITfCompositionSink = self.to_interface();
        let comp = unsafe { ctx.cast::<ITfContextComposition>()?.StartComposition(ec, range, &sink) };
        let comp = comp.map_err(|_| Error::from(TF_E_COMPOSITION_REJECTED))?;
        *self.shown.borrow_mut() = Some(Shown { comp, ctx: ctx.clone() });
        self.shown_text.borrow_mut().clear();
        Ok(())
    }
}

//------------------------------------------------------------------------------
impl ITfTextInputProcessor_Impl for Tip_Impl {
    fn Activate(&self, mgr: Ref<ITfThreadMgr>, id: u32) -> Result<()> {
        guard(|| {
            let r = self.activate(mgr.ok()?, id);
            if r.is_err() {
                self.deactivate();
            }
            r
        })
    }
    fn Deactivate(&self) -> Result<()> {
        guard(|| {
            self.deactivate();
            Ok(())
        })
    }
}

impl ITfThreadMgrEventSink_Impl for Tip_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, doc: Ref<ITfDocumentMgr>, _: Ref<ITfDocumentMgr>) -> Result<()> {
        guard(|| {
            self.finish(false);
            self.word.borrow_mut().comes_after(0);
            self.watch(doc.as_ref());
            *self.last.borrow_mut() = Last::Moved;
            self.strange.set(false);
            self.has_text.set(self.watched.borrow().is_some());
            self.old_edit.set(false); // known with the first key
            self.claim();
            Ok(())
        })
    }
    fn OnPushContext(&self, _: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }
    fn OnPopContext(&self, _: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }
}

impl ITfThreadFocusSink_Impl for Tip_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        guard(|| {
            self.focused.set(true);
            self.claim();
            Ok(())
        })
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        guard(|| {
            self.focused.set(false);
            self.claim();
            Ok(())
        })
    }
}

impl ITfTextEditSink_Impl for Tip_Impl {
    /// Was the caret moved out of the word, with the mouse for example?
    fn OnEndEdit(&self, ctx: Ref<ITfContext>, ec: u32, record: Ref<ITfEditRecord>) -> Result<()> {
        guard(|| {
            let (Some(shown), Some(ctx), Some(record)) = (self.shown(), ctx.as_ref(), record.as_ref()) else {
                return Ok(());
            };
            if self.busy.get() > 0 || shown.ctx != *ctx || !unsafe { record.GetSelectionStatus() }?.as_bool() {
                return Ok(());
            }
            let Some(caret) = selection(ctx, ec) else { return Ok(()) };
            let outside = unsafe {
                let word = shown.comp.GetRange()?;
                caret.CompareStart(ec, &word, TF_ANCHOR_START).is_ok_and(|c| c < 0)
                    || caret.CompareEnd(ec, &word, TF_ANCHOR_END).is_ok_and(|c| c > 0)
            };
            if outside {
                self.finish(false);
                self.word.borrow_mut().comes_after(0);
            }
            Ok(())
        })
    }
}

impl ITfCompositionSink_Impl for Tip_Impl {
    /// The program ended the composition itself.
    fn OnCompositionTerminated(&self, _: u32, comp: Ref<ITfComposition>) -> Result<()> {
        guard(|| {
            if self.shown().is_some_and(|s| Some(&s.comp) == comp.as_ref()) {
                self.count(|l| &l.ended_by_program);
                self.forget();
                self.word.borrow_mut().comes_after(0);
            }
            Ok(())
        })
    }
}

impl ITfDisplayAttributeProvider_Impl for Tip_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        Ok(List::new(false).into())
    }
    fn GetDisplayAttributeInfo(&self, which: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        if unsafe { *which } == PLAIN { Ok(Plain::new().into()) } else { Err(E_INVALIDARG.into()) }
    }
}

impl ITfKeyEventSink_Impl for Tip_Impl {
    fn OnSetFocus(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    fn OnTestKeyDown(&self, ctx: Ref<ITfContext>, key: WPARAM, lp: LPARAM) -> Result<BOOL> {
        guard(|| Ok(self.on_key(ctx.as_ref(), key, lp, true).into()))
    }
    fn OnKeyDown(&self, ctx: Ref<ITfContext>, key: WPARAM, lp: LPARAM) -> Result<BOOL> {
        guard(|| Ok(self.on_key(ctx.as_ref(), key, lp, false).into()))
    }
    fn OnTestKeyUp(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(false.into())
    }
    fn OnKeyUp(&self, _: Ref<ITfContext>, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(false.into())
    }
    fn OnPreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Ok(false.into())
    }
}
