//! Global low-level keyboard/mouse hooks and focus-change events.
//!
//! All callbacks run on the thread that installed them, inside its message
//! loop. They must return quickly: Windows silently removes a low-level hook
//! that takes too long.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, SetWindowsHookExW, UnhookWindowsHookEx, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_XBUTTONDOWN,
};

use crate::inject::MAGIC;

#[derive(Debug, Clone, Copy)]
pub struct KeyEvent {
    pub vk: u16,
    pub scan: u16,
    pub down: bool,
    /// Synthesised by some program (not a physical key press).
    pub injected: bool,
    /// Synthesised by us (see `inject`); always pass these through untouched.
    pub ours: bool,
    /// Alt was held when this event happened.
    pub alt: bool,
    pub extended: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Pass,
    Swallow,
}

#[derive(Debug, Clone, Copy)]
pub enum FocusChange {
    Foreground(isize),
    Focus(isize),
}

type KeyCb = Box<dyn FnMut(&KeyEvent) -> Action>;
type MouseCb = Box<dyn FnMut(i32, i32)>;
type FocusCb = Box<dyn FnMut(FocusChange)>;

/// Timestamp (GetTickCount) of the last event either hook saw.
static LAST_EVENT: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static KEY_CB: RefCell<Option<KeyCb>> = RefCell::new(None);
    static MOUSE_CB: RefCell<Option<MouseCb>> = RefCell::new(None);
    static FOCUS_CB: RefCell<Option<FocusCb>> = RefCell::new(None);
    static HOOKS: RefCell<Vec<HHOOK>> = const { RefCell::new(Vec::new()) };
}

/// Calls `cb` for every key event system-wide (except in windows of
/// elevated apps, which Windows hides from non-elevated hooks).
pub fn install_keyboard(cb: impl FnMut(&KeyEvent) -> Action + 'static) -> windows::core::Result<()> {
    KEY_CB.with(|c| *c.borrow_mut() = Some(Box::new(cb)));
    let h = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0)? };
    HOOKS.with(|v| v.borrow_mut().push(h));
    Ok(())
}

/// Calls `cb(x, y)` on every mouse button press, system-wide.
pub fn install_mouse(cb: impl FnMut(i32, i32) + 'static) -> windows::core::Result<()> {
    MOUSE_CB.with(|c| *c.borrow_mut() = Some(Box::new(cb)));
    let h = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0)? };
    HOOKS.with(|v| v.borrow_mut().push(h));
    Ok(())
}

/// Foreground-window and keyboard-focus changes in other processes.
pub fn install_focus(cb: impl FnMut(FocusChange) + 'static) {
    FOCUS_CB.with(|c| *c.borrow_mut() = Some(Box::new(cb)));
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    unsafe {
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(win_event_proc), 0, 0, flags);
        SetWinEventHook(EVENT_OBJECT_FOCUS, EVENT_OBJECT_FOCUS, None, Some(win_event_proc), 0, 0, flags);
    }
}

/// True when Windows has had input recently that our hooks never saw, which
/// happens if it dropped them (it does so silently when a hook is too slow,
/// e.g. while the PC is under heavy load).
pub fn seem_dead() -> bool {
    let last = LAST_EVENT.load(Ordering::Relaxed);
    let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    if last == 0 || !unsafe { GetLastInputInfo(&mut li) }.as_bool() {
        return false;
    }
    li.dwTime.wrapping_sub(last) as i32 > 5000
}

/// Removes and re-adds the keyboard and mouse hooks, keeping the callbacks.
pub fn reinstall() -> windows::core::Result<()> {
    uninstall_all();
    LAST_EVENT.store(0, Ordering::Relaxed);
    let k = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0)? };
    let m = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0)? };
    HOOKS.with(|v| v.borrow_mut().extend([k, m]));
    Ok(())
}

pub fn uninstall_all() {
    HOOKS.with(|v| {
        for h in v.borrow_mut().drain(..) {
            unsafe {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    });
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        LAST_EVENT.store(k.time, Ordering::Relaxed);
        let ev = KeyEvent {
            vk: k.vkCode as u16,
            scan: k.scanCode as u16,
            down: (k.flags & LLKHF_UP).0 == 0,
            injected: (k.flags & LLKHF_INJECTED).0 != 0,
            ours: k.dwExtraInfo == MAGIC,
            alt: (k.flags & LLKHF_ALTDOWN).0 != 0,
            extended: (k.flags & LLKHF_EXTENDED).0 != 0,
        };
        let action = KEY_CB.with(|c| match c.try_borrow_mut() {
            Ok(mut cb) => cb.as_mut().map_or(Action::Pass, |f| f(&ev)),
            Err(_) => Action::Pass,
        });
        if action == Action::Swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        LAST_EVENT.store(m.time, Ordering::Relaxed);
        let msg = wparam.0 as u32;
        if matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN) {
            MOUSE_CB.with(|c| {
                if let Ok(mut cb) = c.try_borrow_mut() {
                    if let Some(f) = cb.as_mut() {
                        f(m.pt.x, m.pt.y);
                    }
                }
            });
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    let change =
        if event == EVENT_SYSTEM_FOREGROUND { FocusChange::Foreground(hwnd.0 as isize) } else { FocusChange::Focus(hwnd.0 as isize) };
    FOCUS_CB.with(|c| {
        if let Ok(mut cb) = c.try_borrow_mut() {
            if let Some(f) = cb.as_mut() {
                f(change);
            }
        }
    });
}
