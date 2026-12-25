use std::{
    env, fs,
    path::{Path, PathBuf},
};

pub const MIN_WIDTH: i32 = 1;
pub const MAX_WIDTH: i32 = 16;
pub const DEFAULT_WIDTH: i32 = 3;
pub const PORTABLE: bool = cfg!(feature = "portable");

pub const HOTKEY_MOD_ALT: u32 = 0x1;
pub const HOTKEY_MOD_CONTROL: u32 = 0x2;
pub const HOTKEY_MOD_SHIFT: u32 = 0x4;
const SUPPORTED_HOTKEY_MODIFIERS: u32 = HOTKEY_MOD_ALT | HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT;
const VK_BACK: u32 = 0x08;
const VK_TAB: u32 = 0x09;
const VK_RETURN: u32 = 0x0D;
const VK_SPACE: u32 = 0x20;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_INSERT: u32 = 0x2D;
const VK_DELETE: u32 = 0x2E;
const VK_F1: u32 = 0x70;
const VK_F24: u32 = 0x87;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

impl Hotkey {
    pub const DEFAULT: Self = Self {
        modifiers: HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT,
        key: b'P' as u32,
    };

    pub fn new(modifiers: u32, key: u32) -> Option<Self> {
        let modifiers = modifiers & SUPPORTED_HOTKEY_MODIFIERS;
        let is_function_key = (VK_F1..=VK_F24).contains(&key);
        let has_safe_modifier = modifiers & (HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT) != 0;
        (support::is_supported_key(key) && (has_safe_modifier || is_function_key))
            .then_some(Self { modifiers, key })
    }

    pub fn label(self) -> String {
        let mut parts = Vec::with_capacity(4);
        if self.modifiers & HOTKEY_MOD_CONTROL != 0 {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers & HOTKEY_MOD_ALT != 0 {
            parts.push("Alt".to_string());
        }
        if self.modifiers & HOTKEY_MOD_SHIFT != 0 {
            parts.push("Shift".to_string());
        }
        parts.push(settings_key_label(self.key).to_string());
        parts.join("+")
    }
}

fn settings_key_label(key: u32) -> &'static str {
    const LETTERS: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    const DIGITS: [&str; 10] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9"];
    const FUNCTION_KEYS: [&str; 24] = [
        "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "F13", "F14",
        "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
    ];
    if (b'A' as u32..=b'Z' as u32).contains(&key) {
        return LETTERS[(key - b'A' as u32) as usize];
    }
    if (b'0' as u32..=b'9' as u32).contains(&key) {
        return DIGITS[(key - b'0' as u32) as usize];
    }
    if (VK_F1..=VK_F24).contains(&key) {
        return FUNCTION_KEYS[(key - VK_F1) as usize];
    }
    match key {
        VK_BACK => "Backspace",
        VK_TAB => "Tab",
        VK_RETURN => "Enter",
        VK_SPACE => "Пробел",
        VK_PRIOR => "PageUp",
        VK_NEXT => "PageDown",
        VK_END => "End",
        VK_HOME => "Home",
        VK_LEFT => "←",
        VK_UP => "↑",
        VK_RIGHT => "→",
        VK_DOWN => "↓",
        VK_INSERT => "Insert",
        VK_DELETE => "Delete",
        _ => "?",
    }
}

mod support {
    use super::*;

    pub fn is_supported_key(key: u32) -> bool {
        (b'A' as u32..=b'Z' as u32).contains(&key)
            || (b'0' as u32..=b'9' as u32).contains(&key)
            || (VK_F1..=VK_F24).contains(&key)
            || matches!(
                key,
                VK_BACK
                    | VK_TAB
                    | VK_RETURN
                    | VK_SPACE
                    | VK_PRIOR
                    | VK_NEXT
                    | VK_END
                    | VK_HOME
                    | VK_LEFT
                    | VK_UP
                    | VK_RIGHT
                    | VK_DOWN
                    | VK_INSERT
                    | VK_DELETE
            )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum QuickWidget {
    ActiveWindow = 0,
    Border = 1,
    UnpinAll = 2,
    Windows = 3,
    Taskbar = 4,
}

pub const ALL_QUICK_WIDGETS: [QuickWidget; 5] = [
    QuickWidget::ActiveWindow,
    QuickWidget::Border,
    QuickWidget::UnpinAll,
    QuickWidget::Windows,
    QuickWidget::Taskbar,
];
pub const QUICK_WIDGET_MASK: u32 = (1 << ALL_QUICK_WIDGETS.len()) - 1;
pub const DEFAULT_QUICK_WIDGETS: u32 = QuickWidget::ActiveWindow.bit() | QuickWidget::Border.bit();

impl QuickWidget {
    pub const fn bit(self) -> u32 {
        1 << self as u32
    }

    pub const fn label(self) -> &'static str {
        match self {
            QuickWidget::ActiveWindow => "Активное окно",
            QuickWidget::Border => "Рамка",
            QuickWidget::UnpinAll => "Открепить всё",
            QuickWidget::Windows => "Все окна",
            QuickWidget::Taskbar => "Панель задач",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Theme {
    #[default]
    Dark,
    Light,
    System,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Theme::Dark, Theme::Light, Theme::System];

    pub const fn key(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
            Theme::System => "system",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "dark" => Some(Theme::Dark),
            "light" => Some(Theme::Light),
            "system" => Some(Theme::System),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub const fn colorref(self) -> u32 {
        self.r as u32 | (self.g as u32) << 8 | (self.b as u32) << 16
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PastelColor {
    pub name: &'static str,
    pub rgb: Rgb,
}

impl PastelColor {
    const fn new(name: &'static str, r: u8, g: u8, b: u8) -> Self {
        Self {
            name,
            rgb: Rgb::new(r, g, b),
        }
    }
}

pub const PASTEL_COLORS: [PastelColor; 12] = [
    PastelColor::new("Красный", 0xFF, 0xB3, 0xBA),
    PastelColor::new("Оранжевый", 0xFF, 0xD0, 0xA1),
    PastelColor::new("Жёлтый", 0xFF, 0xE9, 0xA3),
    PastelColor::new("Зелёный", 0xB7, 0xE6, 0xB0),
    PastelColor::new("Голубой", 0xA7, 0xD8, 0xFF),
    PastelColor::new("Синий", 0x9F, 0xB8, 0xFF),
    PastelColor::new("Фиолетовый", 0xC9, 0xB6, 0xFF),
    PastelColor::new("Мятный", 0xA8, 0xEB, 0xC5),
    PastelColor::new("Бирюзовый", 0xA0, 0xE6, 0xE1),
    PastelColor::new("Лавандовый", 0xD6, 0xC2, 0xFF),
    PastelColor::new("Малиновый", 0xF6, 0xB4, 0xDF),
    PastelColor::new("Лаймовый", 0xD4, 0xEB, 0xA5),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub border_enabled: bool,
    pub border_width: i32,

    pub next_color: usize,

    pub avoid_taskbar: bool,

    pub theme: Theme,

    pub hotkey: Hotkey,

    pub quick_widgets: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            border_enabled: true,
            border_width: DEFAULT_WIDTH,
            next_color: 0,
            avoid_taskbar: true,
            theme: Theme::Dark,
            hotkey: Hotkey::DEFAULT,
            quick_widgets: DEFAULT_QUICK_WIDGETS,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        let Some(path) = settings_path() else {
            return Self::default();
        };
        match fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn save(self) {
        let Some(path) = settings_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, self.to_text());
    }

    fn to_text(self) -> String {
        format!(
            "border_enabled={}\nborder_width={}\nnext_color={}\navoid_taskbar={}\ntheme={}\nhotkey_modifiers={}\nhotkey_key={}\nquick_widgets={}\n",
            u8::from(self.border_enabled),
            self.border_width,
            self.next_color,
            u8::from(self.avoid_taskbar),
            self.theme.key(),
            self.hotkey.modifiers,
            self.hotkey.key,
            self.quick_widgets & QUICK_WIDGET_MASK
        )
    }

    fn parse(text: &str) -> Self {
        let mut settings = Self::default();
        let mut hotkey_modifiers = None;
        let mut hotkey_key = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "border_enabled" => match value.to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => settings.border_enabled = true,
                    "0" | "false" | "no" | "off" => settings.border_enabled = false,
                    _ => {}
                },
                "border_width" => {
                    if let Ok(width) = value.parse::<i32>() {
                        settings.border_width = normalize_width(width);
                    }
                }
                "next_color" => {
                    if let Ok(index) = value.parse::<usize>() {
                        settings.next_color = index % PASTEL_COLORS.len();
                    }
                }
                "avoid_taskbar" => match value.to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => settings.avoid_taskbar = true,
                    "0" | "false" | "no" | "off" => settings.avoid_taskbar = false,
                    _ => {}
                },
                "theme" => {
                    if let Some(theme) = Theme::parse(value) {
                        settings.theme = theme;
                    }
                }
                "hotkey_modifiers" => {
                    hotkey_modifiers = value.parse::<u32>().ok();
                }
                "hotkey_key" => {
                    hotkey_key = value.parse::<u32>().ok();
                }
                "quick_widgets" => {
                    if let Ok(mask) = value.parse::<u32>() {
                        settings.quick_widgets = mask & QUICK_WIDGET_MASK;
                    }
                }

                "border_color" => {}
                _ => {}
            }
        }
        if let (Some(modifiers), Some(key)) = (hotkey_modifiers, hotkey_key)
            && let Some(hotkey) = Hotkey::new(modifiers, key)
        {
            settings.hotkey = hotkey;
        }
        settings
    }
}

pub fn normalize_width(width: i32) -> i32 {
    width.clamp(MIN_WIDTH, MAX_WIDTH)
}

pub fn next_pastel(next: &mut usize, used: &[Rgb]) -> PastelColor {
    let count = PASTEL_COLORS.len();
    let start = *next % count;
    let index = (0..count)
        .map(|offset| (start + offset) % count)
        .find(|&index| !used.contains(&PASTEL_COLORS[index].rgb))
        .unwrap_or(start);
    *next = (index + 1) % count;
    PASTEL_COLORS[index]
}

pub fn settings_path() -> Option<PathBuf> {
    if PORTABLE {
        return env::current_exe()
            .ok()
            .and_then(|exe| portable_settings_path(&exe));
    }
    env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join("UPin").join("settings.ini"))
}

fn portable_settings_path(exe: &Path) -> Option<PathBuf> {
    exe.parent()
        .filter(|directory| !directory.as_os_str().is_empty())
        .map(|directory| directory.join("settings.ini"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_settings_file_lives_next_to_the_program() {
        assert_eq!(
            portable_settings_path(Path::new(r"C:\Tools\UPin\upin.exe")),
            Some(PathBuf::from(r"C:\Tools\UPin\settings.ini"))
        );
        assert_eq!(
            portable_settings_path(Path::new(r"C:\Tools\UPin\current\upin.exe")),
            Some(PathBuf::from(r"C:\Tools\UPin\current\settings.ini"))
        );
        assert_eq!(portable_settings_path(Path::new("upin.exe")), None);
    }

    #[test]
    fn build_uses_the_expected_settings_location() {
        let path = settings_path().expect("путь к файлу настроек");
        if PORTABLE {
            assert_eq!(
                path,
                env::current_exe()
                    .expect("путь к тестовому exe")
                    .with_file_name("settings.ini")
            );
        } else {
            assert!(path.ends_with(Path::new("UPin").join("settings.ini")));
        }
    }

    #[test]
    fn defaults_enable_border() {
        let settings = Settings::default();
        assert!(settings.border_enabled);
        assert_eq!(settings.border_width, 3);
        assert_eq!(settings.next_color, 0);
        assert!(settings.avoid_taskbar);
        assert_eq!(settings.theme, Theme::Dark);
        assert_eq!(settings.hotkey, Hotkey::DEFAULT);
        assert_eq!(settings.quick_widgets, DEFAULT_QUICK_WIDGETS);
    }

    #[test]
    fn palette_has_distinct_pastel_colors() {
        assert_eq!(PASTEL_COLORS.len(), 12);
        for (index, color) in PASTEL_COLORS.iter().enumerate() {
            assert!(!color.name.is_empty());
            let max = color.rgb.r.max(color.rgb.g).max(color.rgb.b);
            let min = color.rgb.r.min(color.rgb.g).min(color.rgb.b);

            assert!(max >= 0xE0);
            assert!(max - min <= 100);
            for other in &PASTEL_COLORS[index + 1..] {
                assert_ne!(color.rgb, other.rgb);
                assert_ne!(color.name, other.name);
            }
        }
    }

    #[test]
    fn palette_starts_with_a_pastel_rainbow() {
        let rainbow: Vec<&str> = PASTEL_COLORS[..7].iter().map(|color| color.name).collect();
        assert_eq!(
            rainbow,
            [
                "Красный",
                "Оранжевый",
                "Жёлтый",
                "Зелёный",
                "Голубой",
                "Синий",
                "Фиолетовый",
            ]
        );
    }

    #[test]
    fn text_roundtrip() {
        let settings = Settings {
            border_enabled: false,
            border_width: 16,
            next_color: 7,
            avoid_taskbar: false,
            theme: Theme::Light,
            hotkey: Hotkey::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT, b'K' as u32)
                .expect("допустимое сочетание"),
            quick_widgets: QuickWidget::UnpinAll.bit() | QuickWidget::Windows.bit(),
        };
        assert_eq!(Settings::parse(&settings.to_text()), settings);
        assert_eq!(
            settings.to_text(),
            "border_enabled=0\nborder_width=16\nnext_color=7\navoid_taskbar=0\ntheme=light\nhotkey_modifiers=6\nhotkey_key=75\nquick_widgets=12\n"
        );
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        let settings = Settings::parse(
            "border_enabled=maybe\nborder_width=not-a-number\nnext_color=many\nunknown=1\n",
        );
        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn legacy_color_setting_is_accepted_and_ignored() {
        let settings = Settings::parse("border_enabled=0\nborder_color=#00A8FF\nborder_width=2\n");
        assert!(!settings.border_enabled);
        assert_eq!(settings.border_width, 2);
        assert_eq!(settings.next_color, 0);

        assert!(settings.avoid_taskbar);
        assert_eq!(settings.theme, Theme::Dark);
    }

    #[test]
    fn every_theme_is_saved_and_restored() {
        for theme in Theme::ALL {
            let settings = Settings {
                theme,
                ..Settings::default()
            };
            assert_eq!(Settings::parse(&settings.to_text()), settings);
            assert_eq!(
                Settings::parse(&format!("theme={}\n", theme.key())).theme,
                theme
            );
        }

        assert_eq!(Settings::parse("border_width=4\n").theme, Theme::Dark);
        assert_eq!(Settings::parse("theme=unknown\n").theme, Theme::Dark);
    }

    #[test]
    fn taskbar_setting_is_parsed_and_defaults_to_enabled() {
        assert!(Settings::default().avoid_taskbar);
        let custom = Settings::parse("avoid_taskbar=0\nborder_width=8\n");
        assert!(!custom.avoid_taskbar);
        assert_eq!(custom.border_width, 8);
        for enabled in ["1", "true", "YES", "on"] {
            let settings = Settings::parse(&format!("avoid_taskbar={enabled}\n"));
            assert!(settings.avoid_taskbar, "значение {enabled}");
        }
        for disabled in ["0", "false", "No", "OFF"] {
            let settings = Settings::parse(&format!("avoid_taskbar={disabled}\n"));
            assert!(!settings.avoid_taskbar, "значение {disabled}");
        }
        assert!(Settings::parse("avoid_taskbar=maybe\n").avoid_taskbar);
    }

    #[test]
    fn every_pixel_width_in_range_is_supported() {
        for width in MIN_WIDTH..=MAX_WIDTH {
            let settings = Settings::parse(&format!("border_width={width}\n"));
            assert_eq!(settings.border_width, width);
        }
        assert_eq!(Settings::parse("border_width=0\n").border_width, MIN_WIDTH);
        assert_eq!(
            Settings::parse("border_width=999\n").border_width,
            MAX_WIDTH
        );
    }

    #[test]
    fn color_cursor_is_normalized() {
        assert_eq!(Settings::parse("next_color=14\n").next_color, 2);
        let settings = Settings::parse("next_color=999999999999999999999999\n");
        assert_eq!(settings.next_color, 0);
    }

    #[test]
    fn first_windows_get_different_colors_in_palette_order() {
        let mut next = 0;
        let mut used = Vec::new();
        for (index, pastel) in PASTEL_COLORS.iter().enumerate() {
            let chosen = next_pastel(&mut next, &used);
            assert_eq!(chosen, *pastel);
            assert!(!used.contains(&chosen.rgb));
            used.push(chosen.rgb);
            assert_eq!(next, (index + 1) % PASTEL_COLORS.len());
        }
    }

    #[test]
    fn cursor_skips_colors_that_are_already_in_use() {
        let mut next = 1;
        let used = [PASTEL_COLORS[1].rgb, PASTEL_COLORS[2].rgb];
        assert_eq!(next_pastel(&mut next, &used), PASTEL_COLORS[3]);
        assert_eq!(next, 4);
    }

    #[test]
    fn palette_wraps_and_prefers_a_free_color() {
        let count = PASTEL_COLORS.len();
        let mut used: Vec<Rgb> = PASTEL_COLORS.iter().map(|color| color.rgb).collect();
        let mut next = count - 1;

        assert_eq!(next_pastel(&mut next, &used), PASTEL_COLORS[count - 1]);
        assert_eq!(next, 0);

        used.remove(2);
        assert_eq!(next_pastel(&mut next, &used), PASTEL_COLORS[2]);
        assert_eq!(next, 3);
    }

    #[test]
    fn rgb_converts_to_colorref_in_bgr_order() {
        let color = Rgb::new(0x12, 0x34, 0xAB);
        assert_eq!(color.colorref(), 0x00AB3412);
    }

    #[test]
    fn hotkeys_roundtrip_and_reject_unsafe_combinations() {
        for hotkey in [
            Hotkey::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_ALT, b'P' as u32),
            Hotkey::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT, b'K' as u32),
            Hotkey::new(HOTKEY_MOD_ALT, VK_SPACE),
            Hotkey::new(0, VK_F1),
            Hotkey::new(HOTKEY_MOD_SHIFT, 0x86),
        ] {
            let hotkey = hotkey.expect("допустимое сочетание");
            let settings = Settings {
                hotkey,
                ..Settings::default()
            };
            assert_eq!(Settings::parse(&settings.to_text()), settings);
        }
        assert_eq!(Hotkey::DEFAULT.label(), "Ctrl+Alt+P");
        assert_eq!(
            Hotkey::new(HOTKEY_MOD_CONTROL | HOTKEY_MOD_SHIFT, b'K' as u32)
                .unwrap()
                .label(),
            "Ctrl+Shift+K"
        );

        assert_eq!(Hotkey::new(0, b'P' as u32), None);
        assert_eq!(Hotkey::new(HOTKEY_MOD_SHIFT, b'P' as u32), None);
        assert_eq!(Hotkey::new(HOTKEY_MOD_CONTROL, 0x07), None);
        assert_eq!(
            Hotkey::new(0x40 | HOTKEY_MOD_CONTROL, b'P' as u32),
            Some(Hotkey::new(HOTKEY_MOD_CONTROL, b'P' as u32).unwrap())
        );
    }

    #[test]
    fn invalid_or_legacy_settings_keep_default_hotkey_and_widgets() {
        let legacy = Settings::parse("border_width=4\ntheme=system\n");
        assert_eq!(legacy.hotkey, Hotkey::DEFAULT);
        assert_eq!(legacy.quick_widgets, DEFAULT_QUICK_WIDGETS);
        let invalid = Settings::parse("hotkey_modifiers=2\nhotkey_key=7\nquick_widgets=много\n");
        assert_eq!(invalid.hotkey, Hotkey::DEFAULT);
        assert_eq!(invalid.quick_widgets, DEFAULT_QUICK_WIDGETS);
        assert_eq!(
            Settings::parse("quick_widgets=999\n").quick_widgets,
            999 & QUICK_WIDGET_MASK
        );
        assert_eq!(
            Settings::parse("quick_widgets=0\n").quick_widgets,
            0,
            "пользователь может убрать все виджеты"
        );
    }
}
