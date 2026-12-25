//! What the hook did in the last seconds, for a report about a doubled letter.
//!
//! The letters typed by the user are never kept: only that it was a letter, and how much was
//! deleted and sent.

use std::collections::VecDeque;
use std::fmt::Write;
use ukcore::hook::Pace;
use ukcore::vk;

const KEEP: usize = 400;
/// ms
const LAST: u32 = 20_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item {
    Window { is_game: bool, pace: Pace, service: bool },
    Click,
    /// `kind`: see `kind_of`. `waited`: ms between the key and the hook
    Key { kind: &'static str, waited: i32, late: bool },
    /// The text service has the key. `ready`: it has already received the marker
    Service { ready: bool },
    /// The control has no TSF: the hook types
    OldEdit,
    /// It works badly in this program: it did not answer, or what it did since the last key
    Silent,
    Trouble { ended: i32, failed: i32 },
    /// Ctrl+Shift+F6
    Convert { back: bool, ok: bool },
    Sent { filler: bool, backs: usize, letters: usize, again: bool, pace: Pace, took: u32, ok: bool },
}

#[derive(Default)]
pub struct Trace(VecDeque<(u32, Item)>);

pub fn kind_of(key: u8) -> &'static str {
    match key {
        b'A'..=b'Z' => "chữ",
        b'0'..=b'9' | vk::NUMPAD0..=vk::NUMPAD9 => "số",
        vk::SPACE => "cách",
        vk::BACK => "xoá",
        vk::RETURN => "enter",
        vk::TAB => "tab",
        _ if vk::is_modifier(key) => "phím phụ",
        _ => "khác",
    }
}

fn yes(on: bool, text: &str) -> &str {
    if on { text } else { "" }
}

impl Trace {
    pub fn add(&mut self, now: u32, item: Item) {
        if self.0.len() == KEEP {
            self.0.pop_front();
        }
        self.0.push_back((now, item));
    }

    pub fn text(&self, now: u32) -> String {
        let mut s = String::new();
        for (time, item) in self.0.iter().filter(|i| now.wrapping_sub(i.0) <= LAST) {
            let _ = write!(s, "{:>7} ms  ", -(now.wrapping_sub(*time) as i64));
            let _ = match *item {
                Item::Window { is_game, pace, service } => {
                    write!(s, "cửa sổ mới: {}{pace:?}{}", yes(is_game, "game, "), yes(service, ", được dùng TSF"))
                }
                Item::Click => write!(s, "bấm chuột"),
                Item::Key { kind, waited, late } => {
                    write!(s, "phím {kind}, chờ {waited} ms{}", yes(late, ", QUÁ TRỄ"))
                }
                Item::Service { ready } => write!(s, "  TSF gõ{}", yes(!ready, ", chưa trả lời")),
                Item::OldEdit => write!(s, "  ô nhập kiểu cũ, không có TSF"),
                Item::Silent => write!(s, "  TSF KHÔNG TRẢ LỜI"),
                Item::Trouble { ended, failed } => write!(s, "  TSF: chương trình ngắt {ended} từ, {failed} lần lỗi"),
                Item::Convert { back, ok } => {
                    write!(s, "  {} dấu cả đoạn{}", if back { "bỏ" } else { "thêm" }, yes(!ok, ", KHÔNG ĐƯỢC"))
                }
                Item::Sent { filler, backs, letters, again, pace, took, ok } => write!(
                    s,
                    "  gửi{} {backs} lần xoá, {letters} chữ{}, {pace:?}, mất {took} ms{}",
                    yes(filler, " ký tự đệm,"),
                    yes(again, ", gửi lại phím"),
                    yes(!ok, ", THẤT BẠI")
                ),
            };
            s.push_str("\r\n");
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_last_seconds() {
        let mut t = Trace::default();
        for i in 0..1000 {
            t.add(i * 100, Item::Click);
        }
        assert_eq!(t.0.len(), KEEP);
        assert_eq!(t.text(99_900).lines().count(), 201);
        // the clock of Windows starts again after 49 days
        t.add(u32::MAX, Item::Service { ready: false });
        assert_eq!(t.text(9), "    -10 ms  " .to_string() + "  TSF gõ, chưa trả lời\r\n");
    }
}
