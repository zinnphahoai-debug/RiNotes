use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HBRUSH, HFONT, HPEN};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, DestroyMenu, HICON, HMENU};

/// RAII wrapper for a Win32 kernel `HANDLE` closed via `CloseHandle`.
#[derive(Debug)]
pub struct OwnedHandle(pub HANDLE);

impl OwnedHandle {
    pub fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    pub fn get(&self) -> HANDLE {
        self.0
    }

    pub fn is_valid(&self) -> bool {
        !self.0.is_invalid() && !self.0.0.is_null()
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.is_valid() {
            // SAFETY: `self.0` is exclusively owned by this `OwnedHandle` and verified valid/non-null.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// RAII wrapper for a Win32 `HICON` destroyed via `DestroyIcon`.
#[derive(Debug)]
pub struct OwnedHIcon(pub HICON);

impl OwnedHIcon {
    pub fn new(icon: HICON) -> Self {
        Self(icon)
    }

    pub fn get(&self) -> HICON {
        self.0
    }
}

impl Drop for OwnedHIcon {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this `OwnedHIcon` and verified non-null.
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

/// RAII wrapper for a Win32 `HMENU` destroyed via `DestroyMenu`.
#[derive(Debug)]
pub struct OwnedHMenu(pub HMENU);

impl OwnedHMenu {
    pub fn new(menu: HMENU) -> Self {
        Self(menu)
    }

    pub fn get(&self) -> HMENU {
        self.0
    }
}

impl Drop for OwnedHMenu {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is exclusively owned by this `OwnedHMenu` and verified non-null.
            unsafe {
                let _ = DestroyMenu(self.0);
            }
        }
    }
}

/// RAII wrapper for a GDI `HBRUSH` deleted via `DeleteObject`.
#[derive(Debug)]
pub struct OwnedHBrush(pub HBRUSH);

impl Drop for OwnedHBrush {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned GDI brush handle and verified non-null.
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }
}

/// RAII wrapper for a GDI `HPEN` deleted via `DeleteObject`.
#[derive(Debug)]
pub struct OwnedHPen(pub HPEN);

impl Drop for OwnedHPen {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned GDI pen handle and verified non-null.
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }
}

/// RAII wrapper for a GDI `HFONT` deleted via `DeleteObject`.
#[derive(Debug)]
pub struct OwnedHFont(pub HFONT);

impl Drop for OwnedHFont {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned GDI font handle and verified non-null.
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }
}

/// RAII wrapper for a GDI `HBITMAP` deleted via `DeleteObject`.
#[derive(Debug)]
pub struct OwnedHBitmap(pub HBITMAP);

impl Drop for OwnedHBitmap {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            // SAFETY: `self.0` is an exclusively owned GDI bitmap handle and verified non-null.
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }
}
