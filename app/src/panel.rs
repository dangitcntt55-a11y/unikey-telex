//! The window with the settings.

use crate::prefs::Prefs;
use std::cell::Cell;
use ukcore::hook::{Settings, SwitchKey};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{BST_CHECKED, BST_UNCHECKED};
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLOSE: usize = 2; // IDCANCEL, also the Esc key
pub const CTRL_SHIFT: usize = 101;
pub const ALT_Z: usize = 102;
pub const SPELL: usize = 103;
pub const GAME: usize = 104;
pub const GAME_LIST: usize = 105;
pub const SERVICE: usize = 106;
pub const AUTO_START: usize = 107;
pub const DEFAULTS: usize = 108;
pub const PER_PROGRAM: usize = 109;

const CLASS: PCWSTR = w!("UniKeyGame Panel");
const TITLE: PCWSTR = w!("UniKey Telex");
const WIDTH: i32 = 330;
const HEIGHT: i32 = 246;

pub struct Panel {
    window: Cell<HWND>,
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND => {
            // The main window decides what to do
            let owner = GetWindowLongPtrW(window, GWLP_USERDATA);
            if owner != 0 {
                SendMessageW(HWND(owner as *mut _), WM_COMMAND, Some(w), Some(l));
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = ShowWindow(window, SW_HIDE);
            LRESULT(0)
        }
        WM_CTLCOLORSTATIC => {
            SetBkMode(HDC(w.0 as *mut _), TRANSPARENT);
            LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
        }
        _ => DefWindowProcW(window, msg, w, l),
    }
}

impl Panel {
    pub const fn new() -> Panel {
        Panel { window: Cell::new(HWND(std::ptr::null_mut())) }
    }

    pub fn window(&self) -> HWND {
        self.window.get()
    }

    fn create(&self, owner: HWND) -> windows::core::Result<()> {
        unsafe {
            let module = HINSTANCE(GetModuleHandleW(None)?.0);
            let icon = LoadIconW(Some(module), PCWSTR(1 as *const u16)).unwrap_or_default();
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                hIcon: icon,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: GetSysColorBrush(COLOR_WINDOW),
                lpszClassName: CLASS,
                ..Default::default()
            });
            let dpi = GetDpiForSystem() as i32;
            let px = |v: i32| (v * dpi + 48) / 96;
            let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let mut r = RECT { left: 0, top: 0, right: px(WIDTH), bottom: px(HEIGHT) };
            AdjustWindowRect(&mut r, style, false)?;
            let (width, height) = (r.right - r.left, r.bottom - r.top);
            let x = (GetSystemMetrics(SM_CXSCREEN) - width) / 2;
            let y = (GetSystemMetrics(SM_CYSCREEN) - height) / 2;
            let window =
                CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, TITLE, style, x, y, width, height, None, None, Some(module), None)?;
            SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize);
            let mut metrics = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let out = Some((&mut metrics as *mut NONCLIENTMETRICSW).cast());
            let _ = SystemParametersInfoW(SPI_GETNONCLIENTMETRICS, metrics.cbSize, out, Default::default());
            let font = CreateFontIndirectW(&metrics.lfMessageFont);

            let add = |class: PCWSTR, text: &str, style: i32, id: usize, [x, y, w, h]: [i32; 4]| {
                let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
                let (menu, text) = (Some(HMENU(id as *mut _)), HSTRING::from(text));
                let c = CreateWindowExW(
                    Default::default(), class, &text, style, px(x), px(y), px(w), px(h), Some(window), menu, Some(module), None,
                );
                if let Ok(c) = c {
                    SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
                }
            };
            let tab = WS_TABSTOP.0 as i32;
            let (radio, check) = (BS_AUTORADIOBUTTON, BS_AUTOCHECKBOX | tab);
            let group = WS_GROUP.0 as i32;
            let button = w!("BUTTON");
            add(w!("STATIC"), "Phím chuyển Việt – Anh:", 0, 0, [16, 16, 150, 20]);
            add(button, "Ctrl+Shift", radio | tab | group, CTRL_SHIFT, [166, 14, 85, 20]);
            add(button, "Alt+Z", radio, ALT_Z, [254, 14, 64, 20]);
            add(button, "Kiểm tra chính tả", check | group, SPELL, [16, 46, 290, 20]);
            add(button, "Chế độ game", check, GAME, [16, 74, 180, 20]);
            add(button, "Danh sách...", tab, GAME_LIST, [222, 71, 92, 26]);
            add(button, "Dùng TSF chống double chữ (trừ game)", check, SERVICE, [16, 102, 298, 20]);
            add(button, "Nhớ chế độ Việt – Anh theo từng chương trình", check, PER_PROGRAM, [16, 130, 298, 20]);
            add(button, "Chạy cùng Windows", check, AUTO_START, [16, 158, 298, 20]);
            add(button, "Mặc định", tab, DEFAULTS, [122, 202, 92, 28]);
            add(button, "Đóng", tab | BS_DEFPUSHBUTTON, CLOSE, [222, 202, 92, 28]);
            self.window.set(window);
        }
        Ok(())
    }

    pub fn show(&self, owner: HWND, p: &Prefs, auto_start: bool) {
        if self.window().is_invalid() && self.create(owner).is_err() {
            return;
        }
        self.set(p, auto_start);
        show_in_front(self.window());
    }

    fn check(&self, id: usize, on: bool) {
        let state = if on { BST_CHECKED } else { BST_UNCHECKED };
        unsafe {
            if let Ok(c) = GetDlgItem(Some(self.window()), id as i32) {
                SendMessageW(c, BM_SETCHECK, Some(WPARAM(state.0 as usize)), None);
            }
        }
    }

    fn checked(&self, id: usize) -> bool {
        unsafe {
            GetDlgItem(Some(self.window()), id as i32)
                .is_ok_and(|c| SendMessageW(c, BM_GETCHECK, None, None).0 == BST_CHECKED.0 as isize)
        }
    }

    pub fn set(&self, p: &Prefs, auto_start: bool) {
        if self.window().is_invalid() {
            return;
        }
        let alt_z = p.hook.switch_key == SwitchKey::AltZ;
        self.check(CTRL_SHIFT, !alt_z);
        self.check(ALT_Z, alt_z);
        self.check(SPELL, p.hook.spell_check);
        self.check(GAME, p.hook.game_mode);
        self.check(SERVICE, p.service);
        self.check(PER_PROGRAM, p.per_program);
        self.check(AUTO_START, auto_start);
    }

    /// What the user has chosen, and whether the program starts with Windows.
    pub fn get(&self, vietnamese: bool) -> (Prefs, bool) {
        let hook = Settings {
            vietnamese,
            spell_check: self.checked(SPELL),
            game_mode: self.checked(GAME),
            switch_key: if self.checked(ALT_Z) { SwitchKey::AltZ } else { SwitchKey::CtrlShift },
        };
        (Prefs { hook, service: self.checked(SERVICE), per_program: self.checked(PER_PROGRAM) }, self.checked(AUTO_START))
    }
}

/// The shortcut was pressed in another program: Windows only lets the active thread change the
/// foreground window.
fn show_in_front(window: HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    unsafe {
        let active = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let me = GetCurrentThreadId();
        let attached = active != 0 && active != me && AttachThreadInput(me, active, true).as_bool();
        let _ = ShowWindow(window, SW_SHOWNORMAL);
        let _ = BringWindowToTop(window);
        let _ = SetForegroundWindow(window);
        if attached {
            let _ = AttachThreadInput(me, active, false);
        }
    }
}
