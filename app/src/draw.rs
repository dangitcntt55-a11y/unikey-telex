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
/// PixelFormat32bppARGB: the colours as they are, which is what an icon needs.
const STRAIGHT: i32 = 0x26200A;

/// 0xRRGGBB
pub type Color = u32;

/// Of the sign of a mode, everywhere: from the corner at the bottom left to the one at the top right.
fn mode_colors(vietnamese: bool) -> [Color; 2] {
    if vietnamese { [0xB5062F, 0xFF7055] } else { [0x1240A0, 0x52A8F8] }
}

/// The accent over the V
const GOLD: Color = 0xFDBA31;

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
        Canvas::with_format(width, height, PREMULTIPLIED)
    }

    fn with_format(width: i32, height: i32, format: i32) -> Option<Canvas> {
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
            let path = round_path(x, y, w, h, d);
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

    /// The sign of the mode, also the icon of the program: V with an accent, or E, in a square.
    /// Also right on a transparent picture.
    pub fn mode(&self, r: RECT, vietnamese: bool) {
        let side = (r.right - r.left) as f32;
        let (left, top) = (r.left as f32, r.top as f32);
        // Thicker where there are few pixels
        let thick = 1.0 + ((32.0 - side) / 16.0).clamp(0.0, 1.0) * 0.15;
        let [from, to] = mode_colors(vietnamese);
        unsafe {
            let _ = GdiFlush();
            let (tile, mut brush) = (round_path(left, top, side, side, side * 0.4), null_mut());
            let (p, q) = (PointF { X: left, Y: top + side }, PointF { X: left + side, Y: top });
            GdipCreateLineBrush(&p, &q, 0xFF000000 | from, 0xFF000000 | to, WrapModeTileFlipXY, &mut brush);
            GdipFillPath(self.graphics, brush.cast(), tile);
            GdipDeleteBrush(brush.cast());
            GdipDeletePath(tile);
        }
        let strokes = |color, strokes: &[[f32; 6]], thick: f32| unsafe {
            let mut path = null_mut();
            GdipCreatePath(FillModeWinding, &mut path);
            for &[x1, y1, r1, x2, y2, r2] in strokes {
                let end = |x, y, r| (left + x * side, top + y * side, r * side * thick);
                add_stroke(path, end(x1, y1, r1), end(x2, y2, r2));
            }
            self.fill(path, color);
            GdipDeletePath(path);
        };
        if vietnamese {
            strokes(0xFFFFFF, &[[0.296, 0.35, 0.066, 0.5, 0.765, 0.084], [0.704, 0.35, 0.066, 0.5, 0.765, 0.084]], thick);
            strokes(GOLD, &[[0.672, 0.208, 0.022, 0.768, 0.135, 0.04]], thick);
        } else {
            let (l, r, t, b, w) = (0.36, 0.665, 0.275, 0.725, 0.066);
            strokes(0xFFFFFF, &[[l, t, w, l, b, w], [l, t, w, r, t, w], [l, 0.5, w, r - 0.04, 0.5, w], [l, b, w, r, b, w]], thick);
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

/// A rectangle whose corners are quarters of circles with the diameter `d`.
unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, d: f32) -> *mut GpPath {
    let mut path = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

/// A stroke with round ends, each with its own middle and radius: (x, y, r).
unsafe fn add_stroke(path: *mut GpPath, a: (f32, f32, f32), b: (f32, f32, f32)) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let to = dy.atan2(dx).to_degrees();
    let side = ((a.2 - b.2) / dx.hypot(dy)).acos().to_degrees();
    let arc = |(x, y, r): (f32, f32, f32), start, sweep| {
        GdipAddPathArc(path, x - r, y - r, 2.0 * r, 2.0 * r, start, sweep);
    };
    GdipStartPathFigure(path);
    arc(b, to - side, 2.0 * side);
    arc(a, to + side, 360.0 - 2.0 * side);
    GdipClosePathFigure(path);
}

/// The icon of a mode, sharp in every size. `which`: SM_CXSMICON or SM_CXICON.
pub fn mode_icon(which: SYSTEM_METRICS_INDEX, dpi: u32, vietnamese: bool) -> Option<HICON> {
    let side = unsafe { GetSystemMetricsForDpi(which, dpi) };
    let c = Canvas::with_format(side, side, STRAIGHT)?;
    c.mode(c.all(), vietnamese);
    unsafe {
        let mask = CreateBitmap(side, side, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: TRUE, hbmMask: mask, hbmColor: c.bitmap, ..Default::default() });
        let _ = DeleteObject(mask.into());
        icon.ok()
    }
}

/// The same picture from the program file, if it could not be drawn.
pub fn stored_icon(module: Option<HINSTANCE>, vietnamese: bool) -> HICON {
    unsafe { LoadIconW(module, PCWSTR(if vietnamese { 1 } else { 2 } as *const u16)) }.unwrap_or_default()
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
        // Large signs: at least 3. The ends of the letters are at 7/10 of the way at most.
        for v in [true, false] {
            let [a, b] = mode_colors(v);
            let part = |i: u32| ((a >> i & 0xFF) * 3 + (b >> i & 0xFF) * 7) / 10 << i;
            assert!(ratio(0xFFFFFF, part(16) | part(8) | part(0)) >= 3.0);
        }
    }

    const SIZES: [i32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];

    /// The pixels from the top left, 0xAARRGGBB
    fn drawn(side: i32, vietnamese: bool) -> (Canvas, Vec<u32>) {
        let c = Canvas::with_format(side, side, STRAIGHT).unwrap();
        c.mode(c.all(), vietnamese);
        let mut pixels = vec![0u32; (side * side) as usize];
        for (i, p) in pixels.iter_mut().enumerate() {
            unsafe { GdipBitmapGetPixel(c.image, i as i32 % side, i as i32 / side, p) };
        }
        (c, pixels)
    }

    /// One picture of an .ico file: lines from the bottom, then a mask that nobody needs now.
    fn dib(side: i32, pixels: &[u32]) -> Vec<u8> {
        let mask = (side as usize).div_ceil(32) * 4 * side as usize;
        let mut d = Vec::new();
        for v in [40, side as u32, 2 * side as u32, 1 | 32 << 16, 0, pixels.len() as u32 * 4 + mask as u32, 0, 0, 0, 0] {
            d.extend(v.to_le_bytes());
        }
        for line in pixels.chunks(side as usize).rev() {
            d.extend(line.iter().flat_map(|p| p.to_le_bytes()));
        }
        d.resize(d.len() + mask, 0);
        d
    }

    fn png(c: &Canvas) -> Vec<u8> {
        let file = std::env::temp_dir().join(format!("unikey-icon-{}.png", std::process::id()));
        let encoder = windows::core::GUID::from_u128(0x557CF406_1A04_11D3_9A73_0000F81EF32E);
        let r = unsafe { GdipSaveImageToFile(c.image.cast(), &HSTRING::from(file.as_path()), &encoder, std::ptr::null()) };
        assert_eq!(r, Ok);
        let data = std::fs::read(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        data
    }

    fn ico(sizes: &[i32], vietnamese: bool) -> Vec<u8> {
        let pictures: Vec<_> = sizes
            .iter()
            .map(|&side| {
                let (c, pixels) = drawn(side, vietnamese);
                (side, if side < 64 { dib(side, &pixels) } else { png(&c) })
            })
            .collect();
        let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
        let mut at = file.len() + 16 * sizes.len();
        for (side, data) in &pictures {
            let side = *side as u8; // 0 is 256
            file.extend([side, side, 0, 0, 1, 0, 32, 0]);
            file.extend((data.len() as u32).to_le_bytes());
            file.extend((at as u32).to_le_bytes());
            at += data.len();
        }
        pictures.iter().for_each(|(_, data)| file.extend(data));
        file
    }

    /// The icons of the program files are the same picture as the drawn ones.
    /// After a change of the drawing, UNIKEY_ICONS=1 writes them again.
    #[test]
    fn icon_files() {
        for (name, sizes, vietnamese) in [("unikey.ico", &SIZES[..], true), ("english.ico", &SIZES[..4], false)] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("res").join(name);
            if std::env::var_os("UNIKEY_ICONS").is_some() {
                std::fs::write(&path, ico(sizes, vietnamese)).unwrap();
            }
            let file = std::fs::read(&path).unwrap();
            let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!(file[4] as usize, sizes.len(), "{name}");
            for (i, &side) in sizes.iter().enumerate() {
                let entry = 6 + 16 * i;
                let (size, at) = (word(entry + 8), word(entry + 12));
                assert_eq!(file[entry], side as u8, "{name}");
                let data = &file[at..at + size];
                if side >= 64 {
                    assert!(data.starts_with(b"\x89PNG"), "{name} {side}");
                    continue; // the same drawing, but another Windows may pack it in another way
                }
                // GDI+ of another Windows may round in another way
                let new = dib(side, &drawn(side, vietnamese).1);
                assert_eq!(new.len(), size, "{name} {side}");
                let far = new.iter().zip(data).filter(|(a, b)| a.abs_diff(**b) > 16).count();
                assert!(far * 100 <= size, "{name} {side}: {far} of {size} bytes; write the icons again with UNIKEY_ICONS=1");
            }
        }
    }

    #[test]
    fn signs() {
        for side in SIZES {
            let at = |p: &[u32], x: f32, y: f32| p[(y * side as f32) as usize * side as usize + (x * side as f32) as usize];
            let (v, e) = (drawn(side, true).1, drawn(side, false).1);
            for p in [&v, &e] {
                // Round corners, and a full square between them
                assert_eq!(p[0] >> 24, 0, "{side}");
                assert_eq!(at(p, 0.5, 0.0) >> 24, 255, "{side}");
            }
            // Light where the letters are, not next to them
            let white = |c: u32| c >> 8 & 0xFF > 0xD0 && c & 0xFF > 0xD0;
            assert!(white(at(&v, 0.5, 0.77)) && !white(at(&v, 0.5, 0.4)), "{side}");
            assert!(white(at(&e, 0.36, 0.4)) && !white(at(&e, 0.6, 0.39)), "{side}");
            // V is red and E is blue: they must differ even where the letters are too small to read
            let (red, blue) = (|c: u32| c >> 16 & 0xFF, |c: u32| c & 0xFF);
            for (x, y) in [(0.1, 0.5), (0.9, 0.5), (0.5, 0.95)] {
                assert!(red(at(&v, x, y)) > blue(at(&v, x, y)) + 80, "{side}");
                assert!(blue(at(&e, x, y)) > red(at(&e, x, y)) + 80, "{side}");
            }
            // Only the V has an accent
            let gold = |p: &[u32]| p.iter().filter(|&&c| red(c) > 0xE8 && blue(c) < 0x50 && c >> 8 & 0xFF > 0x90).count();
            assert!(gold(&v) > 0 && gold(&e) == 0, "{side}: {}", gold(&v));
        }
    }
}
