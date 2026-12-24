//! Virtual keys of Windows.

pub const BACK: u8 = 0x08;
pub const TAB: u8 = 0x09;
pub const RETURN: u8 = 0x0D;
pub const SHIFT: u8 = 0x10;
pub const CONTROL: u8 = 0x11;
pub const MENU: u8 = 0x12;
pub const CAPITAL: u8 = 0x14;
pub const ESCAPE: u8 = 0x1B;
pub const SPACE: u8 = 0x20;
pub const LWIN: u8 = 0x5B;
pub const RWIN: u8 = 0x5C;
pub const NUMPAD0: u8 = 0x60;
pub const NUMPAD9: u8 = 0x69;
pub const DIVIDE: u8 = 0x6F;
pub const F5: u8 = 0x74;
pub const F6: u8 = 0x75;
pub const F7: u8 = 0x76;
pub const F8: u8 = 0x77;
pub const F9: u8 = 0x78;
pub const NUMLOCK: u8 = 0x90;
pub const SCROLL: u8 = 0x91;
pub const LSHIFT: u8 = 0xA0;
pub const RSHIFT: u8 = 0xA1;
pub const LCONTROL: u8 = 0xA2;
pub const RCONTROL: u8 = 0xA3;
pub const LMENU: u8 = 0xA4;
pub const RMENU: u8 = 0xA5;
/// `/` on the US keyboard
pub const OEM_2: u8 = 0xBF;
/// `` ` ``
pub const OEM_3: u8 = 0xC0;
/// `[`
pub const OEM_4: u8 = 0xDB;
/// `]`
pub const OEM_6: u8 = 0xDD;
/// Text sent by a program
pub const PACKET: u8 = 0xE7;

pub fn is_ctrl(vk: u8) -> bool {
    matches!(vk, CONTROL | LCONTROL | RCONTROL)
}

pub fn is_shift(vk: u8) -> bool {
    matches!(vk, SHIFT | LSHIFT | RSHIFT)
}

pub fn is_alt(vk: u8) -> bool {
    matches!(vk, MENU | LMENU | RMENU)
}

pub fn is_modifier(vk: u8) -> bool {
    is_ctrl(vk) || is_shift(vk) || is_alt(vk) || matches!(vk, LWIN | RWIN | CAPITAL | NUMLOCK | SCROLL)
}

/// Writes a character, on the US keyboard.
pub fn is_character(vk: u8) -> bool {
    matches!(vk, SPACE | b'0'..=b'9' | b'A'..=b'Z' | NUMPAD0..=DIVIDE | 0xBA..=0xC0 | 0xDB..=0xDE | 0xE2)
}

pub fn is_letter(vk: u8) -> bool {
    vk.is_ascii_uppercase()
}
