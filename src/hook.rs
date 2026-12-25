use std::{
    mem::transmute,
    sync::atomic::{AtomicIsize, Ordering},
};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, FindWindowW, GA_ROOT, GetAncestor, GetClassNameW, HHOOK, HOOKPROC, HTCAPTION,
    IsWindow, MSLLHOOKSTRUCT, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_CALLWNDPROC, WH_GETMESSAGE, WH_MOUSE_LL, WM_APP,
    WM_NCHITTEST, WM_RBUTTONDOWN, WM_RBUTTONUP, WindowFromPoint,
};
use windows::core::{PCWSTR, s, w};

pub const WM_TITLEBAR_REQUEST: u32 = WM_APP + 4;

static CALLWND_HOOK: AtomicIsize = AtomicIsize::new(0);
static GETMSG_HOOK: AtomicIsize = AtomicIsize::new(0);
static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
static CAPTION_TARGET: AtomicIsize = AtomicIsize::new(0);

fn is_browser_class(name: &str) -> bool {
    name == "MozillaWindowClass" || name.starts_with("Chrome_WidgetWin_")
}

fn is_browser_window(hwnd: HWND) -> bool {
    let mut name = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut name) };
    if len <= 0 {
        return false;
    }
    is_browser_class(&String::from_utf16_lossy(&name[..len as usize]))
}

fn is_browser_caption(hwnd: HWND, point: POINT) -> bool {
    if hwnd.0.is_null() || !is_browser_window(hwnd) {
        return false;
    }
    let x = point.x as u32 & 0xFFFF;
    let y = point.y as u32 & 0xFFFF;
    let lparam = LPARAM(((y << 16) | x) as isize);
    let mut hit = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NCHITTEST,
            WPARAM(0),
            lparam,
            SMTO_ABORTIFHUNG,
            60,
            Some(&mut hit),
        )
    };
    sent.0 != 0 && hit as u32 == HTCAPTION
}

unsafe fn notify_tray(message: u32, wparam: WPARAM, lparam: LPARAM) {
    let Ok(tray) = (unsafe { FindWindowW(w!("UPinTrayWindow"), w!("UPin")) }) else {
        return;
    };
    if !tray.0.is_null() {
        let _ = unsafe { PostMessageW(Some(tray), message, wparam, lparam) };
    }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && lparam.0 != 0 {
        let message = wparam.0 as u32;
        if message == WM_RBUTTONDOWN {
            CAPTION_TARGET.store(0, Ordering::SeqCst);
            let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
            let root = unsafe { GetAncestor(WindowFromPoint(info.pt), GA_ROOT) };
            if is_browser_caption(root, info.pt) {
                CAPTION_TARGET.store(root.0 as isize, Ordering::SeqCst);
                return LRESULT(1);
            }
        } else if message == WM_RBUTTONUP {
            let target = HWND(CAPTION_TARGET.swap(0, Ordering::SeqCst) as *mut core::ffi::c_void);
            if !target.0.is_null() {
                let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
                let root = unsafe { GetAncestor(WindowFromPoint(info.pt), GA_ROOT) };
                if root == target
                    && unsafe { IsWindow(Some(target)).as_bool() }
                    && is_browser_caption(target, info.pt)
                {
                    unsafe {
                        notify_tray(WM_TITLEBAR_REQUEST, WPARAM(target.0 as usize), LPARAM(0));
                    };
                }
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

pub fn install() -> Result<(), String> {
    if CALLWND_HOOK.load(Ordering::SeqCst) != 0 {
        return Ok(());
    }

    let mut buffer = vec![0u16; 32 * 1024];
    let len = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
    if len == 0 {
        return Err("Не удалось определить путь к upin.exe.".to_string());
    }
    let mut dll_path = std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..len]));
    dll_path.set_file_name("upin_hook.dll");
    let dll_wide: Vec<u16> = dll_path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let module = unsafe { LoadLibraryW(PCWSTR(dll_wide.as_ptr())) }
        .map_err(|err| format!("Не удалось загрузить {}: {err}", dll_path.display()))?;
    let callwnd_proc = unsafe { GetProcAddress(module, s!("upin_callwnd_proc")) };
    let getmsg_proc = unsafe { GetProcAddress(module, s!("upin_getmsg_proc")) };
    let (Some(callwnd_proc), Some(getmsg_proc)) = (callwnd_proc, getmsg_proc) else {
        return Err(format!(
            "В {} нет нужных функций хука. Пересоберите программу.",
            dll_path.display()
        ));
    };

    let instance = HINSTANCE(module.0);
    let callwnd_hook: HOOKPROC = unsafe { transmute(callwnd_proc) };
    let getmsg_hook: HOOKPROC = unsafe { transmute(getmsg_proc) };

    let callwnd = unsafe { SetWindowsHookExW(WH_CALLWNDPROC, callwnd_hook, Some(instance), 0) }
        .map_err(|err| format!("Не удалось установить хук меню окна: {err}"))?;
    let getmsg = match unsafe { SetWindowsHookExW(WH_GETMESSAGE, getmsg_hook, Some(instance), 0) } {
        Ok(hook) => hook,
        Err(err) => {
            let _ = unsafe { UnhookWindowsHookEx(callwnd) };
            return Err(format!("Не удалось установить хук меню окна: {err}"));
        }
    };
    let mouse = match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) } {
        Ok(hook) => hook,
        Err(err) => {
            let _ = unsafe { UnhookWindowsHookEx(getmsg) };
            let _ = unsafe { UnhookWindowsHookEx(callwnd) };
            return Err(format!(
                "Не удалось установить обработчик правого клика: {err}"
            ));
        }
    };

    CALLWND_HOOK.store(callwnd.0 as isize, Ordering::SeqCst);
    GETMSG_HOOK.store(getmsg.0 as isize, Ordering::SeqCst);
    MOUSE_HOOK.store(mouse.0 as isize, Ordering::SeqCst);
    Ok(())
}

pub fn uninstall() {
    for slot in [&CALLWND_HOOK, &GETMSG_HOOK, &MOUSE_HOOK] {
        let raw = slot.swap(0, Ordering::SeqCst);
        if raw != 0 {
            let _ = unsafe { UnhookWindowsHookEx(HHOOK(raw as *mut core::ffi::c_void)) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_classes_match_firefox_and_chromium() {
        for class in [
            "MozillaWindowClass",
            "Chrome_WidgetWin_0",
            "Chrome_WidgetWin_1",
        ] {
            assert!(is_browser_class(class));
        }
        for class in ["Notepad", "MozillaDropShadowWindowClass", "Chrome_Widget"] {
            assert!(!is_browser_class(class));
        }
    }
}
