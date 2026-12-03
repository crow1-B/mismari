//! Windows: a hidden main window for timers/tray/app messages, and
//! per-pixel-alpha overlay windows that never take focus.

use std::cell::RefCell;
use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, TrackMouseEvent, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, CREATESTRUCTW, GWLP_USERDATA, HWND_TOPMOST,
    IDC_ARROW, IDC_HAND, MA_NOACTIVATE, MSG, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA,
    WINDOW_EX_STYLE, WM_APP, WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::{wide, Rect};

const WM_MOUSELEAVE: u32 = 0x02A3;

/// Tray icon notifications arrive as this message.
pub(crate) const TRAY_CALLBACK: u32 = WM_APP + 0x3F00;

#[derive(Debug, Clone, Copy)]
pub enum TrayMouse {
    Left,
    Right,
    Double,
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    MouseMove {
        x: i32,
        y: i32,
    },
    MouseLeave,
    LeftDown {
        x: i32,
        y: i32,
    },
    LeftUp {
        x: i32,
        y: i32,
    },
    RightUp {
        x: i32,
        y: i32,
    },
    CaptureLost,
    Timer(usize),
    Hotkey(i32),
    /// Posted with [`Window::post`]: `WM_APP + id`.
    User {
        id: u32,
        wparam: usize,
        lparam: isize,
    },
    Tray(TrayMouse),
    TaskbarCreated,
    EndSession,
}

/// Returns true when the event was handled.
pub type Handler = Box<dyn FnMut(Event) -> bool>;

struct Slot {
    handler: RefCell<Handler>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window(HWND);

thread_local! {
    static REGISTERED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(PCWSTR(wide("TaskbarCreated").as_ptr())) };
}

fn register_class(name: &str, hand_cursor: bool) {
    let done = REGISTERED.with(|r| r.borrow().iter().any(|n| n == name));
    if done {
        return;
    }
    let wname = wide(name);
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        let cursor = LoadCursorW(None, if hand_cursor { IDC_HAND } else { IDC_ARROW }).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hCursor: cursor,
            lpszClassName: PCWSTR(wname.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);
    }
    REGISTERED.with(|r| r.borrow_mut().push(name.to_string()));
}

fn create(class: &str, ex: WINDOW_EX_STYLE, hand: bool, handler: Handler) -> windows::core::Result<Window> {
    register_class(class, hand);
    let slot = Box::into_raw(Box::new(Slot { handler: RefCell::new(handler) }));
    let wclass = wide(class);
    let hwnd = unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        CreateWindowExW(
            ex,
            PCWSTR(wclass.as_ptr()),
            PCWSTR(wclass.as_ptr()),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(hinst.into()),
            Some(slot as *const c_void),
        )
    };
    match hwnd {
        Ok(h) => Ok(Window(h)),
        Err(e) => {
            drop(unsafe { Box::from_raw(slot) });
            Err(e)
        }
    }
}

/// Hidden window that owns the tray icon, timers, hotkeys and app messages.
pub fn create_main(class: &str, handler: Handler) -> windows::core::Result<Window> {
    create(class, WS_EX_TOOLWINDOW, false, handler)
}

/// Always-on-top, click-through-where-transparent window that never takes
/// keyboard focus, so clicking it leaves the caret in the app you type in.
pub fn create_overlay(class: &str, handler: Handler) -> windows::core::Result<Window> {
    create(class, WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, true, handler)
}

fn lparam_xy(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, ((l.0 >> 16) & 0xFFFF) as i16 as i32)
}

fn translate(msg: u32, w: WPARAM, l: LPARAM) -> Option<Event> {
    let (x, y) = lparam_xy(l);
    Some(match msg {
        WM_MOUSEMOVE => Event::MouseMove { x, y },
        WM_MOUSELEAVE => Event::MouseLeave,
        WM_LBUTTONDOWN => Event::LeftDown { x, y },
        WM_LBUTTONUP => Event::LeftUp { x, y },
        WM_RBUTTONUP => Event::RightUp { x, y },
        WM_CAPTURECHANGED => Event::CaptureLost,
        WM_TIMER => Event::Timer(w.0),
        WM_HOTKEY => Event::Hotkey(w.0 as i32),
        WM_ENDSESSION if w.0 != 0 => Event::EndSession,
        TRAY_CALLBACK => match (l.0 & 0xFFFF) as u32 {
            WM_LBUTTONUP => Event::Tray(TrayMouse::Left),
            WM_RBUTTONUP | WM_CONTEXTMENU => Event::Tray(TrayMouse::Right),
            WM_LBUTTONDBLCLK => Event::Tray(TrayMouse::Double),
            _ => return None,
        },
        m if (WM_APP..TRAY_CALLBACK).contains(&m) => Event::User { id: m - WM_APP, wparam: w.0, lparam: l.0 },
        m if m == TASKBAR_CREATED.with(|t| *t) => Event::TaskbarCreated,
        _ => return None,
    })
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = &*(l.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, w, l);
        }
        if msg == WM_MOUSEACTIVATE {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        let slot = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Slot;
        if msg == WM_NCDESTROY {
            if !slot.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(slot));
            }
            return DefWindowProcW(hwnd, msg, w, l);
        }
        if !slot.is_null() {
            if let Some(ev) = translate(msg, w, l) {
                // Re-entrant calls (e.g. a message sent while the handler is
                // running) fall through to the default handling.
                if let Ok(mut h) = (*slot).handler.try_borrow_mut() {
                    if h(ev) {
                        return LRESULT(0);
                    }
                }
            }
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

impl Window {
    pub fn raw(&self) -> isize {
        self.0 .0 as isize
    }

    pub(crate) fn hwnd(&self) -> HWND {
        self.0
    }

    /// Replaces the window's pixels (premultiplied BGRA, `w*h*4` bytes) and
    /// moves it to (`x`, `y`) in one step.
    pub fn update_layered(&self, x: i32, y: i32, w: u32, h: u32, bgra: &[u8]) -> bool {
        if w == 0 || h == 0 || bgra.len() < (w * h * 4) as usize {
            return false;
        }
        unsafe {
            let screen = GetDC(None);
            let mem = CreateCompatibleDC(Some(screen));
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let ok = match CreateDIBSection(Some(mem), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bmp) if !bits.is_null() => {
                    std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, (w * h * 4) as usize);
                    let old = SelectObject(mem, bmp.into());
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    let r = UpdateLayeredWindow(
                        self.0,
                        Some(screen),
                        Some(&POINT { x, y }),
                        Some(&SIZE { cx: w as i32, cy: h as i32 }),
                        Some(mem),
                        Some(&POINT { x: 0, y: 0 }),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );
                    SelectObject(mem, old);
                    let _ = DeleteObject(bmp.into());
                    r.is_ok()
                }
                _ => false,
            };
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            ok
        }
    }

    /// Shows without activating, on top of other topmost windows.
    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    pub fn hide(&self) {
        unsafe {
            let _ = ShowWindow(self.0, SW_HIDE);
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.0).as_bool() }
    }

    pub fn rect(&self) -> Rect {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.0, &mut r);
        }
        Rect::from_win(r)
    }

    /// Posts `WM_APP + id` to this window.
    pub fn post(&self, id: u32, wparam: usize, lparam: isize) {
        post_raw(self.raw(), id, wparam, lparam);
    }

    pub fn set_timer(&self, id: usize, ms: u32) {
        unsafe {
            SetTimer(Some(self.0), id, ms, None);
        }
    }

    pub fn kill_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.0), id);
        }
    }

    pub fn register_hotkey(&self, id: i32, ctrl: bool, alt: bool, shift: bool, win: bool, vk: u16) -> bool {
        let mut m = MOD_NOREPEAT;
        if ctrl {
            m |= MOD_CONTROL;
        }
        if alt {
            m |= MOD_ALT;
        }
        if shift {
            m |= MOD_SHIFT;
        }
        if win {
            m |= MOD_WIN;
        }
        unsafe { RegisterHotKey(Some(self.0), id, HOT_KEY_MODIFIERS(m.0), vk as u32).is_ok() }
    }

    pub fn unregister_hotkey(&self, id: i32) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.0), id);
        }
    }

    pub fn capture(&self) {
        unsafe {
            SetCapture(self.0);
        }
    }

    pub fn release_capture() {
        unsafe {
            let _ = ReleaseCapture();
        }
    }

    /// Ask for one `MouseLeave` when the pointer leaves the window.
    pub fn track_leave(&self) {
        let mut t = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: self.0,
            dwHoverTime: 0,
        };
        unsafe {
            let _ = TrackMouseEvent(&mut t);
        }
    }

    pub fn set_foreground(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.0);
        }
    }

    /// Finds a window of ours (e.g. from a second instance) by class name.
    pub fn find(class: &str) -> Option<Window> {
        let c = wide(class);
        unsafe { FindWindowW(PCWSTR(c.as_ptr()), PCWSTR::null()).ok().filter(|h| !h.is_invalid()).map(Window) }
    }
}

/// Posts `WM_APP + id` to a window by raw handle (usable from any thread).
pub fn post_raw(hwnd: isize, id: u32, wparam: usize, lparam: isize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut c_void)), WM_APP + id, WPARAM(wparam), LPARAM(lparam));
    }
}

/// Runs the message loop until [`quit`].
pub fn run() {
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn quit() {
    unsafe { PostQuitMessage(0) };
}
