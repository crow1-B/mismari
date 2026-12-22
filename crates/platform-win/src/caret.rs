//! Finding where the user is typing, on a background thread.
//!
//! Strategies, in order:
//! 1. Win32 system caret (`GetGUIThreadInfo`) — classic apps.
//! 2. UI Automation text pattern — Chrome/Edge, Office, VS Code, WinUI apps.
//! 3. MSAA caret object — older apps that only expose IAccessible.
//! 4. The focused element's box, if it is a single-line field.
//!
//! These calls go into other processes and can block (a hung app can stall
//! them for seconds), which is why they never run on the hook thread.

use std::ffi::c_void;
use std::sync::mpsc::{channel, Sender};
use std::time::Duration;

use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, SAFEARRAY};
use windows::Win32::System::Ole::{SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound, SafeArrayUnaccessData};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::{
    AccessibleObjectFromWindow, CUIAutomation, CUIAutomation8, IAccessible, IUIAutomation, IUIAutomation2, IUIAutomationElement,
    IUIAutomationTextPattern, IUIAutomationTextPattern2, IUIAutomationTextRange, TextPatternRangeEndpoint_End, TextPatternRangeEndpoint_Start, TextUnit_Character,
    UIA_TextPattern2Id, UIA_TextPatternId,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, PostMessageW,
    ES_PASSWORD, GUITHREADINFO, GWL_STYLE, OBJID_CARET, WM_APP,
};

use crate::Rect;

#[derive(Debug, Clone)]
pub struct CaretInfo {
    /// Echo of the request id, so stale answers can be ignored.
    pub session: u64,
    pub rect: Option<Rect>,
    /// Which strategy found it ("win32", "uia", "msaa", "element", "none").
    pub source: &'static str,
    /// The focused field is a password box.
    pub password: bool,
    /// Text just before and just after the caret, when asked for and the app
    /// exposes it through UI Automation.
    pub around: Option<(String, String)>,
}

pub struct CaretWorker {
    tx: Sender<(u64, bool)>,
}

const AROUND: i32 = 48;

/// Give the app a moment to process the keystroke before asking where its
/// caret is; this also merges bursts of fast typing into one lookup.
const SETTLE: Duration = Duration::from_millis(30);

impl CaretWorker {
    /// Results are posted to `notify_hwnd` as `WM_APP + msg_offset`, with a
    /// `Box<CaretInfo>` in lParam (reclaim it with [`take`]).
    pub fn spawn(notify_hwnd: isize, msg_offset: u32) -> CaretWorker {
        let (tx, rx) = channel::<(u64, bool)>();
        std::thread::Builder::new()
            .name("caret".into())
            .spawn(move || {
                let uia = unsafe { init_uia() };
                while let Ok((mut session, mut want_text)) = rx.recv() {
                    std::thread::sleep(SETTLE);
                    while let Ok((newer, wt)) = rx.try_recv() {
                        if newer != session {
                            want_text = false;
                        }
                        session = newer;
                        want_text |= wt;
                    }
                    if want_text {
                        std::thread::sleep(SETTLE);
                    }
                    let info = unsafe { locate(uia.as_ref(), session, want_text) };
                    let ptr = Box::into_raw(Box::new(info));
                    let posted = unsafe {
                        PostMessageW(Some(HWND(notify_hwnd as *mut c_void)), WM_APP + msg_offset, WPARAM(0), LPARAM(ptr as isize))
                    };
                    if posted.is_err() {
                        drop(unsafe { Box::from_raw(ptr) });
                    }
                }
            })
            .expect("spawn caret thread");
        CaretWorker { tx }
    }

    pub fn request(&self, session: u64) {
        let _ = self.tx.send((session, false));
    }

    /// Like [`request`](Self::request), and also reads the text around the caret.
    pub fn request_with_text(&self, session: u64) {
        let _ = self.tx.send((session, true));
    }
}

/// Takes ownership of a result delivered in a message's lParam.
///
/// # Safety
/// `lparam` must come from a message posted by [`CaretWorker`], and be taken once.
pub unsafe fn take(lparam: isize) -> Box<CaretInfo> {
    unsafe { Box::from_raw(lparam as *mut CaretInfo) }
}

unsafe fn init_uia() -> Option<IUIAutomation> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
            .ok()?;
        if let Ok(u2) = uia.cast::<IUIAutomation2>() {
            let _ = u2.SetConnectionTimeout(800);
            let _ = u2.SetTransactionTimeout(800);
        }
        Some(uia)
    }
}

unsafe fn locate(uia: Option<&IUIAutomation>, session: u64, want_text: bool) -> CaretInfo {
    let mut info = CaretInfo { session, rect: None, source: "none", password: false, around: None };
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return info;
        }
        let mut win = RECT::default();
        let _ = GetWindowRect(fg, &mut win);
        let inside = |r: Rect| r.left >= win.left - 4 && r.left <= win.right + 4 && r.top >= win.top - 4 && r.bottom <= win.bottom + 4;

        let mut pid = 0u32;
        let tid = GetWindowThreadProcessId(fg, Some(&mut pid));
        if pid == std::process::id() {
            return info;
        }
        let mut gti = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        let mut focus = fg;
        if GetGUIThreadInfo(tid, &mut gti).is_ok() {
            if !gti.hwndFocus.is_invalid() {
                focus = gti.hwndFocus;
                if is_password_edit(focus) {
                    info.password = true;
                    return info;
                }
            }
            if !gti.hwndCaret.is_invalid() && gti.rcCaret.bottom > gti.rcCaret.top {
                let r = gti.rcCaret;
                let mut p = POINT { x: r.left, y: r.top };
                if ClientToScreen(gti.hwndCaret, &mut p).as_bool() {
                    let rect = Rect::new(p.x, p.y, p.x + (r.right - r.left).max(1), p.y + (r.bottom - r.top));
                    if inside(rect) && !(p.x == 0 && p.y == 0) {
                        info.rect = Some(rect);
                        info.source = "win32";
                    }
                }
            }
        }

        let element = uia.and_then(|u| u.GetFocusedElement().ok());
        if let Some(el) = &element {
            if el.CurrentIsPassword().map(|b| b.as_bool()).unwrap_or(false) {
                info.password = true;
                info.rect = None;
                return info;
            }
            if want_text {
                info.around = uia_around(el);
            }
            if info.rect.is_none() {
                if let Some(r) = uia_caret(el).filter(|r| inside(*r)) {
                    info.rect = Some(r);
                    info.source = "uia";
                }
            }
        }
        if info.rect.is_none() {
            if let Some(r) = msaa_caret(focus).filter(|r| inside(*r)) {
                info.rect = Some(r);
                info.source = "msaa";
            }
        }
        if info.rect.is_none() {
            if let Some(el) = &element {
                if let Ok(b) = el.CurrentBoundingRectangle() {
                    let h = b.bottom - b.top;
                    if h > 0 && h < 120 && b.right > b.left {
                        info.rect = Some(Rect::new(b.left + 8, b.top, b.left + 9, b.bottom));
                        info.source = "element";
                    }
                }
            }
        }
    }
    info
}

unsafe fn is_password_edit(hwnd: HWND) -> bool {
    unsafe {
        let mut buf = [0u16; 128];
        let n = GetClassNameW(hwnd, &mut buf);
        let class = String::from_utf16_lossy(&buf[..n.max(0) as usize]).to_ascii_uppercase();
        class.contains("EDIT") && (GetWindowLongW(hwnd, GWL_STYLE) & ES_PASSWORD) != 0
    }
}

unsafe fn uia_caret(el: &IUIAutomationElement) -> Option<Rect> {
    unsafe {
        if let Ok(tp2) = el.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
            let mut active = BOOL(0);
            if let Ok(range) = tp2.GetCaretRange(&mut active) {
                if let Some(r) = range_caret(&range) {
                    return Some(r);
                }
            }
        }
        let tp = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        let sel = tp.GetSelection().ok()?;
        if sel.Length().ok()? < 1 {
            return None;
        }
        range_caret(&sel.GetElement(0).ok()?)
    }
}

unsafe fn caret_range(el: &IUIAutomationElement) -> Option<IUIAutomationTextRange> {
    unsafe {
        if let Ok(tp2) = el.GetCurrentPatternAs::<IUIAutomationTextPattern2>(UIA_TextPattern2Id) {
            let mut active = BOOL(0);
            if let Ok(range) = tp2.GetCaretRange(&mut active) {
                return Some(range);
            }
        }
        let tp = el.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId).ok()?;
        let sel = tp.GetSelection().ok()?;
        if sel.Length().ok()? < 1 {
            return None;
        }
        sel.GetElement(0).ok()
    }
}

unsafe fn uia_around(el: &IUIAutomationElement) -> Option<(String, String)> {
    unsafe {
        let caret = caret_range(el)?;
        if caret.CompareEndpoints(TextPatternRangeEndpoint_Start, &caret, TextPatternRangeEndpoint_End).ok()? != 0 {
            return None;
        }
        let before = caret.Clone().ok()?;
        before.MoveEndpointByRange(TextPatternRangeEndpoint_End, &before, TextPatternRangeEndpoint_Start).ok()?;
        before.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -AROUND).ok()?;
        let after = caret.Clone().ok()?;
        after.MoveEndpointByRange(TextPatternRangeEndpoint_Start, &after, TextPatternRangeEndpoint_End).ok()?;
        after.MoveEndpointByUnit(TextPatternRangeEndpoint_End, TextUnit_Character, AROUND).ok()?;
        let b = before.GetText(AROUND * 2).ok()?.to_string();
        let a = after.GetText(AROUND * 2).ok()?.to_string();
        Some((b, a))
    }
}

/// Caret position from a (usually empty) text range. Empty ranges often have
/// no rectangle, so fall back to the character just before or after it.
unsafe fn range_caret(range: &IUIAutomationTextRange) -> Option<Rect> {
    unsafe {
        if let Some(r) = rects(range).first() {
            return Some(Rect::new(r.left, r.top, r.left + 1, r.bottom));
        }
        if let Ok(before) = range.Clone() {
            if before.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, -1).unwrap_or(0) != 0 {
                if let Some(r) = rects(&before).last() {
                    return Some(Rect::new(r.right, r.top, r.right + 1, r.bottom));
                }
            }
        }
        if let Ok(after) = range.Clone() {
            if after.ExpandToEnclosingUnit(TextUnit_Character).is_ok() {
                if let Some(r) = rects(&after).first() {
                    return Some(Rect::new(r.left, r.top, r.left + 1, r.bottom));
                }
            }
        }
        None
    }
}

unsafe fn rects(range: &IUIAutomationTextRange) -> Vec<Rect> {
    let mut out = Vec::new();
    unsafe {
        let Ok(sa) = range.GetBoundingRectangles() else { return out };
        if sa.is_null() {
            return out;
        }
        read_doubles(sa, |v| {
            for c in v.chunks_exact(4) {
                let (l, t, w, h) = (c[0], c[1], c[2], c[3]);
                if h > 0.0 && w >= 0.0 {
                    out.push(Rect::new(l as i32, t as i32, (l + w) as i32, (t + h) as i32));
                }
            }
        });
        let _ = SafeArrayDestroy(sa);
    }
    out
}

unsafe fn read_doubles(sa: *mut SAFEARRAY, f: impl FnOnce(&[f64])) {
    unsafe {
        let (Ok(lo), Ok(hi)) = (SafeArrayGetLBound(sa, 1), SafeArrayGetUBound(sa, 1)) else { return };
        let n = (hi - lo + 1).max(0) as usize;
        let mut data: *mut c_void = std::ptr::null_mut();
        if n == 0 || SafeArrayAccessData(sa, &mut data).is_err() || data.is_null() {
            return;
        }
        f(std::slice::from_raw_parts(data as *const f64, n));
        let _ = SafeArrayUnaccessData(sa);
    }
}

unsafe fn msaa_caret(hwnd: HWND) -> Option<Rect> {
    unsafe {
        let mut p: *mut c_void = std::ptr::null_mut();
        AccessibleObjectFromWindow(hwnd, OBJID_CARET.0 as u32, &IAccessible::IID, &mut p).ok()?;
        if p.is_null() {
            return None;
        }
        let acc = IAccessible::from_raw(p);
        let mut v = VARIANT::default();
        (*v.Anonymous.Anonymous).vt = VT_I4;
        (*v.Anonymous.Anonymous).Anonymous.lVal = 0; // CHILDID_SELF
        let (mut l, mut t, mut w, mut h) = (0, 0, 0, 0);
        acc.accLocation(&mut l, &mut t, &mut w, &mut h, &v).ok()?;
        if h <= 0 || (l == 0 && t == 0) {
            return None;
        }
        Some(Rect::new(l, t, l + w.max(1), t + h))
    }
}
