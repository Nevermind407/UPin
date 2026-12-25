use std::{
    ffi::c_void,
    mem::size_of,
    sync::atomic::{AtomicBool, Ordering},
};

use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, RECT,
    WPARAM,
};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CombineRgn, CreateRectRgn, CreateSolidBrush, DeleteObject, EndPaint, FillRect,
    HGDIOBJ, InvalidateRect, PAINTSTRUCT, RGN_DIFF, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetClientRect,
    GetWindowLongPtrW, GetWindowRect, HTTRANSPARENT, HWND_TOPMOST, IsWindow, LWA_ALPHA,
    MA_NOACTIVATE, RegisterClassW, SW_HIDE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const BORDER_CLASS: PCWSTR = w!("UPinBorderWindow");
static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);

pub fn frame_rect(hwnd: HWND) -> Option<RECT> {
    unsafe {
        let mut rect = RECT::default();
        let dwm = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut c_void,
            size_of::<RECT>() as u32,
        );
        if dwm.is_ok() && rect.right > rect.left && rect.bottom > rect.top {
            return Some(rect);
        }
        GetWindowRect(hwnd, &mut rect).ok()?;
        (rect.right > rect.left && rect.bottom > rect.top).then_some(rect)
    }
}

pub fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        let result = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        );
        result.is_ok() && cloaked != 0
    }
}

pub struct Border {
    target: HWND,
    overlay: HWND,
    rect: RECT,
    width: i32,
    color: u32,
    shown: bool,
}

impl Border {
    pub fn new(target: HWND) -> Result<Self, String> {
        ensure_class()?;
        unsafe {
            let module = GetModuleHandleW(None)
                .map_err(|err| format!("Не удалось получить модуль программы: {err}"))?;
            let overlay = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_TRANSPARENT
                    | WS_EX_LAYERED,
                BORDER_CLASS,
                w!("UPinBorder"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(HINSTANCE(module.0)),
                None,
            )
            .map_err(|err| format!("Не удалось создать окно рамки: {err}"))?;

            if let Err(err) = SetLayeredWindowAttributes(overlay, COLORREF(0), 255, LWA_ALPHA) {
                let _ = DestroyWindow(overlay);
                return Err(format!("Не удалось настроить прозрачность рамки: {err}"));
            }
            Ok(Self {
                target,
                overlay,
                rect: RECT::default(),
                width: 0,
                color: 0,
                shown: false,
            })
        }
    }

    pub fn target(&self) -> HWND {
        self.target
    }

    pub fn sync(&mut self, rect: RECT, width: i32, color: u32, below_taskbar: bool) {
        let view_width = rect.right - rect.left;
        let view_height = rect.bottom - rect.top;
        if view_width < 4 || view_height < 4 {
            self.hide();
            return;
        }
        let width = width.clamp(1, ((view_width.min(view_height) - 1) / 2).max(1));

        let color_changed = self.color != color;
        if color_changed {
            unsafe {
                SetWindowLongPtrW(self.overlay, GWLP_USERDATA, color as isize);
            }
            self.color = color;
        }

        let geometry_changed = !self.shown || rect != self.rect || width != self.width;

        if geometry_changed {
            unsafe {
                let outer = CreateRectRgn(0, 0, view_width, view_height);
                let inner = CreateRectRgn(width, width, view_width - width, view_height - width);
                if outer.0.is_null() || inner.0.is_null() {
                    if !outer.0.is_null() {
                        let _ = DeleteObject(HGDIOBJ(outer.0));
                    }
                    if !inner.0.is_null() {
                        let _ = DeleteObject(HGDIOBJ(inner.0));
                    }
                    return;
                }
                let combined = CombineRgn(Some(outer), Some(outer), Some(inner), RGN_DIFF);
                let _ = DeleteObject(HGDIOBJ(inner.0));
                if combined.0 == 0 {
                    let _ = DeleteObject(HGDIOBJ(outer.0));
                    return;
                }

                let region_set = SetWindowRgn(self.overlay, Some(outer), true);
                if region_set == 0 {
                    let _ = DeleteObject(HGDIOBJ(outer.0));
                    return;
                }

                let moved = SetWindowPos(
                    self.overlay,
                    Some(HWND_TOPMOST),
                    rect.left,
                    rect.top,
                    view_width,
                    view_height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
                .is_ok();
                if moved && below_taskbar {
                    let _ = crate::taskbar::lower_below_taskbars(self.overlay);
                }
                self.shown = moved;
                self.rect = rect;
                self.width = width;
            }
        } else if color_changed {
            unsafe {
                let _ = InvalidateRect(Some(self.overlay), None, true);
            }
        }
    }

    pub fn raise(&self, below_taskbar: bool) {
        if !self.shown {
            return;
        }
        if below_taskbar {
            let _ = crate::taskbar::pin_below_taskbars(self.overlay);
            return;
        }
        unsafe {
            let _ = SetWindowPos(
                self.overlay,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn ensure_below_taskbar(&self) {
        if self.shown {
            let _ = crate::taskbar::ensure_below_taskbars(self.overlay);
        }
    }

    pub fn hide(&mut self) {
        if self.shown {
            unsafe {
                let _ = ShowWindow(self.overlay, SW_HIDE);
            }
        }
        self.shown = false;
    }
}

impl Drop for Border {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.overlay)).as_bool() {
                let _ = DestroyWindow(self.overlay);
            }
        }
    }
}

fn ensure_class() -> Result<(), String> {
    if CLASS_REGISTERED.load(Ordering::SeqCst) {
        return Ok(());
    }
    unsafe {
        let module = GetModuleHandleW(None)
            .map_err(|err| format!("Не удалось получить модуль программы: {err}"))?;
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(border_proc),
            hInstance: HINSTANCE(module.0),
            lpszClassName: BORDER_CLASS,
            ..Default::default()
        };
        if RegisterClassW(&window_class) == 0 {
            let err = GetLastError();
            if err != ERROR_CLASS_ALREADY_EXISTS {
                return Err(format!("Не удалось зарегистрировать класс рамки: {err:?}"));
            }
        }
    }
    CLASS_REGISTERED.store(true, Ordering::SeqCst);
    Ok(())
}

unsafe extern "system" fn border_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => unsafe {
            let mut paint = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut paint);
            let mut rect = RECT::default();
            let _ = GetClientRect(hwnd, &mut rect);
            let color = COLORREF(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32);
            let brush = CreateSolidBrush(color);
            if !brush.0.is_null() {
                FillRect(hdc, &rect, brush);
                let _ = DeleteObject(HGDIOBJ(brush.0));
            }
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        },
        WM_ERASEBKGND => LRESULT(1),

        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
