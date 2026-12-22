//! Typing into the focused app with SendInput.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
};

use crate::vk as keys;

/// Tag on every event we inject, so our own hook can recognise and ignore it.
pub const MAGIC: usize = 0x4D49_534D;

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MAGIC } },
    }
}

fn send(inputs: &[INPUT]) -> bool {
    if inputs.is_empty() {
        return true;
    }
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// Deletes `deletes` characters after the caret and `backspaces` before it,
/// then types `text`. Sent as one batch so it can't interleave with the
/// user's own typing.
pub fn replace_word(backspaces: usize, deletes: usize, text: &str) -> bool {
    let mut inputs = Vec::with_capacity((backspaces + deletes) * 2 + text.len() * 2);
    for _ in 0..deletes {
        inputs.push(key(keys::DELETE, 0, KEYEVENTF_EXTENDEDKEY));
        inputs.push(key(keys::DELETE, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP));
    }
    for _ in 0..backspaces {
        inputs.push(key(keys::BACK, 0, KEYBD_EVENT_FLAGS(0)));
        inputs.push(key(keys::BACK, 0, KEYEVENTF_KEYUP));
    }
    for unit in text.encode_utf16() {
        inputs.push(key(0, unit, KEYEVENTF_UNICODE));
        inputs.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
    }
    send(&inputs)
}

/// Taps an unassigned key so that releasing Alt after a swallowed Alt+digit
/// doesn't count as a lone Alt press (which would open the app's menu bar).
pub fn mask_key() {
    send(&[key(keys::MASK, 0, KEYBD_EVENT_FLAGS(0)), key(keys::MASK, 0, KEYEVENTF_KEYUP)]);
}
