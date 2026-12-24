//! Drawing: colours that follow Windows, fonts, and rounded shapes with GDI+.

use crate::prefs;
use std::cell::Cell;
use std::ptr::null_mut;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

/// PixelFormat32bppPARGB of GDI+: 32 bits, the colours already multiplied by the opacity.
const PREMULTIPLIED: i32 = 0xE200B;

/// 0xRRGGBB
pub type Color = u32;

/// Of the letters V and E, everywhere.
pub fn mode_color(vietnamese: bool) -> Color {
    if vietnamese { 0xC8323A } else { 0x2F6BC4 }
}

pub fn colorref(c: Color) -> COLORREF {
    COLORREF((c & 0xFF) << 16 | c & 0xFF00 | c >> 16)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub window: Color,
    pub card: Color,
    pub border: Color,
    pub text: Color,
    /// Explanations
    pub weak: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Buttons, the box to type in, and under the mouse
    pub control: Color,
    pub hot: Color,
    pub control_border: Color,
    pub good: Color,
    pub problem: Color,
}

const LIGHT: Palette = Palette {
    dark: false,
    window: 0xF3F3F3,
    card: 0xFFFFFF,
    border: 0xE3E3E3,
    text: 0x1B1B1B,
    weak: 0x606060,
    accent: 0x0067C0,
    on_accent: 0xFFFFFF,
    control: 0xFBFBFB,
    hot: 0xF0F0F0,
    control_border: 0xC6C6C6,
    good: 0x0F7B0F,
    problem: 0xB3261E,
};

const DARK: Palette = Palette {
    dark: true,
    window: 0x202020,
    card: 0x2B2B2B,
    border: 0x3A3A3A,
    text: 0xF5F5F5,
    weak: 0xB8B8B8,
    accent: 0x4CC2FF,
    on_accent: 0x000000,
    control: 0x363636,
    hot: 0x404040,
    control_border: 0x5A5A5A,
    good: 0x6CCB5F,
    problem: 0xFF99A4,
};

impl Palette {
    pub fn get() -> Palette {
        if high_contrast() {
            return Palette::of_windows();
        }
        if prefs::dark() { DARK } else { LIGHT }
    }

    /// Who needs a high contrast has chosen these colours.
    fn of_windows() -> Palette {
        let color = |i| {
            let c = unsafe { GetSysColor(i) };
            (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
        };
        let (back, text, face) = (color(COLOR_WINDOW), color(COLOR_WINDOWTEXT), color(COLOR_BTNFACE));
        Palette {
            dark: false,
            window: back,
            card: back,
            border: text,
            text,
            weak: text,
            accent: color(COLOR_HIGHLIGHT),
            on_accent: color(COLOR_HIGHLIGHTTEXT),
            control: face,
            hot: face,
            control_border: text,
            good: text,
            problem: text,
        }
    }
}

fn high_contrast() -> bool {
    let mut h = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let out = Some((&mut h as *mut HIGHCONTRASTW).cast());
    unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, h.cbSize, out, Default::default()) }.is_ok()
        && h.dwFlags.contains(HCF_HIGHCONTRASTON)
}

//------------------------------------------------------------------------------
// Each screen may have its own size of letters

pub fn dpi_of(window: HWND) -> u32 {
    prefs::dpi(unsafe { GetDpiForWindow(window) })
}

/// Of a screen, with the part of it that the taskbar leaves free.
pub fn screen(monitor: HMONITOR) -> Option<(u32, RECT)> {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut x, mut y) = (96, 96);
    unsafe {
        if !GetMonitorInfoW(monitor, &mut m).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    Some((prefs::dpi(x), m.rcWork))
}

/// From the units of the drawings (96 for an inch) to pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale(pub f32);

impl Scale {
    pub fn px(self, v: i32) -> i32 {
        (v as f32 * self.0).round() as i32
    }
}

pub fn font(height: i32, weight: FONT_WEIGHT) -> HFONT {
    unsafe {
        CreateFontW(
            -height, 0, 0, 0, weight.0 as i32, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY, 0, w!("Segoe UI"),
        )
    }
}

pub fn text_width(dc: HDC, font: HFONT, text: &str) -> i32 {
    let (text, mut size) = (text.encode_utf16().collect::<Vec<_>>(), SIZE::default());
    unsafe {
        let old = SelectObject(dc, font.into());
        let _ = GetTextExtentPoint32W(dc, &text, &mut size);
        SelectObject(dc, old);
    }
    size.cx
}

fn start() -> bool {
    thread_local! { static STARTED: Cell<Option<bool>> = const { Cell::new(None) }; }
    STARTED.get().unwrap_or_else(|| {
        let mut token = 0; // until the end of the program
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let ok = unsafe { GdiplusStartup(&mut token, &input, null_mut()) } == Ok;
        STARTED.set(Some(ok));
        ok
    })
}

//------------------------------------------------------------------------------
/// A picture in memory, transparent at first, with one origin for the shapes and the texts.
pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    image: *mut GpBitmap,
    graphics: *mut GpGraphics,
    width: i32,
    height: i32,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            GdipDeleteGraphics(self.graphics);
            GdipDisposeImage(self.image.cast());
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Option<Canvas> {
        if width <= 0 || height <= 0 || !start() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // the first line is at the top
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, bitmap.into());
            SetBkMode(dc, TRANSPARENT);
            let mut c = Canvas { dc, bitmap, old, image: null_mut(), graphics: null_mut(), width, height };
            let format = PREMULTIPLIED;
            let ok = GdipCreateBitmapFromScan0(width, height, width * 4, format, Some(bits as *const u8), &mut c.image) == Ok
                && GdipGetImageGraphicsContext(c.image.cast(), &mut c.graphics) == Ok;
            GdipSetSmoothingMode(c.graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(c.graphics, PixelOffsetModeHalf);
            ok.then_some(c)
        }
    }

    fn all(&self) -> RECT {
        RECT { left: 0, top: 0, right: self.width, bottom: self.height }
    }

    pub fn clear(&self, c: Color) {
        unsafe {
            GdipGraphicsClear(self.graphics, 0xFF000000 | c);
        }
    }

    unsafe fn fill(&self, path: *mut GpPath, c: Color) {
        let mut brush = null_mut();
        GdipCreateSolidFill(0xFF000000 | c, &mut brush);
        GdipFillPath(self.graphics, brush.cast(), path);
        GdipDeleteBrush(brush.cast());
    }

    /// A rectangle with round corners. The border is inside it.
    pub fn round(&self, r: RECT, radius: i32, fill: Option<Color>, border: Option<(Color, f32)>) {
        let half = border.map_or(0.0, |b| b.1 / 2.0);
        let (x, y) = (r.left as f32 + half, r.top as f32 + half);
        let (w, h) = ((r.right - r.left) as f32 - 2.0 * half, (r.bottom - r.top) as f32 - 2.0 * half);
        let d = (2.0 * (radius as f32 - half)).clamp(0.1, w.min(h));
        unsafe {
            let _ = GdiFlush(); // the texts drawn before
            let mut path = null_mut();
            GdipCreatePath(FillModeAlternate, &mut path);
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
            if let Some(c) = fill {
                self.fill(path, c);
            }
            if let Some((c, width)) = border {
                let mut pen = null_mut();
                GdipCreatePen1(0xFF000000 | c, width, UnitPixel, &mut pen);
                GdipDrawPath(self.graphics, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
    }

    pub fn text(&self, font: HFONT, text: &str, mut r: RECT, color: Color, format: DRAW_TEXT_FORMAT) {
        let mut text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, font.into());
            SetTextColor(self.dc, colorref(color));
            DrawTextW(self.dc, &mut text, &mut r, format | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(self.dc, old);
        }
    }

    /// The sign of the mode: V or E in a square. Also right on a transparent picture.
    pub fn mode(&self, r: RECT, vietnamese: bool) {
        let side = (r.right - r.left) as f32;
        self.round(r, (side * 0.24).round() as i32, Some(mode_color(vietnamese)), None);
        let letter = if vietnamese { w!("V") } else { w!("E") };
        unsafe {
            let (mut family, mut path, mut bounds) = (null_mut(), null_mut(), RectF::default());
            if GdipCreateFontFamilyFromName(w!("Segoe UI"), null_mut(), &mut family) != Ok {
                return;
            }
            GdipCreatePath(FillModeAlternate, &mut path);
            let place = RectF::default();
            GdipAddPathString(path, letter, 1, family, FontStyleBold.0, side * 0.78, &place, std::ptr::null());
            GdipGetPathWorldBounds(path, &mut bounds, std::ptr::null(), std::ptr::null());
            let mut matrix = null_mut();
            let x = r.left as f32 + (side - bounds.Width) / 2.0 - bounds.X;
            let y = r.top as f32 + (side - bounds.Height) / 2.0 - bounds.Y;
            GdipCreateMatrix2(1.0, 0.0, 0.0, 1.0, x, y, &mut matrix);
            GdipTransformPath(path, matrix);
            self.fill(path, 0xFFFFFF);
            GdipDeleteMatrix(matrix);
            GdipDeletePath(path);
            GdipDeleteFontFamily(family);
        }
    }

    pub fn copy_to(&self, dc: HDC, x: i32, y: i32) {
        let _ = unsafe { BitBlt(dc, x, y, self.width, self.height, Some(self.dc), 0, 0, SRCCOPY) };
    }

    /// Shows a window that has the size and the transparency of this picture.
    pub fn show_as(&self, window: HWND, x: i32, y: i32) {
        let blend =
            BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 240, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        let (at, from, size) = (POINT { x, y }, POINT::default(), SIZE { cx: self.width, cy: self.height });
        unsafe {
            let _ = UpdateLayeredWindow(
                window, None, Some(&at), Some(&size), Some(self.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA,
            );
        }
    }
}

/// The icon of a mode, sharp in every size. `which`: SM_CXSMICON or SM_CXICON.
pub fn mode_icon(which: SYSTEM_METRICS_INDEX, dpi: u32, vietnamese: bool) -> Option<HICON> {
    let side = unsafe { GetSystemMetricsForDpi(which, dpi) };
    let c = Canvas::new(side, side)?;
    c.mode(c.all(), vietnamese);
    unsafe {
        let mask = CreateBitmap(side, side, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: TRUE, hbmMask: mask, hbmColor: c.bitmap, ..Default::default() });
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

/// A picture of the old program, if the new one could not be drawn.
pub fn stored_icon(module: Option<HINSTANCE>, vietnamese: bool) -> HICON {
    unsafe { LoadIconW(module, PCWSTR(if vietnamese { 2 } else { 3 } as *const u16)) }.unwrap_or_default()
}

pub fn set_text(window: HWND, text: &str) {
    let _ = unsafe { SetWindowTextW(window, &HSTRING::from(text)) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors() {
        assert_eq!(colorref(0x123456).0, 0x563412);
        // Texts must be readable in both: the ratio of WCAG, at least 4.5
        let light = |c: Color| {
            let part = |v: u32| {
                let v = (v & 0xFF) as f64 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * part(c >> 16) + 0.7152 * part(c >> 8) + 0.0722 * part(c)
        };
        let ratio = |a, b| {
            let (a, b) = (light(a), light(b));
            (f64::max(a, b) + 0.05) / (f64::min(a, b) + 0.05)
        };
        for p in [LIGHT, DARK] {
            for back in [p.window, p.card, p.control, p.hot] {
                for front in [p.text, p.weak] {
                    assert!(ratio(front, back) >= 4.5, "{front:06X} on {back:06X}");
                }
            }
            for (front, back) in [(p.good, p.card), (p.problem, p.card), (p.on_accent, p.accent)] {
                assert!(ratio(front, back) >= 4.5, "{front:06X} on {back:06X}");
            }
        }
        for v in [true, false] {
            assert!(ratio(0xFFFFFF, mode_color(v)) >= 4.5);
        }
    }
}
