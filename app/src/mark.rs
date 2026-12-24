//! V or E for a moment next to the caret, when the user switches.

use crate::caret;
use crate::draw::{Canvas, Scale};
use std::cell::Cell;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("UniKeyGame Mark");
const SIZE: i32 = 30;
const GAP: i32 = 6;
/// ms
pub const TIME: u32 = 1000;

#[derive(Default)]
pub struct Mark {
    window: Cell<HWND>,
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(window, msg, w, l)
}

/// Below the caret and after it, but on the screen, and never on the caret itself.
fn place(caret: RECT, side: i32, gap: i32, screen: RECT) -> POINT {
    let x = (caret.right + gap).min(screen.right - side).max(screen.left);
    let below = caret.bottom + gap;
    let y = if below + side <= screen.bottom { below } else { caret.top - gap - side };
    POINT { x, y: y.max(screen.top) }
}

impl Mark {
    /// It never gets the focus, nor the mouse.
    fn window(&self) -> Option<HWND> {
        if self.window.get().is_invalid() {
            unsafe {
                let module = HINSTANCE(GetModuleHandleW(None).ok()?.0);
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: module,
                    lpszClassName: CLASS,
                    ..Default::default()
                });
                let kind = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
                let w = CreateWindowExW(kind, CLASS, None, WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None).ok()?;
                self.window.set(w);
            }
        }
        Some(self.window.get())
    }

    pub fn show(&self, program: HWND, vietnamese: bool) {
        let scale = Scale(unsafe { GetDpiForSystem() } as f32 / 96.0);
        let side = scale.px(SIZE);
        // Without a caret: the lower part of the window
        let near = caret::place(program).or_else(|| {
            let mut r = RECT::default();
            unsafe { GetWindowRect(program, &mut r) }.ok()?;
            let (x, y) = ((r.left + r.right - side) / 2, r.bottom - 3 * side);
            Some(RECT { left: x, top: y, right: x, bottom: y })
        });
        let (Some(near), Some(window), Some(c)) = (near, self.window(), Canvas::new(side, side)) else { return };
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        unsafe {
            if !GetMonitorInfoW(MonitorFromRect(&near, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
                return;
            }
            let at = place(near, side, scale.px(GAP), m.rcWork);
            c.mode(RECT { left: 0, top: 0, right: side, bottom: side }, vietnamese);
            c.show_as(window, at.x, at.y);
            let keep = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, keep);
        }
    }

    pub fn hide(&self) {
        if !self.window.get().is_invalid() {
            let _ = unsafe { ShowWindow(self.window.get(), SW_HIDE) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_to_the_caret_and_on_the_screen() {
        let screen = RECT { left: 0, top: 0, right: 1000, bottom: 700 };
        let caret = |x, y| RECT { left: x, top: y, right: x + 2, bottom: y + 20 };
        let at = |x, y| {
            let p = place(caret(x, y), 30, 6, screen);
            (p.x, p.y)
        };
        assert_eq!(at(100, 100), (108, 126));
        assert_eq!(at(995, 100), (970, 126), "at the right");
        assert_eq!(at(100, 670), (108, 634), "at the bottom: above the caret");
        assert_eq!(at(-50, 100), (0, 126));
        let left = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert_eq!(place(caret(-10, 5), 30, 6, left).x, -30, "a second screen at the left");
    }
}
