//! The settings, in the registry.

use std::path::PathBuf;
use ukcore::hook::{Settings, SwitchKey};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::*;

/// Another name, for tests that must not touch the settings of the user.
pub const NAME: &str = match option_env!("UNIKEY_NAME") {
    Some(name) => name,
    None => "UniKeyGame",
};
const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prefs {
    pub hook: Settings,
    /// Use the text service, except in games
    pub service: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { hook: Settings::default(), service: true }
    }
}

fn key() -> HSTRING {
    HSTRING::from(format!("Software\\PkLong\\{NAME}"))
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

impl Prefs {
    /// The names are those of the version in C++, except Tsf: there it only worked in a few
    /// programs. Returns true too if this version runs for the first time.
    pub fn load() -> (Prefs, bool) {
        let on = |name, default| read(name).map_or(default, |v| v != 0);
        let switch_key = if read(w!("SwitchKey")) == Some(1) { SwitchKey::AltZ } else { SwitchKey::CtrlShift };
        let hook = Settings {
            vietnamese: on(w!("Vietnamese"), true),
            spell_check: on(w!("SpellCheckEnabled"), true),
            game_mode: on(w!("GameMode"), true),
            switch_key,
        };
        (Prefs { hook, service: on(w!("Tsf"), true) }, read(w!("Tsf")).is_none())
    }

    pub fn save(&self) {
        write(w!("Vietnamese"), self.hook.vietnamese as u32);
        write(w!("SpellCheckEnabled"), self.hook.spell_check as u32);
        write(w!("GameMode"), self.hook.game_mode as u32);
        write(w!("SwitchKey"), (self.hook.switch_key == SwitchKey::AltZ) as u32);
        write(w!("Tsf"), self.service as u32);
    }
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

pub fn auto_start() -> bool {
    let name = HSTRING::from(NAME);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, &name, RRF_RT_REG_SZ, None, None, None) == ERROR_SUCCESS }
}

pub fn set_auto_start(on: bool) {
    let name = HSTRING::from(NAME);
    // quoted: otherwise Windows may start C:\Program.exe instead of C:\Program Files\...
    let command = HSTRING::from(format!("\"{}\"", exe_path().display()));
    unsafe {
        let _ = if on {
            let size = 2 * (command.len() as u32 + 1);
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, &name, REG_SZ.0, Some(command.as_ptr().cast()), size)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, &name)
        };
    }
}
