//! Global low-level keyboard/mouse hooks and focus-change events.
//!
//! All callbacks run on the thread that installed them, inside its message
//! loop. They must return quickly: Windows silently removes a low-level hook
//! that takes too long.

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, MSG, WM_APP, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, HHOOK, KBDLLHOOKSTRUCT,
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
type FocusCb = Box<dyn FnMut(FocusChange)>;

/// Where the mouse hook thread posts button presses, and as which message.
static MOUSE_HWND: AtomicIsize = AtomicIsize::new(0);
static MOUSE_MSG: AtomicU32 = AtomicU32::new(0);
static MOUSE_THREAD: AtomicU32 = AtomicU32::new(0);
const MSG_REHOOK: u32 = WM_APP + 1;

/// Timestamp (GetTickCount) of the last event either hook saw.
static LAST_EVENT: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static KEY_CB: RefCell<Option<KeyCb>> = RefCell::new(None);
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

/// Posts `WM_APP + msg` to `notify_hwnd` on every mouse button press,
/// system-wide, with the screen position packed into lParam (see
/// [`unpack_point`]). The hook runs on its own thread, so a busy UI thread
/// never makes the mouse pointer stutter.
pub fn install_mouse(notify_hwnd: isize, msg: u32) {
    MOUSE_HWND.store(notify_hwnd, Ordering::Relaxed);
    MOUSE_MSG.store(WM_APP + msg, Ordering::Relaxed);
    let _ = std::thread::Builder::new().name("mouse-hook".into()).spawn(|| unsafe {
        MOUSE_THREAD.store(windows::Win32::System::Threading::GetCurrentThreadId(), Ordering::Relaxed);
        let mut hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0).ok();
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if m.message == MSG_REHOOK {
                if let Some(h) = hook.take() {
                    let _ = UnhookWindowsHookEx(h);
                }
                hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0).ok();
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    });
}

pub fn unpack_point(lparam: isize) -> (i32, i32) {
    ((lparam & 0xFFFF_FFFF) as u32 as i32, ((lparam >> 32) & 0xFFFF_FFFF) as u32 as i32)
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
    HOOKS.with(|v| v.borrow_mut().push(k));
    let t = MOUSE_THREAD.load(Ordering::Relaxed);
    if t != 0 {
        unsafe {
            let _ = PostThreadMessageW(t, MSG_REHOOK, WPARAM(0), LPARAM(0));
        }
    }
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
            let hwnd = MOUSE_HWND.load(Ordering::Relaxed);
            if hwnd != 0 {
                let packed = (m.pt.x as u32 as u64) | ((m.pt.y as u32 as u64) << 32);
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd as *mut c_void)),
                        MOUSE_MSG.load(Ordering::Relaxed),
                        WPARAM(0),
                        LPARAM(packed as isize),
                    );
                }
            }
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
