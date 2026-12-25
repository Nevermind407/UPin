use std::{env, fs, mem::size_of, path::Path, slice};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SAM_FLAGS, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{PCWSTR, w};

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE_NAME: PCWSTR = w!("UPin");

const TRAY_ARGUMENT: &str = "--tray";
pub const AVAILABLE: bool = !cfg!(feature = "portable");

pub fn is_enabled() -> bool {
    if !AVAILABLE {
        return false;
    }
    let Some(command) = registered_command() else {
        return false;
    };
    env::current_exe().is_ok_and(|exe| command_points_to(&command, &exe))
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    if !AVAILABLE {
        return Err("В портативной версии автозапуск не используется.".to_string());
    }
    if enabled {
        let exe = env::current_exe()
            .map_err(|err| format!("Не удалось определить путь к UPin: {err}"))?;
        write_command(&command_line(&exe))
    } else {
        delete_command()
    }
}

fn command_line(exe: &Path) -> String {
    format!("\"{}\" {TRAY_ARGUMENT}", exe.display())
}

fn registered_command() -> Option<String> {
    let key = open_run_key(KEY_READ).ok()?;
    let result = read_string(key);
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

fn open_run_key(access: REG_SAM_FLAGS) -> Result<HKEY, WIN32_ERROR> {
    let mut key = HKEY::default();
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, access, &mut key) };
    if status == ERROR_SUCCESS {
        Ok(key)
    } else {
        Err(status)
    }
}

fn read_string(key: HKEY) -> Option<String> {
    unsafe {
        let mut kind = REG_VALUE_TYPE::default();
        let mut size = 0u32;
        let status = RegQueryValueExW(
            key,
            VALUE_NAME,
            None,
            Some(&mut kind),
            None,
            Some(&mut size),
        );
        if status != ERROR_SUCCESS || kind != REG_SZ || size < 2 || size % 2 != 0 {
            return None;
        }

        let mut buffer = vec![0u16; (size / 2) as usize];
        let status = RegQueryValueExW(
            key,
            VALUE_NAME,
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr().cast::<u8>()),
            Some(&mut size),
        );
        if status != ERROR_SUCCESS {
            return None;
        }

        let units = (size as usize / 2).min(buffer.len());
        let end = buffer[..units]
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(units);
        String::from_utf16(&buffer[..end]).ok()
    }
}

fn write_command(command: &str) -> Result<(), String> {
    let key = open_run_key(KEY_SET_VALUE).map_err(|status| {
        format!(
            "Не удалось открыть раздел автозагрузки реестра (код ошибки {}).",
            status.0
        )
    })?;
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes =
        unsafe { slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * size_of::<u16>()) };
    let status = unsafe { RegSetValueExW(key, VALUE_NAME, None, REG_SZ, Some(bytes)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!(
            "Не удалось включить автозапуск (код ошибки {}).",
            status.0
        ))
    }
}

fn delete_command() -> Result<(), String> {
    let key = match open_run_key(KEY_SET_VALUE) {
        Ok(key) => key,

        Err(status) if status == ERROR_FILE_NOT_FOUND => return Ok(()),
        Err(status) => {
            return Err(format!(
                "Не удалось открыть раздел автозагрузки реестра (код ошибки {}).",
                status.0
            ));
        }
    };
    let status = unsafe { RegDeleteValueW(key, VALUE_NAME) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if status == ERROR_SUCCESS || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!(
            "Не удалось отключить автозапуск (код ошибки {}).",
            status.0
        ))
    }
}

fn registered_executable(command: &str) -> Option<&str> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let end = rest.find('"')?;
        let exe = &rest[..end];
        return (!exe.is_empty()).then_some(exe);
    }
    let exe = command
        .split_once(" --")
        .map_or(command, |(exe, _)| exe)
        .trim();
    (!exe.is_empty()).then_some(exe)
}

fn command_points_to(command: &str, exe: &Path) -> bool {
    registered_executable(command).is_some_and(|registered| paths_equal(Path::new(registered), exe))
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    if normalized(a) == normalized(b) {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => normalized(&a) == normalized(&b),
        _ => false,
    }
}

fn normalized(path: &Path) -> String {
    let mut text = path.to_string_lossy().replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_string();
    }
    text.trim_end_matches('\\').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_quotes_executable_and_selects_tray() {
        let path = Path::new(r"C:\Tools\My Apps\UPin\upin.exe");
        let command = command_line(path);
        assert_eq!(command, "\"C:\\Tools\\My Apps\\UPin\\upin.exe\" --tray");
        assert_eq!(
            registered_executable(&command),
            Some(r"C:\Tools\My Apps\UPin\upin.exe")
        );
    }

    #[test]
    fn quoted_and_unquoted_commands_are_understood() {
        assert_eq!(
            registered_executable(r#""C:\Tools\UPin\upin.exe""#),
            Some(r"C:\Tools\UPin\upin.exe")
        );
        assert_eq!(
            registered_executable(r#""C:\Tools\UPin\upin.exe" --settings"#),
            Some(r"C:\Tools\UPin\upin.exe")
        );
        assert_eq!(
            registered_executable(r"C:\Tools\UPin\upin.exe --tray"),
            Some(r"C:\Tools\UPin\upin.exe")
        );
        assert_eq!(registered_executable(""), None);
        assert_eq!(registered_executable("\"\""), None);
    }

    #[test]
    fn path_comparison_ignores_case_slashes_and_verbatim_prefix() {
        assert!(paths_equal(
            Path::new(r"C:\Tools\UPin\upin.exe"),
            Path::new(r"c:\tools\upin\upin.EXE")
        ));
        assert!(paths_equal(
            Path::new(r"\\?\C:\Tools\UPin\upin.exe"),
            Path::new(r"C:\Tools\UPin\upin.exe")
        ));
        assert!(paths_equal(
            Path::new("C:/Tools/UPin/upin.exe"),
            Path::new(r"C:\Tools\UPin\upin.exe")
        ));
        assert!(!paths_equal(
            Path::new(r"C:\Tools\UPin\upin.exe"),
            Path::new(r"C:\Other\upin.exe")
        ));
    }

    #[test]
    fn command_points_only_to_matching_exe() {
        let exe = Path::new(r"C:\Tools\UPin\upin.exe");
        assert!(command_points_to(r#""C:\Tools\UPin\upin.exe" --tray"#, exe));
        assert!(!command_points_to(
            r#""C:\Tools\Other\upin.exe" --tray"#,
            exe
        ));
        assert!(!command_points_to("garbage", exe));
    }

    #[cfg(feature = "portable")]
    #[test]
    fn portable_build_does_not_touch_autostart() {
        const { assert!(!AVAILABLE) };
        assert!(!is_enabled());
        assert!(set_enabled(true).is_err());
    }
}
