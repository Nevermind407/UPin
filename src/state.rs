use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    process,
};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows::core::PWSTR;

use crate::border::{self, Border};
use crate::settings::{Hotkey, QuickWidget, Rgb, Settings, Theme, next_pastel};
use crate::taskbar;
use crate::{is_topmost, window_title};

thread_local! {
    static STATE: RefCell<AppState> = RefCell::new(AppState::new());
}

pub struct AppState {
    pub settings: Settings,
    targets: Vec<Target>,
    borders: Vec<Border>,
}

#[derive(Clone, Copy)]
struct Target {
    hwnd: HWND,
    pid: u32,
    color: Rgb,
}

pub struct OpenWindowInfo {
    pub hwnd: HWND,
    pub title: String,
    pub process: String,
    pub color: Option<Rgb>,
    pub pinned: bool,
    pub minimized: bool,
}

impl AppState {
    fn new() -> Self {
        Self {
            settings: Settings::load(),
            targets: Vec::new(),
            borders: Vec::new(),
        }
    }

    fn add_target(&mut self, hwnd: HWND) {
        if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return;
        }
        let pid = process_id(hwnd);
        if pid == 0 || pid == process::id() {
            return;
        }
        if let Some(position) = self.targets.iter().position(|target| target.hwnd == hwnd) {
            if self.targets[position].pid == pid {
                return;
            }

            self.targets.remove(position);
        }
        let used: Vec<Rgb> = self.targets.iter().map(|target| target.color).collect();
        let color = next_pastel(&mut self.settings.next_color, &used).rgb;
        self.targets.push(Target { hwnd, pid, color });

        self.settings.save();
    }

    fn remove_target(&mut self, hwnd: HWND) {
        self.borders.retain(|border| border.target() != hwnd);
    }

    fn discover_topmost(&mut self) {
        let mut found: Vec<HWND> = Vec::new();
        unsafe {
            let _ = EnumWindows(
                Some(collect_topmost),
                LPARAM(&mut found as *mut Vec<HWND> as isize),
            );
        }
        for hwnd in found {
            self.add_target(hwnd);
        }
    }

    fn refresh_borders(&mut self) -> Result<(), String> {
        self.targets.retain(target_is_alive);
        let targets: Vec<Target> = self
            .targets
            .iter()
            .copied()
            .filter(|target| is_topmost(target.hwnd))
            .collect();
        self.borders
            .retain(|border| targets.iter().any(|target| target.hwnd == border.target()));

        let settings = self.settings;
        let mut lowered_targets = false;
        if settings.avoid_taskbar {
            for target in &targets {
                if taskbar::ensure_below_taskbars(target.hwnd).unwrap_or(false) {
                    lowered_targets = true;
                }
            }
        }

        let mut failed = Vec::new();
        let mut first_error = None;
        for target in &targets {
            if self
                .borders
                .iter()
                .any(|border| border.target() == target.hwnd)
            {
                continue;
            }
            match Border::new(target.hwnd) {
                Ok(border) => self.borders.push(border),
                Err(err) => {
                    first_error.get_or_insert(err);
                    failed.push(target.hwnd);
                }
            }
        }
        if !failed.is_empty() {
            self.targets.retain(|target| !failed.contains(&target.hwnd));
        }

        let width = settings.border_width;
        for border in &mut self.borders {
            if !settings.border_enabled {
                border.hide();
                continue;
            }
            let Some(target) = targets.iter().find(|target| target.hwnd == border.target()) else {
                continue;
            };
            let visible = unsafe { IsWindowVisible(target.hwnd).as_bool() }
                && !unsafe { IsIconic(target.hwnd).as_bool() }
                && !border::is_cloaked(target.hwnd);
            if visible && let Some(rect) = border::frame_rect(target.hwnd) {
                border.sync(rect, width, target.color.colorref(), settings.avoid_taskbar);
            } else {
                border.hide();
            }
            if settings.avoid_taskbar {
                border.ensure_below_taskbar();
            }
        }
        if settings.avoid_taskbar && lowered_targets {
            for border in &self.borders {
                border.raise(true);
            }
        }

        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

fn with_state<R>(f: impl FnOnce(&mut AppState) -> R) -> R {
    STATE.with(|state| f(&mut state.borrow_mut()))
}

pub fn init() {
    with_state(|state| {
        state.discover_topmost();
        let _ = state.refresh_borders();
    });
}

pub fn tick() {
    with_state(|state| {
        state.discover_topmost();
        let _ = state.refresh_borders();
    });
}

pub fn on_foreground(hwnd: HWND) {
    with_state(|state| {
        if is_border_candidate(hwnd) {
            state.add_target(hwnd);
        }
        let _ = state.refresh_borders();
        let avoid_taskbar = state.settings.avoid_taskbar;
        for border in &state.borders {
            border.raise(avoid_taskbar);
        }
    });
}

pub fn on_location_changed(hwnd: HWND) {
    with_state(|state| {
        if state.targets.iter().any(|target| target.hwnd == hwnd) {
            let _ = state.refresh_borders();
        }
    });
}

pub fn add_target(hwnd: HWND) {
    with_state(|state| {
        state.add_target(hwnd);
        let _ = state.refresh_borders();
    });
}

pub fn remove_target(hwnd: HWND) {
    with_state(|state| {
        state.remove_target(hwnd);
        let _ = state.refresh_borders();
    });
}

pub fn shutdown() {
    with_state(|state| {
        state.targets.clear();
        state.borders.clear();
    });
}

pub fn settings_snapshot() -> Settings {
    with_state(|state| state.settings)
}

pub fn border_enabled() -> bool {
    with_state(|state| state.settings.border_enabled)
}

pub fn avoid_taskbar() -> bool {
    with_state(|state| state.settings.avoid_taskbar)
}

pub fn set_border_enabled(enabled: bool) {
    with_state(|state| {
        if state.settings.border_enabled == enabled {
            return;
        }
        state.settings.border_enabled = enabled;
        state.settings.save();
        let _ = state.refresh_borders();
    });
}

pub fn set_border_width(width: i32) {
    let width = crate::settings::normalize_width(width);
    with_state(|state| {
        if state.settings.border_width == width {
            return;
        }
        state.settings.border_width = width;
        state.settings.save();
        let _ = state.refresh_borders();
    });
}

pub fn set_avoid_taskbar(enabled: bool) {
    with_state(|state| {
        if state.settings.avoid_taskbar == enabled {
            return;
        }
        state.settings.avoid_taskbar = enabled;
        state.settings.save();
        if enabled {
            let _ = state.refresh_borders();
            return;
        }

        for target in state
            .targets
            .iter()
            .filter(|target| is_topmost(target.hwnd))
        {
            let _ = taskbar::raise_to_topmost(target.hwnd);
        }
        for border in &state.borders {
            border.raise(false);
        }
        let _ = state.refresh_borders();
    });
}

pub fn tracked_colors() -> Vec<Rgb> {
    with_state(|state| {
        state
            .targets
            .iter()
            .filter(|target| target_is_alive(target))
            .map(|target| target.color)
            .collect()
    })
}

pub fn pinned_count() -> usize {
    with_state(|state| {
        state
            .targets
            .iter()
            .filter(|target| target_is_alive(target) && is_topmost(target.hwnd))
            .count()
    })
}

pub fn tracking_signature() -> u64 {
    let mut hasher = DefaultHasher::new();
    for hwnd in open_window_handles() {
        (hwnd.0 as isize).hash(&mut hasher);
        process_id(hwnd).hash(&mut hasher);
        is_topmost(hwnd).hash(&mut hasher);
        unsafe { IsIconic(hwnd).as_bool() }.hash(&mut hasher);
        crate::window_title(hwnd).hash(&mut hasher);
    }
    hasher.finish()
}

pub fn set_theme(theme: Theme) {
    with_state(|state| {
        if state.settings.theme == theme {
            return;
        }
        state.settings.theme = theme;
        state.settings.save();
    });
}

pub fn set_hotkey(hotkey: Hotkey) {
    with_state(|state| {
        if state.settings.hotkey == hotkey {
            return;
        }
        state.settings.hotkey = hotkey;
        state.settings.save();
    });
}

pub fn toggle_quick_widget(widget: QuickWidget) {
    with_state(|state| {
        state.settings.quick_widgets ^= widget.bit();
        state.settings.quick_widgets &= crate::settings::QUICK_WIDGET_MASK;
        state.settings.save();
    });
}

pub fn set_pinned(hwnd: HWND, pinned: bool) -> Result<(), String> {
    if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        return Err("Окно уже закрыто.".to_string());
    }
    with_state(|state| {
        if pinned {
            if !state.targets.iter().any(|target| target.hwnd == hwnd) {
                state.add_target(hwnd);
            }
            let result = if state.settings.avoid_taskbar {
                taskbar::pin_below_taskbars(hwnd)
            } else {
                crate::set_topmost(hwnd, true)
            };
            result.map_err(|err| format!("Не удалось закрепить окно: {err}"))?;
        } else {
            crate::set_topmost(hwnd, false)
                .map_err(|err| format!("Не удалось открепить окно: {err}"))?;
        }
        let _ = state.refresh_borders();
        Ok(())
    })
}

pub fn unpin_all() -> Result<usize, String> {
    with_state(|state| {
        let pinned: Vec<HWND> = state
            .targets
            .iter()
            .filter(|target| target_is_alive(target) && is_topmost(target.hwnd))
            .map(|target| target.hwnd)
            .collect();
        let count = pinned.len();
        let mut first_error = None;
        for hwnd in pinned {
            if let Err(err) = crate::set_topmost(hwnd, false) {
                first_error
                    .get_or_insert_with(|| format!("Не удалось открепить часть окон: {err}"));
            }
        }
        let _ = state.refresh_borders();
        match first_error {
            Some(err) => Err(err),
            None => Ok(count),
        }
    })
}

fn process_id(hwnd: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

fn target_is_alive(target: &Target) -> bool {
    unsafe { IsWindow(Some(target.hwnd)).as_bool() && process_id(target.hwnd) == target.pid }
}

fn process_name(pid: u32) -> String {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(path.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        if result.is_err() {
            return String::new();
        }
        let full = String::from_utf16_lossy(&path[..length as usize]);
        std::path::Path::new(&full)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

pub fn open_windows() -> Vec<OpenWindowInfo> {
    let handles = open_window_handles();
    with_state(|state| {
        handles
            .into_iter()
            .filter_map(|hwnd| {
                let pid = process_id(hwnd);
                if pid == 0 || pid == process::id() {
                    return None;
                }
                let target = state
                    .targets
                    .iter()
                    .find(|target| target.hwnd == hwnd && target.pid == pid);
                Some(OpenWindowInfo {
                    hwnd,
                    title: window_title(hwnd),
                    process: process_name(pid),
                    color: target.map(|target| target.color),
                    pinned: is_topmost(hwnd),
                    minimized: unsafe { IsIconic(hwnd).as_bool() },
                })
            })
            .collect()
    })
}

pub fn open_window_handles() -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect_open_window),
            LPARAM(&mut found as *mut Vec<HWND> as isize),
        );
    }
    found
}

fn is_open_app_window(hwnd: HWND) -> bool {
    if hwnd.0.is_null()
        || unsafe {
            !IsWindow(Some(hwnd)).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
                || border::is_cloaked(hwnd)
        }
    {
        return false;
    }
    let pid = process_id(hwnd);
    if pid == 0 || pid == process::id() {
        return false;
    }
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
    if ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
        return false;
    }

    let has_owner = unsafe { GetWindow(hwnd, GW_OWNER) }
        .map(|owner| !owner.0.is_null())
        .unwrap_or(false);
    if has_owner && ex_style & WS_EX_APPWINDOW.0 == 0 {
        return false;
    }
    let minimized = unsafe { IsIconic(hwnd).as_bool() };
    if !minimized {
        let Some(rect) = border::frame_rect(hwnd) else {
            return false;
        };
        if rect.right - rect.left < 80 || rect.bottom - rect.top < 50 {
            return false;
        }
    }
    if window_title(hwnd).trim().is_empty() {
        return false;
    }
    let mut class_name = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut class_name) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_name[..len as usize]);
    !is_system_window_class(&class_name)
}

unsafe extern "system" fn collect_open_window(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if is_open_app_window(hwnd) {
        found.push(hwnd);
    }
    windows::core::BOOL(1)
}

fn is_border_candidate(hwnd: HWND) -> bool {
    if hwnd.0.is_null()
        || unsafe {
            !IsWindow(Some(hwnd)).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
                || IsIconic(hwnd).as_bool()
        }
        || !is_topmost(hwnd)
        || border::is_cloaked(hwnd)
    {
        return false;
    }

    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == process::id() {
        return false;
    }

    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as usize;
    let overlay_bits = (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) as usize;
    if ex_style & overlay_bits != 0 {
        return false;
    }

    if window_title(hwnd).is_empty() {
        return false;
    }
    let Some(rect) = border::frame_rect(hwnd) else {
        return false;
    };
    if rect.right - rect.left < 80 || rect.bottom - rect.top < 50 {
        return false;
    }

    let mut class_name = [0u16; 64];
    let len = unsafe { GetClassNameW(hwnd, &mut class_name) };
    if len <= 0 {
        return false;
    }
    let class_name = String::from_utf16_lossy(&class_name[..len as usize]);
    !is_system_window_class(&class_name)
}

fn is_system_window_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Progman"
            | "WorkerW"
            | "ThumbnailDeviceHelperWnd"
            | "XamlExplorerHostIslandWindow_WASDK"
            | "Windows.UI.Core.CoreWindow"
            | "ForegroundStaging"
            | "MultitaskingViewFrame"
            | "TaskListThumbnailWnd"
            | "Shell_InputSwitchTopLevelWindow"
            | "EdgeUiInputTopWndClass"
            | "SysShadow"
    )
}

unsafe extern "system" fn collect_topmost(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    let found = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    if is_border_candidate(hwnd) {
        found.push(hwnd);
    }
    windows::core::BOOL(1)
}
