//! The part of the user: the list of keyboards, the start with Windows, the settings.

use crate::admin::Place;
use crate::*;
use std::path::Path;
use windows::core::{s, w, Owned, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const OLD_CLASS: GUID = GUID::from_u128(ukcore::OLD_SERVICE_CLASS);
const OLD_PROFILE: GUID = GUID::from_u128(ukcore::OLD_SERVICE_PROFILE);
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// The languages of the user where the service is added to the list of keyboards.
fn languages() -> Vec<String> {
    let mine = (1..50).map_while(|i| read_text(HKEY_CURRENT_USER, "Keyboard Layout\\Preload", Some(&i.to_string())));
    let mine: Vec<String> = mine.map(|l| l.to_uppercase()).collect();
    let both = ["0409", "042A"].into_iter().filter(|l| mine.iter().any(|m| m.ends_with(l)));
    let found: Vec<String> = both.map(String::from).collect();
    if found.is_empty() { vec!["0409".into()] } else { found }
}

fn in_keyboard_list(class: &GUID, profile: &GUID, add: bool) -> bool {
    type InstallLayoutOrTip = extern "system" fn(PCWSTR, u32) -> BOOL;
    const UNINSTALL: u32 = 1;
    if TEST {
        return true;
    }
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

pub fn add_keyboard() -> bool {
    in_keyboard_list(&OLD_CLASS, &OLD_PROFILE, false);
    in_keyboard_list(&CLASS, &PROFILE, true)
}

pub fn remove_keyboard() {
    in_keyboard_list(&CLASS, &PROFILE, false);
}

/// Starts this program again as administrator, and waits until it has finished.
pub fn as_admin(what: &str) -> bool {
    let (exe, what) = (HSTRING::from(exe_path().as_path()), HSTRING::from(what));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: if TEST { w!("open") } else { w!("runas") },
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(what.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if ShellExecuteExW(&mut info).is_err() || info.hProcess.is_invalid() {
            return false; // refused by the user
        }
        let process = Owned::new(info.hProcess);
        WaitForSingleObject(*process, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(*process, &mut code).is_ok() && code == 0
    }
}

//------------------------------------------------------------------------------
/// The program that starts with Windows.
pub fn auto_start() -> Option<String> {
    read_text(HKEY_CURRENT_USER, RUN, Some(NAME))
}

pub fn set_auto_start(exe: Option<&Path>) {
    match exe {
        // quoted: otherwise Windows may start C:\Program.exe instead of C:\Program Files\...
        Some(exe) => drop(write_text(HKEY_CURRENT_USER, RUN, Some(NAME), &format!("\"{}\"", exe.display()))),
        None => {
            let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &HSTRING::from(NAME)) };
        }
    }
}

/// Ends the program that is running. False if it does not end, for example because it has the
/// rights of an administrator.
pub fn stop_running() -> bool {
    unsafe {
        let Ok(window) = FindWindowW(&window_class(), None) else { return true };
        let mut pid = 0;
        GetWindowThreadProcessId(window, Some(&mut pid));
        let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).map(|p| Owned::new(p));
        let _ = PostMessageW(Some(HWND(window.0)), WM_CLOSE, WPARAM(0), LPARAM(0));
        match process {
            Ok(p) => WaitForSingleObject(*p, 8000) == windows::Win32::Foundation::WAIT_OBJECT_0,
            Err(_) => false,
        }
    }
}

/// The settings, the words and the report.
fn forget() {
    delete_key(HKEY_CURRENT_USER, &settings_key());
    if let Some(folder) = data_folder() {
        for name in ["ukgame.txt", "tu-tieng-anh.txt", "loi-go.txt"] {
            let _ = std::fs::remove_file(folder.join(name));
        }
        let _ = std::fs::remove_dir(folder); // only if it is empty
    }
}

/// The user has chosen "Uninstall" in the settings of Windows.
pub fn uninstall() -> bool {
    let Some(place) = Place::get() else { return false };
    let text = "Máy sẽ không còn bộ gõ này. Chương trình, phần TSF và biểu tượng trong menu Start đều được gỡ.\n\nWindows sẽ hỏi quyền Administrator.";
    let question = "Xoá cả cài đặt, danh sách game và các từ tiếng Anh đã nhớ";
    let Some(everything) = dialog::ask("Gỡ UniKey Telex khỏi máy?", text, "Gỡ", question, false) else { return false };
    if !stop_running() {
        dialog::message("UniKey đang chạy và không thoát được. Hãy thoát nó ở góc màn hình rồi gỡ lại.", MB_ICONWARNING);
        return false;
    }
    remove_keyboard();
    if !as_admin(REMOVE_PROGRAM) {
        add_keyboard();
        dialog::message("Chưa gỡ được UniKey. Không có gì bị thay đổi.", MB_ICONWARNING);
        return false;
    }
    // Another copy, in another folder, may start with Windows
    let exe = place.exe().display().to_string().to_lowercase();
    if auto_start().is_some_and(|a| a.to_lowercase().contains(&exe)) {
        set_auto_start(None);
    }
    if everything {
        forget();
    }
    let text = "Đã gỡ UniKey.\n\nVài file còn được các chương trình đang mở dùng sẽ tự bị xoá khi khởi động lại máy.";
    dialog::message(text, MB_ICONINFORMATION);
    true
}
