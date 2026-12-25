#![windows_subsystem = "windows"]

use std::{
    env,
    mem::size_of,
    process,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, Ordering},
    },
    thread,
    time::Duration,
};

use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    SetStdHandle,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, FindWindowW,
    GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, KillTimer,
    MB_ICONERROR, MB_OK, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, MessageBoxW,
    PostMessageW, PostQuitMessage, RegisterClassW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE,
    SM_CXSMICON, SM_CYSMICON, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SetForegroundWindow, SetTimer, SetWindowPos, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_HOTKEY, WM_LBUTTONDBLCLK,
    WM_NULL, WM_RBUTTONUP, WM_SYSCOMMAND, WM_TIMER, WNDCLASSW, WS_EX_TOPMOST, WS_OVERLAPPED,
};
use windows::core::{Error as WindowsError, HSTRING, PCWSTR, w};

mod autostart;
mod border;
mod gui;
mod hook;
mod icon;
mod settings;
mod state;
mod taskbar;

const HOTKEY_ID: i32 = 1;
const TRAY_ICON_ID: u32 = 1;
const WM_TRAY_ICON: u32 = WM_APP + 1;

const WM_PIN_REQUEST: u32 = WM_APP + 2;
const WM_SHOW_SETTINGS: u32 = WM_APP + 3;
const MENU_TOGGLE: usize = 1001;
const MENU_EXIT: usize = 1002;
const MENU_SETTINGS: usize = 1003;
const MENU_BORDER: usize = 1004;
const MENU_AUTOSTART: usize = 1005;
const MENU_AVOID_TASKBAR: usize = 1006;
const MENU_TITLE_PIN: usize = 1201;
const BORDER_TIMER_ID: usize = 1;
const BORDER_TIMER_MS: u32 = 250;

static LAST_TARGET: AtomicIsize = AtomicIsize::new(0);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static HOTKEY_ACTIVE: AtomicBool = AtomicBool::new(false);
static ACTIVE_HOTKEY: Mutex<settings::Hotkey> = Mutex::new(settings::Hotkey::DEFAULT);

fn active_hotkey() -> settings::Hotkey {
    *ACTIVE_HOTKEY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn set_active_hotkey(hotkey: settings::Hotkey, active: bool) {
    *ACTIVE_HOTKEY
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = hotkey;
    HOTKEY_ACTIVE.store(active, Ordering::SeqCst);
}

fn register_hotkey_raw(hwnd: HWND, hotkey: settings::Hotkey) -> windows::core::Result<()> {
    unsafe {
        RegisterHotKey(
            Some(hwnd),
            HOTKEY_ID,
            HOT_KEY_MODIFIERS(MOD_NOREPEAT.0 | hotkey.modifiers),
            hotkey.key,
        )
    }
}

fn register_startup_hotkey(hwnd: HWND) -> Option<String> {
    let wanted = state::settings_snapshot().hotkey;
    match register_hotkey_raw(hwnd, wanted) {
        Ok(()) => {
            set_active_hotkey(wanted, true);
            None
        }
        Err(err) if wanted != settings::Hotkey::DEFAULT => {
            match register_hotkey_raw(hwnd, settings::Hotkey::DEFAULT) {
                Ok(()) => {
                    set_active_hotkey(settings::Hotkey::DEFAULT, true);
                    Some(format!(
                        "Не удалось назначить {}: {err}. Временно используется Ctrl+Alt+P.",
                        wanted.label()
                    ))
                }
                Err(_) => {
                    set_active_hotkey(wanted, false);
                    Some(format!(
                        "Не удалось назначить {}: {err}. Upin работает в трее; выберите другое сочетание в настройках.",
                        wanted.label()
                    ))
                }
            }
        }
        Err(err) => {
            set_active_hotkey(wanted, false);
            Some(format!(
                "Не удалось назначить {}: {err}. Upin работает в трее; выберите другое сочетание в настройках.",
                wanted.label()
            ))
        }
    }
}

pub fn change_hotkey(hotkey: settings::Hotkey) -> Result<(), String> {
    let raw = TRAY_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return Err("Служба Upin ещё не готова. Повторите попытку.".to_string());
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    let previous = active_hotkey();
    let was_active = HOTKEY_ACTIVE.load(Ordering::SeqCst);
    if was_active && previous == hotkey {
        state::set_hotkey(hotkey);
        return Ok(());
    }
    if was_active {
        let _ = unsafe { UnregisterHotKey(Some(hwnd), HOTKEY_ID) };
    }
    if register_hotkey_raw(hwnd, hotkey).is_err() {
        let restored = was_active && register_hotkey_raw(hwnd, previous).is_ok();
        HOTKEY_ACTIVE.store(restored, Ordering::SeqCst);
        return Err(format!(
            "Не удалось назначить {}. Возможно, сочетание уже занято другой программой или зарезервировано Windows.",
            hotkey.label()
        ));
    }
    set_active_hotkey(hotkey, true);
    state::set_hotkey(hotkey);
    update_tray_tooltip(hwnd);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Tray,
    Pin,
    Check,
    Toggle,
    Settings,
}

enum Command {
    Help,
    Tray,
    Pin { delay: u64 },
    Check { delay: u64 },
    Toggle,
    Settings,
}

fn main() {
    setup_stdio();

    let command = match parse_args() {
        Ok(command) => command,
        Err(message) => {
            eprintln!("{message}");
            print_usage();
            process::exit(2);
        }
    };

    match command {
        Command::Help => print_usage(),
        Command::Tray => run_background(false),
        Command::Settings => run_background(true),
        Command::Check { delay } => {
            wait_for_window(delay);
            let Some(hwnd) = foreground_window() else {
                eprintln!(
                    "Активное окно не найдено. Переключитесь на нужное окно во время отсчёта."
                );
                process::exit(1);
            };
            println!(
                "Активное окно: \"{}\" (HWND = {:?})",
                window_label(hwnd),
                hwnd.0
            );
            println!(
                "Закреплено поверх других: {}",
                if is_topmost(hwnd) { "да" } else { "нет" }
            );
            println!("Режим проверки: закрепление не выполнялось.");
        }
        Command::Pin { delay } => {
            wait_for_window(delay);
            let Some(hwnd) = foreground_window() else {
                eprintln!(
                    "Активное окно не найдено. Переключитесь на нужное окно во время отсчёта."
                );
                process::exit(1);
            };
            println!(
                "Активное окно: \"{}\" (HWND = {:?})",
                window_label(hwnd),
                hwnd.0
            );
            match pin_window(hwnd) {
                Ok(()) => println!("Готово: окно закреплено поверх остальных."),
                Err(err) => {
                    eprintln!("SetWindowPos завершился ошибкой: {err}");
                    process::exit(1);
                }
            }
        }
        Command::Toggle => {
            if !toggle_foreground_window(None, false) {
                process::exit(1);
            }
        }
    }
}

fn parse_args() -> Result<Command, String> {
    let mut mode: Option<Mode> = None;
    let mut delay: Option<u64> = None;

    for arg in env::args().skip(1) {
        match arg.as_str() {
            "-h" | "--help" => return Ok(Command::Help),
            "--tray" => set_mode(&mut mode, Mode::Tray)?,
            "--pin" => set_mode(&mut mode, Mode::Pin)?,
            "--check" => set_mode(&mut mode, Mode::Check)?,
            "--toggle" => set_mode(&mut mode, Mode::Toggle)?,
            "--settings" => set_mode(&mut mode, Mode::Settings)?,
            _ => match arg.parse::<u64>() {
                Ok(value) if delay.is_none() => delay = Some(value),
                Ok(_) => return Err("Задержка указана дважды.".to_string()),
                Err(_) => return Err(format!("Неизвестный аргумент: {arg}")),
            },
        }
    }

    let delay_given = delay.is_some();
    let delay = delay.unwrap_or(3);
    Ok(match mode {
        Some(Mode::Tray) => Command::Tray,
        Some(Mode::Pin) => Command::Pin { delay },
        Some(Mode::Check) => Command::Check { delay },
        Some(Mode::Toggle) => Command::Toggle,
        Some(Mode::Settings) => Command::Settings,
        None if delay_given => Command::Pin { delay },
        None => Command::Tray,
    })
}

fn set_mode(current: &mut Option<Mode>, mode: Mode) -> Result<(), String> {
    if current.is_some_and(|existing| existing != mode) {
        return Err("Можно указать только один режим.".to_string());
    }
    *current = Some(mode);
    Ok(())
}

fn print_usage() {
    let hotkey_label = state::settings_snapshot().hotkey.label();
    println!(
        "\
upin — закрепляет активное окно поверх остальных.

Использование:
  upin                     запустить в трее с горячей клавишей {hotkey_label}
  upin --tray              то же самое, явно
  upin --toggle            закрепить/открепить активное окно и выйти
  upin --pin [СЕКУНДЫ]     закрепить активное окно (по умолчанию через 3 с)
  upin [СЕКУНДЫ]           то же, что --pin [СЕКУНДЫ]
  upin --check [СЕКУНДЫ]   показать активное окно и его состояние
  upin --settings          открыть окно настроек UPin
  upin --help

В режиме трея:
  {hotkey_label} — закрепить или открепить активное окно;
  правый клик по значку — меню; двойной клик — настройки."
    );
    if settings::PORTABLE {
        println!(
            "\nПортативная сборка: настройки хранятся в settings.ini рядом с upin.exe, автозапуск отключён."
        );
    }
}

fn wait_for_window(seconds: u64) {
    if seconds == 0 {
        return;
    }
    println!("Переключитесь на нужное окно.");
    for remaining in (1..=seconds).rev() {
        println!("  {remaining}...");
        thread::sleep(Duration::from_secs(1));
    }
}

fn foreground_window() -> Option<HWND> {
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.0.is_null()).then_some(hwnd)
}

fn window_title(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }

        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

fn window_label(hwnd: HWND) -> String {
    let title = window_title(hwnd);
    if title.is_empty() {
        "(без названия)".to_string()
    } else {
        title
    }
}

fn is_topmost(hwnd: HWND) -> bool {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    (style as usize & WS_EX_TOPMOST.0 as usize) != 0
}

fn set_topmost(hwnd: HWND, pinned: bool) -> windows::core::Result<()> {
    let insert_after = if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST };
    unsafe {
        SetWindowPos(
            hwnd,
            Some(insert_after),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }
}

fn pin_window(hwnd: HWND) -> windows::core::Result<()> {
    if state::avoid_taskbar() {
        taskbar::pin_below_taskbars(hwnd)
    } else {
        set_topmost(hwnd, true)
    }
}

fn is_trackable_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == process::id() {
            return false;
        }
        if !IsWindowVisible(hwnd).as_bool() {
            return false;
        }
        let mut class_name = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class_name);
        if len <= 0 {
            return true;
        }
        let class_name = String::from_utf16_lossy(&class_name[..len as usize]);
        !matches!(
            class_name.as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Progman"
                | "WorkerW"
        )
    }
}

fn remembered_target() -> Option<HWND> {
    let raw = LAST_TARGET.load(Ordering::SeqCst);
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut core::ffi::c_void);
    unsafe { IsWindow(Some(hwnd)).as_bool().then_some(hwnd) }
}

unsafe extern "system" fn foreground_changed(
    _event_hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND && is_trackable_window(hwnd) {
        LAST_TARGET.store(hwnd.0 as isize, Ordering::SeqCst);
        state::on_foreground(hwnd);
    }
}

unsafe extern "system" fn location_changed(
    _event_hook: windows::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if id_object == 0 && id_child == 0 {
        state::on_location_changed(hwnd);
    }
}

fn target_window(tray_owner: Option<HWND>, prefer_last: bool) -> Option<HWND> {
    if prefer_last && let Some(hwnd) = remembered_target() {
        return Some(hwnd);
    }

    if let Some(hwnd) =
        foreground_window().filter(|hwnd| Some(*hwnd) != tray_owner && is_trackable_window(*hwnd))
    {
        LAST_TARGET.store(hwnd.0 as isize, Ordering::SeqCst);
        return Some(hwnd);
    }

    remembered_target()
}

fn toggle_foreground_window(tray_owner: Option<HWND>, prefer_last: bool) -> bool {
    match target_window(tray_owner, prefer_last) {
        Some(hwnd) => toggle_window(hwnd, tray_owner),
        None => {
            report_error(
                tray_owner,
                "Активное окно не найдено. Переключитесь на нужное окно и повторите.",
            );
            false
        }
    }
}

pub fn toggle_remembered_target(owner: HWND) {
    match remembered_target() {
        Some(target) => {
            toggle_window(target, Some(owner));
        }
        None => report_error(
            Some(owner),
            "Активное окно не найдено. Переключитесь на нужное окно и повторите.",
        ),
    }
}

fn toggle_window(hwnd: HWND, tray_owner: Option<HWND>) -> bool {
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        report_error(tray_owner, "Окно уже закрыто.");
        return false;
    }

    let title = window_label(hwnd);
    let was_topmost = is_topmost(hwnd);
    let changed = if was_topmost {
        set_topmost(hwnd, false)
    } else {
        pin_window(hwnd)
    };
    match changed {
        Ok(()) => {
            if was_topmost {
                state::remove_target(hwnd);
            } else {
                state::add_target(hwnd);
            }
            let action = if was_topmost {
                "Откреплено"
            } else {
                "Закреплено"
            };
            println!("{action}: \"{title}\"");
            true
        }
        Err(err) => {
            report_error(tray_owner, &format!("Не удалось изменить окно: {err}"));
            false
        }
    }
}

fn report_error(tray_owner: Option<HWND>, message: &str) {
    eprintln!("{message}");
    if let Some(owner) = tray_owner {
        show_balloon(owner, "UPin — ошибка", message);
    }
}

fn base_tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uCallbackMessage: WM_TRAY_ICON,
        ..Default::default()
    }
}

fn copy_to_wide(dst: &mut [u16], src: &str) {
    let mut index = 0;
    for unit in src.encode_utf16() {
        if index + 1 >= dst.len() {
            break;
        }
        dst[index] = unit;
        index += 1;
    }
    dst[index] = 0;
}

fn add_tray_icon(hwnd: HWND) -> Result<(), String> {
    unsafe {
        let icon = icon::load(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))?;
        let mut data = base_tray_data(hwnd);
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.hIcon = icon;
        copy_to_wide(
            &mut data.szTip,
            &format!(
                "UPin — закрепить окно ({}); двойной клик — настройки",
                active_hotkey().label()
            ),
        );
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            let code = GetLastError().0;
            let mut message = format!("Не удалось добавить значок в трей (код ошибки {code}).");
            if code == 5 {
                message.push_str(
                    "\n\nПохоже, программа запущена из папки с меткой Low Integrity: \
                     Windows в этом случае не разрешает добавить значок в трей.\n\
                     Скопируйте upin.exe и DLL рядом с ним в обычную папку \
                     (например, C:\\Tools\\UPin) и запустите оттуда.",
                );
            }
            return Err(message);
        }
    }
    Ok(())
}

fn update_tray_tooltip(hwnd: HWND) {
    let mut data = base_tray_data(hwnd);
    data.uFlags = NIF_TIP;
    copy_to_wide(
        &mut data.szTip,
        &format!(
            "UPin — закрепить окно ({}); двойной клик — настройки",
            active_hotkey().label()
        ),
    );
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let data = base_tray_data(hwnd);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

fn show_balloon(owner: HWND, title: &str, text: &str) {
    let mut data = base_tray_data(owner);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = NIIF_INFO;
    copy_to_wide(&mut data.szInfoTitle, title);
    copy_to_wide(&mut data.szInfo, text);
    unsafe {
        let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
    }
}

fn create_tray_window() -> Result<HWND, String> {
    unsafe {
        let module = GetModuleHandleW(None)
            .map_err(|err| format!("Не удалось получить дескриптор модуля: {err}"))?;
        let instance = HINSTANCE(module.0);
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: w!("UPinTrayWindow"),
            ..Default::default()
        };
        if RegisterClassW(&window_class) == 0 {
            return Err(format!(
                "Не удалось зарегистрировать класс окна: {}",
                WindowsError::from_thread()
            ));
        }

        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("UPinTrayWindow"),
            w!("UPin"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|err| format!("Не удалось создать служебное окно: {err}"))
    }
}

fn run_background(open_settings: bool) {
    if let Ok(existing) = unsafe { FindWindowW(w!("UPinTrayWindow"), w!("UPin")) }
        && !existing.0.is_null()
    {
        if open_settings {
            unsafe {
                let _ = PostMessageW(Some(existing), WM_SHOW_SETTINGS, WPARAM(0), LPARAM(0));
            }
        }
        return;
    }

    let hwnd = match create_tray_window() {
        Ok(hwnd) => hwnd,
        Err(err) => {
            eprintln!("{err}");
            process::exit(1);
        }
    };

    TRAY_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    let startup_hotkey_warning = register_startup_hotkey(hwnd);
    if let Some(warning) = &startup_hotkey_warning {
        eprintln!("{warning}");
    }

    if let Err(err) = add_tray_icon(hwnd) {
        eprintln!("{err}");
        unsafe {
            let _ = MessageBoxW(
                Some(hwnd),
                &HSTRING::from(err.as_str()),
                w!("UPin"),
                MB_OK | MB_ICONERROR,
            );
        }
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            HOTKEY_ACTIVE.store(false, Ordering::SeqCst);
        }
        process::exit(1);
    }
    if let Some(warning) = &startup_hotkey_warning {
        show_balloon(hwnd, "UPin — горячая клавиша", warning);
    }

    let event_hook = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if event_hook.0.is_null() {
        eprintln!("Не удалось отслеживать активные окна; пункт меню трея возьмёт текущее окно.");
    }

    let location_hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_LOCATIONCHANGE,
            EVENT_OBJECT_LOCATIONCHANGE,
            None,
            Some(location_changed),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if location_hook.0.is_null() {
        eprintln!("Не удалось отслеживать перемещение окон; рамка обновится по таймеру.");
    }

    if let Err(err) = hook::install() {
        eprintln!("Пункт в меню заголовка окон недоступен: {err}");
    }

    state::init();
    if unsafe { SetTimer(Some(hwnd), BORDER_TIMER_ID, BORDER_TIMER_MS, None) } == 0 {
        eprintln!("Не удалось запустить таймер обновления рамки.");
    }

    println!("UPin запущен в фоне.");
    println!(
        "Горячая клавиша {}: закрепить или открепить активное окно.",
        active_hotkey().label()
    );
    println!("ПКМ по заголовку окна (или Alt+Space) — «Закрепить поверх других окон».");
    println!("Правый клик по значку в трее — меню; двойной клик — настройки.");
    if open_settings {
        gui::show_settings_window();
    }

    let mut message = MSG::default();
    loop {
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == 0 {
            break;
        }
        if result.0 == -1 {
            eprintln!("Ошибка цикла сообщений.");
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
            }
            HOTKEY_ACTIVE.store(false, Ordering::SeqCst);
            remove_tray_icon(hwnd);
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            process::exit(1);
        }
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    let _ = unsafe { KillTimer(Some(hwnd), BORDER_TIMER_ID) };
    state::shutdown();
    hook::uninstall();
    if !event_hook.0.is_null() {
        unsafe {
            let _ = UnhookWinEvent(event_hook);
        }
    }
    if !location_hook.0.is_null() {
        unsafe {
            let _ = UnhookWinEvent(location_hook);
        }
    }
}

fn setup_stdio() {
    use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_MODE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::core::w;

    let has_args = env::args_os().len() > 1;
    unsafe {
        let output_ok = GetStdHandle(STD_OUTPUT_HANDLE).is_ok();
        let error_ok = GetStdHandle(STD_ERROR_HANDLE).is_ok();
        if output_ok && error_ok {
            return;
        }

        if has_args {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
            if let Ok(handle) = CreateFileW(
                w!("CONOUT$"),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0),
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            ) {
                if !output_ok {
                    let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
                }
                if !error_ok {
                    let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
                }
                return;
            }
        }

        if let Ok(handle) = CreateFileW(
            w!("NUL"),
            GENERIC_WRITE.0,
            FILE_SHARE_MODE(FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0),
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        ) {
            if !output_ok {
                let _ = SetStdHandle(STD_OUTPUT_HANDLE, handle);
            }
            if !error_ok {
                let _ = SetStdHandle(STD_ERROR_HANDLE, handle);
            }
        }
    }
}

fn show_tray_menu(hwnd: HWND) {
    unsafe {
        let target = target_window(Some(hwnd), true);
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };

        let toggle_label: Vec<u16> = format!(
            "Закрепить / открепить активное окно\t{}",
            active_hotkey().label()
        )
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
        let _ = AppendMenuW(menu, MF_STRING, MENU_TOGGLE, PCWSTR(toggle_label.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, w!(""));
        let border_flag = MF_STRING
            | if state::border_enabled() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let _ = AppendMenuW(
            menu,
            border_flag,
            MENU_BORDER,
            w!("Рамка вокруг закреплённых окон"),
        );
        let taskbar_flag = MF_STRING
            | if state::avoid_taskbar() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };
        let _ = AppendMenuW(
            menu,
            taskbar_flag,
            MENU_AVOID_TASKBAR,
            w!("Не перекрывать панель задач"),
        );
        if autostart::AVAILABLE {
            let autostart_flag = MF_STRING
                | if autostart::is_enabled() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
            let _ = AppendMenuW(
                menu,
                autostart_flag,
                MENU_AUTOSTART,
                w!("Запускать при входе в Windows"),
            );
        }
        let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("Настройки…"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, w!(""));
        let _ = AppendMenuW(menu, MF_STRING, MENU_EXIT, w!("Выход"));

        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);

        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RETURNCMD,
            point.x,
            point.y,
            None,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if let Some(window) = target {
            let _ = SetForegroundWindow(window);
        }

        match command.0 as usize {
            MENU_TOGGLE => {
                if let Some(target) = target {
                    toggle_window(target, Some(hwnd));
                } else {
                    report_error(Some(hwnd), "Активное окно не найдено.");
                }
            }
            MENU_BORDER => {
                state::set_border_enabled(!state::border_enabled());
                gui::refresh_controls();
            }
            MENU_AVOID_TASKBAR => {
                state::set_avoid_taskbar(!state::avoid_taskbar());
                gui::refresh_controls();
            }
            MENU_AUTOSTART => {
                if let Err(err) = autostart::set_enabled(!autostart::is_enabled()) {
                    report_error(Some(hwnd), &err);
                }
                gui::refresh_controls();
            }
            MENU_SETTINGS => {
                gui::show_settings_window();
            }
            MENU_EXIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

fn show_titlebar_menu(owner: HWND, target: HWND) {
    if !unsafe { IsWindow(Some(target)).as_bool() } {
        return;
    }
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
        return;
    };

    LAST_TARGET.store(target.0 as isize, Ordering::SeqCst);
    let pinned = is_topmost(target);
    let pin_flags = MF_STRING | if pinned { MF_CHECKED } else { MF_UNCHECKED };
    let pin_label = if pinned {
        w!("Открепить")
    } else {
        w!("Закрепить поверх других окон")
    };
    let minimized = unsafe { IsIconic(target).as_bool() };
    let maximized = unsafe { IsZoomed(target).as_bool() };
    let mut point = POINT::default();

    unsafe {
        let _ = AppendMenuW(menu, pin_flags, MENU_TITLE_PIN, pin_label);
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, w!(""));
        if minimized || maximized {
            let _ = AppendMenuW(menu, MF_STRING, SC_RESTORE as usize, w!("Восстановить"));
        }
        if !minimized {
            let _ = AppendMenuW(menu, MF_STRING, SC_MINIMIZE as usize, w!("Свернуть"));
        }
        if !minimized && !maximized {
            let _ = AppendMenuW(menu, MF_STRING, SC_MAXIMIZE as usize, w!("Развернуть"));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, w!(""));
        let _ = AppendMenuW(menu, MF_STRING, SC_CLOSE as usize, w!("Закрыть\tAlt+F4"));
        let _ = GetCursorPos(&mut point);
        let _ = SetForegroundWindow(target);
        let _ = SetForegroundWindow(owner);
    }

    let command = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RIGHTBUTTON | TPM_RETURNCMD,
            point.x,
            point.y,
            None,
            owner,
            None,
        )
    };
    unsafe {
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let _ = SetForegroundWindow(target);
    }

    let command = command.0 as usize;
    if command == MENU_TITLE_PIN {
        toggle_window(target, Some(owner));
    } else if command == SC_RESTORE as usize
        || command == SC_MINIMIZE as usize
        || command == SC_MAXIMIZE as usize
        || command == SC_CLOSE as usize
    {
        let _ = unsafe { PostMessageW(Some(target), WM_SYSCOMMAND, WPARAM(command), LPARAM(0)) };
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY => {
                if wparam.0 as i32 == HOTKEY_ID {
                    toggle_foreground_window(Some(hwnd), false);
                }
                LRESULT(0)
            }
            WM_PIN_REQUEST => {
                let target = HWND(wparam.0 as *mut core::ffi::c_void);
                if !target.0.is_null() {
                    toggle_window(target, Some(hwnd));
                }
                LRESULT(0)
            }
            crate::hook::WM_TITLEBAR_REQUEST => {
                let target = HWND(wparam.0 as *mut core::ffi::c_void);
                if !target.0.is_null() {
                    show_titlebar_menu(hwnd, target);
                }
                LRESULT(0)
            }
            WM_SHOW_SETTINGS => {
                gui::show_settings_window();
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == BORDER_TIMER_ID {
                    state::tick();
                    gui::refresh_tracking_controls();
                }
                LRESULT(0)
            }
            WM_TRAY_ICON => {
                let event = lparam.0 as u32;
                if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                    show_tray_menu(hwnd);
                } else if event == WM_LBUTTONDBLCLK {
                    gui::show_settings_window();
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID);
                HOTKEY_ACTIVE.store(false, Ordering::SeqCst);
                TRAY_HWND.store(0, Ordering::SeqCst);
                remove_tray_icon(hwnd);
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWNA, ShowWindow, WS_POPUP};
    use windows::core::w;

    #[test]
    fn topmost_style_can_be_toggled() {
        unsafe {
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("UPin test window"),
                WS_POPUP,
                0,
                0,
                100,
                100,
                None,
                None,
                None,
                None,
            )
            .expect("не удалось создать тестовое окно");

            let _ = ShowWindow(hwnd, SW_SHOWNA);
            assert!(!is_topmost(hwnd));
            set_topmost(hwnd, true).expect("не удалось закрепить тестовое окно");
            assert!(is_topmost(hwnd));
            set_topmost(hwnd, false).expect("не удалось открепить тестовое окно");
            assert!(!is_topmost(hwnd));

            let _ = DestroyWindow(hwnd);
        }
    }
}
