//! UniKey - Vietnamese Keyboard for Windows
//! Copyright (C) 1998-2002 Pham Kim Long
//! Copyright (C) 2026 dangitcntt55-a11y (rewritten in Rust)
//!
//! This program is free software; you can redistribute it and/or modify it under the terms
//! of the GNU General Public License as published by the Free Software Foundation; either
//! version 2 of the License, or (at your option) any later version. It is distributed in the
//! hope that it will be useful, but WITHOUT ANY WARRANTY. See the GNU General Public License
//! for more details.
//!
//! What to do with each key, in normal programs and in games. Nothing here calls the keyboard
//! functions of Windows, so that everything can be tested. Rewritten in Rust in 2026.

#![deny(unsafe_code)]

pub mod around;
pub mod composer;
#[allow(unsafe_code)]
pub mod focus;
pub mod games;
pub mod hook;
pub mod learned;
pub mod link;
#[allow(unsafe_code)]
pub mod mapping;
pub mod modes;
pub mod vk;

/// Names of the text service in Windows: its class, and its entry in the list of keyboards.
pub const SERVICE_CLASS: u128 = 0x5e3c9a14_b7d2_4f68_a1c5_90e4d62f7b38;
pub const SERVICE_PROFILE: u128 = 0xc1f7042d_6e8b_4a93_b25d_37a8e05c914f;
/// The version written in C++ typed even without UniKeyGame. Programs may still have it in
/// memory, so it must never be selected again: this is why the names have changed.
pub const OLD_SERVICE_CLASS: u128 = 0x7d1b6a0e_3c52_4e0b_9b1f_5a6c1e9d3f21;
pub const OLD_SERVICE_PROFILE: u128 = 0x2f4b8c77_91d5_4b6e_8a3d_6e0f7c2b1a54;
