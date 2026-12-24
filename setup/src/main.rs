//! One file with everything. It asks once, writes the files as administrator, and starts UniKey.

#![windows_subsystem = "windows"]

use std::process::{exit, Command};
use ukinstall::admin::{install_program, Place};
use ukinstall::{dialog, user, DLL, EXE, GUIDE, LICENSES, SOURCES, TEST};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_ICONWARNING};

const ADMIN: &str = "--admin";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FILES: [(&str, &[u8]); 5] = [
    (EXE, include_bytes!(env!("FILE_EXE"))),
    (DLL, include_bytes!(env!("FILE_DLL"))),
    (GUIDE, include_bytes!(env!("FILE_GUIDE"))),
    (LICENSES, include_bytes!(env!("FILE_LICENSES"))),
    (SOURCES, include_bytes!(env!("FILE_SOURCES"))),
];

fn main() {
    let Some(place) = Place::get() else { exit(1) };
    if std::env::args().nth(1).as_deref() == Some(ADMIN) {
        exit(install_program(&place, &FILES, VERSION).is_err() as i32);
    }
    exit(!setup(&place) as i32);
}

fn setup(place: &Place) -> bool {
    let old = place.version();
    let title = match &old {
        Some(old) if old != VERSION => format!("Cập nhật UniKey Telex từ {old} lên {VERSION}?"),
        Some(_) => format!("Cài lại UniKey Telex {VERSION}?"),
        None => format!("Cài UniKey Telex {VERSION}?"),
    };
    let text = "Bộ gõ tiếng Việt kiểu Telex, bảng mã Unicode. Đây là bản viết lại từ mã nguồn mở UniKey của Phạm Kim Long, không phải bản chính thức của unikey.org.\n\nWindows sẽ hỏi quyền Administrator một lần. Gỡ được bất cứ lúc nào trong Settings, mục Installed apps.";
    let button = if old.is_some() { "Cập nhật" } else { "Cài đặt" };
    let start = old.is_none() || user::auto_start().is_some();
    let Some(start) = dialog::ask(&title, text, button, "Chạy UniKey cùng Windows", start) else { return false };

    // A version that is running goes on until the new one is ready
    if !user::as_admin(ADMIN) {
        dialog::message("Chưa cài được UniKey.", MB_ICONWARNING);
        return false;
    }
    let keyboard = user::add_keyboard();
    user::set_auto_start(start.then(|| place.exe()).as_deref());
    if !user::stop_running() {
        dialog::message("Đã cài xong, nhưng bản UniKey cũ vẫn đang chạy. Hãy thoát nó ở góc màn hình, rồi mở UniKey Telex trong menu Start.", MB_ICONWARNING);
        return true;
    }
    let mut text = String::from("Đã cài xong UniKey.\n\nHãy đóng rồi mở lại các chương trình đang mở (trình duyệt, Discord, Word…) để gõ không bị double chữ.");
    if !keyboard {
        text += "\n\nWindows chưa thêm được bàn phím UniKey Telex (TSF), nên UniKey tạm gõ theo kiểu cũ.";
    }
    let started = Command::new(place.exe()).spawn().is_ok();
    if !started {
        text += "\n\nHãy mở UniKey Telex trong menu Start.";
    }
    dialog::message(&text, MB_ICONINFORMATION);
    started || TEST
}
