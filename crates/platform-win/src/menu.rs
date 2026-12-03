//! Right-click popup menus.

use windows::core::PCWSTR;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, TrackPopupMenu, HMENU, MF_CHECKED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

use crate::wide;
use crate::window::Window;

#[derive(Debug, Clone)]
pub enum Item {
    Action { id: u32, text: String, checked: bool },
    Separator,
    Submenu { text: String, items: Vec<Item> },
}

impl Item {
    pub fn action(id: u32, text: &str) -> Item {
        Item::Action { id, text: text.into(), checked: false }
    }
    pub fn check(id: u32, text: &str, checked: bool) -> Item {
        Item::Action { id, text: text.into(), checked }
    }
}

fn build(items: &[Item]) -> Option<HMENU> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for item in items {
            match item {
                Item::Action { id, text, checked } => {
                    let flags = if *checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                    let w = wide(text);
                    let _ = AppendMenuW(menu, flags, *id as usize, PCWSTR(w.as_ptr()));
                }
                Item::Separator => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
                Item::Submenu { text, items } => {
                    if let Some(sub) = build(items) {
                        let w = wide(text);
                        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
                    }
                }
            }
        }
        Some(menu)
    }
}

/// Shows the menu at the mouse pointer and returns the chosen item's id.
/// Runs a modal loop: other messages are dispatched while it is open.
pub fn popup(owner: &Window, items: &[Item]) -> Option<u32> {
    let menu = build(items)?;
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
        // Needed so the menu closes when clicking elsewhere.
        owner.set_foreground();
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, pt.x, pt.y, None, owner.hwnd(), None);
        let _ = PostMessageW(Some(owner.hwnd()), WM_NULL, Default::default(), Default::default());
        let _ = DestroyMenu(menu);
        (cmd.0 > 0).then_some(cmd.0 as u32)
    }
}
