use windows::Win32::Foundation::HINSTANCE;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, LoadImageW,
};
use windows::core::PCWSTR;

const APP_ICON_ID: usize = 1;

pub fn load(width: i32, height: i32) -> Result<HICON, String> {
    unsafe {
        let module = GetModuleHandleW(None)
            .map_err(|err| format!("Не удалось получить модуль UPin: {err}"))?;
        let handle = LoadImageW(
            Some(HINSTANCE(module.0)),
            PCWSTR(APP_ICON_ID as *const u16),
            IMAGE_ICON,
            width,
            height,
            LR_DEFAULTCOLOR | LR_SHARED,
        )
        .map_err(|err| format!("Не удалось загрузить значок UPin: {err}"))?;
        Ok(HICON(handle.0))
    }
}
