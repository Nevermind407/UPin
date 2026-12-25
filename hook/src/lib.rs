use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CWPSTRUCT, CallNextHookEx, FindWindowW, GWL_EXSTYLE, GetMenuState, GetSystemMenu,
    GetWindowLongPtrW, MF_BYCOMMAND, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED,
    ModifyMenuW, PostMessageW, WM_APP, WM_INITMENUPOPUP, WM_SYSCOMMAND, WS_EX_TOPMOST,
};
use windows::core::w;

const MENU_PIN_ID: u32 = 0xE000;

pub const WM_PIN_REQUEST: u32 = WM_APP + 2;

fn is_topmost(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    (style as usize & WS_EX_TOPMOST.0 as usize) != 0
}

unsafe fn update_system_menu(hwnd: HWND, menu_handle: WPARAM) {
    let menu = unsafe { GetSystemMenu(hwnd, false) };
    if menu.0.is_null() || menu.0 != menu_handle.0 as *mut core::ffi::c_void {
        return;
    }

    let pinned = is_topmost(hwnd);
    let flags = if pinned {
        MF_BYCOMMAND | MF_STRING | MF_CHECKED
    } else {
        MF_BYCOMMAND | MF_STRING | MF_UNCHECKED
    };
    let text = if pinned {
        w!("Открепить")
    } else {
        w!("Закрепить поверх других окон")
    };

    let state = unsafe { GetMenuState(menu, MENU_PIN_ID, MF_BYCOMMAND) };
    if state == u32::MAX {
        let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, w!("")) };
        let _ = unsafe { AppendMenuW(menu, flags, MENU_PIN_ID as usize, text) };
    } else {
        let _ = unsafe { ModifyMenuW(menu, MENU_PIN_ID, flags, MENU_PIN_ID as usize, text) };
    }
}

unsafe fn notify_owner(hwnd: HWND) {
    let Ok(tray) = (unsafe { FindWindowW(w!("UPinTrayWindow"), w!("UPin")) }) else {
        return;
    };
    let _ = unsafe {
        PostMessageW(
            Some(tray),
            WM_PIN_REQUEST,
            WPARAM(hwnd.0 as usize),
            LPARAM(0),
        )
    };
}

#[allow(clippy::missing_safety_doc)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn upin_callwnd_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam.0 != 0 {
        let message = unsafe { &*(lparam.0 as *const CWPSTRUCT) };
        unsafe {
            match message.message {
                WM_INITMENUPOPUP => update_system_menu(message.hwnd, message.wParam),
                WM_SYSCOMMAND if (message.wParam.0 & 0xFFF0) as u32 == MENU_PIN_ID => {
                    notify_owner(message.hwnd);
                }
                _ => {}
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

#[allow(clippy::missing_safety_doc)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn upin_getmsg_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && wparam.0 == 1 && lparam.0 != 0 {
        let message =
            unsafe { &mut *(lparam.0 as *mut windows::Win32::UI::WindowsAndMessaging::MSG) };
        if message.message == WM_SYSCOMMAND && (message.wParam.0 & 0xFFF0) as u32 == MENU_PIN_ID {
            unsafe { notify_owner(message.hwnd) };
            message.message = 0;
            message.wParam = WPARAM(0);
            message.lParam = LPARAM(0);
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}
