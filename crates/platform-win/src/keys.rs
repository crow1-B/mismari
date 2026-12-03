//! Modifier state and key-to-character translation.

use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::vk::{CAPITAL, CONTROL, LWIN, MENU, RWIN, SHIFT};

#[derive(Debug, Clone, Copy, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
}

fn down(vk: u16) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

/// Modifier keys physically held right now.
pub fn mods() -> Mods {
    Mods { shift: down(SHIFT), ctrl: down(CONTROL), alt: down(MENU), win: down(LWIN) || down(RWIN) }
}

/// The character this key produces in the foreground app's keyboard layout,
/// without disturbing dead-key state. `None` for non-character keys.
pub fn translate(vk: u16, scan: u16) -> Option<char> {
    let mut state = [0u8; 256];
    let m = mods();
    if m.shift {
        state[SHIFT as usize] = 0x80;
    }
    if m.ctrl {
        state[CONTROL as usize] = 0x80;
    }
    if m.alt {
        state[MENU as usize] = 0x80;
    }
    if unsafe { GetKeyState(CAPITAL as i32) } & 1 != 0 {
        state[CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 8];
    let n = unsafe {
        let fg = GetForegroundWindow();
        let tid = GetWindowThreadProcessId(fg, None);
        let layout = GetKeyboardLayout(tid);
        // Flag 0x4: don't change keyboard state (Windows 10 1607+), so dead
        // keys keep working in the app being typed into.
        ToUnicodeEx(vk as u32, scan as u32, &state, &mut buf, 0x4, Some(layout))
    };
    if n == 1 {
        char::from_u32(buf[0] as u32)
    } else {
        None
    }
}
