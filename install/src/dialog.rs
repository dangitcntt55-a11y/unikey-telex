//! One question with one checkbox.

use crate::{HSTRING, PCWSTR, TITLE};
use windows::core::{s, w, BOOL, HRESULT};
use windows::Win32::Foundation::{HINSTANCE, S_OK};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn message(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(TITLE), style | MB_SETFOREGROUND) }
}

/// Returns the state of the checkbox, or None if the user does not want it.
pub fn ask(title: &str, text: &str, button: &str, checkbox: &str, checked: bool) -> Option<bool> {
    type TaskDialog =
        unsafe extern "system" fn(*const TASKDIALOGCONFIG, *mut i32, *mut i32, *mut BOOL) -> HRESULT;
    let [name, title, text, button, checkbox] = [TITLE, title, text, button, checkbox].map(HSTRING::from);
    let p = |s: &HSTRING| PCWSTR(s.as_ptr());
    let buttons = [TASKDIALOG_BUTTON { nButtonID: IDOK.0, pszButtonText: p(&button) }];
    let (mut chosen, mut on) = (0, BOOL::from(checked));
    unsafe {
        // Only the version of the manifest has it, and the tests have no manifest
        let f = LoadLibraryW(w!("comctl32.dll")).ok().and_then(|m| GetProcAddress(m, s!("TaskDialogIndirect")))?;
        let f: TaskDialog = std::mem::transmute(f);
        let config = TASKDIALOGCONFIG {
            cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
            hInstance: HINSTANCE(GetModuleHandleW(None).ok()?.0),
            dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | if checked { TDF_VERIFICATION_FLAG_CHECKED } else { Default::default() },
            dwCommonButtons: TDCBF_CANCEL_BUTTON,
            pszWindowTitle: p(&name),
            Anonymous1: TASKDIALOGCONFIG_0 { pszMainIcon: PCWSTR(1 as *const u16) },
            pszMainInstruction: p(&title),
            pszContent: p(&text),
            cButtons: 1,
            pButtons: buttons.as_ptr(),
            nDefaultButton: IDOK.0,
            pszVerificationText: p(&checkbox),
            ..Default::default()
        };
        let r = f(&config, &mut chosen, std::ptr::null_mut(), &mut on);
        (r == S_OK && chosen == IDOK.0).then(|| on.as_bool())
    }
}
