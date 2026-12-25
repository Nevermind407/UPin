use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowPos,
};
use windows::core::BOOL;

const MOVE_FLAGS: windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS =
    windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(
        SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOACTIVATE.0 | SWP_NOOWNERZORDER.0,
    );

fn is_taskbar(hwnd: HWND) -> bool {
    let mut class_name = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut class_name) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_name[..len as usize]);
    matches!(
        class_name.as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

struct LowestTaskbar {
    found: Option<HWND>,
}

unsafe extern "system" fn find_lowest_taskbar(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let scan = unsafe { &mut *(lparam.0 as *mut LowestTaskbar) };

    if is_taskbar(hwnd) && crate::is_topmost(hwnd) {
        scan.found = Some(hwnd);
    }
    BOOL(1)
}

fn lowest_taskbar() -> Option<HWND> {
    let mut scan = LowestTaskbar { found: None };
    unsafe {
        let _ = EnumWindows(
            Some(find_lowest_taskbar),
            LPARAM(&mut scan as *mut LowestTaskbar as isize),
        );
    }
    scan.found
}

fn is_above_taskbar(window_index: usize, lowest_taskbar_index: usize) -> bool {
    window_index < lowest_taskbar_index
}

struct OrderScan {
    target: HWND,
    index: usize,
    target_index: Option<usize>,
    lowest_taskbar: Option<(usize, HWND)>,
}

unsafe extern "system" fn scan_order(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let scan = unsafe { &mut *(lparam.0 as *mut OrderScan) };
    let index = scan.index;
    scan.index += 1;
    if hwnd == scan.target {
        scan.target_index = Some(index);
    }
    if is_taskbar(hwnd) && crate::is_topmost(hwnd) {
        scan.lowest_taskbar = Some((index, hwnd));
    }
    BOOL(1)
}

pub fn ensure_below_taskbars(hwnd: HWND) -> windows::core::Result<bool> {
    if !crate::is_topmost(hwnd) {
        return Ok(false);
    }
    let mut scan = OrderScan {
        target: hwnd,
        index: 0,
        target_index: None,
        lowest_taskbar: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(scan_order),
            LPARAM(&mut scan as *mut OrderScan as isize),
        );
    }
    let Some((taskbar_index, taskbar)) = scan.lowest_taskbar else {
        return Ok(false);
    };
    let Some(window_index) = scan.target_index else {
        return Ok(false);
    };
    if !is_above_taskbar(window_index, taskbar_index) {
        return Ok(false);
    }
    unsafe {
        SetWindowPos(hwnd, Some(taskbar), 0, 0, 0, 0, MOVE_FLAGS)?;
    }
    Ok(true)
}

pub fn lower_below_taskbars(hwnd: HWND) -> windows::core::Result<bool> {
    let Some(taskbar) = lowest_taskbar() else {
        return Ok(false);
    };
    unsafe {
        SetWindowPos(hwnd, Some(taskbar), 0, 0, 0, 0, MOVE_FLAGS)?;
    }
    Ok(true)
}

pub fn raise_to_topmost(hwnd: HWND) -> windows::core::Result<()> {
    unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, MOVE_FLAGS) }
}

pub fn pin_below_taskbars(hwnd: HWND) -> windows::core::Result<()> {
    let show_flags = windows::Win32::UI::WindowsAndMessaging::SET_WINDOW_POS_FLAGS(
        MOVE_FLAGS.0 | SWP_SHOWWINDOW.0,
    );
    unsafe {
        SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, show_flags)?;
    }
    if let Err(err) = lower_below_taskbars(hwnd) {
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, MOVE_FLAGS);
        }
        return Err(err);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_window_above_lowest_taskbar_needs_lowering() {
        assert!(is_above_taskbar(3, 8));
        assert!(!is_above_taskbar(8, 8));
        assert!(!is_above_taskbar(12, 8));
    }
}
