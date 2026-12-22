//! Small system queries: monitors, DPI, processes, taskbar, autostart, shell.

use std::path::PathBuf;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE,
    REG_SZ,
};
use windows::Win32::System::Threading::{
    CreateMutexW, GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, MessageBoxW, MB_ICONINFORMATION, MB_OK,
    SW_SHOWNORMAL,
};

use crate::{wide, Rect};

/// Use real pixels everywhere (call before creating any window).
pub fn set_dpi_aware() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

fn monitor_info(x: i32, y: i32) -> (Rect, Rect, f32) {
    unsafe {
        let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (Rect::from_win(mi.rcWork), Rect::from_win(mi.rcMonitor), dx.max(48) as f32 / 96.0)
    }
}

/// Work area (screen minus taskbar) of the monitor nearest to the point.
pub fn work_area(x: i32, y: i32) -> Rect {
    monitor_info(x, y).0
}

/// Display scaling at the point (1.0 = 100%).
pub fn scale_at(x: i32, y: i32) -> f32 {
    monitor_info(x, y).2
}

pub fn primary_work_area() -> Rect {
    work_area(0, 0)
}

/// True if the point is on any monitor.
pub fn on_screen(x: i32, y: i32) -> bool {
    unsafe { !MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL).is_invalid() }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub fn foreground() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}

/// Process id and exe file name ("chrome.exe") owning a window.
pub fn window_process(hwnd: isize) -> (u32, String) {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(HWND(hwnd as *mut _), Some(&mut pid));
        if pid == 0 {
            return (0, String::new());
        }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (pid, String::new()) };
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return (pid, String::new());
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let name = path.rsplit(['\\', '/']).next().unwrap_or("").to_string();
        (pid, name)
    }
}

pub fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

/// A full-screen app, game or presentation is in front.
pub fn fullscreen_busy() -> bool {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(s) => s == QUNS_BUSY || s == QUNS_RUNNING_D3D_FULL_SCREEN || s == QUNS_PRESENTATION_MODE,
        Err(_) => false,
    }
}

/// Screen rectangles of the taskbars on all monitors.
pub fn taskbar_rects() -> Vec<Rect> {
    let mut out = Vec::new();
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let c = wide(class);
        let mut after: Option<HWND> = None;
        loop {
            let found = unsafe { FindWindowExW(None, after, PCWSTR(c.as_ptr()), PCWSTR::null()) };
            let Ok(h) = found else { break };
            if h.is_invalid() {
                break;
            }
            let mut r = RECT::default();
            if unsafe { GetWindowRect(h, &mut r) }.is_ok() {
                out.push(Rect::from_win(r));
            }
            after = Some(h);
        }
    }
    out
}

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

fn open_run_key(access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
    let k = wide(RUN_KEY);
    let mut key = HKEY::default();
    let r = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), None, access, &mut key) };
    r.is_ok().then_some(key)
}

/// Whether "Start with Windows" is on for `name`.
pub fn autostart_enabled(name: &str) -> bool {
    let Some(key) = open_run_key(KEY_QUERY_VALUE) else { return false };
    let n = wide(name);
    let r = unsafe { RegQueryValueExW(key, PCWSTR(n.as_ptr()), None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    r.is_ok()
}

/// Adds or removes this exe from the current user's startup programs.
pub fn set_autostart(name: &str, enable: bool) -> bool {
    let Some(key) = open_run_key(KEY_SET_VALUE) else { return false };
    let n = wide(name);
    let ok = if enable {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let value = wide(&format!("\"{exe}\""));
        let bytes: Vec<u8> = value.iter().flat_map(|u| u.to_le_bytes()).collect();
        unsafe { RegSetValueExW(key, PCWSTR(n.as_ptr()), None, REG_SZ, Some(&bytes)).is_ok() }
    } else {
        unsafe { RegDeleteValueW(key, PCWSTR(n.as_ptr())).is_ok() }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    ok
}

/// Opens a file or folder with its default program; text files without an
/// association open in Notepad.
pub fn open_path(path: &std::path::Path) {
    let p = wide(&path.display().to_string());
    let open = wide("open");
    let r = unsafe { ShellExecuteW(None, PCWSTR(open.as_ptr()), PCWSTR(p.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    if (r.0 as isize) <= 32 {
        let np = wide("notepad.exe");
        unsafe {
            ShellExecuteW(None, PCWSTR(open.as_ptr()), PCWSTR(np.as_ptr()), PCWSTR(p.as_ptr()), PCWSTR::null(), SW_SHOWNORMAL);
        }
    }
}

/// Returns false if another instance already holds `name`.
pub fn single_instance(name: &str) -> bool {
    let n = wide(name);
    unsafe {
        let h = CreateMutexW(None, true, PCWSTR(n.as_ptr()));
        // The handle is intentionally kept open for the life of the process.
        h.is_ok() && GetLastError() != ERROR_ALREADY_EXISTS
    }
}

pub fn message_box(title: &str, text: &str) {
    let t = wide(title);
    let m = wide(text);
    unsafe {
        MessageBoxW(None, PCWSTR(m.as_ptr()), PCWSTR(t.as_ptr()), MB_OK | MB_ICONINFORMATION);
    }
}

/// %APPDATA%\<app>
pub fn app_data_dir(app: &str) -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join(app)
}

/// System and per-user font folders.
pub fn font_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(w) = std::env::var_os("WINDIR") {
        v.push(PathBuf::from(w).join("Fonts"));
    } else {
        v.push(PathBuf::from("C:\\Windows\\Fonts"));
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(l).join("Microsoft\\Windows\\Fonts"));
    }
    v
}

/// Today's local date as (month 1–12, day 1–31).
pub fn today() -> (u32, u32) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wMonth as u32, t.wDay as u32)
}

/// Text on the clipboard, if any.
pub fn clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT).ok()?;
        OpenClipboard(None).ok()?;
        let text = (|| {
            let h = GetClipboardData(CF_UNICODETEXT).ok()?;
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let mut n = 0;
            while *p.add(n) != 0 && n < 1 << 20 {
                n += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        })();
        let _ = CloseClipboard();
        text
    }
}

fn file_dialog(owner: isize, save: bool, default_name: &str) -> Option<PathBuf> {
    use windows::core::PWSTR;
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    let mut buf = [0u16; 1024];
    for (i, u) in default_name.encode_utf16().take(1000).enumerate() {
        buf[i] = u;
    }
    let filter: Vec<u16> = "Text files (*.txt;*.tsv)\0*.txt;*.tsv\0All files\0*.*\0\0".encode_utf16().collect();
    let ext = wide("txt");
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(owner as *mut std::ffi::c_void),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        lpstrDefExt: PCWSTR(ext.as_ptr()),
        Flags: OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | if save { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    let ok = unsafe { if save { GetSaveFileNameW(&mut ofn).as_bool() } else { GetOpenFileNameW(&mut ofn).as_bool() } };
    if !ok {
        return None;
    }
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

pub fn open_file_dialog(owner: isize) -> Option<PathBuf> {
    file_dialog(owner, false, "")
}

pub fn save_file_dialog(owner: isize, default_name: &str) -> Option<PathBuf> {
    file_dialog(owner, true, default_name)
}
