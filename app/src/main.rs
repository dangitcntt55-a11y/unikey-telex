//! UniKey - Vietnamese Keyboard for Windows
//! Copyright (C) 1998-2002 Pham Kim Long
//! Copyright (C) 2026 dangitcntt55-a11y (rewritten in Rust)
//!
//! This program is free software; you can redistribute it and/or modify it under the terms
//! of the GNU General Public License as published by the Free Software Foundation; either
//! version 2 of the License, or (at your option) any later version. It is distributed in the
//! hope that it will be useful, but WITHOUT ANY WARRANTY. See the GNU General Public License
//! for more details.
//!
//! The main window: the icon in the taskbar, its menu, and what follows the active program.
//! Rewritten in Rust in 2026, for Telex and Unicode only.

#![windows_subsystem = "windows"]

mod caret;
mod draw;
mod keyboard;
mod mark;
mod panel;
mod prefs;
mod programs;
mod service;
mod status;
mod trace;
mod words;

use keyboard::{Command, Keyboard, WM_NOTICE};
use mark::Mark;
use prefs::Prefs;
use programs::{Program, Programs};
use status::{explain, Facts, Status, Typist};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;
use ukcore::hook::App;
use ukcore::modes::Modes;
use words::WordFile;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const TITLE: PCWSTR = w!("UniKey");
const WM_TRAY: u32 = WM_APP + 10;
const WM_CARET: u32 = WM_APP + 11;
/// wParam: was it an installation? lParam: did it work?
const WM_INSTALLED: u32 = WM_APP + 12;
/// Sent by a second instance
const WM_SHOW: u32 = WM_APP + 13;
const TIMER: usize = 1;
/// The text service has had enough time to convert a text
const TIMER_CONVERT: usize = 2;
/// V or E was shown long enough
const TIMER_MARK: usize = 3;
const REPORT_FILE: &str = "loi-go.txt";

const MENU_SWITCH: usize = 201;
const MENU_PANEL: usize = 202;
const MENU_PROGRAM: usize = 203;
const MENU_HELP: usize = 204;
const MENU_REMOVE: usize = 205;
const MENU_EXIT: usize = 206;
const MENU_INSTALL: usize = 207;
const MENU_WORDS: usize = 208;

/// What a click on the message above the icon does.
#[derive(Clone, Copy, Default, PartialEq)]
enum Click {
    #[default]
    Nothing,
    Install,
    OpenReport,
}

/// The messages come at any time, even while a function of Windows is running: nothing stays
/// borrowed while one of them is called.
#[derive(Default)]
struct Gui {
    window: Cell<HWND>,
    prefs: Cell<Prefs>,
    keyboard: RefCell<Option<Keyboard>>,
    switcher: OnceCell<service::Switcher>,
    programs: RefCell<Programs>,
    words: RefCell<WordFile>,
    modes: RefCell<Modes>,
    active: RefCell<Program>,
    /// The last one that is not the taskbar or UniKey: the menu is about it
    last_used: RefCell<Program>,
    /// A game may change its window several times when it starts
    checks: Cell<u32>,
    was_fullscreen: Cell<bool>,
    /// Service selected by us
    selected: Cell<bool>,
    installed: Cell<bool>,
    installing: Cell<bool>,
    icon_shown: Cell<bool>,
    /// What the icon shows now
    icon: RefCell<(bool, u32, String)>,
    /// Vietnamese, and not, for the taskbar with this size of letters
    icons: Cell<(u32, [HICON; 2])>,
    mark: Mark,
    click: Cell<Click>,
    /// Programs where a word was typed
    typed: RefCell<HashMap<String, Typist>>,
    taskbar_created: Cell<u32>,
    caret_hook: Cell<HWINEVENTHOOK>,
    caret_window: Cell<HWND>,
    /// A WM_CARET message is waiting
    caret_moved: Cell<bool>,
    in_page: Cell<bool>,
    warned: RefCell<(Option<Instant>, String)>,
}

thread_local! {
    static GUI: Gui = Gui::default();
}

/// Neither the taskbar nor UniKey itself.
fn is_program(window: HWND) -> bool {
    const TASKBAR: [&str; 4] =
        ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland"];
    programs::process_of(window) != std::process::id() && !TASKBAR.contains(&programs::class_of(window).as_str())
}

fn message(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(text), TITLE, style | MB_SETFOREGROUND) }
}

fn beep(style: MESSAGEBOX_STYLE) {
    let _ = unsafe { windows::Win32::System::Diagnostics::Debug::MessageBeep(style) };
}

fn copy_text(to: &mut [u16], text: &str) {
    let end = to.len() - 1;
    for (t, c) in to[..end].iter_mut().zip(text.encode_utf16()) {
        *t = c;
    }
}

fn open(file: &std::path::Path, with: Option<PCWSTR>) {
    let file = HSTRING::from(file);
    let quoted = HSTRING::from(format!("\"{file}\""));
    unsafe {
        let (program, argument) = match with {
            Some(p) => (p, PCWSTR(quoted.as_ptr())),
            None => (PCWSTR(file.as_ptr()), PCWSTR::null()),
        };
        ShellExecuteW(None, w!("open"), program, argument, None, SW_SHOWNORMAL);
    }
}

//------------------------------------------------------------------------------
impl Gui {
    fn tell(&self, c: Command) {
        if let Some(k) = self.keyboard.borrow().as_ref() {
            k.tell(c);
        }
    }

    fn icon_data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window.get(),
            uID: 1,
            ..Default::default()
        }
    }

    fn update_icon(&self) {
        self.update_panel();
        let vietnamese = keyboard::vietnamese();
        let mode = if vietnamese { "đang gõ tiếng Việt" } else { "đang tắt tiếng Việt" };
        let program = self.active.borrow();
        let text = match self.how(&program) {
            Some(how) if program.exe.len() < 60 => format!("UniKey {mode}\n{}: {how}", program.exe),
            _ => format!("UniKey {mode}"),
        };
        drop(program);
        let dpi = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.map_or(96, draw::dpi_of);
        let new = (vietnamese, dpi, text);
        if self.icon_shown.get() && *self.icon.borrow() == new {
            return;
        }
        let mut data = self.icon_data();
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        copy_text(&mut data.szTip, &new.2);
        let old = self.icons.get();
        if old.0 != dpi {
            self.icons.set((dpi, icons(dpi)));
        }
        unsafe {
            data.hIcon = self.icons.get().1[!vietnamese as usize];
            // At logon the taskbar may not be ready: the icon is added again when the
            // TaskbarCreated message arrives
            let what = if self.icon_shown.get() { NIM_MODIFY } else { NIM_ADD };
            self.icon_shown.set(Shell_NotifyIconW(what, &data).as_bool());
            if old.0 != dpi {
                for icon in old.1.into_iter().filter(|i| !i.is_invalid()) {
                    let _ = DestroyIcon(icon);
                }
            }
        }
        *self.icon.borrow_mut() = new;
    }

    /// How the letters get into this program. None: nothing was typed there yet.
    fn how(&self, p: &Program) -> Option<&'static str> {
        if p.elevated {
            return Some("không gõ được, vì chạy quyền Administrator");
        }
        if p.app.is_game && self.prefs.get().hook.game_mode {
            return Some("chế độ game");
        }
        match self.typed.borrow().get(&p.exe) {
            None => None,
            Some(Typist::Service) => Some("gõ bằng TSF"),
            Some(Typist::HookInOldEdit) => Some("gõ kiểu cũ, vì ô này không có TSF"),
            Some(Typist::Hook) if p.app.text_service && self.prefs.get().service => {
                Some(if self.installed.get() { "gõ kiểu cũ, chưa nhận TSF" } else { "gõ kiểu cũ, chưa cài TSF" })
            }
            Some(Typist::Hook) => Some("gõ kiểu cũ"),
        }
    }

    /// About the program used last, for the window with the settings.
    fn status(&self) -> Status {
        let p = self.last_used.borrow().clone();
        let prefs = self.prefs.get();
        explain(&Facts {
            other: self.warned.borrow().1.clone(),
            elevated: p.elevated,
            game: p.app.is_game && prefs.hook.game_mode,
            service: prefs.service,
            installed: self.installed.get() || self.installing.get(),
            allowed: p.app.text_service,
            foreign_keyboard: self.switcher.get().is_some_and(service::Switcher::is_foreign),
            game_running: self.programs.borrow_mut().game_running(),
            typed: self.typed.borrow().get(&p.exe).copied(),
            exe: p.exe,
        })
    }

    fn update_panel(&self) {
        if panel::with(|p| p.is_visible()) == Some(true) {
            let status = self.status();
            panel::with(|p| p.set_status(keyboard::vietnamese(), status));
            self.update_list();
        }
    }

    fn update_list(&self) {
        let modes = self.modes.borrow();
        let (list, enabled, general) = (modes.list(), modes.enabled, modes.general);
        drop(modes);
        panel::with(|p| p.set_programs(list, enabled, general));
    }

    /// The user has changed the list of the programs. None: forget this one.
    fn change_mode(&self, exe: &str, vietnamese: Option<bool>) {
        self.modes.borrow_mut().set(exe, vietnamese);
        match vietnamese {
            Some(v) => prefs::save_mode(exe, v),
            None => prefs::forget_mode(exe),
        }
        // The window tells the mode of the program used last
        let last = self.last_used.borrow().exe == exe;
        if let Some(v) = self.modes.borrow().wanted(exe).filter(|_| last) {
            self.tell(Command::Mode(prefs::foreground().0 as isize, v));
        }
        self.update_list();
    }

    fn show_mark(&self, window: isize) {
        let active = self.active.borrow().app;
        if self.prefs.get().show_mode && !(active.is_game && active.hwnd == window) {
            self.mark.show(HWND(window as *mut _), keyboard::vietnamese());
            let _ = unsafe { SetTimer(Some(self.window.get()), TIMER_MARK, mark::TIME, None) };
        }
    }

    /// Something was typed wrong: what was done is written to a file, without the letters.
    fn report(&self) {
        let steps = keyboard::take_report();
        let p = self.active.borrow().clone();
        let file = local_data().map(|d| d.join(prefs::NAME));
        let time = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let prefs = self.prefs.get();
        let text = format!(
            "==== {:04}-{:02}-{:02} {:02}:{:02}:{:02}  {} ====\r\nUniKey {}, {}. Cửa sổ {}. TSF: {}, {}, {}. Chính tả: {}.\r\n{steps}\r\n",
            time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond,
            p.exe,
            env!("CARGO_PKG_VERSION"),
            self.how(&p).unwrap_or("chưa gõ chữ nào"),
            programs::class_of(HWND(p.app.hwnd as *mut _)),
            if prefs.service { "bật" } else { "tắt" },
            if self.installed.get() { "đã cài" } else { "chưa cài" },
            if self.switcher.get().is_some_and(service::Switcher::is_on) { "đang chọn" } else { "không được chọn" },
            if prefs.hook.spell_check { "bật" } else { "tắt" },
        );
        let written = file.is_some_and(|folder| {
            let _ = std::fs::create_dir_all(&folder);
            let file = folder.join(REPORT_FILE);
            // Only the last errors are useful
            let mut old = std::fs::read(&file).unwrap_or_default();
            if old.len() > 200_000 {
                old.clear();
            }
            if old.is_empty() {
                old.extend("\u{FEFF}Nhật ký lỗi gõ của UniKey. Không có chữ bạn đã gõ, chỉ lưu trên máy này.\r\n\r\n".as_bytes());
            }
            old.extend(text.as_bytes());
            std::fs::write(&file, old).is_ok()
        });
        beep(if written { MB_ICONASTERISK } else { MB_ICONHAND });
        if written && !p.app.is_game {
            self.balloon(&format!("Đã ghi lại lỗi gõ ở {}. Bấm vào đây để mở file.", p.exe), Click::OpenReport);
        }
    }

    /// Something else may remove the service while this program is running.
    fn check_installed(&self) {
        if self.installing.get() || self.active.borrow().app.is_game {
            return;
        }
        let now = service::is_installed();
        if self.installed.replace(now) == now {
            return;
        }
        if !now && self.prefs.get().service {
            self.balloon("Phần TSF đã bị gỡ khỏi Windows nên có thể lại bị double chữ. Bấm vào đây để cài lại.", Click::Install);
        }
        self.check_active(true);
    }

    fn balloon(&self, text: &str, click: Click) {
        self.click.set(click);
        let mut data = self.icon_data();
        data.uFlags = NIF_INFO;
        data.dwInfoFlags = NIIF_WARNING;
        copy_text(&mut data.szInfoTitle, "UniKey");
        copy_text(&mut data.szInfo, text);
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    //--------------------------------------------------------------------------
    // The active program

    fn check_active(&self, force: bool) {
        let window = prefs::foreground();
        let full = programs::is_fullscreen(window);
        let old = self.active.borrow().app;
        if window.0 as isize != old.hwnd {
            self.checks.set(0);
        } else if !force && (old.is_game || (self.checks.get() >= 5 && full == self.was_fullscreen.get())) {
            return;
        }
        self.checks.set(self.checks.get() + 1);
        self.was_fullscreen.set(full);
        let mut p = self.programs.borrow_mut().identify(window);
        self.watch_caret(window, p.app.fix_autocomplete && !p.app.is_game && caret::is_chromium(window));
        if self.in_page.get() {
            p.app.fix_autocomplete = false;
        }
        let real = !p.exe.is_empty() && is_program(window);
        if real {
            *self.last_used.borrow_mut() = p.clone();
        }
        let mode = self.modes.borrow().wanted(&p.exe).filter(|_| real && window.0 as isize != old.hwnd);
        let app = p.app;
        *self.active.borrow_mut() = p;
        self.tell(Command::App(app));
        if let Some(vietnamese) = mode {
            self.tell(Command::Mode(app.hwnd, vietnamese));
        }
        self.update_service(force || self.checks.get() <= 2, false);
        self.update_icon();
    }

    /// The user has switched, in this window. 0: with the icon or the menu.
    fn switched(&self, window: isize) {
        let window = HWND(window as *mut _);
        let last = self.last_used.borrow().clone();
        let exe = if window.is_invalid() || last.app.hwnd == window.0 as isize || !is_program(window) {
            last.exe
        } else {
            self.programs.borrow_mut().identify(window).exe
        };
        let vietnamese = keyboard::vietnamese();
        if self.modes.borrow_mut().switched(&exe, vietnamese) {
            prefs::save_mode(&exe, vietnamese);
        }
    }

    fn update_words(&self) {
        let words = self.keyboard.borrow().as_ref().and_then(Keyboard::words);
        if let (Some(w), false) = (words, self.active.borrow().app.is_game) {
            self.words.borrow_mut().update(w);
        }
    }

    /// The service is selected when a program that uses it becomes active, and only then: if
    /// the user selects another keyboard there, it stays. `changed`: a program has just become
    /// active.
    fn update_service(&self, changed: bool, ending: bool) {
        let Some(switcher) = self.switcher.get() else { return };
        let usable = self.prefs.get().service
            && self.installed.get()
            && !self.installing.get()
            && self.keyboard.borrow().as_ref().is_some_and(Keyboard::has_link);
        let want = !ending
            && usable
            && self.active.borrow().app.text_service
            && !self.programs.borrow_mut().game_running();
        if want {
            // Windows may refuse, or select the old keyboard again (after the installation)
            if changed || !self.selected.get() {
                self.selected.set(switcher.on());
            }
        } else if self.selected.replace(false) || (changed && usable) {
            // If the user selected it by hand, it must not follow into the next program either
            switcher.off();
        }
    }

    /// Only the events of the active browser are received.
    fn watch_caret(&self, window: HWND, want: bool) {
        if want && !self.caret_hook.get().is_invalid() && self.caret_window.get() == window {
            return;
        }
        let old = self.caret_hook.replace(HWINEVENTHOOK::default());
        self.in_page.set(false);
        self.caret_window.set(window);
        unsafe {
            if !old.is_invalid() {
                let _ = UnhookWinEvent(old);
            }
            if want {
                let (event, pid) = (EVENT_OBJECT_LOCATIONCHANGE, programs::process_of(window));
                let hook = SetWinEventHook(event, event, None, Some(caret_event), pid, 0, WINEVENT_OUTOFCONTEXT);
                self.caret_hook.set(hook);
                self.ask_caret();
            }
        }
    }

    /// Several events for each key: the browser is asked only once.
    fn ask_caret(&self) {
        if !self.caret_moved.get() {
            let posted = unsafe { PostMessageW(Some(self.window.get()), WM_CARET, WPARAM(0), LPARAM(0)) };
            self.caret_moved.set(posted.is_ok());
        }
    }

    fn check_caret(&self) {
        self.caret_moved.set(false);
        let window = self.caret_window.get();
        if self.caret_hook.get().is_invalid() {
            return;
        }
        let place = caret::caret_in_page(window);
        // the messages of other windows are processed while waiting for the browser
        let mut active = self.active.borrow_mut();
        let Some(in_page) = place else { return };
        if active.app.hwnd != window.0 as isize || self.caret_window.get() != window || self.in_page.get() == in_page {
            return;
        }
        self.in_page.set(in_page);
        active.app.fix_autocomplete = !in_page;
        let app: App = active.app;
        drop(active);
        self.tell(Command::App(app));
    }

    /// The other program may be started later, for example by Windows at logon.
    fn warn_other_keyboard(&self) {
        let pause = if panel::with(|p| p.is_visible()) == Some(true) { 3 } else { 30 };
        if self.active.borrow().app.is_game || self.warned.borrow().0.is_some_and(|t| t.elapsed().as_secs() < pause) {
            return;
        }
        let other = programs::other_keyboard().unwrap_or_default();
        let mut warned = self.warned.borrow_mut();
        let new = !other.is_empty() && other != warned.1;
        *warned = (Some(Instant::now()), other.clone());
        drop(warned);
        if new {
            self.balloon(&format!("{other} cũng đang chạy nên chữ sẽ bị nhân đôi. Hãy thoát một trong hai bộ gõ."), Click::Nothing);
        }
    }

    //--------------------------------------------------------------------------
    // The settings

    /// Works at once, and is written at once: the end of the program may never be seen.
    fn apply(&self, p: Prefs) {
        let mut modes = self.modes.borrow_mut();
        if modes.enabled != p.per_program {
            modes.enabled = p.per_program;
            modes.general = keyboard::vietnamese();
        }
        drop(modes);
        self.prefs.set(p);
        self.tell(Command::Settings { hook: p.hook, service: p.service });
        self.save();
        self.update_service(false, false);
    }

    fn save(&self) {
        let mut p = self.prefs.get();
        p.hook.vietnamese = self.modes.borrow().general;
        self.prefs.set(p);
        p.save();
    }

    fn show_panel(&self) {
        self.warned.borrow_mut().1 = programs::other_keyboard().unwrap_or_default();
        let (prefs, status) = (self.prefs.get(), self.status());
        self.update_list();
        panel::with(|p| p.show(self.window.get(), &prefs, prefs::auto_start(), keyboard::vietnamese(), status));
    }

    /// `asked`: the user has just switched it on.
    fn offer_service(&self, asked: bool) {
        let state = service::state();
        self.installed.set(state != service::State::Missing);
        if !self.prefs.get().service || state == service::State::Ready || self.installing.get() {
            return;
        }
        let missing = state == service::State::Missing;
        if !service::new_dll().exists() {
            if missing {
                if asked {
                    message("Không tìm thấy UniKeyTSF.dll bên cạnh UniKeyGame.exe nên chưa cài được TSF.", MB_ICONWARNING);
                }
                self.service_off();
            }
            return;
        }
        let text = if missing {
            "Để không còn bị double chữ, UniKey cần cài thêm phần TSF vào Windows. Windows sẽ hỏi quyền Administrator một lần.\n\nCài ngay?\n\n(Chọn No thì vẫn gõ được theo kiểu cũ, có thể bật lại trong bảng cài đặt.)"
        } else {
            "Phần TSF đang cài trong Windows khác với bản đi kèm UniKey này. Cập nhật ngay?"
        };
        self.installing.set(true); // the message box also processes our messages
        if message(text, MB_YESNO | MB_ICONQUESTION) == IDYES {
            self.start_install(true);
            return;
        }
        self.installing.set(false);
        if missing {
            self.service_off();
        }
    }

    fn service_off(&self) {
        self.apply(Prefs { service: false, ..self.prefs.get() });
        panel::with(|p| p.set(&self.prefs.get(), prefs::auto_start()));
    }

    fn start_install(&self, install: bool) {
        self.installing.set(true);
        self.update_service(true, false);
        let window = self.window.get().0 as isize;
        std::thread::spawn(move || {
            let ok = if install { service::install() } else { service::remove() };
            let window = Some(HWND(window as *mut _));
            let _ = unsafe { PostMessageW(window, WM_INSTALLED, WPARAM(install as usize), LPARAM(ok as isize)) };
        });
    }

    fn installed(&self, install: bool, ok: bool) {
        self.installing.set(false);
        self.installed.set(service::state() != service::State::Missing);
        if install && ok {
            message("Đã cài xong TSF. Hãy đóng rồi mở lại các chương trình đang mở (trình duyệt, Discord, ONLYOFFICE…) để dùng được ngay.", MB_ICONINFORMATION);
        } else if install {
            message("Chưa cài được TSF. UniKey vẫn gõ theo kiểu cũ.", MB_ICONWARNING);
            if !self.installed.get() {
                self.service_off();
            }
        } else {
            message(if ok { "Đã gỡ TSF khỏi Windows." } else { "Chưa gỡ được TSF." }, MB_ICONINFORMATION);
            self.offer_service(true); // if it was switched on again in the meantime
        }
        self.checks.set(0);
        self.check_active(true);
    }

    //--------------------------------------------------------------------------
    fn show_menu(&self) {
        let last = self.last_used.borrow().clone();
        let service = self.prefs.get().service && self.installed.get();
        // The shortcuts are at the right, as in every menu
        let switch = if self.prefs.get().hook.switch_key == ukcore::hook::SwitchKey::AltZ { "Alt+Z" } else { "Ctrl+Shift" };
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let add = |id: usize, text: &str, on: bool| {
                let flags = MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED };
                let _ = AppendMenuW(menu, flags, id, &HSTRING::from(text));
            };
            let line = || {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
            };
            add(MENU_SWITCH, &format!("Gõ tiếng Việt\t{switch}"), keyboard::vietnamese());
            if service && last.service_possible {
                let on = self.programs.borrow().service_allowed(&last.exe);
                add(MENU_PROGRAM, &format!("Dùng TSF trong {}", last.exe.replace('&', "&&")), on);
            }
            if self.prefs.get().service && !self.installed.get() && !self.installing.get() {
                add(MENU_INSTALL, "Cài TSF chống double chữ…", false);
            }
            if !last.exe.is_empty() {
                let how = self.how(&last).unwrap_or("chưa gõ chữ nào");
                let text = HSTRING::from(format!("{}: {how}", last.exe.replace('&', "&&")));
                let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, &text);
            }
            line();
            add(MENU_PANEL, "Cài đặt và phím tắt…\tCtrl+Shift+F5", false);
            add(panel::GAME_LIST, "Danh sách game…", false);
            add(MENU_WORDS, "Từ tiếng Anh đã nhớ…", false);
            add(MENU_HELP, "Hướng dẫn", false);
            if !self.prefs.get().service && self.installed.get() && !self.installing.get() {
                add(MENU_REMOVE, "Gỡ TSF khỏi Windows…", false);
            }
            line();
            add(MENU_EXIT, "Thoát", false);
            let _ = SetMenuDefaultItem(menu, MENU_PANEL as u32, 0);
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let _ = SetForegroundWindow(self.window.get());
            let _ = TrackPopupMenu(menu, TPM_RIGHTALIGN | TPM_BOTTOMALIGN, at.x, at.y, None, self.window.get(), None);
            let _ = PostMessageW(Some(self.window.get()), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }

    fn command(&self, id: usize) {
        match id {
            MENU_SWITCH => self.tell(Command::SwitchMode),
            MENU_PANEL => self.show_panel(),
            MENU_PROGRAM => {
                let exe = self.last_used.borrow().exe.clone();
                let allowed = self.programs.borrow().service_allowed(&exe);
                if !self.programs.borrow_mut().allow_service(&exe, !allowed) {
                    beep(MB_ICONHAND);
                }
                self.check_active(true);
            }
            MENU_HELP => open(&ukinstall::exe_path().with_file_name(ukinstall::GUIDE), None),
            MENU_REMOVE => self.start_install(false),
            MENU_INSTALL => self.offer_service(true),
            MENU_EXIT => {
                let _ = unsafe { DestroyWindow(self.window.get()) };
            }
            panel::GAME_LIST => {
                let file = self.programs.borrow().path().to_path_buf();
                open(&file, Some(w!("notepad.exe")));
            }
            MENU_WORDS => {
                self.update_words();
                let file = self.words.borrow_mut().path().to_path_buf();
                open(&file, Some(w!("notepad.exe")));
            }
            panel::CLOSE => {
                panel::with(|p| p.hide());
            }
            panel::DEFAULTS => {
                self.modes.borrow_mut().clear();
                prefs::forget_modes();
                self.apply(Prefs::default());
                self.modes.borrow_mut().general = true;
                self.save();
                panel::with(|p| p.set(&self.prefs.get(), prefs::auto_start()));
                self.update_list();
                self.offer_service(true);
            }
            panel::CTRL_SHIFT | panel::ALT_Z | panel::SPELL | panel::GAME | panel::SERVICE | panel::PER_PROGRAM
            | panel::SHOW_MODE => {
                let Some((prefs, auto_start)) = panel::with(|p| p.get(keyboard::vietnamese())) else { return };
                self.apply(prefs);
                panel::with(|p| p.set(&prefs, auto_start)); // the list of the shortcuts
                self.update_list();
                if id == panel::SERVICE {
                    self.offer_service(true);
                    self.check_active(true);
                }
            }
            panel::PROGRAM_CHANGED => {
                if let Some((exe, vietnamese)) = panel::with(|p| p.take_change()).flatten() {
                    self.change_mode(&exe, vietnamese);
                }
            }
            panel::AUTO_START => prefs::set_auto_start(panel::with(|p| p.get(false).1) == Some(true)),
            _ => {}
        }
    }

    fn notice(&self, what: usize, window: isize) {
        match what {
            keyboard::SERVICE_TYPES | keyboard::HOOK_TYPES | keyboard::EDIT_TYPES => {
                let p = self.active.borrow().clone();
                if p.app.hwnd == window && !p.exe.is_empty() {
                    let who = match what {
                        keyboard::SERVICE_TYPES => Typist::Service,
                        keyboard::EDIT_TYPES => Typist::HookInOldEdit,
                        _ => Typist::Hook,
                    };
                    self.typed.borrow_mut().insert(p.exe, who);
                    self.update_icon();
                }
            }
            keyboard::REPORTED => self.report(),
            keyboard::MODE_APPLIED => self.update_icon(),
            keyboard::CONVERTING => {
                let _ = unsafe { SetTimer(Some(self.window.get()), TIMER_CONVERT, 500, None) };
            }
            keyboard::NOT_CONVERTED => beep(MB_ICONHAND),
            keyboard::MODE_CHANGED | keyboard::MODE_CHANGED_SILENTLY => {
                self.switched(window);
                self.update_icon();
                if what == keyboard::MODE_CHANGED {
                    self.show_mark(window);
                    beep(MB_ICONASTERISK);
                }
            }
            keyboard::SHOW_PANEL => self.show_panel(),
            keyboard::TOGGLE_GAME => {
                let state = self.programs.borrow_mut().toggle_game(prefs::foreground());
                beep(state.map_or(MB_ICONHAND, |game| if game { MB_ICONASTERISK } else { MB_OK }));
                self.check_active(true);
            }
            keyboard::CHAT_OPENED => beep(MB_ICONASTERISK),
            keyboard::CHAT_CLOSED => beep(MB_OK),
            keyboard::NO_ANSWER => {
                let exe = self.active.borrow().exe.clone();
                self.programs.borrow_mut().silent.push(exe);
                self.check_active(true);
            }
            _ => {}
        }
    }

    /// None: Windows does the usual thing.
    fn message(&self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_TRAY => match l.0 as u32 {
                WM_LBUTTONDOWN => self.tell(Command::SwitchMode),
                WM_RBUTTONUP => self.show_menu(),
                NIN_BALLOONUSERCLICK => match self.click.take() {
                    Click::Nothing => {}
                    Click::Install => self.offer_service(true),
                    Click::OpenReport => {
                        if let Some(d) = local_data() {
                            open(&d.join(prefs::NAME).join(REPORT_FILE), Some(w!("notepad.exe")));
                        }
                    }
                },
                WM_LBUTTONDBLCLK => {
                    self.tell(Command::SwitchMode); // the first click has changed it
                    self.show_panel();
                }
                _ => {}
            },
            WM_NOTICE => self.notice(w.0, l.0),
            WM_SHOW => self.show_panel(),
            WM_CARET => self.check_caret(),
            WM_INSTALLED => self.installed(w.0 != 0, l.0 != 0),
            WM_COMMAND => self.command(w.0 & 0xFFFF),
            WM_TIMER if w.0 == TIMER_CONVERT => {
                let _ = unsafe { KillTimer(Some(self.window.get()), TIMER_CONVERT) };
                if !self.keyboard.borrow().as_ref().is_some_and(Keyboard::converted) {
                    beep(MB_ICONHAND);
                }
            }
            WM_TIMER if w.0 == TIMER_MARK => {
                let _ = unsafe { KillTimer(Some(self.window.get()), TIMER_MARK) };
                self.mark.hide();
            }
            WM_TIMER => {
                self.check_active(false);
                self.check_installed();
                self.update_service(false, false); // a game may have been started
                self.update_words();
                self.warn_other_keyboard();
                self.update_panel();
            }
            WM_POWERBROADCAST => {
                if w.0 as u32 == PBT_APMRESUMEAUTOMATIC {
                    self.tell(Command::Reinstall);
                }
                return Some(LRESULT(1));
            }
            WM_WTSSESSION_CHANGE => {
                if matches!(w.0 as u32, WTS_SESSION_UNLOCK | WTS_CONSOLE_CONNECT) {
                    self.tell(Command::Reinstall);
                }
            }
            WM_QUERYENDSESSION => {
                self.update_service(true, true);
                self.update_words();
                self.save();
                return Some(LRESULT(1));
            }
            WM_DESTROY => {
                self.update_service(true, true);
                self.update_words();
                self.save();
                if self.icon_shown.get() {
                    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &self.icon_data()) };
                }
                unsafe { PostQuitMessage(0) };
            }
            _ if msg == self.taskbar_created.get() => {
                self.icon_shown.set(false);
                self.update_icon();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

/// A mistake here must not end the program: the keyboard works in its own thread.
fn protected<T>(f: impl FnOnce(&Gui) -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(|| GUI.try_with(f).ok())).ok().flatten()
}

unsafe extern "system" fn main_window(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let done = protected(|g| if g.window.get() == window { g.message(msg, w, l) } else { None });
    done.flatten().unwrap_or_else(|| DefWindowProcW(window, msg, w, l))
}

unsafe extern "system" fn foreground_event(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    protected(|g| g.check_active(false));
}

unsafe extern "system" fn caret_event(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_CARET.0 {
        protected(|g| {
            if window == g.caret_window.get() {
                g.ask_caret();
            }
        });
    }
}

//------------------------------------------------------------------------------
/// For the taskbar.
fn icons(dpi: u32) -> [HICON; 2] {
    let module = unsafe { GetModuleHandleW(None) }.ok().map(|m| HINSTANCE(m.0));
    [true, false].map(|v| draw::mode_icon(SM_CXSMICON, dpi, v).unwrap_or_else(|| draw::stored_icon(module, v)))
}

fn local_data() -> Option<std::path::PathBuf> {
    ukinstall::known_folder(&FOLDERID_LocalAppData)
}

fn start(gui: &Gui, class: &HSTRING) -> windows::core::Result<()> {
    unsafe {
        let module = HINSTANCE(GetModuleHandleW(None)?.0);
        let info = WNDCLASSW {
            lpfnWndProc: Some(main_window),
            hInstance: module,
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&info);
        // Never shown. A message-only window would not receive TaskbarCreated
        let style = WS_OVERLAPPEDWINDOW;
        let window = CreateWindowExW(WS_EX_TOOLWINDOW, class, TITLE, style, 0, 0, 0, 0, None, None, Some(module), None)?;
        gui.window.set(window);
        gui.taskbar_created.set(RegisterWindowMessageW(w!("TaskbarCreated")));

        let (prefs, first_time) = Prefs::load();
        gui.prefs.set(prefs);
        *gui.modes.borrow_mut() = Modes::new(prefs.per_program, prefs.hook.vietnamese, prefs::modes());
        let exe = ukinstall::exe_path();
        // The folder of the installed program is not for files of the user, even if this
        // program has the rights to write there
        let folder = local_data().filter(|_| ukinstall::is_installed_program()).map(|d| d.join(prefs::NAME));
        let folder = folder.filter(|f| std::fs::create_dir_all(f).is_ok());
        *gui.programs.borrow_mut() = Programs::new(folder.as_deref().unwrap_or(exe.parent().unwrap_or(&exe)), local_data());
        let keyboard = Keyboard::start(window, prefs.hook, prefs.service).ok_or(E_FAIL)?;
        if let (Some(folder), Some(words)) = (local_data(), keyboard.words()) {
            *gui.words.borrow_mut() = WordFile::new(&folder.join(prefs::NAME), words);
        }
        *gui.keyboard.borrow_mut() = Some(keyboard);

        let switcher = service::Switcher::new();
        switcher.off(); // left by a session that did not end normally
        let _ = gui.switcher.set(switcher);
        gui.installed.set(service::state() != service::State::Missing);
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        let event = EVENT_SYSTEM_FOREGROUND;
        SetWinEventHook(event, event, None, Some(foreground_event), 0, 0, WINEVENT_OUTOFCONTEXT);
        SetTimer(Some(window), TIMER, 2000, None);
        gui.warned.borrow_mut().0 = Some(Instant::now());
        gui.update_icon();
        gui.check_active(true);
        gui.save();
        if first_time {
            gui.show_panel();
        }
        gui.offer_service(false);
        gui.check_active(true);
    }
    Ok(())
}

fn removed() -> bool {
    use ukinstall::admin::{remove_program, Place};
    Place::get().is_some_and(|p| remove_program(&p).is_ok())
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some(service::INSTALL) => std::process::exit(!service::install_as_admin() as i32),
        Some(service::REMOVE) => std::process::exit(!service::remove_as_admin() as i32),
        Some(ukinstall::UNINSTALL) => std::process::exit(!ukinstall::user::uninstall() as i32),
        Some(ukinstall::REMOVE_PROGRAM) => std::process::exit(!removed() as i32),
        _ => {}
    }
    let class = ukinstall::window_class();
    unsafe {
        if let Ok(other) = FindWindowW(&class, None) {
            // It is running already: show its settings
            let mut pid = 0;
            GetWindowThreadProcessId(other, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            let _ = PostMessageW(Some(other), WM_SHOW, WPARAM(0), LPARAM(0));
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    while let Some(other) = programs::other_keyboard() {
        let text = format!(
            "{other} đang chạy. Hai bộ gõ cùng lúc sẽ gõ sai chữ.\n\nHãy thoát nó (chuột phải vào biểu tượng ở góc màn hình) rồi bấm Retry."
        );
        if message(&text, MB_RETRYCANCEL | MB_ICONEXCLAMATION) != IDRETRY {
            return;
        }
    }
    GUI.with(|gui| {
        if start(gui, &class).is_err() {
            message("UniKey không khởi động được.", MB_ICONERROR);
            return;
        }
        let mut m = MSG::default();
        while unsafe { GetMessageW(&mut m, None, 0, 0) }.0 > 0 {
            let panel = panel::with(|p| p.window()).unwrap_or_default();
            unsafe {
                if panel.is_invalid() || !IsDialogMessageW(panel, &m).as_bool() {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
        }
        gui.watch_caret(HWND::default(), false);
        let keyboard = gui.keyboard.borrow_mut().take();
        drop(keyboard); // removes the hook
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_the_letters_get_there() {
        let g = Gui::default();
        let app = App { text_service: true, ..App::default() };
        let mut p = Program { app, exe: "a.exe".into(), service_possible: true, elevated: false };
        assert_eq!(g.how(&p), None);
        g.typed.borrow_mut().insert("a.exe".into(), Typist::Hook);
        assert_eq!(g.how(&p), Some("gõ kiểu cũ, chưa cài TSF"));
        g.installed.set(true);
        assert_eq!(g.how(&p), Some("gõ kiểu cũ, chưa nhận TSF"));
        g.typed.borrow_mut().insert("a.exe".into(), Typist::Service);
        assert_eq!(g.how(&p), Some("gõ bằng TSF"));
        p.app.is_game = true;
        assert_eq!(g.how(&p), Some("chế độ game"));
        p.elevated = true;
        assert!(g.how(&p).unwrap().contains("Administrator"));
    }
}
