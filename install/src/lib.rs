//! Puts UniKey into Windows and takes it out again.
//!
//! Used by the setup program, and by UniKeyGame itself, which can add only the text service.
//! What needs an administrator is done by a second process with the same program file. The rest
//! belongs to the user, who may not be an administrator, so it is never done by that process.

pub mod admin;
pub mod dialog;
pub mod user;

use std::path::PathBuf;
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;

/// Another name, for tests: they must not touch what belongs to the user.
pub const NAME: &str = match option_env!("UNIKEY_NAME") {
    Some(name) => name,
    None => "UniKeyGame",
};
pub const TEST: bool = option_env!("UNIKEY_NAME").is_some();

pub const TITLE: &str = "UniKey Telex";
pub const EXE: &str = "UniKeyGame.exe";
pub const DLL: &str = "UniKeyTSF.dll";
pub const GUIDE: &str = "HuongDan.txt";
/// The license asks that everybody who receives the program can have the sources.
pub const SOURCES: &str = "MaNguon.zip";
pub const LICENSES: &str = "GiayPhep.txt";

/// Command lines of UniKeyGame: the user removes the program, and the part of the administrator.
pub const UNINSTALL: &str = "--go-bo";
pub const REMOVE_PROGRAM: &str = "--go-bo-admin";

const CLASS: GUID = GUID::from_u128(ukcore::SERVICE_CLASS);
const PROFILE: GUID = GUID::from_u128(ukcore::SERVICE_PROFILE);

/// Of the main window, which is never shown.
pub fn window_class() -> HSTRING {
    HSTRING::from(format!("{NAME} 4"))
}

/// The settings of the user, in HKEY_CURRENT_USER.
pub fn settings_key() -> String {
    format!("Software\\PkLong\\{NAME}")
}

pub fn known_folder(which: &GUID) -> Option<PathBuf> {
    // Not from the environment, which belongs to the user
    unsafe {
        let path = SHGetKnownFolderPath(which, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}

/// Files of the user: the list of games, the English words, the report about errors.
pub fn data_folder() -> Option<PathBuf> {
    known_folder(&FOLDERID_LocalAppData).map(|d| d.join(NAME))
}

pub fn exe_path() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// Is this the program that was installed, and not a copy in another folder?
pub fn is_installed_program() -> bool {
    let same = |a: PathBuf, b: PathBuf| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
    admin::Place::get().is_some_and(|p| exe_path().parent().is_some_and(|f| same(f.into(), p.folder)))
}

//------------------------------------------------------------------------------
fn read_text(root: HKEY, key: &str, name: Option<&str>) -> Option<String> {
    let (key, name) = (HSTRING::from(key), name.map(HSTRING::from));
    let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let out = Some(text.as_mut_ptr().cast());
    let r = unsafe { RegGetValueW(root, &key, name, RRF_RT_REG_SZ, None, out, Some(&mut size)) };
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    (r == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..end]))
}

fn write_text(root: HKEY, key: &str, name: Option<&str>, value: &str) -> bool {
    let (key, name, value) = (HSTRING::from(key), name.map(HSTRING::from), HSTRING::from(value));
    let name = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let size = 2 * (value.len() as u32 + 1);
    unsafe { RegSetKeyValueW(root, &key, name, REG_SZ.0, Some(value.as_ptr().cast()), size) == ERROR_SUCCESS }
}

fn delete_key(root: HKEY, key: &str) {
    let _ = unsafe { RegDeleteTreeW(root, &HSTRING::from(key)) };
}
