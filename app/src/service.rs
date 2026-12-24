//! Installs the text service (UniKeyTSF.dll), selects it and leaves it.
//!
//! It is selected for the whole session, because Windows cannot do it for one program. So it is
//! selected while a program that uses it is active, and never while a game runs: Windows would
//! try to load the DLL there too.

use crate::prefs::{exe_path, NAME};
use crate::programs::wide;
use std::path::{Path, PathBuf};
use windows::core::{s, w, Result, BOOL, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LoadLibraryW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::TextServices::*;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

const CLASS: GUID = GUID::from_u128(ukcore::SERVICE_CLASS);
const PROFILE: GUID = GUID::from_u128(ukcore::SERVICE_PROFILE);
const OLD_CLASS: GUID = GUID::from_u128(ukcore::OLD_SERVICE_CLASS);
const OLD_PROFILE: GUID = GUID::from_u128(ukcore::OLD_SERVICE_PROFILE);
const DLL: &str = "UniKeyTSF.dll";
/// The layout must give plain letters.
const ENGLISH: u16 = 0x0409;

/// Command lines of the part that needs an administrator.
pub const INSTALL: &str = "--cai-tsf";
pub const REMOVE: &str = "--go-tsf";

//------------------------------------------------------------------------------
pub struct Switcher {
    _thread: Option<ITfThreadMgr>,
    profiles: Option<ITfInputProcessorProfileMgr>,
}

impl Switcher {
    pub fn new() -> Switcher {
        unsafe {
            // Without a thread manager, GetActiveProfile does not follow what the user selects
            let thread: Option<ITfThreadMgr> = CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER).ok();
            if let Some(t) = &thread {
                let _ = t.Activate();
            }
            let profiles = CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).ok();
            Switcher { _thread: thread, profiles }
        }
    }

    fn active(&self) -> Option<TF_INPUTPROCESSORPROFILE> {
        let mut p = TF_INPUTPROCESSORPROFILE::default();
        unsafe { self.profiles.as_ref()?.GetActiveProfile(&GUID_TFCAT_TIP_KEYBOARD, &mut p).ok()? };
        Some(p)
    }

    pub fn is_on(&self) -> bool {
        self.active().is_some_and(|p| p.clsid == CLASS)
    }

    /// Only from the English keyboard: another one was selected by the user. Returns false if
    /// the service is not selected now.
    pub fn on(&self) -> bool {
        let (Some(p), Some(profiles)) = (self.active(), &self.profiles) else { return false };
        if p.clsid == CLASS || TEST {
            return true;
        }
        p.dwProfileType == TF_PROFILETYPE_KEYBOARDLAYOUT
            && p.langid == ENGLISH
            && unsafe {
                profiles.ActivateProfile(
                    TF_PROFILETYPE_INPUTPROCESSOR, ENGLISH, &CLASS, &PROFILE, HKL::default(), TF_IPPMF_FORSESSION,
                )
            }
            .is_ok()
    }

    pub fn off(&self) {
        let (Some(p), Some(profiles)) = (self.active(), &self.profiles) else { return };
        if p.clsid == CLASS {
            let kind = TF_PROFILETYPE_INPUTPROCESSOR;
            let _ = unsafe {
                profiles.DeactivateProfile(kind, p.langid, &CLASS, &PROFILE, HKL::default(), TF_IPPMF_FORSESSION)
            };
        }
    }
}

//------------------------------------------------------------------------------
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Missing,
    /// Not the same as the file next to this program
    Different,
    Ready,
}

/// A build for tests must not find or select the service of the user. It believes the registry
/// key of its own settings.
const TEST: bool = option_env!("UNIKEY_NAME").is_some();

fn registered_dll() -> Option<PathBuf> {
    let (root, key) = if TEST {
        (HKEY_CURRENT_USER, format!("Software\\PkLong\\{NAME}\\Dll"))
    } else {
        (HKEY_LOCAL_MACHINE, format!("Software\\Classes\\CLSID\\{{{CLASS:?}}}\\InprocServer32"))
    };
    let key = HSTRING::from(key);
    let mut path = [0u16; 1024];
    let mut size = size_of_val(&path) as u32;
    let out = Some(path.as_mut_ptr().cast());
    let r = unsafe { RegGetValueW(root, &key, PCWSTR::null(), RRF_RT_REG_SZ, None, out, Some(&mut size)) };
    (r == ERROR_SUCCESS).then(|| PathBuf::from(wide(&path)))
}

/// Quick: asked again and again.
pub fn is_installed() -> bool {
    registered_dll().is_some_and(|p| p.exists())
}

pub fn new_dll() -> PathBuf {
    exe_path().with_file_name(DLL)
}

pub fn state() -> State {
    let Some(installed) = registered_dll().and_then(|p| std::fs::read(p).ok()) else { return State::Missing };
    match std::fs::read(new_dll()) {
        Ok(new) if new != installed => State::Different,
        _ => State::Ready,
    }
}

//------------------------------------------------------------------------------
// The part of the administrator

fn folder() -> Option<PathBuf> {
    // Not from the environment, which belongs to the user
    let path = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()? };
    let folder = unsafe { path.to_string().ok().map(|p| Path::new(&p).join("UniKey Telex")) };
    unsafe { CoTaskMemFree(Some(path.0.cast())) };
    folder
}

/// Calls a function of the DLL without arguments.
fn call(dll: &Path, function: windows::core::PCSTR) -> Result<()> {
    unsafe {
        let module = LoadLibraryW(&HSTRING::from(dll))?;
        let f = GetProcAddress(module, function).ok_or(E_FAIL)?;
        let f: extern "system" fn() -> windows::core::HRESULT = std::mem::transmute(f);
        let r = f().ok();
        let _ = FreeLibrary(module);
        r
    }
}

/// The programs still use the old file: it can be renamed, but not deleted.
fn move_away(folder: &Path) -> std::io::Result<()> {
    if !folder.exists() {
        return Ok(());
    }
    let dll = folder.join(DLL);
    if dll.exists() {
        let now = std::time::SystemTime::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos());
        std::fs::rename(&dll, folder.join(format!("cu-{now}.tmp")))?;
    }
    for f in std::fs::read_dir(folder)?.flatten() {
        let name = f.file_name().to_string_lossy().to_lowercase();
        if name.starts_with("cu-") && name.ends_with(".tmp") {
            let _ = std::fs::remove_file(f.path());
        }
    }
    Ok(())
}

pub fn install_as_admin() -> bool {
    let work = || -> Option<()> {
        let folder = folder()?;
        std::fs::create_dir_all(&folder).ok()?;
        move_away(&folder).ok()?;
        let dll = folder.join(DLL);
        std::fs::copy(new_dll(), &dll).ok()?;
        call(&dll, s!("DllRegisterServer")).ok()?;
        // The folder of the first versions. The program that removed the one in C++ also removed
        // this one when both were there
        let old = folder.with_file_name("UniKeyTSF");
        let _ = move_away(&old);
        let _ = std::fs::remove_dir(&old); // only if it is empty
        Some(())
    };
    work().is_some()
}

pub fn remove_as_admin() -> bool {
    let work = || -> Option<()> {
        let folder = folder()?;
        let dll = folder.join(DLL);
        if dll.exists() {
            call(&dll, s!("DllUnregisterServer")).ok()?;
            move_away(&folder).ok()?;
        }
        let _ = std::fs::remove_dir(&folder); // only if it is empty
        Some(())
    };
    work().is_some()
}

//------------------------------------------------------------------------------
// The part of the user

/// The languages of the user where the service is added to the list of keyboards.
fn languages() -> Vec<String> {
    let mut mine = Vec::new();
    for i in 1..50 {
        let name = HSTRING::from(i.to_string());
        let mut buf = [0u16; 16];
        let mut size = size_of_val(&buf) as u32;
        let (key, out) = (w!("Keyboard Layout\\Preload"), Some(buf.as_mut_ptr().cast()));
        let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, &name, RRF_RT_REG_SZ, None, out, Some(&mut size)) };
        if r != ERROR_SUCCESS {
            break;
        }
        mine.push(wide(&buf).to_uppercase());
    }
    let both = ["0409", "042A"].into_iter().filter(|l| mine.iter().any(|m| m.ends_with(l)));
    let found: Vec<String> = both.map(String::from).collect();
    if found.is_empty() { vec!["0409".into()] } else { found }
}

fn in_keyboard_list(class: &GUID, profile: &GUID, add: bool) -> bool {
    type InstallLayoutOrTip = extern "system" fn(PCWSTR, u32) -> BOOL;
    const UNINSTALL: u32 = 1;
    let f = unsafe {
        LoadLibraryExW(w!("input.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
            .ok()
            .and_then(|m| GetProcAddress(m, s!("InstallLayoutOrTip")))
            .map(|f| std::mem::transmute::<_, InstallLayoutOrTip>(f))
    };
    let Some(f) = f else { return false };
    let mut ok = true;
    for l in languages() {
        let text = HSTRING::from(format!("{l}:{{{class:?}}}{{{profile:?}}}"));
        ok &= f(PCWSTR(text.as_ptr()), if add { 0 } else { UNINSTALL }).as_bool();
    }
    ok
}

/// Starts this program again as administrator, and waits until it has finished.
fn as_admin(what: &str) -> bool {
    let (exe, what) = (HSTRING::from(exe_path().as_path()), HSTRING::from(what));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(what.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
            return false; // refused by the user
        }
        let process = windows::core::Owned::new(info.hProcess);
        WaitForSingleObject(*process, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(*process, &mut code).is_ok() && code == 0
    }
}

/// To be called in a thread of its own.
pub fn install() -> bool {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if !as_admin(INSTALL) {
        return false;
    }
    in_keyboard_list(&OLD_CLASS, &OLD_PROFILE, false);
    in_keyboard_list(&CLASS, &PROFILE, true)
}

pub fn remove() -> bool {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    in_keyboard_list(&CLASS, &PROFILE, false);
    let ok = as_admin(REMOVE);
    if !ok {
        in_keyboard_list(&CLASS, &PROFILE, true);
    }
    ok
}
