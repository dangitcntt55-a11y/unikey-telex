//! A program with the real TSF of Windows, for the tests: its message loop, its edit controls and
//! what the hook sends to it.
//!
//! TSF accepts a key event sink from registered text services only. The thread manager given to
//! the service is the real one, except that it keeps the sink for the test.
#![allow(dead_code, unused_imports)] // each test uses a part of it

pub use std::cell::RefCell;
pub use std::collections::VecDeque;
pub use std::ffi::c_void;
pub use std::path::{Path, PathBuf};
pub use std::process::{exit, Command};
pub use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
pub use ukcore::focus::in_old_edit;
pub use ukcore::hook::*;
pub use ukcore::learned::{pack, unpack, Words};
pub use ukcore::link::{self, Answer, LinkView};
pub use ukcore::vk;
pub use windows::core::*;
pub use windows::Win32::Foundation::*;
pub use windows::Win32::System::Com::*;
pub use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
pub use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, SetThreadDesktop};
pub use windows::Win32::System::Threading::GetCurrentProcessId;
pub use windows::Win32::System::Variant::VARIANT;
pub use windows::Win32::UI::Controls::RichEdit::{EM_SETEDITSTYLE, SES_USECTF};
pub use windows::Win32::UI::Input::KeyboardAndMouse::*;
pub use windows::Win32::UI::TextServices::*;
pub use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLASS: GUID = GUID::from_u128(ukcore::SERVICE_CLASS);
pub static PASSED: AtomicU32 = AtomicU32::new(0);
pub static FAILED: AtomicU32 = AtomicU32::new(0);
pub static LOST: AtomicU32 = AtomicU32::new(0);

pub fn check(ok: bool, what: &str) {
    if ok {
        PASSED.fetch_add(1, SeqCst);
    } else {
        FAILED.fetch_add(1, SeqCst);
        println!("  FAIL {what}");
    }
}

pub fn eq(got: impl AsRef<str>, want: &str, what: &str) {
    let short = |s: &str| s.chars().take(80).collect::<String>();
    check(got.as_ref() == want, &format!("{what}: got {:?} want {:?}", short(got.as_ref()), short(want)));
}

//------------------------------------------------------------------------------
#[implement(ITfThreadMgr, ITfKeystrokeMgr, ITfSource, ITfCompartmentMgr)]
pub struct Manager {
    pub real: ITfThreadMgr,
    pub sink: RefCell<Option<ITfKeyEventSink>>,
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
pub struct Scoped {
    pub real: ITfContext,
    pub scope: InputScope,
}

#[implement(ITfReadOnlyProperty, ITfInputScope)]
pub struct Scope(pub InputScope);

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
pub fn pump() {
    let mut m = MSG::default();
    unsafe {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Key and Shift for a character of the US keyboard.
pub fn key_of(c: char) -> (u8, bool) {
    let k = unsafe { VkKeyScanW(if c == '\n' { 13 } else { c as u16 }) };
    (k as u8, k & 0x100 != 0)
}

/// The DLL that is tested.
pub fn service_dll() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    // cargo test does not build it: run cargo build first
    let folder = exe.ancestors().find(|a| a.ends_with("release") || a.ends_with("debug")).unwrap();
    let path = folder.join("UniKeyTSF.dll");
    assert!(path.exists(), "build the DLL first");
    path
}

pub struct Bench {
    pub manager: ComObject<Manager>,
    pub win: HWND,
    pub edit: HWND,
    pub taken: u32,
    /// The program itself
    pub other_client: u32,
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
    /// A program on a hidden desktop, with a rich edit control. `style`: of this control.
    pub unsafe fn start(style: i32) -> Bench {
        let name = HSTRING::from(format!("UkTsfTest{}", GetCurrentProcessId()));
        let desk = CreateDesktopW(&name, None, None, Default::default(), GENERIC_ALL.0, None).unwrap();
        SetThreadDesktop(desk).unwrap();
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
        LoadLibraryW(w!("msftedit.dll")).unwrap();
        let window = WS_OVERLAPPEDWINDOW | WS_VISIBLE;
        let win = CreateWindowExW(Default::default(), w!("STATIC"), w!(""), window, 0, 0, 600, 300, None, None, None, None).unwrap();
        let real: ITfThreadMgr = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).unwrap();
        let id = real.Activate().unwrap();
        let manager = Manager { real, sink: RefCell::new(None) }.into_object();
        let mut b = Bench { manager, win, edit: HWND::default(), taken: 0, other_client: id };
        let _ = SetForegroundWindow(win);
        b.edit = b.new_edit(style);
        b
    }

    /// The text service, activated like Windows does it, but not registered.
    pub unsafe fn service(&self, path: &Path) -> (ITfTextInputProcessor, HMODULE) {
        let dll = LoadLibraryW(&HSTRING::from(path)).unwrap();
        type GetClass = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;
        let get: GetClass = std::mem::transmute(GetProcAddress(dll, s!("DllGetClassObject")).unwrap());
        let mut raw = std::ptr::null_mut();
        get(&CLASS, &IClassFactory::IID, &mut raw).ok().unwrap();
        let factory = IClassFactory::from_raw(raw);
        let tip: ITfTextInputProcessor = factory.CreateInstance(None).unwrap();
        let mgr: ITfThreadMgr = self.manager.to_interface();
        // The link exists before the service is activated, or appears later
        tip.Activate(&mgr, self.other_client).unwrap();
        (tip, dll)
    }

    /// What the message loop of a program does with a key; true if the service took it.
    pub fn offer(&self, key: u8, lp: isize) -> bool {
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

    pub fn context(&self) -> ITfContext {
        unsafe { self.manager.real.GetFocus().unwrap().GetTop().unwrap() }
    }

    /// Is there a composition in the program?
    pub fn composing(&self) -> bool {
        let mut found = [None];
        let mut n = 0;
        unsafe {
            let all = self.context().cast::<ITfContextComposition>().unwrap().EnumCompositions().unwrap();
            let _ = all.Next(&mut found, &mut n);
        }
        n > 0
    }

    pub fn caret_to_start(&self) {
        let ctx = self.context();
        let work: ITfEditSession = CaretToStart(ctx.clone()).into();
        let flags = TF_ES_SYNC | TF_ES_READWRITE;
        unsafe { ctx.RequestEditSession(self.other_client, &work, flags).unwrap().ok().unwrap() };
        pump();
    }

    pub fn press_with(&mut self, key: u8, shift: bool, ctrl: bool) {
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

    pub fn char(&self, c: u16) {
        unsafe { SendMessageW(self.edit, WM_CHAR, Some(WPARAM(c as usize)), Some(LPARAM(1))) };
    }

    pub fn press(&mut self, key: u8) {
        self.press_with(key, false, false);
    }

    pub fn keys(&mut self, s: &str) {
        for c in s.chars() {
            let (key, shift) = key_of(c);
            self.press_with(key, shift, false);
        }
    }

    pub fn text(&self) -> String {
        let mut b = [0u16; 8000];
        let n = unsafe { GetWindowTextW(self.edit, &mut b) } as usize;
        String::from_utf16_lossy(&b[..n]).replace("\r\n", "\n").replace('\r', "\n")
    }

    pub fn set_text(&self, s: &str) {
        unsafe { SetWindowTextW(self.edit, &HSTRING::from(s)).unwrap() };
        pump();
    }

    pub fn message(&self, msg: u32, w: usize, l: isize) {
        unsafe { SendMessageW(self.edit, msg, Some(WPARAM(w)), Some(LPARAM(l))) };
        pump();
    }

    pub fn clear(&mut self) {
        self.press(vk::ESCAPE);
        self.set_text("");
    }

    pub fn typed(&mut self, s: &str) -> String {
        self.clear();
        self.keys(s);
        self.press(0x27); // right arrow: ends the word
        self.text()
    }

    /// The user clicks in a text, where the | is.
    pub fn click_in(&mut self, link: &LinkView, s: &str) {
        self.clear();
        let at = s.chars().position(|c| c == '|').unwrap();
        self.set_text(&s.replace('|', ""));
        self.message(0xB1, at, at as isize); // EM_SETSEL
        link.clicks.fetch_add(1, SeqCst);
    }

    /// What follows a click there.
    pub fn clicked(&mut self, link: &LinkView, s: &str, keys: &str) -> String {
        self.click_in(link, s);
        self.keys(keys);
        self.press(0x27);
        self.text()
    }

    /// Ctrl+Shift+F6 in the hook.
    pub fn command(&self, link: &LinkView, what: i32) -> bool {
        link.command.store(what, SeqCst);
        self.offer(link::MARKER, 1 | (link::COMMAND as isize) << 16);
        pump();
        link.command.load(SeqCst) == link::DONE
    }

    pub fn new_edit(&self, style: i32) -> HWND {
        let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
        unsafe {
            let e = CreateWindowExW(Default::default(), w!("RICHEDIT50W"), w!(""), style, 0, 0, 580, 250, Some(self.win), None, None, None);
            let e = e.unwrap();
            SendMessageW(e, EM_SETEDITSTYLE, Some(WPARAM(SES_USECTF as usize)), Some(LPARAM(SES_USECTF as isize)));
            let _ = SetFocus(Some(e)); // an error if nothing had the focus
            pump();
            e
        }
    }
}

//------------------------------------------------------------------------------
// The hook and the text service together, like in UniKeyGame. What the hook sends and lets
// through goes to a queue, and the program reads it later.

#[derive(Clone, Copy)]
pub enum Item {
    Marker(u16),
    Key(u8, bool),
    Text(u16),
}

pub struct Wire {
    pub queue: VecDeque<Item>,
    pub link: &'static LinkView,
    pub window: HWND,
    pub ch: u8,
    pub state: i32,
    pub by_hook: u32,
    pub by_service: u32,
    pub handovers: u32,
    /// The hook looks at the control, like in UniKeyGame
    pub looks: bool,
    pub last: i64,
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
        let wanted = wanted && self.state & link::ENABLED != 0;
        let old_edit = wanted && self.looks && in_old_edit(self.window);
        let answer = self.link.give_key(wanted && !old_edit, me, may_start, e.time);
        let driver = self.link.driver.load(SeqCst);
        if driver != std::mem::replace(&mut self.last, driver) {
            self.handovers += 1;
        }
        *if matches!(answer, Answer::Hook | Answer::Silent) { &mut self.by_hook } else { &mut self.by_service } += 1;
        match answer {
            Answer::Hook | Answer::Silent if old_edit => Service::OldEdit,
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

pub fn learned(link: &LinkView) -> Vec<String> {
    link.words.learned().into_iter().map(unpack).collect()
}

pub struct Joint {
    pub core: HookCore,
    pub wire: Wire,
}

impl Joint {
    pub fn new(b: &Bench) -> Joint {
        let link = ukcore::mapping::open(true).unwrap();
        link.serve(b.win.0 as isize as i32);
        let mut core = HookCore::default();
        core.set_app(App { hwnd: 1, text_service: true, ..App::default() });
        let mut j = Joint {
            core,
            wire: Wire {
                queue: VecDeque::new(),
                link,
                window: b.win,
                ch: 0,
                state: 0,
                by_hook: 0,
                by_service: 0,
                handovers: 0,
                looks: true,
                last: 0,
            },
        };
        j.publish();
        j
    }

    pub fn publish(&mut self) {
        let s = &self.core.settings;
        let flag = |on: bool, bit: i32| if on { bit } else { 0 };
        self.wire.state = link::ENABLED | flag(s.vietnamese, link::VIETNAMESE) | flag(s.spell_check, link::SPELL_CHECK);
        self.wire.link.state.store(self.wire.state, SeqCst);
    }

    pub fn service(&mut self, on: bool) {
        self.core.set_app(App { text_service: on, ..*self.core.app() });
    }

    pub fn hit(&mut self, c: char) {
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
    pub fn convert(&mut self, b: &mut Bench) {
        for down in [true, false] {
            self.core.on_key(&KeyEvent { vk: vk::F6, ctrl: true, shift: true, down, ..KeyEvent::default() }, &mut self.wire);
        }
        self.publish();
        self.read(b, usize::MAX);
    }

    /// The program reads `n` items.
    pub fn read(&mut self, b: &mut Bench, n: usize) {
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

    pub fn enter(&mut self, b: &mut Bench, s: &str) {
        for c in s.chars() {
            self.hit(c);
            self.read(b, usize::MAX);
        }
    }

    pub fn typed(&mut self, b: &mut Bench, s: &str) -> String {
        self.read(b, usize::MAX);
        b.clear();
        self.core.reset_word();
        (self.wire.by_hook, self.wire.by_service) = (0, 0);
        self.enter(b, s);
        b.press(0x27);
        b.text()
    }

    /// Who typed since the last call of `typed`.
    pub fn who(&self) -> &'static str {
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
