//! Where the user types: the control with the focus, in another program.

use crate::games;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Is it an edit control where the text service types badly? See `games::is_old_edit`. For each
/// key: nothing is sent to the program, which could be busy.
pub fn is_old_edit(control: HWND) -> bool {
    let mut class = [0u16; 64];
    unsafe {
        let n = RealGetWindowClassW(control, &mut class);
        let class = String::from_utf16_lossy(&class[..n as usize]);
        games::is_old_edit(&class, GetWindowLongPtrW(control, GWL_STYLE) as u32)
    }
}

/// Does the user type in one? `window`: the active one.
pub fn in_old_edit(window: HWND) -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        thread != 0 && GetGUIThreadInfo(thread, &mut info).is_ok() && is_old_edit(info.hwndFocus)
    }
}
