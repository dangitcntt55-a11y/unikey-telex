//! The text service in a real edit control (RichEdit) with the real TSF of Windows, alone and
//! together with the hook. Nothing is registered: the DLL is loaded and activated by hand, on a
//! hidden desktop.
//!
//! TSF accepts a key event sink from registered text services only. The thread manager given to
//! the service is the real one, except that it keeps the sink for the test.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::{exit, Command};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use ukcore::hook::*;
use ukcore::learned::{pack, unpack, Words};
use ukcore::link::{self, Answer, LinkView};
use ukcore::vk;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Controls::RichEdit::{EM_SETEDITSTYLE, SES_USECTF};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: GUID = GUID::from_u128(ukcore::SERVICE_CLASS);
static PASSED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static LOST: AtomicU32 = AtomicU32::new(0);

fn check(ok: bool, what: &str) {
    if ok {
        PASSED.fetch_add(1, SeqCst);
    } else {
        FAILED.fetch_add(1, SeqCst);
        println!("  FAIL {what}");
    }
}

fn eq(got: impl AsRef<str>, want: &str, what: &str) {
    let short = |s: &str| s.chars().take(80).collect::<String>();
    check(got.as_ref() == want, &format!("{what}: got {:?} want {:?}", short(got.as_ref()), short(want)));
}

//------------------------------------------------------------------------------
#[implement(ITfThreadMgr, ITfKeystrokeMgr, ITfSource, ITfCompartmentMgr)]
struct Manager {
    real: ITfThreadMgr,
    sink: RefCell<Option<ITfKeyEventSink>>,
}

impl ITfThreadMgr_Impl for Manager_Impl {
    fn Activate(&self) -> Result<u32> {
        unsafe { self.real.Activate() }
    }
    fn Deactivate(&self) -> Result<()> {
        unsafe { self.real.Deactivate() }
    }
    fn CreateDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        unsafe { self.real.CreateDocumentMgr() }
    }
    fn EnumDocumentMgrs(&self) -> Result<IEnumTfDocumentMgrs> {
        unsafe { self.real.EnumDocumentMgrs() }
    }
    fn GetFocus(&self) -> Result<ITfDocumentMgr> {
        unsafe { self.real.GetFocus() }
    }
    fn SetFocus(&self, doc: Ref<ITfDocumentMgr>) -> Result<()> {
        unsafe { self.real.SetFocus(doc.as_ref()) }
    }
    fn AssociateFocus(&self, w: HWND, doc: Ref<ITfDocumentMgr>) -> Result<ITfDocumentMgr> {
        unsafe { self.real.AssociateFocus(w, doc.as_ref()) }
    }
    fn IsThreadFocus(&self) -> Result<BOOL> {
        Ok(true.into()) // the test desktop is never in front
    }
    fn GetFunctionProvider(&self, class: *const GUID) -> Result<ITfFunctionProvider> {
        unsafe { self.real.GetFunctionProvider(class) }
    }
    fn EnumFunctionProviders(&self) -> Result<IEnumTfFunctionProviders> {
        unsafe { self.real.EnumFunctionProviders() }
    }
    fn GetGlobalCompartment(&self) -> Result<ITfCompartmentMgr> {
        unsafe { self.real.GetGlobalCompartment() }
    }
}

impl ITfSource_Impl for Manager_Impl {
    fn AdviseSink(&self, iid: *const GUID, sink: Ref<IUnknown>) -> Result<u32> {
        unsafe { self.real.cast::<ITfSource>()?.AdviseSink(iid, sink.as_ref()) }
    }
    fn UnadviseSink(&self, cookie: u32) -> Result<()> {
        unsafe { self.real.cast::<ITfSource>()?.UnadviseSink(cookie) }
    }
}

impl ITfCompartmentMgr_Impl for Manager_Impl {
    fn GetCompartment(&self, which: *const GUID) -> Result<ITfCompartment> {
        unsafe { self.real.cast::<ITfCompartmentMgr>()?.GetCompartment(which) }
    }
    fn ClearCompartment(&self, id: u32, which: *const GUID) -> Result<()> {
        unsafe { self.real.cast::<ITfCompartmentMgr>()?.ClearCompartment(id, which) }
    }
    fn EnumCompartments(&self) -> Result<IEnumGUID> {
        unsafe { self.real.cast::<ITfCompartmentMgr>()?.EnumCompartments() }
    }
}

impl ITfKeystrokeMgr_Impl for Manager_Impl {
    fn AdviseKeyEventSink(&self, _: u32, sink: Ref<ITfKeyEventSink>, _: BOOL) -> Result<()> {
        *self.sink.borrow_mut() = sink.cloned();
        Ok(())
    }
    fn UnadviseKeyEventSink(&self, _: u32) -> Result<()> {
        self.sink.borrow_mut().take();
        Ok(())
    }
    fn GetForeground(&self) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn TestKeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn TestKeyUp(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn KeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn KeyUp(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKey(&self, _: Ref<ITfContext>, _: *const TF_PRESERVEDKEY) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn IsPreservedKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn PreserveKey(&self, _: u32, _: *const GUID, _: *const TF_PRESERVEDKEY, _: &PCWSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn UnpreserveKey(&self, _: *const GUID, _: *const TF_PRESERVEDKEY) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn SetPreservedKeyDescription(&self, _: *const GUID, _: &PCWSTR, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPreservedKeyDescription(&self, _: *const GUID) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn SimulatePreservedKey(&self, _: Ref<ITfContext>, _: *const GUID) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
}

//------------------------------------------------------------------------------
/// The real context, with a property like those of the browsers.
#[implement(ITfContext)]
struct Scoped {
    real: ITfContext,
    scope: InputScope,
}

#[implement(ITfReadOnlyProperty, ITfInputScope)]
struct Scope(InputScope);

impl ITfContext_Impl for Scoped_Impl {
    fn RequestEditSession(&self, id: u32, work: Ref<ITfEditSession>, flags: TF_CONTEXT_EDIT_CONTEXT_FLAGS) -> Result<HRESULT> {
        unsafe { self.real.RequestEditSession(id, work.as_ref(), flags) }
    }
    fn GetSelection(&self, ec: u32, index: u32, count: u32, out: *mut TF_SELECTION, fetched: *mut u32) -> Result<()> {
        unsafe { self.real.GetSelection(ec, index, std::slice::from_raw_parts_mut(out, count as usize), fetched) }
    }
    fn GetStatus(&self) -> Result<TS_STATUS> {
        unsafe { self.real.GetStatus() }
    }
    fn GetAppProperty(&self, which: *const GUID) -> Result<ITfReadOnlyProperty> {
        if unsafe { *which } == GUID_PROP_INPUTSCOPE { Ok(Scope(self.scope).into()) } else { Err(E_NOTIMPL.into()) }
    }
    fn InWriteSession(&self, _: u32) -> Result<BOOL> {
        Err(E_NOTIMPL.into())
    }
    fn SetSelection(&self, _: u32, _: u32, _: *const TF_SELECTION) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetStart(&self, _: u32) -> Result<ITfRange> {
        Err(E_NOTIMPL.into())
    }
    fn GetEnd(&self, _: u32) -> Result<ITfRange> {
        Err(E_NOTIMPL.into())
    }
    fn GetActiveView(&self) -> Result<ITfContextView> {
        Err(E_NOTIMPL.into())
    }
    fn EnumViews(&self) -> Result<IEnumTfContextViews> {
        Err(E_NOTIMPL.into())
    }
    fn GetProperty(&self, _: *const GUID) -> Result<ITfProperty> {
        Err(E_NOTIMPL.into())
    }
    fn TrackProperties(&self, _: *const *const GUID, _: u32, _: *const *const GUID, _: u32) -> Result<ITfReadOnlyProperty> {
        Err(E_NOTIMPL.into())
    }
    fn EnumProperties(&self) -> Result<IEnumTfProperties> {
        Err(E_NOTIMPL.into())
    }
    fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        Err(E_NOTIMPL.into())
    }
    fn CreateRangeBackup(&self, _: u32, _: Ref<ITfRange>) -> Result<ITfRangeBackup> {
        Err(E_NOTIMPL.into())
    }
}

impl ITfReadOnlyProperty_Impl for Scope_Impl {
    fn GetValue(&self, _: u32, _: Ref<ITfRange>) -> Result<VARIANT> {
        Ok(VARIANT::from(self.to_interface::<IUnknown>()))
    }
    fn GetType(&self) -> Result<GUID> {
        Err(E_NOTIMPL.into())
    }
    fn EnumRanges(&self, _: u32, _: OutRef<IEnumTfRanges>, _: Ref<ITfRange>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetContext(&self) -> Result<ITfContext> {
        Err(E_NOTIMPL.into())
    }
}

impl ITfInputScope_Impl for Scope_Impl {
    fn GetInputScopes(&self, list: *mut *mut InputScope, count: *mut u32) -> Result<()> {
        unsafe {
            let p = CoTaskMemAlloc(size_of::<InputScope>()) as *mut InputScope;
            *p = self.0;
            *list = p;
            *count = 1;
        }
        Ok(())
    }
    fn GetPhrase(&self, _: *mut *mut BSTR, _: *mut u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetRegularExpression(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetSRGS(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
    fn GetXML(&self) -> Result<BSTR> {
        Err(E_NOTIMPL.into())
    }
}

//------------------------------------------------------------------------------
fn pump() {
    let mut m = MSG::default();
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Key and Shift for a character of the US keyboard.
fn key_of(c: char) -> (u8, bool) {
    let k = unsafe { VkKeyScanW(if c == '\n' { 13 } else { c as u16 }) };
    (k as u8, k & 0x100 != 0)
}

struct Bench {
    manager: ComObject<Manager>,
    win: HWND,
    edit: HWND,
    taken: u32,
    /// The program itself
    other_client: u32,
}

#[implement(ITfEditSession)]
struct CaretToStart(ITfContext);

impl ITfEditSession_Impl for CaretToStart_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        unsafe {
            let start = self.0.GetStart(ec)?;
            let style = TF_SELECTIONSTYLE { ase: TF_AE_NONE, fInterimChar: false.into() };
            self.0.SetSelection(ec, &[TF_SELECTION { range: std::mem::ManuallyDrop::new(Some(start)), style }])
        }
    }
}

impl Bench {
    /// What the message loop of a program does with a key; true if the service took it.
    fn offer(&self, key: u8, lp: isize) -> bool {
        let Some(sink) = self.manager.sink.borrow().clone() else { return false };
        let (key, lp) = (WPARAM(key as usize), LPARAM(lp));
        unsafe {
            let Ok(ctx) = self.manager.real.GetFocus().and_then(|d| d.GetTop()) else { return false };
            // An error is a "no"
            let said = sink.OnTestKeyDown(&ctx, key, lp).is_ok_and(|b| b.as_bool());
            let taken = said && sink.OnKeyDown(&ctx, key, lp).is_ok_and(|b| b.as_bool());
            if said && !taken {
                LOST.fetch_add(1, SeqCst); // some programs do not use the key after such an answer
            }
            taken
        }
    }

    fn context(&self) -> ITfContext {
        unsafe { self.manager.real.GetFocus().unwrap().GetTop().unwrap() }
    }

    /// Is there a composition in the program?
    fn composing(&self) -> bool {
        let mut found = [None];
        let mut n = 0;
        unsafe {
            let all = self.context().cast::<ITfContextComposition>().unwrap().EnumCompositions().unwrap();
            let _ = all.Next(&mut found, &mut n);
        }
        n > 0
    }

    fn caret_to_start(&self) {
        let ctx = self.context();
        let work: ITfEditSession = CaretToStart(ctx.clone()).into();
        let flags = TF_ES_SYNC | TF_ES_READWRITE;
        unsafe { ctx.RequestEditSession(self.other_client, &work, flags).unwrap().ok().unwrap() };
        pump();
    }

    fn press_with(&mut self, key: u8, shift: bool, ctrl: bool) {
        let mut state = [0u8; 256];
        state[vk::SHIFT as usize] = if shift { 0x80 } else { 0 };
        state[vk::CONTROL as usize] = if ctrl { 0x80 } else { 0 };
        unsafe {
            SetKeyboardState(&state).unwrap();
            let lp = 1 | (MapVirtualKeyW(key as u32, MAPVK_VK_TO_VSC) << 16) as isize;
            if self.offer(key, lp) {
                self.taken += 1;
            } else {
                SendMessageW(self.edit, WM_KEYDOWN, Some(WPARAM(key as usize)), Some(LPARAM(lp)));
                let mut b = [0u16; 4];
                if !ctrl && ToUnicode(key as u32, 0, Some(&state), &mut b, 4) == 1 {
                    self.char(b[0]);
                }
            }
            SetKeyboardState(&[0u8; 256]).unwrap();
        }
        pump();
    }

    fn char(&self, c: u16) {
        unsafe { SendMessageW(self.edit, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(1))) };
    }

    fn press(&mut self, key: u8) {
        self.press_with(key, false, false);
    }

    fn keys(&mut self, s: &str) {
        for c in s.chars() {
            let (key, shift) = key_of(c);
            self.press_with(key, shift, false);
        }
    }

    fn text(&self) -> String {
        let mut b = [0u16; 8000];
        let n = unsafe { GetWindowTextW(self.edit, &mut b) } as usize;
        String::from_utf16_lossy(&b[..n]).replace("\r\n", "\n").replace('\r', "\n")
    }

    fn set_text(&self, s: &str) {
        unsafe { SetWindowTextW(self.edit, &HSTRING::from(s)).unwrap() };
        pump();
    }

    fn message(&self, msg: u32, w: usize, l: isize) {
        unsafe { SendMessageW(self.edit, msg, Some(WPARAM(w)), Some(LPARAM(l))) };
        pump();
    }

    fn clear(&mut self) {
        self.press(vk::ESCAPE);
        self.set_text("");
    }

    fn typed(&mut self, s: &str) -> String {
        self.clear();
        self.keys(s);
        self.press(0x27); // right arrow: ends the word
        self.text()
    }

    /// The user clicks in a text, where the | is.
    fn click_in(&mut self, link: &LinkView, s: &str) {
        self.clear();
        let at = s.chars().position(|c| c == '|').unwrap();
        self.set_text(&s.replace('|', ""));
        self.message(0xB1, at, at as isize); // EM_SETSEL
        link.clicks.fetch_add(1, SeqCst);
    }

    /// What follows a click there.
    fn clicked(&mut self, link: &LinkView, s: &str, keys: &str) -> String {
        self.click_in(link, s);
        self.keys(keys);
        self.press(0x27);
        self.text()
    }

    /// Ctrl+Shift+F6 in the hook.
    fn command(&self, link: &LinkView, what: i32) -> bool {
        link.command.store(what, SeqCst);
        self.offer(link::MARKER, 1 | (link::COMMAND as isize) << 16);
        pump();
        link.command.load(SeqCst) == link::DONE
    }

    fn new_edit(&self, style: i32) -> HWND {
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
        unsafe {
            let e = CreateWindowExW(Default::default(), w!("RICHEDIT50W"), w!(""), style, 0, 0, 580, 250, Some(self.win), None, None, None);
            let e = e.unwrap();
            SendMessageW(e, EM_SETEDITSTYLE, Some(WPARAM(SES_USECTF as usize)), Some(LPARAM(SES_USECTF as isize)));
            SetFocus(Some(e)).unwrap();
            pump();
            e
        }
    }
}

//------------------------------------------------------------------------------
// The hook and the text service together, like in UniKeyGame. What the hook sends and lets
// through goes to a queue, and the program reads it later.

#[derive(Clone, Copy)]
enum Item {
    Marker(u16),
    Key(u8, bool),
    Text(u16),
}

struct Wire {
    queue: VecDeque<Item>,
    link: &'static LinkView,
    ch: u8,
    state: i32,
    by_hook: u32,
    by_service: u32,
    handovers: u32,
    last: i64,
}

impl Env for Wire {
    fn translate(&mut self, _: &KeyEvent) -> Char {
        Char { ascii: self.ch, remapped: false }
    }
    fn send(&mut self, e: &Edit) -> bool {
        if e.filler != 0 {
            self.queue.push_back(Item::Text(e.filler));
        }
        self.queue.extend(std::iter::repeat_n(Item::Key(vk::BACK, false), e.backs));
        self.queue.extend(e.text.iter().map(|&c| Item::Text(c)));
        self.queue.extend(e.resend.map(|k| Item::Key(k.vk, k.shift)));
        true
    }
    fn late(&mut self, _: &KeyEvent) -> bool {
        false
    }
    fn ask_service(&mut self, e: &KeyEvent, wanted: bool, may_start: bool) -> Service {
        let me = unsafe { GetCurrentProcessId() };
        let answer = self.link.give_key(wanted && self.state & link::ENABLED != 0, me, may_start, e.time);
        let driver = self.link.driver.load(SeqCst);
        if driver != std::mem::replace(&mut self.last, driver) {
            self.handovers += 1;
        }
        *if matches!(answer, Answer::Hook | Answer::Silent) { &mut self.by_hook } else { &mut self.by_service } += 1;
        match answer {
            Answer::Hook | Answer::Silent => Service::No,
            Answer::Service => Service::LetThrough,
            Answer::Start(turn) => {
                self.queue.extend([Item::Marker(turn), Item::Key(e.vk, e.shift)]);
                Service::SentAgain
            }
        }
    }
    fn notify(&mut self, _: Notice) {}
    fn convert(&mut self, typed: Option<usize>) -> bool {
        let ok = self.link.give_command(unsafe { GetCurrentProcessId() }, typed.map_or(link::REVERT, |n| n as i32));
        if ok {
            self.queue.push_back(Item::Marker(link::COMMAND));
        }
        ok
    }
    fn words(&self) -> Option<&'static Words> {
        Some(&self.link.words)
    }
}

fn learned(link: &LinkView) -> Vec<String> {
    link.words.learned().into_iter().map(unpack).collect()
}

struct Joint {
    core: HookCore,
    wire: Wire,
}

impl Joint {
    fn new(b: &Bench) -> Joint {
        let link = ukcore::mapping::open(true).unwrap();
        link.serve(b.win.0 as isize as i32);
        let mut core = HookCore::default();
        core.set_app(App { hwnd: 1, text_service: true, ..App::default() });
        let mut j = Joint {
            core,
            wire: Wire { queue: VecDeque::new(), link, ch: 0, state: 0, by_hook: 0, by_service: 0, handovers: 0, last: 0 },
        };
        j.publish();
        j
    }

    fn publish(&mut self) {
        let s = &self.core.settings;
        let flag = |on: bool, bit: i32| if on { bit } else { 0 };
        self.wire.state = link::ENABLED | flag(s.vietnamese, link::VIETNAMESE) | flag(s.spell_check, link::SPELL_CHECK);
        self.wire.link.state.store(self.wire.state, SeqCst);
    }

    fn service(&mut self, on: bool) {
        self.core.set_app(App { text_service: on, ..*self.core.app() });
    }

    fn hit(&mut self, c: char) {
        let (key, shift) = key_of(c);
        self.wire.ch = if c >= ' ' { c as u8 } else { 0 };
        let mut e = KeyEvent { vk: key, shift, down: true, ..KeyEvent::default() };
        let blocked = self.core.on_key(&e, &mut self.wire);
        self.publish();
        if !blocked {
            self.wire.queue.push_back(Item::Key(key, shift));
        }
        e.down = false;
        self.core.on_key(&e, &mut self.wire);
    }

    /// Ctrl+Shift+F6
    fn convert(&mut self, b: &mut Bench) {
        for down in [true, false] {
            self.core.on_key(&KeyEvent { vk: vk::F6, ctrl: true, shift: true, down, ..KeyEvent::default() }, &mut self.wire);
        }
        self.publish();
        self.read(b, usize::MAX);
    }

    /// The program reads `n` items.
    fn read(&mut self, b: &mut Bench, n: usize) {
        for _ in 0..n {
            match self.wire.queue.pop_front() {
                None => return,
                Some(Item::Marker(turn)) => {
                    b.offer(link::MARKER, 1 | (turn as isize) << 16);
                }
                Some(Item::Key(key, shift)) => b.press_with(key, shift, false),
                Some(Item::Text(c)) => {
                    if !b.offer(vk::PACKET, 1) {
                        b.char(c);
                    }
                    pump();
                }
            }
        }
    }

    fn enter(&mut self, b: &mut Bench, s: &str) {
        for c in s.chars() {
            self.hit(c);
            self.read(b, usize::MAX);
        }
    }

    fn typed(&mut self, b: &mut Bench, s: &str) -> String {
        self.read(b, usize::MAX);
        b.clear();
        self.core.reset_word();
        (self.wire.by_hook, self.wire.by_service) = (0, 0);
        self.enter(b, s);
        b.press(0x27);
        b.text()
    }

    /// Who typed since the last call of `typed`.
    fn who(&self) -> &'static str {
        match (self.wire.by_hook, self.wire.by_service) {
            (0, 1..) => "service",
            (1.., 0) => "hook",
            _ => "both",
        }
    }
}

impl Drop for Joint {
    fn drop(&mut self) {
        self.wire.link.serve(0);
    }
}

//------------------------------------------------------------------------------
fn alone(b: &mut Bench, owner: i64) {
    println!("the text service in a rich edit control");
    let link = ukcore::mapping::open(true).unwrap();
    link.serve(b.win.0 as isize as i32);
    link.state.store(link::ENABLED | link::VIETNAMESE | link::SPELL_CHECK, SeqCst);
    link.driver.store(owner, SeqCst);
    b.press(vk::ESCAPE); // the service finds the link with this key

    eq(b.typed("ee"), "ê", "ee");
    check(b.taken > 0, "the service takes keys");
    eq(b.typed("tieengs vieetj"), "tiếng việt", "two words");
    eq(b.typed("Tooi ddang gox tieengs Vieetj, coos lafm ddungs."), "Tôi đang gõ tiếng Việt, cố làm đúng.", "sentence");
    eq(b.typed("window server text file "), "window server text file ", "English");
    eq(b.typed("text\n"), "text\n", "restored before enter");
    eq(b.typed("ddi\nnhes"), "đi\nnhé", "two lines");
    eq(b.typed("DDAF NAWNGX"), "ĐÀ NẴNG", "capitals");
    eq(b.typed("toans\x08\x08i"), "toi", "backspace in a word");
    eq(b.typed("ee\x08"), "", "delete the only letter");
    eq(b.typed("ab cd\x08\x08\x08\x08"), "a", "backspace into the previous word");
    eq(b.typed("1234 a1 56"), "1234 a1 56", "digits");

    // suggestion selected after the caret, like the address bar of a browser
    b.clear();
    b.keys("t");
    b.press(vk::ESCAPE);
    b.set_text("email");
    b.message(0xB1, 1, 5); // EM_SETSEL
    b.keys("ee");
    b.press(0x27);
    eq(b.text(), "eê", "a new word replaces the selection only");

    b.clear();
    b.keys("tie");
    unsafe { SendMessageW(b.edit, 0xC2, Some(WPARAM(0)), Some(LPARAM(w!("").as_ptr() as isize))) }; // EM_REPLACESEL
    b.keys("engs");
    b.press(0x27);
    // the program ended the word: what follows is a new one, but nothing is doubled
    eq(b.text(), "tieéng", "the program edits its text during a word");

    // the mouse moves the caret while a word is being typed
    b.clear();
    b.keys("abc xe");
    let mut p = POINT::default();
    unsafe { SendMessageW(b.edit, 0xD6, Some(WPARAM(&mut p as *mut _ as usize)), Some(LPARAM(0))) }; // EM_POSFROMCHAR
    let at = ((p.y + 4) << 16 | p.x) as isize;
    b.message(WM_LBUTTONDOWN, 1, at);
    b.message(WM_LBUTTONUP, 0, at);
    b.keys("dd");
    b.press(0x27);
    eq(b.text(), "đabc xe", "caret moved during a word");

    // or the program moves it
    b.clear();
    b.keys("abc xe");
    check(b.composing(), "a word is being typed");
    b.caret_to_start();
    check(!b.composing(), "caret moved by the program: the word is finished");
    b.keys("dd");
    b.press(0x27);
    eq(b.text(), "đabc xe", "caret moved by the program during a word");

    // another program sends text during a word
    b.clear();
    b.keys("vie");
    check(!b.offer(vk::PACKET, 1) && !b.composing(), "text sent by a program ends the word");
    b.char(b'-' as u16);
    pump();
    b.keys("e");
    b.press(0x27);
    eq(b.text(), "vie-e", "text sent by a program during a word");

    b.clear();
    b.keys("viee");
    b.press_with(b'A', false, true);
    b.keys("x");
    b.press(0x27);
    let t = b.text();
    check(t.starts_with("viêx") || t == "x", &format!("a Ctrl shortcut ends the word: {t}"));

    let normal = b.edit;
    b.edit = b.new_edit(ES_PASSWORD);
    let before = b.taken;
    eq(b.typed("tieengs ddaya"), "tieengs ddaya", "password");
    check(b.taken == before && LOST.load(SeqCst) == 0, "no key of a password is taken");
    unsafe {
        DestroyWindow(b.edit).unwrap();
        b.edit = normal;
        SetFocus(Some(normal)).unwrap();
    }
    pump();
    eq(b.typed("ddax xong"), "đã xong", "after the password");

    // Browsers say it with the property InputScope. The edit control does not have it
    b.clear();
    let sink = b.manager.sink.borrow().clone().unwrap();
    for (scope, wanted) in [(IS_DEFAULT, true), (IS_PASSWORD, false)] {
        let ctx: ITfContext = Scoped { real: b.context(), scope }.into();
        let taken = unsafe { sink.OnTestKeyDown(&ctx, WPARAM(b'E' as usize), LPARAM(1)) }.unwrap().as_bool();
        check(taken == wanted, &format!("a key in a field with scope {}: {taken}", scope.0));
    }

    // a long text at full speed
    eq(b.typed(&"nguwowfi vieejt ".repeat(150)), &"người việt ".repeat(150), "300 words");

    println!("English words");
    let same = "error, password keep more tests data office. ";
    eq(b.typed(same), same, "words that Telex would break");
    link.words.replace(&[]);
    eq(b.typed("test "), "tét ", "Vietnamese as long as nothing was taught");
    eq(b.typed("tesst tesst tesst\n"), "test test test\n", "corrected, but only twice before a space");
    check(learned(link).is_empty(), "not learned yet");
    eq(b.typed("tesst test Test "), "test test Test ", "the third time");
    eq(learned(link).join(" "), "test", "learned");
    eq(b.typed("test \x08\x08\x08\x08\x08test test "), "tét tét ", "deleted and typed again: Vietnamese");
    link.words.replace(&[pack(b"car").unwrap()]);
    eq(b.typed("mua car roi car. "), "mua car roi car. ", "from the file of the user");
    link.words.replace(&[]);

    println!("words that are in the program already");
    eq(b.clicked(link, "tiêng|", "s"), "tiếng", "a click after the word, and a tone");
    eq(b.clicked(link, "một tiêng| Việt", "s"), "một tiếng Việt", "in the middle of a text");
    eq(b.clicked(link, "Tiêng|\nhai", "s"), "Tiếng\nhai", "at the end of a line");
    eq(b.clicked(link, "duoc|", "dwj"), "được", "several keys");
    eq(b.clicked(link, "tieng|", "es viet| "), "tiếng viet| ", "and the next word");
    eq(b.clicked(link, "tiếng|", "z"), "tiêng", "without a tone");
    eq(b.clicked(link, "hoa|", "f\x08"), "hò", "and Backspace");
    eq(b.clicked(link, "tiếng|", "s"), "tiếngs", "the same tone again is a letter");
    eq(b.clicked(link, "ti|êng", "s"), "tisêng", "inside a word");
    eq(b.clicked(link, "tiêng |", "s"), "tiêng s", "after a space");
    eq(b.clicked(link, "window|", "s"), "windows", "a word that is not Vietnamese");
    eq(b.clicked(link, "tiên|", "ge"), "tiênge", "keys that are no marks");
    eq(b.clicked(link, "test |", "tieesng"), "test tiếng", "a new word");
    b.click_in(link, "tiêng|");
    b.message(0xB1, 3, 5);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiês", "a selection is replaced");
    b.click_in(link, "một tiêng|");
    b.message(0xB1, 7, 9);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "một tiês", "a selection in a longer text");
    b.click_in(link, "một tiêng hai|");
    b.message(0xB1, 9, 13);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "một tiêngs", "a selection that begins with a space");
    b.click_in(link, "aa tiêng ho x|");
    b.message(0xB1, 8, 13);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "aa tiêngs", "a selection with words in it");
    b.clear();
    b.keys("tieeng 1");
    b.message(0xB1, 5, 5);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêngs 1", "the program has moved the caret");
    b.clear();
    b.keys("tieeng 1");
    b.message(0xB1, 5, 5);
    link.clicks.fetch_add(1, SeqCst);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiếng 1", "the mouse has moved it");
    b.click_in(link, "tiêng|");
    b.press_with(b'G', false, true);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêngs", "a Ctrl shortcut is no letter");
    b.click_in(link, "hai |");
    check(!b.offer(vk::BACK, 1), "Backspace is for the program");
    b.set_text("tiêng");
    b.message(0xB1, 5, 5);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêngs", "it shows another text instead");
    b.click_in(link, "tiêng|");
    b.keys("s");
    check(b.composing(), "the old word is being typed");
    b.keys(" ");
    check(!b.composing(), "and finished");

    b.clear();
    b.keys("tieeng ");
    b.press(vk::BACK);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiếng", "back over the space, then a tone");
    b.clear();
    b.keys("tieeng mootj");
    for _ in 0..3 {
        b.press(0x25);
    }
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêng smột", "arrows, but not to the end of a word");
    b.clear();
    b.keys("tieeng mootj");
    for _ in 0..4 {
        b.press(0x25);
    }
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiếng một", "arrows, to the end of a word");

    println!("what is before the word");
    for (keys, want) in [
        ("100w ", "100w "), ("a[1] arr[23] ", "a[1] arr[23] "), ("covid19 wowng ", "covid19 ương "), ("nha, [r ", "nha, ở "),
        ("3x\x08w ", "3w "), ("3 \x08w ", "3w "), ("let x={}; ", "let x={}; "), ("(w) ", "(ư) "), ("ab\n[ ", "ab\nơ "),
    ] {
        eq(b.typed(keys), want, keys);
    }
    eq(b.clicked(link, "arr|", "[0]"), "arr[0]", "a bracket after a click");
    eq(b.clicked(link, "window|", "w"), "windoww", "w after a click behind an English word");
    eq(b.clicked(link, "t|", "[i"), "tơi", "a bracket for a word that needs it");
    eq(b.clicked(link, "win|", "do[1] [r"), "windo[1] ở", "a bracket is never lost");
    eq(b.clicked(link, "100|", "w"), "100w", "w after a click behind a number");
    eq(b.clicked(link, "xin |", "w"), "xin ư", "w after a click behind a space");
    for (word, keys, want) in [
        ("q|", "uaf ", "quà "), ("thu|", "owng ", "thương "), ("tiê|", "ngs ", "tiếng "), ("an ng|, ha", "uowif", "an người, ha"),
        ("win|", "dows ", "windows "), ("th|", "es\x08oo ", "thô "), ("a1|", "tieengs ", "a1tiếng "), ("t|", "hw ", "thư "),
    ] {
        eq(b.clicked(link, word, keys), want, &format!("{word} goes on with {keys}"));
    }
    b.clear();
    for c in "1+2w".chars() {
        let key = match c { '+' => 0x6B, 'w' => b'W', d => vk::NUMPAD0 + d as u8 - b'0' };
        b.press(key);
    }
    b.press(0x27);
    eq(b.text(), "1+2w", "the numeric keypad");

    // The program did nothing with the key: maybe it only shows an old text
    b.click_in(link, "tiêng|");
    b.press(0x23); // End
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêngs", "the caret has not moved");
    b.click_in(link, "tiêng|");
    check(!b.offer(b' ', 1), "a space that the program does not show");
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêngs", "it is a new word");
    eq(b.clicked(link, "tiêng|", "s"), "tiêngs", "nor after a click");
    b.click_in(link, "tieengs|");
    check(!b.command(link, 7) && b.text() == "tieengs", "nor converted");
    b.typed("a b ");
    eq(b.clicked(link, "tiêng|", "s"), "tiếng", "until the text is right again");

    // Anywhere in a text: only the word before the caret may change
    let words = ["tiêng", "viêt", "hoa", "đang", "window", "toi", "Nguyên", "quyêt", "a", "x", "123", "được", "test"];
    let mut state = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let seed = state;
    let mut rnd = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (state >> 33) as usize % n
    };
    let (mut bad, mut changed) = (0, 0);
    for _ in 0..400 {
        let text: Vec<u16> = (0..4).map(|_| format!("{}{}", words[rnd(words.len())], [" ", ", ", "\n", " ("][rnd(4)])).collect::<String>().encode_utf16().collect();
        let ends: Vec<usize> = (1..text.len()).filter(|&i| ukcore::around::in_word(text[i - 1])).collect();
        let at = ends[rnd(ends.len())];
        let key = b"sfrxjzdaeow"[rnd(11)];
        let (before, after) = text.split_at(at);
        let mut want = before.to_vec();
        match ukcore::around::resume(before, after.first().copied(), key, true) {
            Some((n, word)) => {
                want.truncate(at - n);
                want.extend_from_slice(word.text());
                changed += 1;
            }
            None if key == b'w' && ukcore::around::context(before, key, true) == 0 => want.extend("ư".encode_utf16()),
            None => want.push(key as u16),
        }
        want.extend_from_slice(after);
        let string = |t: &[u16]| String::from_utf16_lossy(t);
        let got = b.clicked(link, &format!("{}|{}", string(before), string(after)), &(key as char).to_string());
        if got != string(&want) {
            bad += 1;
            if bad == 1 {
                println!("  seed {seed}: {:?} + {} -> {got:?}", format!("{}|{}", string(before), string(after)), key as char);
            }
        }
    }
    check(bad == 0 && changed > 10, &format!("random places: {bad} texts are wrong, {changed} words were changed"));

    link.state.store(link::ENABLED, SeqCst);
    b.click_in(link, "tiêng|");
    b.press(0x23);
    link.state.store(link::ENABLED | link::VIETNAMESE | link::SPELL_CHECK, SeqCst);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "tiêngs", "nothing is known about a key in English mode");

    println!("typed in English mode by mistake");
    let mode = |v: i32| link.state.store(link::ENABLED | link::SPELL_CHECK | v, SeqCst);
    mode(0);
    link.words.replace(&[pack(b"test").unwrap()]);
    let (raw, good) = ("tooi gox test tieengs Vieetj, window ", "tôi gõ test tiếng Việt, window ");
    for (before, after) in [("", ""), ("đã có ", " và sau"), ("xin ", "\nchào")] {
        b.click_in(link, &format!("{before}|{after}"));
        b.keys(raw);
        check(b.command(link, raw.len() as i32), "converted");
        eq(b.text(), &format!("{before}{good}{after}"), "the text is converted");
        check(!b.composing(), "nothing is left open");
        check(b.command(link, link::REVERT), "taken back");
        eq(b.text(), &format!("{before}{raw}{after}"), "the old text");
        check(!b.command(link, link::REVERT), "only once");
        check(b.command(link, raw.len() as i32), "converted again");
        eq(b.text(), &format!("{before}{good}{after}"), "the text is converted again");
    }
    eq(learned(link).join(" "), "test", "nothing is learned from it");
    link.words.replace(&[]);
    b.click_in(link, "|");
    b.keys("tieengs vie");
    check(b.command(link, 11), "the last word is not finished");
    mode(link::VIETNAMESE);
    b.keys("etj nam");
    b.press(0x27);
    eq(b.text(), "tiếng việt nam", "it goes on in Vietnamese");
    b.click_in(link, "tieengs|");
    check(b.command(link, 7), "converted before a change");
    b.set_text("khác hẳn");
    b.message(0xB1, 8, 8);
    check(!b.command(link, link::REVERT), "another text is not touched");
    eq(b.text(), "khác hẳn", "another text");
    b.click_in(link, "|");
    mode(0);
    b.keys("mootj hoaf");
    check(b.command(link, 10), "the last key was a mark");
    mode(link::VIETNAMESE);
    b.keys("s");
    b.press(0x27);
    eq(b.text(), "một hóa", "it can be changed");
    b.click_in(link, "window|");
    check(!b.command(link, 6), "nothing to convert");
    b.click_in(link, "tieengs|");
    b.message(0xB1, 0, 3);
    check(!b.command(link, 7) && b.text() == "tieengs", "something is selected");
    b.click_in(link, "tieengs|");
    link.state.store(0, SeqCst);
    check(!b.command(link, 7) && b.text() == "tieengs", "UniKeyGame does not want the service");
    mode(link::VIETNAMESE);
    b.click_in(link, "tieengs|");
    unsafe {
        let ctx: ITfContext = Scoped { real: b.context(), scope: IS_PASSWORD }.into();
        link.command.store(7, SeqCst);
        let _ = sink.OnKeyDown(&ctx, WPARAM(link::MARKER as usize), LPARAM(1 | (link::COMMAND as isize) << 16));
        check(b.text() == "tieengs" && link.command.load(SeqCst) == 7, "a password is not converted");
        for (scope, wanted) in [(IS_PASSWORD, false), (IS_DEFAULT, true)] {
            b.click_in(link, "tiêng|");
            let ctx: ITfContext = Scoped { real: b.context(), scope }.into();
            let taken = sink.OnKeyDown(&ctx, WPARAM(b'S' as usize), LPARAM(1)).unwrap().as_bool();
            // The false context cannot do more: the old text stays as it is
            check(!taken || wanted, &format!("a word in a field with scope {}", scope.0));
            eq(b.text().replace("s", ""), "tiêng", "text in that field");
        }
    }
    b.clear();
    b.click_in(link, &format!("{}|", "cacs banj ".repeat(60)));
    check(b.command(link, 300), "a long text");
    eq(b.text(), &format!("{}{}", "cacs banj ".repeat(30), "các bạn ".repeat(30)), "300 characters");

    // what UniKeyGame says
    link.state.store(link::ENABLED | link::VIETNAMESE, SeqCst);
    eq(b.typed("text "), "tẽt ", "without spelling check");
    link.state.store(link::ENABLED, SeqCst);
    eq(b.typed("ddi "), "ddi ", "English mode");
    link.state.store(link::ENABLED | link::VIETNAMESE, SeqCst);
    link.driver.store(owner + 1, SeqCst);
    eq(b.typed("ddi "), "ddi ", "the keys were given to another program");
    link.driver.store(owner, SeqCst);
    eq(b.typed("ddi "), "đi ", "and given back");
    link.serve(0);
}

fn together(b: &mut Bench, tip: &ITfTextInputProcessor) {
    println!("the hook and the text service together");
    let mut j = Joint::new(b);
    b.press(vk::ESCAPE);
    let (keys, out) = ("Tooi ddang gox tieengs Vieetj, window server text. ", "Tôi đang gõ tiếng Việt, window server text. ");
    eq(j.typed(b, keys), out, "both running");
    eq(j.who(), "service", "who types");

    j.service(false);
    eq(j.typed(b, keys), out, "program without the service");
    eq(j.who(), "hook", "who types there");
    j.service(true);

    let link = j.wire.link;
    link.words.replace(&[]);
    j.service(false);
    eq(j.typed(b, "test tesst tesst tesst tesst test "), "tét test test test test test ", "the hook learns");
    j.service(true);
    eq(j.typed(b, "test "), "test ", "and the service knows it");
    eq(j.who(), "service", "who typed that");
    j.service(false);
    eq(j.typed(b, "test \x08\x08\x08\x08\x08test "), "tét ", "deleted and typed again, with the hook");
    eq(j.typed(b, &"car hai carr ba car ".repeat(9)), &"cả hai car ba cả ".repeat(9), "never learned");
    j.service(true);
    eq(j.typed(b, &"car hai carr ba car ".repeat(9)), &"cả hai car ba cả ".repeat(9), "never learned by the service");
    link.words.replace(&[]);

    j.core.settings.vietnamese = false;
    eq(j.typed(b, "ddi ttee "), "ddi ttee ", "switched to English");
    j.core.settings.vietnamese = true;
    eq(j.typed(b, "ddi "), "đi ", "and back");
    j.typed(b, "ddi vie");
    j.core.settings.vietnamese = false;
    j.enter(b, "ee ");
    eq(b.text(), "đi vieee ", "switched to English during a word");
    j.core.settings.vietnamese = true;
    j.core.settings.spell_check = false;
    eq(j.typed(b, "a text "), "a tẽt ", "without spelling check");
    j.core.settings.spell_check = true;

    // Typed in the wrong mode, seen by both
    j.core.settings.vietnamese = false;
    j.typed(b, "");
    for (keys, want) in [("tieengs vieetj ", "tiếng việt "), ("nam", "tiếng việt nam")] {
        j.enter(b, keys);
        if keys.len() > 3 {
            j.convert(b);
        }
        eq(b.text(), want, "converted with Ctrl+Shift+F6");
    }
    check(j.core.settings.vietnamese, "and Vietnamese from now on");
    eq(j.typed(b, "ddax xong "), "đã xong ", "Vietnamese goes on");
    j.core.settings.vietnamese = false;
    j.typed(b, "");
    j.enter(b, "ddax");
    j.convert(b);
    j.convert(b);
    eq(b.text(), "ddax", "pressed twice");
    check(!j.core.settings.vietnamese, "and English again");
    j.convert(b);
    j.enter(b, " xong");
    eq(b.text(), "đã xong", "three times");
    j.core.settings.vietnamese = true;
    // The first letter comes with a hand-over
    j.service(false);
    j.typed(b, "ddax ");
    j.service(true);
    b.click_in(j.wire.link, "tiêng|");
    j.enter(b, "s mootj");
    b.press(0x27);
    eq(b.text(), "tiếng một", "a tone for an old word, with the hook");
    j.service(false);
    eq(j.typed(b, "tieeng \x08s"), "tiếng", "the hook remembers the last word itself");
    j.service(true);

    // The focus goes to a place without text and comes back. TSF never moves the focus on the
    // test desktop: the notifications are sent by hand
    unsafe {
        let owner = || j.wire.link.owner.load(SeqCst);
        let doc = b.manager.real.GetFocus().unwrap();
        let (text, thread): (ITfThreadMgrEventSink, ITfThreadFocusSink) = (tip.cast().unwrap(), tip.cast().unwrap());
        text.OnSetFocus(None, &doc).unwrap();
        check(owner() == 0, "no text field: nothing is claimed");
        eq(j.typed(b, "ddi "), "đi ", "no text field for TSF");
        eq(j.who(), "hook", "who types without a text field");
        text.OnSetFocus(&doc, None).unwrap();
        let owner = || j.wire.link.owner.load(SeqCst);
        check(owner() != 0, "text field: claimed");
        for strange in [false, true] {
            j.typed(b, "");
            j.enter(b, "tieeng");
            if strange {
                b.press(0x23);
                check(!b.offer(b' ', 1), "a space that is not shown");
                j.enter(b, "a\x08");
            }
            text.OnSetFocus(&doc, None).unwrap();
            j.core.reset_word();
            j.enter(b, "s");
            b.press(0x27);
            eq(b.text(), "tiếng", "the focus comes back after a word");
        }
        thread.OnKillThreadFocus().unwrap();
        check(owner() == 0, "another window is active");
        thread.OnSetThreadFocus().unwrap();
        check(owner() != 0, "this one again");
    }
    eq(j.typed(b, "ddi "), "đi ", "after coming back");

    // Hand-over at any moment, while the program is late: no letter doubled or lost
    let words = [
        "tieengs", "vieetj", "dduwowngf", "nguwowif", "window", "text", "server", "hoaf", "quaan", "ddi", "a", "ee",
        "khoong", "email", "toans", "vaanx", "chuyeenr", "book", "tieesng", "ddax",
    ];
    j.service(false);
    let expected = words.map(|w| j.typed(b, &format!("{w} "))); // by the hook alone
    let seed = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_millis() as u64;
    let mut state = seed;
    let mut rnd = |n: u64| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((state >> 33) % n) as usize
    };
    let (mut bad, before) = (0, j.wire.handovers);
    for _ in 0..250 {
        j.read(b, usize::MAX);
        b.clear();
        j.core.reset_word();
        let (mut want, mut keys) = (String::new(), String::new());
        for _ in 0..5 {
            let n = rnd(20);
            // The hook takes over between two words, when the program has read everything
            if j.core.app().text_service && rnd(2) == 1 {
                j.read(b, usize::MAX);
                j.service(false);
            }
            for c in words[n].chars() {
                // the text service may become ready at any moment
                if !j.core.app().text_service && rnd(8) == 0 {
                    j.service(true);
                }
                j.hit(c);
                if rnd(3) == 0 {
                    j.read(b, rnd(8));
                }
            }
            j.hit(' ');
            keys += words[n];
            keys += " ";
            want += &expected[n];
        }
        j.read(b, usize::MAX);
        b.press(0x27);
        if b.text() != want {
            bad += 1;
            if bad == 1 {
                println!("  seed {seed}: {keys} -> {}", b.text());
            }
        }
    }
    println!("  {} hand-overs", j.wire.handovers - before);
    check(bad == 0, &format!("hand-over at random moments: {bad} texts are wrong"));
}

fn the_end(b: &mut Bench, tip: ITfTextInputProcessor, dll: HMODULE) {
    println!("switching off");
    drop(Joint::new(b));
    let before = b.taken;
    eq(b.typed("ee"), "ee", "UniKeyGame has ended: the service does nothing");
    check(b.taken == before, "and takes no key");
    let mut j = Joint::new(b);
    eq(j.typed(b, "ee "), "ê ", "started again");
    eq(j.who(), "service", "who types then");
    unsafe { tip.Deactivate().unwrap() };
    check(j.wire.link.owner.load(SeqCst) == 0, "deactivated: the keys are given back");
    eq(j.typed(b, "tieengs "), "tiếng ", "the hook types at once");
    eq(j.who(), "hook", "who types at the end");
    drop(j);
    drop(tip);
    let can: extern "system" fn() -> HRESULT = unsafe { std::mem::transmute(GetProcAddress(dll, s!("DllCanUnloadNow")).unwrap()) };
    check(can() == S_OK, "no object is left");
    check(LOST.load(SeqCst) == 0, "every key was treated as announced");
}

/// This program again, with the name of a game: the DLL must refuse to be loaded.
fn refused_by_games(dll: &PathBuf) {
    println!("loading into other programs");
    let dir = std::env::temp_dir().join(format!("uktsf{}", std::process::id()));
    let run = |name: &str, with: Option<&str>| {
        let folder = dir.join(name.replace('.', "_"));
        std::fs::create_dir_all(&folder).unwrap();
        if let Some(f) = with {
            std::fs::write(folder.join(f), "").unwrap();
        }
        let exe = folder.join(name);
        std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        Command::new(exe).arg("load").arg(dll).status().unwrap().code()
    };
    check(run("editor.exe", None) == Some(0), "a normal program loads it");
    check(run("cs2.exe", None) == Some(7), "a known game does not");
    check(run("unknown.exe", Some("UnityPlayer.dll")) == Some(7), "nor a game made with Unity");
    std::fs::remove_dir_all(dir).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, load, dll] = args.as_slice() {
        if load == "load" {
            exit(if unsafe { LoadLibraryW(&HSTRING::from(dll.as_str())) }.is_ok() { 0 } else { 7 });
        }
    }
    let exe = std::env::current_exe().unwrap();
    // cargo test does not build it: run cargo build first
    let folder = exe.ancestors().find(|a| a.ends_with("release") || a.ends_with("debug")).unwrap();
    let path = folder.join("UniKeyTSF.dll");
    assert!(path.exists(), "build the DLL first");
    refused_by_games(&path);

    unsafe {
        let name = HSTRING::from(format!("UkTsfTest{}", GetCurrentProcessId()));
        let desk = CreateDesktopW(&name, None, None, Default::default(), GENERIC_ALL.0, None).unwrap();
        SetThreadDesktop(desk).unwrap();
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        LoadLibraryW(w!("msftedit.dll")).unwrap();
        let style = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let win = CreateWindowExW(Default::default(), w!("STATIC"), w!(""), style, 0, 0, 600, 300, None, None, None, None).unwrap();
        let real: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).unwrap();
        let id = real.Activate().unwrap();
        let manager = Manager { real, sink: RefCell::new(None) }.into_object();
        let mut b = Bench { manager, win, edit: HWND::default(), taken: 0, other_client: id };
        let _ = SetForegroundWindow(win);
        b.edit = b.new_edit(ES_MULTILINE);

        let dll = LoadLibraryW(&HSTRING::from(path.as_path())).unwrap();
        type GetClass = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
        let get: GetClass = std::mem::transmute(GetProcAddress(dll, s!("DllGetClassObject")).unwrap());
        let mut raw = std::ptr::null_mut();
        get(&CLASS, &IClassFactory::IID, &mut raw).ok().unwrap();
        let factory = IClassFactory::from_raw(raw);
        let tip: ITfTextInputProcessor = factory.CreateInstance(None).unwrap();
        drop(factory);
        let mgr: ITfThreadMgr = b.manager.to_interface();
        // The link exists before the service is activated, or appears later
        tip.Activate(&mgr, id).unwrap();
        let owner = link::owner_id(GetCurrentProcessId(), windows::Win32::System::Threading::GetCurrentThreadId());
        alone(&mut b, owner);
        together(&mut b, &tip);
        the_end(&mut b, tip, dll);
    }
    println!("{} passed, {} failed", PASSED.load(SeqCst), FAILED.load(SeqCst));
    exit((FAILED.load(SeqCst) > 0) as i32);
}
