//! The settings, in the registry.

use ukcore::hook::{Settings, SwitchKey};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_SUCCESS, HWND};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

pub use ukinstall::NAME;

/// The active window. A program that is tested runs on a desktop that is not shown, where no
/// window is ever active: the test says which one it is.
pub fn foreground() -> HWND {
    if ukinstall::TEST {
        return HWND(read(w!("Foreground")).unwrap_or(0) as usize as *mut _);
    }
    unsafe { GetForegroundWindow() }
}

/// 96 is 100%. Only a test can say that the screen has other letters.
pub fn dpi(real: u32) -> u32 {
    let wanted = if ukinstall::TEST { read(w!("Dpi")) } else { None };
    wanted.unwrap_or(real).max(96)
}

/// Does the user want dark windows? A test chooses without changing Windows.
pub fn dark() -> bool {
    if let (true, Some(d)) = (ukinstall::TEST, read(w!("Dark"))) {
        return d != 0;
    }
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let (mut light, mut size) = (1u32, 4u32);
    let out = Some((&mut light as *mut u32).cast());
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, out, Some(&mut size))
    };
    r == ERROR_SUCCESS && light == 0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub hook: Settings,
    /// Use the text service, except in games
    pub service: bool,
    /// Vietnamese or not: remembered for each program, `hook.vietnamese` is for the others
    pub per_program: bool,
    /// V or E next to the caret when the user switches
    pub show_mode: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { hook: Settings::default(), service: true, per_program: true, show_mode: true }
    }
}

fn key() -> HSTRING {
    HSTRING::from(ukinstall::settings_key())
}

fn read(name: PCWSTR) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let out = Some((&mut value as *mut u32).cast());
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key(), name, RRF_RT_REG_DWORD, None, out, Some(&mut size)) };
    (r == ERROR_SUCCESS).then_some(value)
}

fn write(name: PCWSTR, value: u32) {
    let data = Some((&value as *const u32).cast());
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key(), name, REG_DWORD.0, data, 4) };
}

/// Name of a program -> Vietnamese (1) or not (0).
fn modes_key() -> HSTRING {
    HSTRING::from(format!("{}\\Modes", key()))
}

pub fn save_mode(exe: &str, vietnamese: bool) {
    let value = vietnamese as u32;
    let data = Some((&value as *const u32).cast());
    let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &modes_key(), &HSTRING::from(exe), REG_DWORD.0, data, 4) };
}

pub fn forget_mode(exe: &str) {
    let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &modes_key(), &HSTRING::from(exe)) };
}

pub fn forget_modes() {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &modes_key()) };
}

pub fn modes() -> Vec<(String, bool)> {
    let mut found = Vec::new();
    let mut list = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &modes_key(), None, KEY_READ, &mut list) != ERROR_SUCCESS {
            return found;
        }
        for i in 0.. {
            let mut name = [0u16; 300];
            let (mut length, mut value, mut size, mut kind) = (name.len() as u32, 0u32, 4u32, 0);
            let (text, data) = (Some(PWSTR(name.as_mut_ptr())), Some((&mut value as *mut u32).cast()));
            match RegEnumValueW(list, i, text, &mut length, None, Some(&mut kind), data, Some(&mut size)) {
                ERROR_SUCCESS if kind == REG_DWORD.0 => {
                    found.push((String::from_utf16_lossy(&name[..length as usize]).to_lowercase(), value != 0));
                }
                ERROR_SUCCESS | ERROR_MORE_DATA => {} // not ours
                _ => break,
            }
        }
        let _ = RegCloseKey(list);
    }
    found
}

impl Prefs {
    /// The names are those of the version in C++, except Tsf: there it only worked in a few
    /// programs. Returns true too if this version runs for the first time.
    pub fn load() -> (Prefs, bool) {
        let on = |name, default| read(name).map_or(default, |v| v != 0);
        let switch_key = if read(w!("SwitchKey")) == Some(1) { SwitchKey::AltZ } else { SwitchKey::CtrlShift };
        let hook = Settings {
            // Before 4.3 this was the last mode, now it is the one of all the other programs
            vietnamese: on(w!("Vietnamese"), true) || read(w!("PerProgram")).is_none(),
            spell_check: on(w!("SpellCheckEnabled"), true),
            game_mode: on(w!("GameMode"), true),
            switch_key,
        };
        let p = Prefs {
            hook,
            service: on(w!("Tsf"), true),
            per_program: on(w!("PerProgram"), true),
            show_mode: on(w!("ShowMode"), true),
        };
        (p, read(w!("Tsf")).is_none())
    }

    pub fn save(&self) {
        write(w!("Vietnamese"), self.hook.vietnamese as u32);
        write(w!("SpellCheckEnabled"), self.hook.spell_check as u32);
        write(w!("GameMode"), self.hook.game_mode as u32);
        write(w!("SwitchKey"), (self.hook.switch_key == SwitchKey::AltZ) as u32);
        write(w!("Tsf"), self.service as u32);
        write(w!("PerProgram"), self.per_program as u32);
        write(w!("ShowMode"), self.show_mode as u32);
    }
}

pub fn auto_start() -> bool {
    ukinstall::user::auto_start().is_some()
}

pub fn set_auto_start(on: bool) {
    ukinstall::user::set_auto_start(on.then(ukinstall::exe_path).as_deref());
}
