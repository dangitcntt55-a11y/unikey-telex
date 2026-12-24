//! Is the user typing in the address bar of the browser, or in a page?
//!
//! The address bar selects its suggestion after the caret, and the hook then needs one more
//! Backspace. In a page this would be visible.

use crate::programs::class_of;
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::PtInRect;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowRect, IsWindowVisible, CHILDID_SELF, OBJID_CARET};

pub fn is_chromium(window: HWND) -> bool {
    class_of(window).starts_with("Chrome_WidgetWin_")
}

/// None: the browser does not say.
pub fn caret_in_page(browser: HWND) -> Option<bool> {
    // The object of the caret only. Chrome then turns on its native accessibility, but not the
    // accessibility of the web pages, which would slow them down
    let mut raw = std::ptr::null_mut();
    let (mut x, mut y, mut width, mut height) = (0, 0, 0, 0);
    unsafe {
        AccessibleObjectFromWindow(browser, OBJID_CARET.0 as u32, &IAccessible::IID, &mut raw).ok()?;
        let object = (!raw.is_null()).then(|| IAccessible::from_raw(raw))?;
        object.accLocation(&mut x, &mut y, &mut width, &mut height, &VARIANT::from(CHILDID_SELF as i32)).ok()?;
        if height <= 0 {
            return None; // there is no caret
        }
        // The pages are covered by child windows of this class. The list of suggestions is one
        // of them too, but the caret is never inside it
        let caret = POINT { x, y: y + height / 2 };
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
