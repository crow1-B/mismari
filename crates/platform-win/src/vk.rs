//! Virtual-key codes and helpers (plain data, usable on any OS for tests).

pub const BACK: u16 = 0x08;
pub const TAB: u16 = 0x09;
pub const RETURN: u16 = 0x0D;
pub const SHIFT: u16 = 0x10;
pub const CONTROL: u16 = 0x11;
pub const MENU: u16 = 0x12;
pub const CAPITAL: u16 = 0x14;
pub const ESCAPE: u16 = 0x1B;
pub const SPACE: u16 = 0x20;
pub const PRIOR: u16 = 0x21;
pub const NEXT: u16 = 0x22;
pub const END: u16 = 0x23;
pub const HOME: u16 = 0x24;
pub const LEFT: u16 = 0x25;
pub const UP: u16 = 0x26;
pub const RIGHT: u16 = 0x27;
pub const DOWN: u16 = 0x28;
pub const INSERT: u16 = 0x2D;
pub const DELETE: u16 = 0x2E;
pub const KEY_0: u16 = 0x30;
pub const KEY_9: u16 = 0x39;
pub const LWIN: u16 = 0x5B;
pub const RWIN: u16 = 0x5C;
pub const APPS: u16 = 0x5D;
pub const NUMLOCK: u16 = 0x90;
pub const SCROLL: u16 = 0x91;
pub const LSHIFT: u16 = 0xA0;
pub const RSHIFT: u16 = 0xA1;
pub const LCONTROL: u16 = 0xA2;
pub const RCONTROL: u16 = 0xA3;
pub const LMENU: u16 = 0xA4;
pub const RMENU: u16 = 0xA5;
/// Unassigned key used to stop a lone Alt press from opening menus.
pub const MASK: u16 = 0xE8;

pub fn is_modifier(vk: u16) -> bool {
    matches!(vk, SHIFT | CONTROL | MENU | LSHIFT | RSHIFT | LCONTROL | RCONTROL | LMENU | RMENU | LWIN | RWIN | CAPITAL | NUMLOCK | SCROLL)
}

pub fn is_alt(vk: u16) -> bool {
    matches!(vk, MENU | LMENU | RMENU)
}

/// Parses a virtual key from a name such as "S", "F7", "Space".
pub fn vk_from_name(name: &str) -> Option<u16> {
    let n = name.trim().to_ascii_uppercase();
    match n.as_str() {
        "SPACE" => return Some(SPACE),
        "TAB" => return Some(TAB),
        "ENTER" | "RETURN" => return Some(RETURN),
        "ESC" | "ESCAPE" => return Some(ESCAPE),
        _ => {}
    }
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u16);
        }
    }
    if let Some(num) = n.strip_prefix('F').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&num) {
            return Some(0x70 + num - 1);
        }
    }
    None
}
