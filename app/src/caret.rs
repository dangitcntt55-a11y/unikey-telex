//! Where is the caret of another program?
//!
//! For browsers: in the address bar, or in a page? The address bar selects its suggestion after the caret, and the hook then needs one more
//! Backspace. In a page this would be visible.

use crate::programs::class_of;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, PtInRect};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::HiDpi::{
    GetWindowDpiAwarenessContext, LogicalToPhysicalPointForPerMonitorDPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetGUIThreadInfo, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, CHILDID_SELF, GUITHREADINFO,
    OBJID_CARET,
};

pub fn is_chromium(window: HWND) -> bool {
    class_of(window).starts_with("Chrome_WidgetWin_")
}

/// None: the browser does not say, or there is no caret.
fn caret_of_chromium(browser: HWND) -> Option<RECT> {
    // The object of the caret only. Chrome then turns on its native accessibility, but not the
    // accessibility of the web pages, which would slow them down
    let mut raw = std::ptr::null_mut();
    let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
    unsafe {
        AccessibleObjectFromWindow(browser, OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw).ok()?;
        let object = (!raw.is_null()).then(|| IAccessible::from_raw(raw))?;
        object.accLocation(&mut x, &mut y, &mut width, &mut height, &VARIANT::from(CHILDID_SELF as i32)).ok()?;
    }
    (height > 0).then_some(RECT { left: x, top: y, right: x + width, bottom: y + height })
}

/// Windows gives the caret in the units of its program, which may not know the size of the letters
/// of the screen: Windows then stretches its windows.
fn to_screen(window: HWND, mut at: POINT) -> Option<POINT> {
    unsafe {
        let mine = SetThreadDpiAwarenessContext(GetWindowDpiAwarenessContext(window));
        let ok = ClientToScreen(window, &mut at).as_bool();
        if !mine.0.is_null() {
            SetThreadDpiAwarenessContext(mine);
        }
        let _ = LogicalToPhysicalPointForPerMonitorDPI(Some(window), &mut at);
        ok.then_some(at)
    }
}

/// On the screen. None: the program does not say.
pub fn place(window: HWND) -> Option<RECT> {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe {
        let thread = GetWindowThreadProcessId(window, None);
        if thread != 0 && GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndCaret.is_invalid() {
            let r = info.rcCaret;
            let point = |x, y| to_screen(info.hwndCaret, POINT { x, y });
            if let (true, Some(a), Some(b)) = (r.bottom > r.top, point(r.left, r.top), point(r.right, r.bottom)) {
                return Some(RECT { left: a.x, top: a.y, right: b.x, bottom: b.y });
            }
        }
    }
    is_chromium(window).then(|| caret_of_chromium(window)).flatten()
}

/// None: the browser does not say.
pub fn caret_in_page(browser: HWND) -> Option<bool> {
    let caret = caret_of_chromium(browser)?;
    unsafe {
        // The pages are covered by child windows of this class. The list of suggestions is one
        // of them too, but the caret is never inside it
        let caret = POINT { x: caret.left, y: (caret.top + caret.bottom) / 2 };
        let (mut pages, mut page) = (false, None);
        while let Ok(p) = FindWindowExW(Some(browser), page, w!("Chrome_RenderWidgetHostHWND"), PCWSTR::null()) {
            page = Some(p);
            let mut r = RECT::default();
            if !IsWindowVisible(p).as_bool() || GetWindowRect(p, &mut r).is_err() {
                continue;
            }
            pages = true;
            if PtInRect(&r, caret).as_bool() {
                return Some(true);
            }
        }
        pages.then_some(false)
    }
}
