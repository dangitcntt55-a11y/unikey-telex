//! The window with the settings and the shortcuts.
//!
//! Everything in it is a control of Windows with its name, so the keyboard and the screen readers
//! work as usual. Only the drawing is ours.

use crate::draw::{self, Canvas, Palette, Scale};
use crate::prefs::Prefs;
use crate::status::{Kind, Status};
use crate::{MENU_HELP, MENU_INSTALL, MENU_SWITCH, MENU_WORDS};
use std::cell::{Cell, RefCell};
use ukcore::hook::{Settings, SwitchKey};
use windows::core::{w, BOOL, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows::Win32::System::SystemServices::{SS_NOPREFIX, SS_OWNERDRAW};
use windows::Win32::UI::Controls::RichEdit::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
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
pub const SHOW_MODE: usize = 110;
const TRY: usize = 111;
const STATUS: usize = 112;
const TELEX: usize = 113;
const TITLES: usize = 114;
/// The first of the rows with the shortcuts
const SHORTCUT: usize = 120;

const CLASS: PCWSTR = w!("UniKeyGame Panel");
const TITLE: PCWSTR = w!("UniKey Telex");

// The drawing, in units of 1/96 inch: a list of settings, a list of shortcuts, a box to try
const WIDTH: i32 = 720;
const HEIGHT: i32 = 609;
const CARD_STATUS: [i32; 4] = [16, 12, 688, 88];
const CARD_SETTINGS: [i32; 4] = [16, 112, 336, 343];
const CARD_SHORTCUTS: [i32; 4] = [364, 112, 340, 343];
const CARD_TRY: [i32; 4] = [16, 467, 688, 88];
const BOX_TRY: [i32; 4] = [30, 504, 228, 34];
const PLACE_STATUS: [i32; 4] = [30, 14, 456, 84];
const PLACE_TELEX: [i32; 4] = [276, 479, 416, 64];
const TITLE_LINE: i32 = 29;
const MARKS_GAP: i32 = 12;
const ROW: i32 = 43;
const FIRST_ROW: i32 = 146;

const SETTINGS: [(usize, &str, &str); 6] = [
    (SERVICE, "Dùng TSF chống double chữ", "Tự tắt khi có game đang chạy"),
    (SPELL, "Kiểm tra chính tả", "Trả lại từ tiếng Anh: window, password"),
    (PER_PROGRAM, "Nhớ chế độ từng chương trình", "Ví dụ: VS Code tiếng Anh, Zalo tiếng Việt"),
    (SHOW_MODE, "Báo V / E khi chuyển", "Hiện cạnh con trỏ gõ trong 1 giây"),
    (GAME, "Chế độ game", "Chỉ gõ dấu trong khung chat của game"),
    (AUTO_START, "Chạy cùng Windows", "Khỏi phải mở lại sau khi bật máy"),
];

/// "Phím dấu": the keys of the marks. The first row follows the setting.
const SHORTCUTS: [(&str, &str, &[&str]); 7] = [
    ("Chuyển Việt – Anh", "Hoặc bấm biểu tượng ở góc màn hình", &[]),
    ("Thêm dấu cho chữ vừa gõ", "tieengs vieetj → tiếng việt", &["Ctrl", "Shift", "F6"]),
    ("Sửa dấu từ đã gõ xong", "Con trỏ ở cuối từ: tiêng, s → tiếng", &["s f r x j"]),
    ("Mở bảng này", "Hoặc bấm đúp vào biểu tượng", &["Ctrl", "Shift", "F5"]),
    ("Bật / tắt gõ dấu để chat", "Trong game, khi không tự bật", &["Ctrl", "Shift", "F7"]),
    ("Đánh dấu là game", "Bấm lần nữa để bỏ đánh dấu", &["Ctrl", "Shift", "F8"]),
    ("Ghi lại lỗi gõ", "Bấm ngay khi vừa bị double chữ", &["Ctrl", "Shift", "F9"]),
];

const TELEX_MARKS: [(&str, &str); 6] =
    [("s", "sắc"), ("f", "huyền"), ("r", "hỏi"), ("x", "ngã"), ("j", "nặng"), ("z", "xoá dấu")];
const TELEX_LETTERS: [(&str, &str); 7] =
    [("aa", "â"), ("ee", "ê"), ("oo", "ô"), ("aw", "ă"), ("ow", "ơ"), ("uw", "ư"), ("dd", "đ")];

fn keys_of(row: usize, alt_z: bool) -> &'static [&'static str] {
    match row {
        0 if alt_z => &["Alt", "Z"],
        0 => &["Ctrl", "Shift"],
        _ => SHORTCUTS[row].2,
    }
}

//------------------------------------------------------------------------------
#[derive(Clone, Copy)]
struct Fonts {
    title: HFONT,
    heading: HFONT,
    normal: HFONT,
    small: HFONT,
}

/// What the drawing needs. Copied, so that nothing stays borrowed while Windows is called.
#[derive(Clone, Copy)]
struct Look {
    palette: Palette,
    scale: Scale,
    fonts: Fonts,
    card: HBRUSH,
}

impl Look {
    fn rect(&self, [x, y, w, h]: [i32; 4]) -> RECT {
        let s = self.scale;
        RECT { left: s.px(x), top: s.px(y), right: s.px(x + w), bottom: s.px(y + h) }
    }

    /// Returns the place before it.
    fn keycap(&self, c: &Canvas, right: i32, middle: i32, text: &str) -> i32 {
        let (s, p) = (self.scale, &self.palette);
        let width = (draw::text_width(c.dc, self.fonts.small, text) + s.px(12)).max(s.px(22));
        let r = RECT { left: right - width, top: middle - s.px(11), right, bottom: middle + s.px(11) };
        // The lower edge is thicker, like a key
        c.round(r, s.px(4), Some(p.control_border), None);
        let line = s.px(1).max(1);
        let face = RECT { left: r.left + line, top: r.top + line, right: r.right - line, bottom: r.bottom - 2 * line };
        c.round(face, s.px(3), Some(p.control), None);
        c.text(self.fonts.small, text, face, p.text, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
        r.left
    }

    /// Two lines at the left of a row.
    fn two_lines(&self, c: &Canvas, r: RECT, name: &str, more: &str) {
        let s = self.scale;
        let line = |top, bottom| RECT { top: r.top + s.px(top), bottom: r.top + s.px(bottom), ..r };
        c.text(self.fonts.normal, name, line(3, 22), self.palette.text, DT_SINGLELINE | DT_VCENTER);
        c.text(self.fonts.small, more, line(22, 39), self.palette.weak, DT_SINGLELINE | DT_VCENTER);
    }

    fn focus(&self, c: &Canvas, r: RECT) {
        c.round(r, self.scale.px(5), None, Some((self.palette.text, 1.5 * self.scale.0)));
    }
}

/// The buttons, as Windows sees them.
#[derive(Clone, Copy)]
struct ButtonState {
    on: bool,
    hot: bool,
    pressed: bool,
    focus: bool,
}

fn draw_setting(l: &Look, c: &Canvas, r: RECT, i: usize, b: ButtonState) {
    let (s, p) = (l.scale, &l.palette);
    if b.hot {
        c.round(r, s.px(5), Some(p.hot), None);
    }
    let inner = RECT { left: s.px(8), right: r.right - s.px(56), ..r };
    l.two_lines(c, inner, SETTINGS[i].1, SETTINGS[i].2);
    let middle = r.bottom / 2;
    let track = RECT { left: r.right - s.px(48), top: middle - s.px(10), right: r.right - s.px(8), bottom: middle + s.px(10) };
    let (fill, knob) = if b.on { (p.accent, p.on_accent) } else { (p.control, p.weak) };
    c.round(track, s.px(10), Some(fill), (!b.on).then_some((p.weak, s.0)));
    let size = s.px(if b.pressed { 14 } else { 12 });
    let center = if b.on { track.right - s.px(10) } else { track.left + s.px(10) };
    let knob_at = RECT { left: center - size / 2, top: middle - size / 2, right: center - size / 2 + size, bottom: middle - size / 2 + size };
    c.round(knob_at, size / 2, Some(knob), None);
    if b.focus {
        l.focus(c, r);
    }
}

fn draw_button(l: &Look, c: &Canvas, r: RECT, text: &str, b: ButtonState) {
    let (s, p) = (l.scale, &l.palette);
    let fill = match b {
        ButtonState { on: true, .. } => p.accent,
        ButtonState { pressed: true, .. } => p.window,
        ButtonState { hot: true, .. } => p.hot,
        _ => p.control,
    };
    c.round(r, s.px(5), Some(fill), (!b.on).then_some((p.control_border, s.0)));
    let color = if b.on { p.on_accent } else { p.text };
    c.text(l.fonts.normal, text, r, color, DT_SINGLELINE | DT_CENTER | DT_VCENTER);
    if b.focus {
        let gap = s.px(if b.on { 3 } else { 0 });
        let inner = RECT { left: r.left + gap, top: r.top + gap, right: r.right - gap, bottom: r.bottom - gap };
        c.round(inner, s.px(4), None, Some((color, 1.5 * s.0)));
    }
}

fn draw_shortcut(l: &Look, c: &Canvas, r: RECT, row: usize, alt_z: bool) {
    let s = l.scale;
    let mut right = r.right;
    for (i, key) in keys_of(row, alt_z).iter().rev().enumerate() {
        right = l.keycap(c, right - if i > 0 { s.px(4) } else { 0 }, r.bottom / 2, key);
    }
    let text = RECT { right: right - s.px(6), ..r };
    l.two_lines(c, text, SHORTCUTS[row].0, SHORTCUTS[row].1);
}

fn draw_status(l: &Look, c: &Canvas, r: RECT, vietnamese: bool, status: &Status) {
    let (s, p) = (l.scale, &l.palette);
    let (side, middle) = (s.px(52), r.bottom / 2);
    c.mode(RECT { left: 0, top: middle - side / 2, right: side, bottom: middle - side / 2 + side }, vietnamese);
    let left = side + s.px(16);
    let title = RECT { left, top: 0, right: r.right, bottom: s.px(TITLE_LINE) };
    c.text(l.fonts.title, mode_text(vietnamese), title, p.text, DT_SINGLELINE | DT_VCENTER);
    let text = RECT { left, top: s.px(TITLE_LINE + 3), right: r.right, bottom: r.bottom };
    let color = match status.kind {
        Kind::Good => p.good,
        Kind::Info => p.weak,
        Kind::Problem => p.problem,
    };
    c.text(l.fonts.small, &status.text, text, color, DT_WORDBREAK | DT_EDITCONTROL);
}

fn draw_telex(l: &Look, c: &Canvas, r: RECT) {
    let s = l.scale;
    let row = |middle: i32, gap: i32, list: &[(&str, &str)]| {
        let mut x = 0;
        for (key, text) in list {
            let width = (draw::text_width(c.dc, l.fonts.small, key) + s.px(12)).max(s.px(22));
            l.keycap(c, x + width, middle, key);
            let left = x + width + s.px(5);
            let end = left + draw::text_width(c.dc, l.fonts.normal, text);
            let place = RECT { left, top: middle - s.px(12), right: end + 1, bottom: middle + s.px(12) };
            c.text(l.fonts.normal, text, place, l.palette.text, DT_SINGLELINE | DT_VCENTER);
            x = end + s.px(gap);
        }
    };
    row(s.px(14), MARKS_GAP, &TELEX_MARKS);
    row(r.bottom - s.px(14), MARKS_GAP, &TELEX_LETTERS);
}

pub fn mode_text(vietnamese: bool) -> &'static str {
    if vietnamese { "Đang gõ tiếng Việt" } else { "Đang gõ tiếng Anh" }
}

fn switch_text(vietnamese: bool) -> &'static str {
    if vietnamese { "Chuyển sang tiếng Anh" } else { "Chuyển sang tiếng Việt" }
}

//------------------------------------------------------------------------------
#[derive(Default)]
pub struct Panel {
    window: Cell<HWND>,
    owner: Cell<HWND>,
    look: Cell<Option<Look>>,
    alt_z: Cell<bool>,
    vietnamese: Cell<bool>,
    status: RefCell<Status>,
    /// The control that had the focus when the user left the window
    focus: Cell<HWND>,
}

thread_local! {
    static PANEL: Panel = Panel::default();
}

/// `None` while the thread ends.
pub fn with<T>(f: impl FnOnce(&Panel) -> T) -> Option<T> {
    PANEL.try_with(f).ok()
}

unsafe extern "system" fn procedure(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    // A mistake here must not end the program
    let done = catch_unwind(AssertUnwindSafe(|| with(|p| p.message(window, msg, w, l)).flatten()));
    done.ok().flatten().unwrap_or_else(|| DefWindowProcW(window, msg, w, l))
}

impl Panel {
    pub fn window(&self) -> HWND {
        self.window.get()
    }

    pub fn is_visible(&self) -> bool {
        unsafe { !self.window().is_invalid() && IsWindowVisible(self.window()).as_bool() }
    }

    fn item(&self, id: usize) -> Option<HWND> {
        unsafe { GetDlgItem(Some(self.window()), id as i32) }.ok()
    }

    /// The colours, again after every change in Windows.
    fn new_look(&self, scale: Scale) -> Look {
        let palette = Palette::get();
        let old = self.look.get();
        let fonts = old.map_or_else(
            || Fonts {
                title: draw::font(scale.px(20), FW_SEMIBOLD),
                heading: draw::font(scale.px(14), FW_SEMIBOLD),
                normal: draw::font(scale.px(14), FW_NORMAL),
                small: draw::font(scale.px(12), FW_NORMAL),
            },
            |l| l.fonts,
        );
        let card = unsafe { CreateSolidBrush(draw::colorref(palette.card)) };
        let look = Look { palette, scale, fonts, card };
        self.look.set(Some(look));
        if let Some(l) = old {
            let _ = unsafe { DeleteObject(l.card.into()) };
        }
        look
    }

    fn color_title(&self, window: HWND, dark: bool) {
        let dark = BOOL::from(dark);
        let value = (&dark as *const BOOL).cast();
        // Only Windows 11 and the last versions of Windows 10 can do it
        let _ = unsafe { DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, value, size_of::<BOOL>() as u32) };
    }

    fn color_box(&self, p: &Palette) {
        let Some(b) = self.item(TRY) else { return };
        let mut format = CHARFORMATW { cbSize: size_of::<CHARFORMATW>() as u32, dwMask: CFM_COLOR, ..Default::default() };
        format.crTextColor = draw::colorref(p.text);
        let format = LPARAM(&format as *const CHARFORMATW as isize);
        unsafe {
            SendMessageW(b, EM_SETBKGNDCOLOR, None, Some(LPARAM(draw::colorref(p.control).0 as isize)));
            for which in [SCF_DEFAULT, SCF_ALL] {
                SendMessageW(b, EM_SETCHARFORMAT, Some(WPARAM(which as usize)), Some(format));
            }
        }
    }

    fn message(&self, window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let look = self.look.get()?;
        let dc = HDC(w.0 as *mut _);
        unsafe {
            match msg {
                WM_COMMAND => {
                    if w.0 & 0xFFFF == TRY {
                        if matches!((w.0 >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS) {
                            let _ = InvalidateRect(Some(window), Some(&look.rect(BOX_TRY)), false);
                        }
                    } else {
                        // The main window decides what to do
                        SendMessageW(self.owner.get(), WM_COMMAND, Some(w), Some(l));
                    }
                }
                WM_CLOSE => {
                    let _ = ShowWindow(window, SW_HIDE);
                }
                WM_ERASEBKGND => return Some(LRESULT(1)),
                WM_PAINT => {
                    let mut paint = PAINTSTRUCT::default();
                    let dc = BeginPaint(window, &mut paint);
                    self.paint(&look, dc);
                    let _ = EndPaint(window, &paint);
                }
                // The parts of the controls that are not painted by us
                WM_PRINTCLIENT => self.paint(&look, dc),
                WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, draw::colorref(look.palette.text));
                    return Some(LRESULT(look.card.0 as isize));
                }
                WM_DRAWITEM => {
                    let d = &*(l.0 as *const DRAWITEMSTRUCT);
                    self.draw_static(&look, d.CtlID as usize, d.hDC, d.rcItem);
                    return Some(LRESULT(1));
                }
                WM_NOTIFY => {
                    let d = &*(l.0 as *const NMCUSTOMDRAW);
                    if d.hdr.code != NM_CUSTOMDRAW || d.dwDrawStage != CDDS_PREPAINT {
                        return None;
                    }
                    let done = self.draw_control(&look, d);
                    return Some(LRESULT(if done { CDRF_SKIPDEFAULT } else { CDRF_DODEFAULT } as isize));
                }
                WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                    if Palette::get() != look.palette {
                        let new = self.new_look(look.scale);
                        self.color_title(window, new.palette.dark);
                        self.color_box(&new.palette);
                        let all = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME;
                        let _ = RedrawWindow(Some(window), None, None, all);
                    }
                    return None;
                }
                WM_ACTIVATE => {
                    if w.0 & 0xFFFF == WA_INACTIVE as usize {
                        self.focus.set(GetFocus());
                    }
                    return None;
                }
                WM_SETFOCUS => {
                    let last = self.focus.get();
                    if !last.is_invalid() && last != window && IsWindow(Some(last)).as_bool() {
                        let _ = SetFocus(Some(last));
                    }
                }
                _ => return None,
            }
        }
        Some(LRESULT(0))
    }

    //--------------------------------------------------------------------------
    // The drawing

    fn paint(&self, l: &Look, dc: HDC) {
        let (s, p) = (l.scale, &l.palette);
        let Some(c) = Canvas::new(s.px(WIDTH), s.px(HEIGHT)) else { return };
        c.clear(p.window);
        for card in [CARD_STATUS, CARD_SETTINGS, CARD_SHORTCUTS, CARD_TRY] {
            c.round(l.rect(card), s.px(8), Some(p.card), Some((p.border, s.0)));
        }
        let typing = self.item(TRY).is_some_and(|t| unsafe { GetFocus() } == t);
        let border = if typing { (p.accent, 2.0 * s.0) } else { (p.control_border, s.0) };
        c.round(l.rect(BOX_TRY), s.px(5), Some(p.control), Some(border));
        c.copy_to(dc, 0, 0);
    }

    fn draw_static(&self, l: &Look, id: usize, dc: HDC, r: RECT) {
        let Some(c) = Canvas::new(r.right, r.bottom) else { return };
        c.clear(l.palette.card);
        match id {
            STATUS => draw_status(l, &c, r, self.vietnamese.get(), &self.status.borrow()),
            TELEX => draw_telex(l, &c, r),
            _ => {
                if let Some(row) = id.checked_sub(SHORTCUT).filter(|&i| i < SHORTCUTS.len()) {
                    draw_shortcut(l, &c, r, row, self.alt_z.get());
                }
            }
        }
        c.copy_to(dc, 0, 0);
    }

    fn draw_control(&self, l: &Look, d: &NMCUSTOMDRAW) -> bool {
        let id = d.hdr.idFrom;
        let (width, height) = (d.rc.right - d.rc.left, d.rc.bottom - d.rc.top);
        let Some(c) = Canvas::new(width, height) else { return false };
        let has = |flag: NMCUSTOMDRAW_DRAW_STATE_FLAGS| d.uItemState.0 & flag.0 != 0;
        let window = d.hdr.hwndFrom;
        let hidden = unsafe { SendMessageW(window, WM_QUERYUISTATE, None, None).0 as u32 } & UISF_HIDEFOCUS != 0;
        let b = ButtonState {
            on: self.checked(id) || id == CLOSE || id == MENU_INSTALL,
            hot: has(CDIS_HOT),
            pressed: has(CDIS_SELECTED),
            focus: has(CDIS_FOCUS) && !hidden,
        };
        // The buttons at the bottom are not on a card
        c.clear(if [DEFAULTS, GAME_LIST, MENU_WORDS, MENU_HELP, CLOSE].contains(&id) { l.palette.window } else { l.palette.card });
        let all = RECT { left: 0, top: 0, right: width, bottom: height };
        match SETTINGS.iter().position(|s| s.0 == id) {
            Some(i) => draw_setting(l, &c, all, i, b),
            None => {
                let mut text = [0u16; 64];
                let n = unsafe { GetWindowTextW(window, &mut text) };
                draw_button(l, &c, all, &String::from_utf16_lossy(&text[..n.max(0) as usize]), b);
            }
        }
        c.copy_to(d.hdc, d.rc.left, d.rc.top);
        true
    }

    //--------------------------------------------------------------------------
    fn create(&self, owner: HWND) -> windows::core::Result<()> {
        self.owner.set(owner);
        unsafe {
            let module = HINSTANCE(GetModuleHandleW(None)?.0);
            let big = draw::mode_icon(GetSystemMetrics(SM_CXICON), true);
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                hIcon: big.unwrap_or_else(|| draw::stored_icon(Some(module), true)),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            });
            let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let mut frame = RECT::default();
            AdjustWindowRect(&mut frame, style, false)?;
            let (frame_x, frame_y) = (frame.right - frame.left, frame.bottom - frame.top);
            let mut screen = RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) };
            let _ = SystemParametersInfoW(SPI_GETWORKAREA, 0, Some((&mut screen as *mut RECT).cast()), Default::default());
            // Smaller on a small screen with large letters: the buttons must be visible
            let (free_x, free_y) = (screen.right - screen.left - frame_x, screen.bottom - screen.top - frame_y);
            let fits = (free_x as f32 / WIDTH as f32).min(free_y as f32 / HEIGHT as f32);
            let look = self.new_look(Scale((GetDpiForSystem() as f32 / 96.0).min(fits)));
            let s = look.scale;
            let (width, height) = (s.px(WIDTH) + frame_x, s.px(HEIGHT) + frame_y);
            let x = screen.left + (screen.right - screen.left - width) / 2;
            let y = screen.top + (screen.bottom - screen.top - height) / 2;
            let window =
                CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, TITLE, style, x, y, width, height, None, None, Some(module), None)?;
            self.window.set(window);
            if let Some(small) = draw::mode_icon(GetSystemMetrics(SM_CXSMICON), true) {
                SendMessageW(window, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(small.0 as isize)));
            }
            self.color_title(window, look.palette.dark);
            self.add_controls(&look, module);
        }
        Ok(())
    }

    fn add_controls(&self, look: &Look, module: HINSTANCE) {
        let add = |class: PCWSTR, text: &str, style: i32, id: usize, font: HFONT, place: [i32; 4]| {
            let r = look.rect(place);
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
            let (menu, text) = (Some(HMENU(id as *mut _)), HSTRING::from(text));
            unsafe {
                let c = CreateWindowExW(
                    Default::default(), class, &text, style, r.left, r.top, r.right - r.left, r.bottom - r.top,
                    Some(self.window()), menu, Some(module), None,
                );
                if let Ok(c) = c {
                    SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(0)));
                }
            }
        };
        let (button, text) = (w!("BUTTON"), w!("STATIC"));
        let (tab, group) = (WS_TABSTOP.0 as i32, WS_GROUP.0 as i32);
        let drawn = (SS_OWNERDRAW.0 | SS_NOPREFIX.0) as i32;
        let (normal, heading) = (look.fonts.normal, look.fonts.heading);

        add(text, "", drawn, STATUS, normal, PLACE_STATUS);
        add(button, "", tab | group, MENU_SWITCH, normal, [504, 0, 186, 30]);
        add(button, "Cài TSF…", tab, MENU_INSTALL, normal, [504, 0, 186, 30]);

        add(text, "Cài đặt", 0, TITLES, heading, [32, 122, 200, 22]);
        for (i, (id, name, _)) in SETTINGS.iter().enumerate() {
            let style = BS_AUTOCHECKBOX | tab | if i == 0 { group } else { 0 };
            add(button, name, style, *id, normal, [24, FIRST_ROW + i as i32 * ROW, 320, ROW - 1]);
        }
        let last = FIRST_ROW + SETTINGS.len() as i32 * ROW;
        add(text, "Phím chuyển", group, TITLES, normal, [32, last + 11, 104, 22]);
        add(button, "Ctrl+Shift", BS_AUTORADIOBUTTON | tab | group, CTRL_SHIFT, normal, [148, last + 6, 100, 30]);
        add(button, "Alt+Z", BS_AUTORADIOBUTTON, ALT_Z, normal, [254, last + 6, 82, 30]);

        add(text, "Phím tắt", group, TITLES, heading, [380, 122, 200, 22]);
        for row in 0..SHORTCUTS.len() {
            add(text, "", drawn, SHORTCUT + row, normal, [380, FIRST_ROW + row as i32 * ROW, 308, ROW - 1]);
        }

        add(text, "Gõ thử: tieengs vieetj", 0, TITLES, heading, [32, 476, 200, 22]);
        let [x, y, w, h] = BOX_TRY;
        // The kind of box where all the functions of the text service work
        let rich = unsafe { LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok();
        let class = if rich { MSFTEDIT_CLASS } else { w!("EDIT") };
        add(class, "", ES_AUTOHSCROLL | tab | group, TRY, normal, [x + 9, y + 7, w - 18, h - 13]);
        let spoken: Vec<_> = TELEX_MARKS.iter().chain(&TELEX_LETTERS).map(|(k, t)| format!("{k}: {t}")).collect();
        add(text, &spoken.join(", "), drawn, TELEX, normal, PLACE_TELEX);

        for (name, id, x, width) in [
            ("Mặc định", DEFAULTS, 16, 86),
            ("Danh sách game…", GAME_LIST, 110, 132),
            ("Từ tiếng Anh đã nhớ…", MENU_WORDS, 250, 164),
            ("Hướng dẫn", MENU_HELP, 422, 94),
            ("Đóng", CLOSE, 614, 90),
        ] {
            add(button, name, tab | group, id, normal, [x, 567, width, 30]);
        }
        unsafe {
            if let Some(t) = self.item(TRY) {
                SendMessageW(t, EM_SETTEXTMODE, Some(WPARAM(TM_PLAINTEXT.0 as usize)), None);
                SendMessageW(t, EM_SETEDITSTYLE, Some(WPARAM(SES_USECTF as usize)), Some(LPARAM(SES_USECTF as isize)));
                SendMessageW(t, EM_SETEVENTMASK, None, Some(LPARAM(ENM_NONE as isize)));
                self.color_box(&look.palette);
                self.focus.set(t);
            }
            // The frame of the focus appears when the keyboard is used
            let hide = WPARAM((UIS_INITIALIZE | UISF_HIDEFOCUS << 16) as usize);
            SendMessageW(self.window(), WM_CHANGEUISTATE, Some(hide), None);
        }
    }

    /// Returns false if the window could not be made.
    pub fn show(&self, owner: HWND, p: &Prefs, auto_start: bool, vietnamese: bool, status: Status) -> bool {
        if self.window().is_invalid() && self.create(owner).is_err() {
            return false;
        }
        self.set(p, auto_start);
        self.set_status(vietnamese, status);
        show_in_front(self.window());
        true
    }

    /// Only what has changed is drawn again.
    pub fn set_status(&self, vietnamese: bool, status: Status) {
        let Some(sign) = self.item(STATUS) else { return };
        let text = format!("{}. {}", mode_text(vietnamese), status.text);
        let install = status.install;
        let old = self.status.replace(status);
        let first = unsafe { GetWindowTextLengthW(sign) } == 0;
        if !first && old == *self.status.borrow() && self.vietnamese.get() == vietnamese {
            return;
        }
        self.vietnamese.set(vietnamese);
        draw::set_text(sign, &text);
        let (Some(switch), Some(add), Some(l)) = (self.item(MENU_SWITCH), self.item(MENU_INSTALL), self.look.get()) else { return };
        draw::set_text(switch, switch_text(vietnamese));
        let (first, second) = if install { (23, 59) } else { (41, 59) };
        unsafe {
            for (button, y) in [(switch, first), (add, second)] {
                let _ = SetWindowPos(button, None, l.scale.px(504), l.scale.px(y), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            let _ = ShowWindow(add, if install { SW_SHOWNA } else { SW_HIDE });
            let _ = InvalidateRect(Some(sign), None, false);
        }
    }

    fn check(&self, id: usize, on: bool) {
        let state = if on { BST_CHECKED } else { BST_UNCHECKED };
        if let Some(c) = self.item(id) {
            unsafe { SendMessageW(c, BM_SETCHECK, Some(WPARAM(state.0 as usize)), None) };
        }
    }

    fn checked(&self, id: usize) -> bool {
        self.item(id).is_some_and(|c| unsafe { SendMessageW(c, BM_GETCHECK, None, None) }.0 == BST_CHECKED.0 as isize)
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
        self.check(SHOW_MODE, p.show_mode);
        self.check(AUTO_START, auto_start);
        self.alt_z.set(alt_z);
        for (row, (name, more, _)) in SHORTCUTS.iter().enumerate() {
            if let Some(c) = self.item(SHORTCUT + row) {
                draw::set_text(c, &format!("{name}: {}. {more}", keys_of(row, alt_z).join("+")));
                let _ = unsafe { InvalidateRect(Some(c), None, false) };
            }
        }
    }

    /// What the user has chosen, and whether the program starts with Windows.
    pub fn get(&self, vietnamese: bool) -> (Prefs, bool) {
        let hook = Settings {
            vietnamese,
            spell_check: self.checked(SPELL),
            game_mode: self.checked(GAME),
            switch_key: if self.checked(ALT_Z) { SwitchKey::AltZ } else { SwitchKey::CtrlShift },
        };
        let p = Prefs {
            hook,
            service: self.checked(SERVICE),
            per_program: self.checked(PER_PROGRAM),
            show_mode: self.checked(SHOW_MODE),
        };
        (p, self.checked(AUTO_START))
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.window(), SW_HIDE) };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::{explain, Facts};

    /// With the font of this computer: nothing is cut, whatever the size of the letters.
    #[test]
    fn every_text_has_enough_room() {
        for size in [1.0, 1.25, 1.5, 2.0] {
            let look = Panel::default().new_look(Scale(size));
            let (f, c) = (look.fonts, Canvas::new(1, 1).unwrap());
            let fits = |font, text: &str, width: i32| {
                let needed = draw::text_width(c.dc, font, text);
                assert!(needed <= look.scale.px(width), "{text}: {needed} > {} at {size}", look.scale.px(width));
            };
            for (_, name, more) in SETTINGS {
                fits(f.normal, name, 320 - 8 - 56);
                fits(f.small, more, 320 - 8 - 56);
            }
            for (row, (name, more, _)) in SHORTCUTS.iter().enumerate() {
                for alt_z in [false, true] {
                    let keys: i32 = keys_of(row, alt_z)
                        .iter()
                        .map(|k| (draw::text_width(c.dc, f.small, k) as f32 / size) as i32 + 13 + 4)
                        .map(|w| w.max(26))
                        .sum();
                    fits(f.normal, name, 308 - 6 - keys);
                    fits(f.small, more, 308 - 6 - keys);
                }
            }
            for v in [true, false] {
                fits(f.title, mode_text(v), PLACE_STATUS[2] - 68);
                fits(f.normal, switch_text(v), 186 - 16);
            }
            let list = |marks: &[(&str, &str)], gap: i32| {
                let one = |(k, t): &(&str, &str)| {
                    let width = |font, t| (draw::text_width(c.dc, font, t) as f32 / size) as i32 + 1;
                    (width(f.small, k) + 12).max(22) + 5 + width(f.normal, t) + gap
                };
                marks.iter().map(one).sum::<i32>() - gap
            };
            assert!(list(&TELEX_MARKS, MARKS_GAP).max(list(&TELEX_LETTERS, MARKS_GAP)) <= PLACE_TELEX[2]);

            // The longest names are about 30 letters
            let exe = "MotChuongTrinhTenRatDai64.exe".to_string();
            let base = Facts { exe, service: true, allowed: true, installed: true, ..Facts::default() };
            let all = [
                Facts { other: base.exe.clone(), ..base.clone() },
                Facts { exe: String::new(), ..base.clone() },
                Facts { elevated: true, ..base.clone() },
                Facts { game: true, ..base.clone() },
                Facts { installed: false, ..base.clone() },
                Facts { foreign_keyboard: true, ..base.clone() },
                Facts { typed: Some(true), ..base.clone() },
                Facts { typed: Some(false), ..base.clone() },
                Facts { typed: Some(false), game_running: true, ..base.clone() },
                Facts { typed: Some(false), allowed: false, ..base.clone() },
                base,
            ];
            for text in all.map(|f| explain(&f).text) {
                let mut r = RECT { left: 0, top: 0, right: look.scale.px(PLACE_STATUS[2] - 68), bottom: 0 };
                let mut wide: Vec<u16> = text.encode_utf16().collect();
                unsafe {
                    SelectObject(c.dc, f.small.into());
                    DrawTextW(c.dc, &mut wide, &mut r, DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX | DT_CALCRECT);
                }
                assert!(r.bottom <= look.scale.px(PLACE_STATUS[3] - TITLE_LINE - 3), "{text}: {} at {size}", r.bottom);
            }
        }
    }
}
