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
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DELETE, VK_SPACE,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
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
/// Opens the list of the programs, in place of the settings and the shortcuts
const PROGRAMS: usize = 115;
const BACK: usize = 116;
const LIST: usize = 117;
const HINT: usize = 118;
/// The first of the rows with the shortcuts
const SHORTCUT: usize = 120;
/// Sent to the main window, which then calls `take_change`
pub const PROGRAM_CHANGED: usize = 130;

const CLASS: PCWSTR = w!("UniKeyGame Panel");
const TITLE: PCWSTR = w!("UniKey Telex");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_CLIPCHILDREN.0);
/// Posted to the window itself
const WM_FIT_BOX: u32 = WM_APP + 1;

// The drawing, in units of 1/96 inch: a list of settings, a list of shortcuts, a box to try
const WIDTH: i32 = 720;
const HEIGHT: i32 = 609;
const CARD_STATUS: [i32; 4] = [16, 12, 688, 88];
const CARD_SETTINGS: [i32; 4] = [16, 112, 336, 343];
const CARD_SHORTCUTS: [i32; 4] = [364, 112, 340, 343];
const CARD_LIST: [i32; 4] = [16, 112, 688, 343];
const PLACE_LIST: [i32; 4] = [24, 172, 672, 252];
const LIST_ROW: i32 = 36;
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

/// Name, id, left, width
const FOOTER: [(&str, usize, i32, i32); 6] = [
    ("Mặc định", DEFAULTS, 16, 84),
    ("Chương trình đã nhớ…", PROGRAMS, 107, 160),
    ("Danh sách game…", GAME_LIST, 274, 130),
    ("Từ tiếng Anh…", MENU_WORDS, 411, 112),
    ("Hướng dẫn", MENU_HELP, 530, 90),
    ("Đóng", CLOSE, 628, 76),
];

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

#[derive(Clone, Copy)]
enum Letters {
    Heading,
    Normal,
    Small,
}

impl Fonts {
    fn of(&self, which: Letters) -> HFONT {
        match which {
            Letters::Heading => self.heading,
            Letters::Normal => self.normal,
            Letters::Small => self.small,
        }
    }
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

    /// Of the normal letters, in pixels.
    fn line_height(&self) -> i32 {
        let mut m = TEXTMETRICW::default();
        unsafe {
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, self.fonts.normal.into());
            let _ = GetTextMetricsW(dc, &mut m);
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
        }
        m.tmHeight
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

/// What can be clicked in a row of the list of programs.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Vietnamese,
    English,
    Forget,
}

const PARTS: [(Part, &str, i32, i32); 3] =
    [(Part::Vietnamese, "Tiếng Việt", 276, 92), (Part::English, "Tiếng Anh", 180, 92), (Part::Forget, "Quên", 76, 68)];

/// `row`: the whole row, in pixels.
fn place_of(s: Scale, row: RECT, right: i32, width: i32) -> RECT {
    let (left, middle) = (row.right - s.px(right), (row.top + row.bottom) / 2);
    RECT { left, top: middle - s.px(14), right: left + s.px(width), bottom: middle + s.px(14) }
}

fn part_at(s: Scale, row: RECT, x: i32, y: i32) -> Option<Part> {
    let inside = |r: RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    PARTS.iter().find(|p| inside(place_of(s, row, p.2, p.3))).map(|p| p.0)
}

fn draw_program(l: &Look, c: &Canvas, r: RECT, (exe, vietnamese): &(String, bool), hot: Option<Part>, chosen: bool, focus: bool) {
    let s = l.scale;
    if chosen {
        c.round(r, s.px(5), Some(l.palette.hot), None);
    }
    let name = RECT { left: r.left + s.px(8), right: r.right - s.px(284), ..r };
    c.text(l.fonts.normal, exe, name, l.palette.text, DT_SINGLELINE | DT_VCENTER);
    for (part, text, right, width) in PARTS {
        let on = part == if *vietnamese { Part::Vietnamese } else { Part::English };
        let b = ButtonState { on, hot: hot == Some(part), pressed: false, focus: false };
        draw_button(l, c, place_of(s, r, right, width), text, b);
    }
    if focus {
        l.focus(c, r);
    }
}

/// Above the list.
fn list_hint(count: usize, enabled: bool, general: bool, alt_z: bool) -> String {
    if !enabled {
        return "Đang tắt “Nhớ chế độ từng chương trình” nên danh sách này chưa có tác dụng.".into();
    }
    let keys = keys_of(0, alt_z).join("+");
    if count == 0 {
        return format!("Chưa có chương trình nào. Vào một chương trình, bấm {keys} để chuyển Việt – Anh là nó hiện ở đây.");
    }
    let others = if general { "tiếng Việt" } else { "tiếng Anh" };
    format!("Bấm {keys} trong chương trình nào thì nó được thêm vào đây. Các chương trình khác dùng {others}.")
}

const LIST_KEYS: &str = "Bằng bàn phím: ↑ ↓ để chọn, phím cách để đổi Việt – Anh, Delete để quên.";

pub fn mode_text(vietnamese: bool) -> &'static str {
    if vietnamese { "Đang gõ tiếng Việt" } else { "Đang gõ tiếng Anh" }
}

fn switch_text(vietnamese: bool) -> &'static str {
    if vietnamese { "Chuyển sang tiếng Anh" } else { "Chuyển sang tiếng Việt" }
}

//------------------------------------------------------------------------------
/// The scale and the size of the window with its frame. `free`: the part of the screen that can be
/// used. On a small screen with large letters everything is smaller: the buttons must be visible.
fn measure(dpi: u32, free: Option<RECT>) -> (Scale, i32, i32) {
    let mut frame = RECT::default();
    let _ = unsafe { AdjustWindowRectExForDpi(&mut frame, STYLE, false, WS_EX_CONTROLPARENT, dpi) };
    let (x, y) = (frame.right - frame.left, frame.bottom - frame.top);
    let fits = free.map_or(f32::MAX, |r| {
        ((r.right - r.left - x) as f32 / WIDTH as f32).min((r.bottom - r.top - y) as f32 / HEIGHT as f32)
    });
    let s = Scale((dpi as f32 / 96.0).min(fits.max(0.5)));
    (s, s.px(WIDTH) + x, s.px(HEIGHT) + y)
}

/// Of a line that is not as high as wanted. A small difference is only the way it is measured.
fn zoom(wanted: i32, line: i32) -> Option<(i32, i32)> {
    (line > 0 && (wanted - line).abs() * 8 > wanted).then_some((wanted, line))
}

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
    /// The controls of the settings with the shortcuts, and those of the list of programs
    pages: RefCell<[Vec<HWND>; 2]>,
    list_shown: Cell<bool>,
    /// Every control with its place in the drawing
    controls: RefCell<Vec<(HWND, [i32; 4], Letters)>>,
    icons: Cell<[HICON; 2]>,
    /// Height of a line in the box to try, in pixels
    line: Cell<i32>,
    programs: RefCell<Vec<(String, bool)>>,
    /// The button of the list under the mouse, and the one that was pressed
    hot: Cell<Option<(usize, Part)>>,
    pressed: Cell<Option<(usize, Part)>>,
    change: RefCell<Option<(String, Option<bool>)>>,
}

thread_local! {
    static PANEL: Panel = Panel::default();
}

/// `None` while the thread ends.
pub fn with<T>(f: impl FnOnce(&Panel) -> T) -> Option<T> {
    PANEL.try_with(f).ok()
}

/// The list: Windows chooses the rows, we the buttons in them.
unsafe extern "system" fn list_procedure(list: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    use std::panic::{catch_unwind, AssertUnwindSafe};
    let result = DefSubclassProc(list, msg, w, l);
    let _ = catch_unwind(AssertUnwindSafe(|| with(|p| p.list_message(list, msg, w, l))));
    result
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

    /// The colours, again after every change in Windows, and the fonts if the size is new. The
    /// controls may still use the old fonts.
    fn new_look(&self, scale: Scale) -> Look {
        let palette = Palette::get();
        let old = self.look.get();
        let fonts = old.filter(|l| l.scale == scale).map_or_else(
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
        // The scroll bar. Older versions of Windows do not know this name, and keep a light one
        if let Some(list) = self.item(LIST) {
            let theme = if p.dark { w!("DarkMode_Explorer") } else { w!("Explorer") };
            let _ = unsafe { SetWindowTheme(list, theme, None) };
        }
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
                    let id = w.0 & 0xFFFF;
                    if id == PROGRAMS || id == BACK {
                        self.show_list(id == PROGRAMS);
                    } else if id == LIST {
                        if matches!((w.0 >> 16) as u32, LBN_SETFOCUS | LBN_KILLFOCUS) {
                            let _ = InvalidateRect(self.item(LIST), None, false);
                        }
                    } else if id == TRY {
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
                WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLORLISTBOX => {
                    let weak = GetDlgCtrlID(HWND(l.0 as *mut _)) == HINT as i32;
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, draw::colorref(if weak { look.palette.weak } else { look.palette.text }));
                    return Some(LRESULT(look.card.0 as isize));
                }
                WM_DRAWITEM => {
                    let d = &*(l.0 as *const DRAWITEMSTRUCT);
                    if d.CtlID as usize == LIST {
                        self.draw_row(&look, d);
                    } else {
                        self.draw_static(&look, d.CtlID as usize, d.hDC, d.rcItem);
                    }
                    return Some(LRESULT(1));
                }
                WM_DPICHANGED => {
                    // Windows proposes a place where the mouse still holds the window
                    self.rescale((w.0 & 0xFFFF) as u32, *(l.0 as *const RECT));
                }
                WM_GETDPISCALEDSIZE => {
                    let (_, cx, cy) = measure(w.0 as u32, None);
                    *(l.0 as *mut SIZE) = SIZE { cx, cy };
                    return Some(LRESULT(1));
                }
                WM_FIT_BOX => self.fit_box(&look),
                WM_NOTIFY => {
                    if (*(l.0 as *const NMHDR)).code == EN_REQUESTRESIZE {
                        let r = (*(l.0 as *const REQRESIZE)).rc;
                        self.line.set(r.bottom - r.top);
                        return Some(LRESULT(0));
                    }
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
        let mut client = RECT::default();
        let _ = unsafe { GetClientRect(self.window(), &mut client) };
        let Some(c) = Canvas::new(client.right.max(s.px(WIDTH)), client.bottom.max(s.px(HEIGHT))) else { return };
        c.clear(p.window);
        let cards: &[[i32; 4]] = if self.list_shown.get() {
            &[CARD_STATUS, CARD_LIST, CARD_TRY]
        } else {
            &[CARD_STATUS, CARD_SETTINGS, CARD_SHORTCUTS, CARD_TRY]
        };
        for &card in cards {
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

    fn draw_row(&self, l: &Look, d: &DRAWITEMSTRUCT) {
        let r = d.rcItem;
        let row = RECT { left: 0, top: 0, right: r.right - r.left, bottom: r.bottom - r.top };
        let (programs, i) = (self.programs.borrow(), d.itemID as usize);
        let (Some(program), Some(c)) = (programs.get(i), Canvas::new(row.right, row.bottom)) else { return };
        c.clear(l.palette.card);
        let hot = self.hot.get().filter(|h| h.0 == i).map(|h| h.1);
        let focused = unsafe { GetFocus() } == d.hwndItem;
        let chosen = focused && d.itemState.0 & ODS_SELECTED.0 != 0;
        let hidden = unsafe { SendMessageW(d.hwndItem, WM_QUERYUISTATE, None, None).0 as u32 } & UISF_HIDEFOCUS != 0;
        draw_program(l, &c, row, program, hot, chosen, chosen && !hidden);
        c.copy_to(d.hDC, r.left, r.top);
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
        c.clear(if FOOTER.iter().any(|f| f.1 == id) { l.palette.window } else { l.palette.card });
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
    // The list of the programs

    fn list_message(&self, list: HWND, msg: u32, w: WPARAM, l: LPARAM) {
        let Some(look) = self.look.get() else { return };
        let send = |msg: u32, w: usize, l: isize| unsafe { SendMessageW(list, msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0;
        let row = |i: usize| {
            let mut r = RECT::default();
            send(LB_GETITEMRECT, i, &mut r as *mut RECT as isize);
            r
        };
        let under_mouse = || {
            let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
            let found = send(LB_ITEMFROMPOINT, 0, l.0);
            let i = (found & 0xFFFF) as usize;
            // The upper half: the mouse is below the last row
            (found >> 16 == 0 && i < self.programs.borrow().len()).then(|| part_at(look.scale, row(i), x, y).map(|p| (i, p))).flatten()
        };
        match msg {
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let now = if msg == WM_MOUSEMOVE { under_mouse() } else { None };
                let before = self.hot.replace(now);
                if before != now {
                    for (i, _) in before.into_iter().chain(now) {
                        let _ = unsafe { InvalidateRect(Some(list), Some(&row(i)), false) };
                    }
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: list,
                        dwHoverTime: 0,
                    };
                    let _ = unsafe { TrackMouseEvent(&mut track) };
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.pressed.set(under_mouse()),
            WM_LBUTTONUP => {
                let pressed = self.pressed.take();
                if let Some((i, part)) = pressed.filter(|_| pressed == under_mouse()) {
                    self.changed(i, part);
                }
            }
            WM_KEYDOWN => {
                let i = send(LB_GETCURSEL, 0, 0);
                let vietnamese = usize::try_from(i).ok().and_then(|i| self.programs.borrow().get(i).map(|p| p.1));
                match (vietnamese, w.0 as u16) {
                    (Some(v), k) if k == VK_SPACE.0 => self.changed(i as usize, if v { Part::English } else { Part::Vietnamese }),
                    (Some(_), k) if k == VK_DELETE.0 => self.changed(i as usize, Part::Forget),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn changed(&self, i: usize, part: Part) {
        let Some((exe, old)) = self.programs.borrow().get(i).cloned() else { return };
        let new = match part {
            Part::Vietnamese => Some(true),
            Part::English => Some(false),
            Part::Forget => None,
        };
        if new != Some(old) {
            self.change.replace(Some((exe, new)));
            unsafe { SendMessageW(self.owner.get(), WM_COMMAND, Some(WPARAM(PROGRAM_CHANGED)), None) };
        }
    }

    /// None: forget the program.
    pub fn take_change(&self) -> Option<(String, Option<bool>)> {
        self.change.take()
    }

    /// Only what has changed is written again: the user may be scrolling.
    pub fn set_programs(&self, new: Vec<(String, bool)>, enabled: bool, general: bool) {
        let (Some(list), Some(hint)) = (self.item(LIST), self.item(HINT)) else { return };
        let text = list_hint(new.len(), enabled, general, self.alt_z.get());
        let mut old_text = [0u16; 200];
        let n = unsafe { GetWindowTextW(hint, &mut old_text) };
        if String::from_utf16_lossy(&old_text[..n.max(0) as usize]) != text {
            draw::set_text(hint, &text);
        }
        if *self.programs.borrow() == new {
            return;
        }
        let send = |msg: u32, w: usize, l: isize| unsafe { SendMessageW(list, msg, Some(WPARAM(w)), Some(LPARAM(l))) }.0;
        let (chosen, top) = (send(LB_GETCURSEL, 0, 0), send(LB_GETTOPINDEX, 0, 0));
        let exe = usize::try_from(chosen).ok().and_then(|i| self.programs.borrow().get(i).map(|p| p.0.clone()));
        // The same program again, or the one that has taken its place
        let next = new.iter().position(|p| Some(&p.0) == exe.as_ref()).map_or(chosen.min(new.len() as isize - 1), |i| i as isize);
        send(WM_SETREDRAW, 0, 0);
        send(LB_RESETCONTENT, 0, 0);
        for (exe, vietnamese) in &new {
            let text = HSTRING::from(format!("{exe}: {}", if *vietnamese { "tiếng Việt" } else { "tiếng Anh" }));
            send(LB_ADDSTRING, 0, text.as_ptr() as isize);
        }
        self.hot.set(None);
        self.programs.replace(new);
        send(LB_SETTOPINDEX, top.max(0) as usize, 0);
        if next >= 0 {
            send(LB_SETCURSEL, next as usize, 0);
        }
        send(WM_SETREDRAW, 1, 0);
        let _ = unsafe { InvalidateRect(Some(list), None, true) };
    }

    fn show_list(&self, list: bool) {
        self.list_shown.set(list);
        let show = |controls: &[HWND], on: bool| {
            for &c in controls {
                let _ = unsafe { ShowWindow(c, if on { SW_SHOWNA } else { SW_HIDE }) };
            }
        };
        let pages = self.pages.borrow().clone();
        show(&pages[list as usize], true);
        // The focus must not stay in a control that disappears
        if let Some(c) = self.item(if list { LIST } else { PROGRAMS }) {
            unsafe {
                if list && SendMessageW(c, LB_GETCURSEL, None, None).0 < 0 {
                    SendMessageW(c, LB_SETCURSEL, Some(WPARAM(0)), None);
                }
                let _ = SetFocus(Some(c));
            }
        }
        show(&pages[!list as usize], false);
        let _ = unsafe { InvalidateRect(Some(self.window()), None, false) };
    }

    //--------------------------------------------------------------------------
    fn create(&self, owner: HWND) -> windows::core::Result<()> {
        self.owner.set(owner);
        unsafe {
            let module = HINSTANCE(GetModuleHandleW(None)?.0);
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(procedure),
                hInstance: module,
                hIcon: draw::stored_icon(Some(module), true),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            });
            // Its size depends on the screen where it is
            let window = CreateWindowExW(WS_EX_CONTROLPARENT, CLASS, TITLE, STYLE, 0, 0, 0, 0, None, None, Some(module), None)?;
            self.window.set(window);
            let (dpi, free) = draw::screen(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)).ok_or(E_FAIL)?;
            let (scale, width, height) = measure(dpi, Some(free));
            let look = self.new_look(scale);
            self.center(free, width, height);
            self.set_icons(dpi);
            self.color_title(window, look.palette.dark);
            self.add_controls(&look, module);
        }
        Ok(())
    }

    fn center(&self, free: RECT, width: i32, height: i32) {
        let (x, y) = (free.left + (free.right - free.left - width) / 2, free.top + (free.bottom - free.top - height) / 2);
        let _ = unsafe { SetWindowPos(self.window(), None, x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    fn set_icons(&self, dpi: u32) {
        let new = [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)].map(|(which, size)| {
            let icon = draw::mode_icon(size, dpi, true).unwrap_or_default();
            unsafe { SendMessageW(self.window(), WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(icon.0 as isize))) };
            icon
        });
        for old in self.icons.replace(new).into_iter().filter(|i| !i.is_invalid()) {
            let _ = unsafe { DestroyIcon(old) };
        }
    }

    /// The window is on a screen with another size of letters, or the user has changed it.
    /// `at`: the place that Windows proposes.
    fn rescale(&self, dpi: u32, at: RECT) {
        let Some(old) = self.look.get() else { return };
        let free = draw::screen(unsafe { MonitorFromRect(&at, MONITOR_DEFAULTTONEAREST) }).map(|s| s.1);
        let (scale, width, height) = measure(dpi, free);
        let look = self.new_look(scale);
        unsafe {
            let _ = SetWindowPos(self.window(), None, at.left, at.top, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.set_icons(dpi);
        self.place_controls(&look);
        if look.scale != old.scale {
            for font in [old.fonts.title, old.fonts.heading, old.fonts.normal, old.fonts.small] {
                let _ = unsafe { DeleteObject(font.into()) };
            }
        }
        let all = RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN;
        unsafe {
            let _ = RedrawWindow(Some(self.window()), None, None, all);
            // The box to try hears about the new screen after us
            let _ = PostMessageW(Some(self.window()), WM_FIT_BOX, WPARAM(0), LPARAM(0));
        }
    }

    fn place_controls(&self, look: &Look) {
        for &(control, place, which) in self.controls.borrow().iter() {
            let r = look.rect(place);
            unsafe {
                let _ = SetWindowPos(control, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                SendMessageW(control, WM_SETFONT, Some(WPARAM(look.fonts.of(which).0 as usize)), Some(LPARAM(0)));
            }
        }
        if let Some(list) = self.item(LIST) {
            unsafe { SendMessageW(list, LB_SETITEMHEIGHT, None, Some(LPARAM(look.scale.px(LIST_ROW) as isize))) };
        }
        self.place_switch(look, self.status.borrow().install);
        self.color_box(&look.palette);
        self.fit_box(look);
    }

    /// With the installation there are two buttons.
    fn place_switch(&self, look: &Look, install: bool) {
        for (id, y) in [(MENU_SWITCH, if install { 23 } else { 41 }), (MENU_INSTALL, 59)] {
            if let Some(button) = self.item(id) {
                let (x, y) = (look.scale.px(504), look.scale.px(y));
                let _ = unsafe { SetWindowPos(button, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            }
        }
    }

    /// The box to try has its own idea of the size of the letters on each screen, and different
    /// versions of Windows do not agree. So the height of its line is measured, and corrected.
    fn fit_box(&self, look: &Look) {
        let Some(b) = self.item(TRY) else { return };
        let send = |msg: u32, w: usize, l: isize| unsafe { SendMessageW(b, msg, Some(WPARAM(w)), Some(LPARAM(l))) };
        send(EM_SETZOOM, 0, 0);
        self.line.set(0);
        send(EM_SETEVENTMASK, 0, ENM_REQUESTRESIZE as isize);
        send(EM_REQUESTRESIZE, 0, 0); // answers with EN_REQUESTRESIZE
        send(EM_SETEVENTMASK, 0, ENM_NONE as isize);
        let (wanted, line) = (look.line_height(), self.line.get());
        if let Some((up, down)) = zoom(wanted, line) {
            send(EM_SETZOOM, up as usize, down as isize);
        }
    }

    /// Before the window is shown: the screens may have changed while it was hidden.
    fn fit_screen(&self) {
        let (window, Some(look)) = (self.window(), self.look.get()) else { return };
        unsafe {
            if IsIconic(window).as_bool() {
                return;
            }
            if MonitorFromWindow(window, MONITOR_DEFAULTTONULL).is_invalid() {
                if let Some((dpi, free)) = draw::screen(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)) {
                    let (_, width, height) = measure(dpi, Some(free));
                    self.center(free, width, height);
                }
            }
            let dpi = draw::dpi_of(window);
            let free = draw::screen(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)).map(|s| s.1);
            let mut at = RECT::default();
            if measure(dpi, free).0 != look.scale && GetWindowRect(window, &mut at).is_ok() {
                self.rescale(dpi, at);
            }
        }
    }

    fn add_controls(&self, look: &Look, module: HINSTANCE) {
        let page = Cell::new(None::<usize>);
        let add = |class: PCWSTR, text: &str, style: i32, id: usize, letters: Letters, place: [i32; 4]| {
            let r = look.rect(place);
            let style = WS_CHILD | WS_VISIBLE | WINDOW_STYLE(style as u32);
            let (menu, text) = (Some(HMENU(id as *mut _)), HSTRING::from(text));
            unsafe {
                let c = CreateWindowExW(
                    Default::default(), class, &text, style, r.left, r.top, r.right - r.left, r.bottom - r.top,
                    Some(self.window()), menu, Some(module), None,
                );
                if let Ok(c) = c {
                    self.controls.borrow_mut().push((c, place, letters));
                    if let Some(p) = page.get() {
                        self.pages.borrow_mut()[p].push(c);
                    }
                }
            }
        };
        let (button, text) = (w!("BUTTON"), w!("STATIC"));
        let (tab, group) = (WS_TABSTOP.0 as i32, WS_GROUP.0 as i32);
        let drawn = (SS_OWNERDRAW.0 | SS_NOPREFIX.0) as i32;
        let (normal, heading, small) = (Letters::Normal, Letters::Heading, Letters::Small);

        add(text, "", drawn, STATUS, normal, PLACE_STATUS);
        add(button, "", tab | group, MENU_SWITCH, normal, [504, 0, 186, 30]);
        add(button, "Cài TSF…", tab, MENU_INSTALL, normal, [504, 0, 186, 30]);

        page.set(Some(0));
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

        page.set(Some(1));
        add(text, "Chương trình đã nhớ chế độ Việt – Anh", 0, TITLES, heading, [32, 122, 400, 22]);
        add(button, "Quay lại", tab | group, BACK, normal, [600, 119, 90, 28]);
        add(text, "", SS_NOPREFIX.0 as i32, HINT, small, [32, 148, 656, 18]);
        let rows = LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOTIFY | LBS_NOINTEGRALHEIGHT | WS_VSCROLL.0 as i32;
        add(w!("LISTBOX"), "Chương trình đã nhớ", rows | tab | group, LIST, normal, PLACE_LIST);
        add(text, LIST_KEYS, group, HINT, small, [32, 430, 656, 18]);
        page.set(None);
        if let Some(list) = self.item(LIST) {
            let _ = unsafe { SetWindowSubclass(list, Some(list_procedure), 1, 0) };
        }
        for c in &self.pages.borrow()[1] {
            let _ = unsafe { ShowWindow(*c, SW_HIDE) };
        }

        add(text, "Gõ thử: tieengs vieetj", 0, TITLES, heading, [32, 476, 200, 22]);
        let [x, y, w, h] = BOX_TRY;
        // The kind of box where all the functions of the text service work
        let rich = unsafe { LoadLibraryExW(w!("Msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok();
        let class = if rich { MSFTEDIT_CLASS } else { w!("EDIT") };
        add(class, "", ES_AUTOHSCROLL | tab | group, TRY, normal, [x + 9, y + 7, w - 18, h - 13]);
        let spoken: Vec<_> = TELEX_MARKS.iter().chain(&TELEX_LETTERS).map(|(k, t)| format!("{k}: {t}")).collect();
        add(text, &spoken.join(", "), drawn, TELEX, normal, PLACE_TELEX);

        for (name, id, x, width) in FOOTER {
            add(button, name, tab | group, id, normal, [x, 567, width, 30]);
        }
        unsafe {
            if let Some(t) = self.item(TRY) {
                SendMessageW(t, EM_SETTEXTMODE, Some(WPARAM(TM_PLAINTEXT.0 as usize)), None);
                SendMessageW(t, EM_SETEDITSTYLE, Some(WPARAM(SES_USECTF as usize)), Some(LPARAM(SES_USECTF as isize)));
                self.focus.set(t);
            }
            self.place_controls(look);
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
        if !self.is_visible() && self.list_shown.get() {
            self.show_list(false);
        }
        self.fit_screen();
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
        self.place_switch(&l, install);
        unsafe {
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
    use crate::status::{explain, Facts, Typist};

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
            for (name, _, _, width) in FOOTER {
                fits(f.normal, name, width - 12);
            }
            for (_, name, _, width) in PARTS {
                fits(f.normal, name, width - 12);
            }
            for (count, enabled, general, alt_z) in [(0, true, true, false), (3, true, true, false), (3, true, false, true), (3, false, true, false)] {
                fits(f.small, &list_hint(count, enabled, general, alt_z), 656);
            }
            fits(f.small, LIST_KEYS, 656);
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
                Facts { typed: Some(Typist::Service), ..base.clone() },
                Facts { typed: Some(Typist::HookInOldEdit), ..base.clone() },
                Facts { typed: Some(Typist::Hook), ..base.clone() },
                Facts { typed: Some(Typist::Hook), game_running: true, ..base.clone() },
                Facts { typed: Some(Typist::Hook), allowed: false, ..base.clone() },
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

    #[test]
    fn the_buttons_of_a_row() {
        let row = RECT { left: 0, top: 36, right: 672, bottom: 72 };
        let at = |x, y| part_at(Scale(1.0), row, x, y);
        assert_eq!((at(20, 54), at(395, 54)), (None, None), "the name");
        assert_eq!((at(396, 54), at(487, 54), at(488, 54)), (Some(Part::Vietnamese), Some(Part::Vietnamese), None));
        assert_eq!((at(492, 54), at(596, 54), at(663, 54), at(664, 54)), (Some(Part::English), Some(Part::Forget), Some(Part::Forget), None));
        assert_eq!((at(450, 39), at(450, 40), at(450, 67), at(450, 68)), (None, Some(Part::Vietnamese), Some(Part::Vietnamese), None));
        for (_, name, right, width) in PARTS {
            assert!(right - width >= 8 && right < 300, "{name} is inside");
        }
    }

    #[test]
    fn a_screen_with_larger_letters() {
        assert_eq!((zoom(19, 0), zoom(19, 20), zoom(28, 42), zoom(28, 19)), (None, None, Some((28, 42)), Some((28, 19))));
        let small = RECT { left: 0, top: 0, right: 1366, bottom: 728 };
        let (s, width, height) = measure(144, Some(small));
        assert!(s.0 < 1.5 && width <= 1366 && height <= 728, "it fits: {s:?} {width} {height}");
        assert_eq!(measure(144, None).0, Scale(1.5));

        // A real window that is never shown, and the message of Windows
        with(|p| {
            p.create(HWND::default()).unwrap();
            let window = p.window();
            let rect = |w: HWND| {
                let mut r = RECT::default();
                unsafe { GetWindowRect(w, &mut r) }.unwrap();
                r
            };
            let check = |dpi: u32| {
                let at = RECT { left: 40, top: 30, right: 900, bottom: 700 };
                let place = LPARAM(&at as *const RECT as isize);
                unsafe { SendMessageW(window, WM_DPICHANGED, Some(WPARAM((dpi | dpi << 16) as usize)), Some(place)) };
                let free = draw::screen(unsafe { MonitorFromRect(&at, MONITOR_DEFAULTTONEAREST) }).unwrap().1;
                let (scale, width, height) = measure(dpi, Some(free));
                let r = rect(window);
                assert_eq!((r.left, r.top, r.right - r.left, r.bottom - r.top), (40, 30, width, height));
                let mut client = RECT::default();
                unsafe { GetClientRect(window, &mut client) }.unwrap();
                let look = p.look.get().unwrap();
                assert_eq!(look.scale, scale);
                for &(c, place, which) in p.controls.borrow().iter() {
                    let r = rect(c);
                    let font = unsafe { SendMessageW(c, WM_GETFONT, None, None) }.0;
                    assert_eq!((r.right - r.left), scale.px(place[0] + place[2]) - scale.px(place[0]), "{place:?} at {dpi}");
                    // The box to try and the texts drawn by us do not say which font they have
                    assert!(font == 0 || font == look.fonts.of(which).0 as isize, "{place:?} at {dpi}");
                }
                let row = unsafe { SendMessageW(p.item(LIST).unwrap(), LB_GETITEMHEIGHT, None, None) }.0;
                assert_eq!(row, scale.px(LIST_ROW) as isize);
                // What the user types is as high as the other texts
                let line = |id| {
                    let b = p.item(id).unwrap();
                    unsafe {
                        SendMessageW(b, EM_SETEVENTMASK, None, Some(LPARAM(ENM_REQUESTRESIZE as isize)));
                        SendMessageW(b, EM_REQUESTRESIZE, None, None);
                    }
                    p.line.get()
                };
                let (got, wanted) = (line(TRY), look.line_height());
                println!("{dpi}: a line of {got}, wanted {wanted}");
                assert!((got - wanted).abs() * 8 <= wanted, "{got} and not {wanted} at {dpi}");
                let mut size = SIZE::default();
                let out = LPARAM(&mut size as *mut SIZE as isize);
                assert_eq!(unsafe { SendMessageW(window, WM_GETDPISCALEDSIZE, Some(WPARAM(dpi as usize)), Some(out)) }.0, 1);
                assert_eq!((size.cx, size.cy), (measure(dpi, None).1, measure(dpi, None).2));
            };
            for dpi in [96, 144, 120, 192, 96] {
                check(dpi);
            }
            let _ = unsafe { DestroyWindow(window) };
            p.window.set(HWND::default());
        });
    }
}
