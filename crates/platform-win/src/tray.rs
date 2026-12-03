//! Notification-area (tray) icon.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS};
use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW};
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, DestroyIcon, GetSystemMetrics, HICON, ICONINFO, SM_CXSMICON};

use crate::window::{Window, TRAY_CALLBACK};

pub struct Tray {
    hwnd: HWND,
    icon: Option<HICON>,
    tip: String,
    added: bool,
}

/// Pixel size Windows uses for tray icons at the current scaling.
pub fn icon_size() -> u32 {
    let s = unsafe { GetSystemMetrics(SM_CXSMICON) };
    if s > 0 {
        s as u32
    } else {
        16
    }
}

impl Tray {
    pub fn new(owner: &Window) -> Tray {
        Tray { hwnd: owner.hwnd(), icon: None, tip: String::new(), added: false }
    }

    /// Sets the image (premultiplied BGRA, `size`×`size`) and tooltip, adding
    /// the icon on first use. Mouse events arrive as `Event::Tray`.
    pub fn set(&mut self, bgra: &[u8], size: u32, tip: &str) {
        if let Some(new_icon) = make_icon(bgra, size) {
            if let Some(old) = self.icon.replace(new_icon) {
                unsafe {
                    let _ = DestroyIcon(old);
                }
            }
        }
        self.tip = tip.to_string();
        self.apply(if self.added { NIM_MODIFY } else { NIM_ADD });
    }

    /// Re-adds the icon after Explorer restarts.
    pub fn readd(&mut self) {
        self.added = false;
        self.apply(NIM_ADD);
    }

    pub fn remove(&mut self) {
        if self.added {
            let data = self.data();
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            }
            self.added = false;
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: TRAY_CALLBACK,
            hIcon: self.icon.unwrap_or_default(),
            ..Default::default()
        };
        for (dst, src) in d.szTip.iter_mut().zip(self.tip.encode_utf16().take(127)) {
            *dst = src;
        }
        d
    }

    fn apply(&mut self, op: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) {
        let data = self.data();
        let ok = unsafe { Shell_NotifyIconW(op, &data).as_bool() };
        if ok && op == NIM_ADD {
            self.added = true;
        } else if !ok && op == NIM_MODIFY {
            // Explorer may have lost it; try adding again.
            if unsafe { Shell_NotifyIconW(NIM_ADD, &data).as_bool() } {
                self.added = true;
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        if let Some(i) = self.icon.take() {
            unsafe {
                let _ = DestroyIcon(i);
            }
        }
    }
}

/// Builds an HICON from premultiplied BGRA pixels.
fn make_icon(bgra: &[u8], size: u32) -> Option<HICON> {
    if bgra.len() < (size * size * 4) as usize {
        return None;
    }
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size as i32,
                biHeight: -(size as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(color.into());
            return None;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, (size * size * 4) as usize);
        let mask = CreateBitmap(size as i32, size as i32, 1, 1, None);
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}
