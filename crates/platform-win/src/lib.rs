//! Everything that talks to Windows. The app crate only sees plain Rust types
//! (events, rects, key codes), so the rest of the code stays OS-agnostic and
//! testable. Only `vk` and `Rect` exist on other platforms (for tests).

#[cfg(windows)]
pub mod caret;
#[cfg(windows)]
pub mod hooks;
#[cfg(windows)]
pub mod inject;
#[cfg(windows)]
pub mod keys;
#[cfg(windows)]
pub mod menu;
#[cfg(windows)]
pub mod sys;
#[cfg(windows)]
pub mod tray;
pub mod vk;
#[cfg(windows)]
pub mod window;

/// Screen rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn new(left: i32, top: i32, right: i32, bottom: i32) -> Rect {
        Rect { left, top, right, bottom }
    }
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    #[cfg(windows)]
    pub(crate) fn from_win(r: windows::Win32::Foundation::RECT) -> Rect {
        Rect::new(r.left, r.top, r.right, r.bottom)
    }
}

/// UTF-16, NUL-terminated.
#[cfg(windows)]
pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
