use std::{
    cell::RefCell,
    ffi::c_void,
    mem::size_of,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use windows::Win32::Foundation::{GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION,
    DWM_TNP_SOURCECLIENTAREAONLY, DWM_TNP_VISIBLE, DWM_WINDOW_CORNER_PREFERENCE,
    DWMWA_BORDER_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DwmGetColorizationColor, DwmRegisterThumbnail, DwmSetWindowAttribute,
    DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EndPaint, HBRUSH, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, SRCCOPY, ScreenToClient,
    SelectObject,
};
use windows::Win32::Graphics::GdiPlus as gp;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GCLP_HICON, GCLP_HICONSM, GetClassLongPtrW, GetSystemMetrics,
    HICON, HTCLIENT, HWND_TOPMOST, ICON_BIG, IDC_ARROW, IDC_HAND, IsIconic, IsWindow,
    IsWindowVisible, LoadCursorW, MB_ICONERROR, MB_OK, MINMAXINFO, MessageBoxW, RegisterClassExW,
    SM_CXICON, SM_CXSCREEN, SM_CXSMICON, SM_CYICON, SM_CYSCREEN, SM_CYSMICON, SMTO_ABORTIFHUNG,
    SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
    SendMessageTimeoutW, SetCursor, SetForegroundWindow, SetWindowPos, ShowWindow,
    WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND,
    WM_GETICON, WM_GETMINMAXINFO, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_PAINT,
    WM_SETCURSOR, WM_SETFOCUS, WM_SETTINGCHANGE, WM_SYSKEYDOWN, WNDCLASSEXW, WS_EX_APPWINDOW,
    WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use crate::autostart;
use crate::icon;
use crate::settings::{
    self, ALL_QUICK_WIDGETS, HOTKEY_MOD_ALT, HOTKEY_MOD_CONTROL, HOTKEY_MOD_SHIFT, Hotkey,
    MAX_WIDTH, MIN_WIDTH, PASTEL_COLORS, QuickWidget, Theme, next_pastel,
};
use crate::state;

const SETTINGS_CLASS: PCWSTR = w!("UPinSettingsWindow");

const WINDOW_WIDTH: i32 = 1040;
const WINDOW_HEIGHT: i32 = 740;
const TITLEBAR_HEIGHT: i32 = 56;
const TABBAR_HEIGHT: i32 = 44;
const CONTENT_X: i32 = 28;
const CONTENT_WIDTH: i32 = WINDOW_WIDTH - CONTENT_X * 2;
const PAGE_TITLE_Y: i32 = 117;
const PAGE_CARD_TOP: i32 = 180;
const FOOTER_Y: i32 = WINDOW_HEIGHT - 42;
const CARD_RADIUS: f32 = 14.0;

const TAB_WINDOWS_BOUNDS: Bounds = Bounds::new(20, TITLEBAR_HEIGHT, 116, TABBAR_HEIGHT);
const TAB_SETTINGS_BOUNDS: Bounds = Bounds::new(138, TITLEBAR_HEIGHT, 130, TABBAR_HEIGHT);
const WINDOWS_TAB_LABEL_X: i32 = 28;
const WINDOWS_TAB_BADGE_X: i32 = 76;
const SETTINGS_TAB_LABEL_X: i32 = 150;
const TAB_UNDERLINE_Y: i32 = TITLEBAR_HEIGHT + TABBAR_HEIGHT - 5;

const MINIMIZE_BOUNDS: Bounds = Bounds::new(WINDOW_WIDTH - 88, 11, 36, 34);
const CLOSE_BOUNDS: Bounds = Bounds::new(WINDOW_WIDTH - 48, 11, 36, 34);

const LIST_X: i32 = CONTENT_X;
const LIST_Y: i32 = 180;
const LIST_WIDTH: i32 = CONTENT_WIDTH;
const LIST_HEIGHT: i32 = 495;
const LIST_HEADER_HEIGHT: i32 = 43;
const LIST_BODY_Y: i32 = LIST_Y + LIST_HEADER_HEIGHT;
const ROW_HEIGHT: i32 = 90;
const VISIBLE_ROWS: usize = 5;
const LIST_COLUMN_LEFT: i32 = 48;
const LIST_COLUMN_RIGHT: i32 = 990;
const ROW_PREVIEW_X: i32 = 46;
const ROW_PREVIEW_Y: i32 = 13;
const ROW_PREVIEW_WIDTH: i32 = 114;
const ROW_PREVIEW_HEIGHT: i32 = 64;
const ROW_TEXT_X: i32 = 176;
const ROW_TEXT_WIDTH: i32 = 420;
const ROW_SWATCH_X: i32 = 628;
const ROW_SWATCH_SIZE: i32 = 20;
const ROW_STATUS_X: i32 = 667;
const ROW_STATUS_Y: i32 = 30;
const ROW_STATUS_WIDTH: i32 = 124;
const ROW_STATUS_HEIGHT: i32 = 28;
const ROW_ACTION_BOUNDS: Bounds = Bounds::new(878, 27, 112, 36);
const SCROLLBAR_X: i32 = 1000;
const SCROLLBAR_Y: i32 = LIST_BODY_Y + 6;
const SCROLLBAR_HEIGHT: i32 = VISIBLE_ROWS as i32 * ROW_HEIGHT - 12;
const UNPIN_ALL_BOUNDS: Bounds = Bounds::new(WINDOW_WIDTH - CONTENT_X - 176, 123, 176, 36);

const LEFT_X: i32 = CONTENT_X;
const LEFT_WIDTH: i32 = 632;
const LEFT_INNER_LEFT: i32 = LEFT_X + 22;
const LEFT_INNER_RIGHT: i32 = LEFT_X + LEFT_WIDTH - 22;
const LEFT_INNER_WIDTH: i32 = LEFT_INNER_RIGHT - LEFT_INNER_LEFT;
const RIGHT_X: i32 = LEFT_X + LEFT_WIDTH + 20;
const RIGHT_WIDTH: i32 = CONTENT_WIDTH - LEFT_WIDTH - 20;
const RIGHT_INNER_LEFT: i32 = RIGHT_X + 22;
const APPEARANCE_BOUNDS: Bounds = Bounds::new(LEFT_X, PAGE_CARD_TOP, LEFT_WIDTH, 354);
const BEHAVIOR_BOUNDS: Bounds = Bounds::new(LEFT_X, 550, LEFT_WIDTH, 126);
const PREVIEW_BOUNDS: Bounds = Bounds::new(RIGHT_X, PAGE_CARD_TOP, RIGHT_WIDTH, 354);
const SHORTCUTS_BOUNDS: Bounds = Bounds::new(RIGHT_X, 550, RIGHT_WIDTH, 126);
const TOGGLE_WIDTH: i32 = 46;
const TOGGLE_HEIGHT: i32 = 26;
const BORDER_TOGGLE_BOUNDS: Bounds = Bounds::new(
    LEFT_INNER_RIGHT - TOGGLE_WIDTH,
    230,
    TOGGLE_WIDTH,
    TOGGLE_HEIGHT,
);
const STEP_BUTTON_SIZE: i32 = 28;
const STEP_BUTTON_Y: i32 = 326;
const MINUS_BOUNDS: Bounds = Bounds::new(
    LEFT_INNER_LEFT,
    STEP_BUTTON_Y,
    STEP_BUTTON_SIZE,
    STEP_BUTTON_SIZE,
);
const PLUS_BOUNDS: Bounds = Bounds::new(
    LEFT_INNER_RIGHT - STEP_BUTTON_SIZE,
    STEP_BUTTON_Y,
    STEP_BUTTON_SIZE,
    STEP_BUTTON_SIZE,
);
const SLIDER_CENTER_Y: i32 = 340;
const SLIDER_LEFT: i32 = LEFT_INNER_LEFT + 50;
const SLIDER_RIGHT: i32 = LEFT_INNER_RIGHT - 50;
const SLIDER_GAP: f32 = (SLIDER_RIGHT - SLIDER_LEFT) as f32;
const SLIDER_HIT_BOUNDS: Bounds = Bounds::new(LEFT_INNER_LEFT, 314, LEFT_INNER_WIDTH, 52);
const VALUE_CHIP_BOUNDS: Bounds = Bounds::new(LEFT_INNER_RIGHT - 74, 282, 74, 28);
const SWATCH_Y: i32 = 417;
const SWATCH_SIZE: i32 = 30;
const SWATCH_RADIUS: f32 = 9.0;
const THEME_CONTROL_WIDTH: i32 = 366;
const THEME_CONTROL_HEIGHT: i32 = 34;
const THEME_CONTROL_X: i32 = LEFT_INNER_RIGHT - THEME_CONTROL_WIDTH;
const THEME_CONTROL_Y: i32 = 469;
const THEME_SEGMENT_WIDTH: i32 = THEME_CONTROL_WIDTH / 3;
const AVOID_TASKBAR_BOUNDS: Bounds = Bounds::new(
    LEFT_INNER_RIGHT - TOGGLE_WIDTH,
    585,
    TOGGLE_WIDTH,
    TOGGLE_HEIGHT,
);
const AUTOSTART_BOUNDS: Bounds = Bounds::new(
    LEFT_INNER_RIGHT - TOGGLE_WIDTH,
    634,
    TOGGLE_WIDTH,
    TOGGLE_HEIGHT,
);
const PREVIEW_SCENE_BOUNDS: Bounds = Bounds::new(RIGHT_INNER_LEFT, 232, RIGHT_WIDTH - 44, 192);
const HOTKEY_FIELD_BOUNDS: Bounds = Bounds::new(RIGHT_INNER_LEFT, 610, RIGHT_WIDTH - 44, 38);

const QUICK_WIDGET_Y: i32 = FOOTER_Y + 6;
const QUICK_WIDGET_HEIGHT: i32 = 30;
const QUICK_WIDGET_START_X: i32 = 146;
const QUICK_WIDGET_GAP: i32 = 8;
const QUICK_ACCESS_BUTTON_BOUNDS: Bounds = Bounds::new(
    WINDOW_WIDTH - CONTENT_X - 118,
    QUICK_WIDGET_Y,
    118,
    QUICK_WIDGET_HEIGHT,
);
const QUICK_PANEL_WIDTH: i32 = 368;
const QUICK_PANEL_HEADER_HEIGHT: i32 = 52;
const QUICK_PANEL_ROW_HEIGHT: i32 = 52;
const QUICK_PANEL_HEIGHT: i32 =
    QUICK_PANEL_HEADER_HEIGHT + ALL_QUICK_WIDGETS.len() as i32 * QUICK_PANEL_ROW_HEIGHT + 8;
const QUICK_PANEL_BOUNDS: Bounds = Bounds::new(
    WINDOW_WIDTH - CONTENT_X - QUICK_PANEL_WIDTH,
    FOOTER_Y - 8 - QUICK_PANEL_HEIGHT,
    QUICK_PANEL_WIDTH,
    QUICK_PANEL_HEIGHT,
);

const fn opaque(rgb: u32) -> u32 {
    0xFF00_0000 | rgb
}

#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    bg_tint: u32,
    topbar_line: u32,
    card_border: u32,
    divider: u32,
    row_hover: u32,
    text: u32,
    text_soft: u32,
    text_secondary: u32,
    text_muted: u32,
    section: u32,
    accent: u32,
    accent_hover: u32,
    accent_pressed: u32,
    accent_tint: u32,
    accent_dark: u32,
    accent_text: u32,
    control: u32,
    control_hover: u32,
    control_pressed: u32,
    control_border: u32,
    control_border_hover: u32,
    control_disabled: u32,
    control_disabled_border: u32,
    icon: u32,
    icon_disabled: u32,
    icon_active: u32,
    track: u32,
    off_track: u32,
    off_track_hover: u32,
    off_track_pressed: u32,
    knob: u32,
    knob_off: u32,
    focus_ring: u32,
    close_hover: u32,
    close_pressed: u32,
    min_hover: u32,
    min_pressed: u32,
    slider_halo: u32,
    danger: u32,
    danger_hover: u32,
    danger_pressed: u32,
    danger_tint: u32,
    danger_border: u32,
    scrollbar: u32,
    scroll_thumb: u32,
    preview_bg: u32,
    preview_window: u32,
    preview_line: u32,
    dwm_border: u32,
}

const DARK: Palette = Palette {
    bg: opaque(0x25282D),
    bg_tint: opaque(0x25282D),
    topbar_line: opaque(0x333D45),
    card_border: opaque(0x35404A),
    divider: opaque(0x303A43),
    row_hover: opaque(0x2A343D),
    text: opaque(0xEFF3F6),
    text_soft: opaque(0xD0DAE2),
    text_secondary: opaque(0x9FADB9),
    text_muted: opaque(0x95A6B4),
    section: opaque(0x9BAAB7),
    accent: opaque(0x4CC2FF),
    accent_hover: opaque(0x6BCFFF),
    accent_pressed: opaque(0x36B3F0),
    accent_tint: opaque(0x193541),
    accent_dark: opaque(0x0B2632),
    accent_text: opaque(0x071D27),
    control: opaque(0x2A333C),
    control_hover: opaque(0x34414C),
    control_pressed: opaque(0x232C34),
    control_border: opaque(0x3B4854),
    control_border_hover: opaque(0x566776),
    control_disabled: opaque(0x252C33),
    control_disabled_border: opaque(0x2C353E),
    icon: opaque(0xC1CDD8),
    icon_disabled: opaque(0x586674),
    icon_active: opaque(0xFFFFFF),
    track: opaque(0x34414C),
    off_track: opaque(0x3B4855),
    off_track_hover: opaque(0x4A5C6B),
    off_track_pressed: opaque(0x303C47),
    knob: opaque(0xF7FBFF),
    knob_off: opaque(0xB9C8D4),
    focus_ring: opaque(0x66CCFF),
    close_hover: opaque(0xB94350),
    close_pressed: opaque(0x9C3541),
    min_hover: opaque(0x303941),
    min_pressed: opaque(0x262F37),
    slider_halo: opaque(0x193A48),
    danger: opaque(0xF2979E),
    danger_hover: opaque(0x422A32),
    danger_pressed: opaque(0x322027),
    danger_tint: opaque(0x39252C),
    danger_border: opaque(0x5A3540),
    scrollbar: opaque(0x2C3640),
    scroll_thumb: opaque(0x526575),
    preview_bg: opaque(0x1A2025),
    preview_window: opaque(0x242B32),
    preview_line: opaque(0x394651),
    dwm_border: 0x004C4135,
};

const LIGHT: Palette = Palette {
    bg: opaque(0xF1F4F7),
    bg_tint: opaque(0xF1F4F7),
    topbar_line: opaque(0xD8E0E8),
    card_border: opaque(0xD4DCE5),
    divider: opaque(0xE3E8EE),
    row_hover: opaque(0xEEF5F9),
    text: opaque(0x17232E),
    text_soft: opaque(0x30414F),
    text_secondary: opaque(0x4F6171),
    text_muted: opaque(0x526474),
    section: opaque(0x536575),
    accent: opaque(0x046F8C),
    accent_hover: opaque(0x04789A),
    accent_pressed: opaque(0x046984),
    accent_tint: opaque(0xDFF2F8),
    accent_dark: opaque(0xFFFFFF),
    accent_text: opaque(0xFFFFFF),
    control: opaque(0xF4F7FA),
    control_hover: opaque(0xE8EFF5),
    control_pressed: opaque(0xDDE7EF),
    control_border: opaque(0xCBD5DF),
    control_border_hover: opaque(0xA1B3C4),
    control_disabled: opaque(0xF2F4F7),
    control_disabled_border: opaque(0xE3E8ED),
    icon: opaque(0x405464),
    icon_disabled: opaque(0xA3B1BD),
    icon_active: opaque(0x122430),
    track: opaque(0xD3DDE6),
    off_track: opaque(0xC7D2DD),
    off_track_hover: opaque(0xB4C3D0),
    off_track_pressed: opaque(0xAABBC9),
    knob: opaque(0xFFFFFF),
    knob_off: opaque(0xFFFFFF),
    focus_ring: opaque(0x046F8C),
    close_hover: opaque(0xD74754),
    close_pressed: opaque(0xBC3643),
    min_hover: opaque(0xE8EEF4),
    min_pressed: opaque(0xDDE5ED),
    slider_halo: opaque(0xD2ECF5),
    danger: opaque(0xB4232F),
    danger_hover: opaque(0xFCE3E6),
    danger_pressed: opaque(0xF7D2D7),
    danger_tint: opaque(0xFFF0F2),
    danger_border: opaque(0xE8C4C9),
    scrollbar: opaque(0xE3E9EF),
    scroll_thumb: opaque(0x9AAEBD),
    preview_bg: opaque(0xEDF2F6),
    preview_window: opaque(0xFFFFFF),
    preview_line: opaque(0xD6DFE8),
    dwm_border: 0x00D4C7BA,
};

static CLASS_REGISTERED: AtomicBool = AtomicBool::new(false);
static GDI_PLUS: OnceLock<usize> = OnceLock::new();

thread_local! {
    static GUI: RefCell<GuiState> = const {
        RefCell::new(GuiState {
            hwnd: None,
            fonts: None,
            hover: None,
            pressed: None,
            focus: Hit::TabSettings,
            focus_visible: false,
            dragging_slider: false,
            page: Page::Settings,
            scroll_row: 0,
            tracking_signature: 0,
            hotkey_capturing: false,
            hotkey_notice: None,
            quick_access_open: false,
            quick_panel_focus: None,
            thumbnails: Vec::new(),
        })
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl Bounds {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    #[cfg(test)]
    fn center(self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }

    fn rect_f(self) -> gp::RectF {
        gp::RectF {
            X: self.x as f32,
            Y: self.y as f32,
            Width: self.w as f32,
            Height: self.h as f32,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Windows,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    None,
    TabWindows,
    TabSettings,
    BorderToggle,
    WidthMinus,
    WidthSlider,
    WidthPlus,
    Theme(Theme),
    AvoidTaskbar,
    Autostart,
    HotkeyField,
    UnpinAll,
    WindowRow(isize),
    WindowToggle(isize),
    QuickWidget(QuickWidget),
    QuickAccessButton,
    QuickPanelWidget(QuickWidget),
    Minimize,
    Close,
}

impl Hit {
    fn is_action(self) -> bool {
        !matches!(self, Hit::None | Hit::WindowRow(_))
    }

    fn is_focusable(self) -> bool {
        !matches!(
            self,
            Hit::None | Hit::Minimize | Hit::Close | Hit::WindowRow(_) | Hit::QuickPanelWidget(_)
        )
    }
}

#[derive(Clone, Copy)]
enum TextAlign {
    Left,
    Center,
}

struct GuiState {
    hwnd: Option<HWND>,
    fonts: Option<Fonts>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    focus: Hit,
    focus_visible: bool,
    dragging_slider: bool,
    page: Page,
    scroll_row: usize,
    tracking_signature: u64,
    hotkey_capturing: bool,
    hotkey_notice: Option<(bool, String)>,
    quick_access_open: bool,
    quick_panel_focus: Option<usize>,
    thumbnails: Vec<ThumbnailBinding>,
}

struct ThumbnailBinding {
    source: HWND,
    id: isize,
}

struct Fonts {
    families: Vec<*mut gp::GpFontFamily>,
    brand: *mut gp::GpFont,
    heading: *mut gp::GpFont,
    section: *mut gp::GpFont,
    tab: *mut gp::GpFont,
    row: *mut gp::GpFont,
    body: *mut gp::GpFont,
    value: *mut gp::GpFont,
    button: *mut gp::GpFont,
    small: *mut gp::GpFont,
}

impl Fonts {
    fn new() -> Result<Self, String> {
        init_gdiplus()?;
        let text_family = load_family("Segoe UI Variable Text", "Segoe UI")?;
        let strong_family = match load_family("Segoe UI Semibold", "Segoe UI") {
            Ok(family) => family,
            Err(err) => {
                unsafe {
                    let _ = gp::GdipDeleteFontFamily(text_family);
                }
                return Err(err);
            }
        };
        let mut fonts = Self {
            families: vec![text_family, strong_family],
            brand: null_mut(),
            heading: null_mut(),
            section: null_mut(),
            tab: null_mut(),
            row: null_mut(),
            body: null_mut(),
            value: null_mut(),
            button: null_mut(),
            small: null_mut(),
        };
        fonts.brand = make_font(strong_family, 17.2)?;
        fonts.heading = make_font(strong_family, 27.0)?;
        fonts.section = make_font(strong_family, 12.2)?;
        fonts.tab = make_font(strong_family, 13.4)?;
        fonts.row = make_font(strong_family, 14.6)?;
        fonts.body = make_font(text_family, 12.4)?;
        fonts.value = make_font(strong_family, 13.2)?;
        fonts.button = make_font(strong_family, 12.8)?;
        fonts.small = make_font(text_family, 11.4)?;
        Ok(fonts)
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for font in [
                self.brand,
                self.heading,
                self.section,
                self.tab,
                self.row,
                self.body,
                self.value,
                self.button,
                self.small,
            ] {
                if !font.is_null() {
                    let _ = gp::GdipDeleteFont(font);
                }
            }
            for family in &self.families {
                let _ = gp::GdipDeleteFontFamily(*family);
            }
        }
    }
}

fn init_gdiplus() -> Result<(), String> {
    let ready = *GDI_PLUS.get_or_init(|| {
        let input = gp::GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        let mut token = 0usize;
        let status = unsafe { gp::GdiplusStartup(&mut token, &input, null_mut()) };
        if status == gp::Ok { token } else { 0 }
    });
    if ready == 0 {
        Err("Не удалось запустить графическую подсистему GDI+.".to_string())
    } else {
        Ok(())
    }
}

fn load_family(primary: &str, fallback: &str) -> Result<*mut gp::GpFontFamily, String> {
    for name in [primary, fallback] {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        let mut family = null_mut();
        let status = unsafe {
            gp::GdipCreateFontFamilyFromName(PCWSTR(wide.as_ptr()), null_mut(), &mut family)
        };
        if status == gp::Ok && !family.is_null() {
            return Ok(family);
        }
    }
    Err(format!("Не удалось найти шрифт {primary}."))
}

fn make_font(family: *mut gp::GpFontFamily, size: f32) -> Result<*mut gp::GpFont, String> {
    let mut font = null_mut();
    let status = unsafe {
        gp::GdipCreateFont(
            family,
            size,
            gp::FontStyleRegular.0,
            gp::UnitPixel,
            &mut font,
        )
    };
    if status == gp::Ok && !font.is_null() {
        Ok(font)
    } else {
        Err("Не удалось подготовить шрифты окна настроек.".to_string())
    }
}

struct Canvas {
    graphics: *mut gp::GpGraphics,
}

impl Canvas {
    fn new(hdc: HDC) -> Option<Self> {
        let mut graphics = null_mut();
        if unsafe { gp::GdipCreateFromHDC(hdc, &mut graphics) } != gp::Ok {
            return None;
        }
        unsafe {
            let _ = gp::GdipSetSmoothingMode(graphics, gp::SmoothingModeAntiAlias);
            let _ = gp::GdipSetPixelOffsetMode(graphics, gp::PixelOffsetModeHighQuality);
            let _ = gp::GdipSetCompositingQuality(graphics, gp::CompositingQualityHighQuality);
            let _ = gp::GdipSetTextRenderingHint(graphics, gp::TextRenderingHintClearTypeGridFit);
        }
        Some(Self { graphics })
    }

    fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let mut path = null_mut();
        unsafe {
            if gp::GdipCreatePath(gp::FillModeWinding, &mut path) != gp::Ok {
                return;
            }
            let _ = gp::GdipAddPathRectangle(path, x as f32, y as f32, w as f32, h as f32);
            self.fill_path(path, color);
            let _ = gp::GdipDeletePath(path);
        }
    }

    fn gradient_rect(&self, x: i32, y: i32, w: i32, h: i32, start: u32, end: u32) {
        let rect = gp::RectF {
            X: x as f32,
            Y: y as f32,
            Width: w as f32,
            Height: h as f32,
        };
        let mut brush = null_mut();
        unsafe {
            if gp::GdipCreateLineBrushFromRect(
                &rect,
                start,
                end,
                gp::LinearGradientModeForwardDiagonal,
                gp::WrapModeTileFlipXY,
                &mut brush,
            ) == gp::Ok
            {
                let _ =
                    gp::GdipFillRectangleI(self.graphics, brush as *mut gp::GpBrush, x, y, w, h);
                let _ = gp::GdipDeleteBrush(brush as *mut gp::GpBrush);
            } else {
                self.fill_rect(x, y, w, h, end);
            }
        }
    }

    fn round_rect(&self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32) {
        let mut path = null_mut();
        unsafe {
            if gp::GdipCreatePath(gp::FillModeWinding, &mut path) != gp::Ok {
                return;
            }
            let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
            if radius > 0.0 {
                let diameter = radius * 2.0;
                let right = x + w - diameter;
                let bottom = y + h - diameter;
                let _ = gp::GdipAddPathArc(path, x, y, diameter, diameter, 180.0, 90.0);
                let _ = gp::GdipAddPathArc(path, right, y, diameter, diameter, 270.0, 90.0);
                let _ = gp::GdipAddPathArc(path, right, bottom, diameter, diameter, 0.0, 90.0);
                let _ = gp::GdipAddPathArc(path, x, bottom, diameter, diameter, 90.0, 90.0);
                let _ = gp::GdipClosePathFigure(path);
            } else {
                let _ = gp::GdipAddPathRectangle(path, x, y, w, h);
            }
            self.fill_path(path, color);
            let _ = gp::GdipDeletePath(path);
        }
    }

    fn fill_path(&self, path: *mut gp::GpPath, color: u32) {
        let mut brush = null_mut();
        unsafe {
            if gp::GdipCreateSolidFill(color, &mut brush) == gp::Ok {
                let _ = gp::GdipFillPath(self.graphics, brush as *mut gp::GpBrush, path);
                let _ = gp::GdipDeleteBrush(brush as *mut gp::GpBrush);
            }
        }
    }

    fn circle(&self, center_x: f32, center_y: f32, radius: f32, color: u32) {
        let mut brush = null_mut();
        unsafe {
            if gp::GdipCreateSolidFill(color, &mut brush) == gp::Ok {
                let _ = gp::GdipFillEllipse(
                    self.graphics,
                    brush as *mut gp::GpBrush,
                    center_x - radius,
                    center_y - radius,
                    radius * 2.0,
                    radius * 2.0,
                );
                let _ = gp::GdipDeleteBrush(brush as *mut gp::GpBrush);
            }
        }
    }

    fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: u32) {
        let mut pen = null_mut();
        unsafe {
            if gp::GdipCreatePen1(color, width, gp::UnitPixel, &mut pen) != gp::Ok {
                return;
            }
            let _ = gp::GdipSetPenStartCap(pen, gp::LineCapRound);
            let _ = gp::GdipSetPenEndCap(pen, gp::LineCapRound);
            let _ = gp::GdipDrawLine(self.graphics, pen, x1, y1, x2, y2);
            let _ = gp::GdipDeletePen(pen);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_round_rect(
        &self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        width: f32,
        color: u32,
    ) {
        let mut path = null_mut();
        let mut pen = null_mut();
        unsafe {
            if gp::GdipCreatePath(gp::FillModeWinding, &mut path) != gp::Ok {
                return;
            }
            let radius = radius.min(w / 2.0).min(h / 2.0).max(0.0);
            if radius > 0.0 {
                let diameter = radius * 2.0;
                let right = x + w - diameter;
                let bottom = y + h - diameter;
                let _ = gp::GdipAddPathArc(path, x, y, diameter, diameter, 180.0, 90.0);
                let _ = gp::GdipAddPathArc(path, right, y, diameter, diameter, 270.0, 90.0);
                let _ = gp::GdipAddPathArc(path, right, bottom, diameter, diameter, 0.0, 90.0);
                let _ = gp::GdipAddPathArc(path, x, bottom, diameter, diameter, 90.0, 90.0);
                let _ = gp::GdipClosePathFigure(path);
            } else {
                let _ = gp::GdipAddPathRectangle(path, x, y, w, h);
            }
            if gp::GdipCreatePen1(color, width, gp::UnitPixel, &mut pen) == gp::Ok {
                let _ = gp::GdipSetPenLineJoin(pen, gp::LineJoinRound);
                let _ = gp::GdipDrawPath(self.graphics, pen, path);
                let _ = gp::GdipDeletePen(pen);
            }
            let _ = gp::GdipDeletePath(path);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        text: &str,
        font: *mut gp::GpFont,
        rect: gp::RectF,
        color: u32,
        align: TextAlign,
    ) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut brush = null_mut();
        let mut format = null_mut();
        unsafe {
            if gp::GdipCreateSolidFill(color, &mut brush) != gp::Ok {
                return;
            }
            if gp::GdipCreateStringFormat(0, 0, &mut format) == gp::Ok {
                let _ = gp::GdipSetStringFormatFlags(format, gp::StringFormatFlagsNoWrap.0);
                let alignment = match align {
                    TextAlign::Left => gp::StringAlignmentNear,
                    TextAlign::Center => gp::StringAlignmentCenter,
                };
                let _ = gp::GdipSetStringFormatAlign(format, alignment);
                let _ = gp::GdipSetStringFormatLineAlign(format, gp::StringAlignmentCenter);
                let _ =
                    gp::GdipSetStringFormatTrimming(format, gp::StringTrimmingEllipsisCharacter);
                let _ = gp::GdipSetStringFormatHotkeyPrefix(format, gp::HotkeyPrefixNone.0);
                let _ = gp::GdipDrawString(
                    self.graphics,
                    PCWSTR(wide.as_ptr()),
                    wide.len() as i32,
                    font,
                    &rect,
                    format,
                    brush as *const gp::GpBrush,
                );
                let _ = gp::GdipDeleteStringFormat(format);
            }
            let _ = gp::GdipDeleteBrush(brush as *mut gp::GpBrush);
        }
    }

    fn draw_icon(&self, hicon: HICON, x: i32, y: i32, size: i32) {
        let mut bitmap = null_mut();
        unsafe {
            if gp::GdipCreateBitmapFromHICON(hicon, &mut bitmap) == gp::Ok {
                let _ = gp::GdipDrawImageRectI(
                    self.graphics,
                    bitmap as *mut gp::GpImage,
                    x,
                    y,
                    size,
                    size,
                );
                let _ = gp::GdipDisposeImage(bitmap as *mut gp::GpImage);
            }
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = gp::GdipFlush(self.graphics, gp::FlushIntentionSync);
            let _ = gp::GdipDeleteGraphics(self.graphics);
        }
    }
}

fn system_uses_light_theme() -> bool {
    let mut light: u32 = 1;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    status.0 == 0 && light != 0
}

fn effective_light(theme: Theme) -> bool {
    match theme {
        Theme::Dark => false,
        Theme::Light => true,
        Theme::System => system_uses_light_theme(),
    }
}

fn system_accent() -> settings::Rgb {
    let mut color = 0u32;
    let mut opaque_blend = BOOL(0);
    if unsafe { DwmGetColorizationColor(&mut color, &mut opaque_blend) }.is_ok() {
        settings::Rgb::new(
            ((color >> 16) & 0xFF) as u8,
            ((color >> 8) & 0xFF) as u8,
            (color & 0xFF) as u8,
        )
    } else {
        settings::Rgb::new(0x4C, 0xC2, 0xFF)
    }
}

fn wash_color(base: u32, accent: settings::Rgb, weight: u32) -> u32 {
    let weight = weight.min(100);
    let keep = 100 - weight;
    let blend = |channel: u32, accent: u8| (channel * keep + accent as u32 * weight + 50) / 100;
    let red = blend((base >> 16) & 0xFF, accent.r);
    let green = blend((base >> 8) & 0xFF, accent.g);
    let blue = blend(base & 0xFF, accent.b);
    opaque((red << 16) | (green << 8) | blue)
}

fn palette_for_accent(theme: Theme, accent: settings::Rgb) -> Palette {
    let light = effective_light(theme);
    let mut colors = if light { LIGHT } else { DARK };
    colors.bg_tint = wash_color(colors.bg, accent, if light { 4 } else { 6 });
    colors
}

fn palette_for(theme: Theme) -> Palette {
    palette_for_accent(theme, system_accent())
}

fn theme_label(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "Тёмная",
        Theme::Light => "Светлая",
        Theme::System => "Системная",
    }
}

fn theme_bounds(theme: Theme) -> Bounds {
    let index = Theme::ALL
        .iter()
        .position(|candidate| *candidate == theme)
        .unwrap_or(0) as i32;
    Bounds::new(
        THEME_CONTROL_X + index * THEME_SEGMENT_WIDTH + 3,
        THEME_CONTROL_Y + 3,
        THEME_SEGMENT_WIDTH - 6,
        THEME_CONTROL_HEIGHT - 6,
    )
}

fn rgb_argb(rgb: settings::Rgb) -> u32 {
    opaque((rgb.r as u32) << 16 | (rgb.g as u32) << 8 | rgb.b as u32)
}

pub fn show_settings_window() {
    let Some(hwnd) = ensure_window() else {
        return;
    };
    GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        gui.hover = None;
        gui.pressed = None;
        gui.focus = Hit::TabSettings;
        gui.focus_visible = false;
        gui.dragging_slider = false;
        gui.page = Page::Settings;
        gui.scroll_row = 0;
        gui.tracking_signature = state::tracking_signature();
        gui.hotkey_capturing = false;
        gui.hotkey_notice = None;
        gui.quick_access_open = false;
        gui.quick_panel_focus = None;
        unregister_thumbnails(&mut gui);
    });
    let light = effective_light(state::settings_snapshot().theme);
    apply_window_style(hwnd, light);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

pub fn refresh_controls() {
    let hwnd = GUI.with(|gui| gui.borrow().hwnd);
    if let Some(hwnd) = hwnd
        && unsafe { IsWindowVisible(hwnd).as_bool() }
    {
        invalidate(hwnd);
    }
}

pub fn refresh_tracking_controls() {
    let signature = state::tracking_signature();
    let changed = GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        if gui.tracking_signature == signature {
            false
        } else {
            gui.tracking_signature = signature;
            true
        }
    });
    if changed {
        refresh_controls();
    }
}

fn invalidate(hwnd: HWND) {
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn ensure_window() -> Option<HWND> {
    let existing = GUI.with(|gui| gui.borrow().hwnd);
    if let Some(hwnd) = existing
        && unsafe { IsWindow(Some(hwnd)).as_bool() }
    {
        return Some(hwnd);
    }

    match create_window() {
        Ok((hwnd, fonts)) => {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.hwnd = Some(hwnd);
                gui.fonts = Some(fonts);
                gui.tracking_signature = state::tracking_signature();
            });
            Some(hwnd)
        }
        Err(err) => {
            eprintln!("{err}");
            show_error(None, &err);
            None
        }
    }
}

fn show_error(owner: Option<HWND>, message: &str) {
    unsafe {
        let _ = MessageBoxW(
            owner,
            &HSTRING::from(message),
            w!("UPin"),
            MB_OK | MB_ICONERROR,
        );
    }
}

fn create_window() -> Result<(HWND, Fonts), String> {
    register_class()?;
    let fonts = Fonts::new()?;
    let screen_width = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let screen_height = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let x = ((screen_width - WINDOW_WIDTH) / 2).max(0);
    let y = ((screen_height - WINDOW_HEIGHT) / 2).max(0);
    let module = unsafe { GetModuleHandleW(None) }
        .map_err(|err| format!("Не удалось получить модуль программы: {err}"))?;

    let style = WS_POPUP | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX;
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW,
            SETTINGS_CLASS,
            w!("UPin"),
            style,
            x,
            y,
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
            None,
            None,
            Some(HINSTANCE(module.0)),
            None,
        )
    }
    .map_err(|err| format!("Не удалось создать окно настроек: {err}"))?;

    apply_window_style(hwnd, effective_light(state::settings_snapshot().theme));
    Ok((hwnd, fonts))
}

fn apply_window_style(hwnd: HWND, light: bool) {
    let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let dark = BOOL(i32::from(!light));
    let border: u32 = if light {
        LIGHT.dwm_border
    } else {
        DARK.dwm_border
    };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const c_void,
            size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );
    }
}

fn register_class() -> Result<(), String> {
    if CLASS_REGISTERED.load(Ordering::SeqCst) {
        return Ok(());
    }
    unsafe {
        let module = GetModuleHandleW(None)
            .map_err(|err| format!("Не удалось получить модуль программы: {err}"))?;
        let large_icon = icon::load(GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON))?;
        let small_icon = icon::load(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))?;
        let cursor = LoadCursorW(None, IDC_ARROW)
            .unwrap_or(windows::Win32::UI::WindowsAndMessaging::HCURSOR(null_mut()));
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(settings_proc),
            hInstance: HINSTANCE(module.0),
            hIcon: large_icon,
            hIconSm: small_icon,
            hCursor: cursor,
            hbrBackground: HBRUSH(null_mut()),
            lpszClassName: SETTINGS_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&window_class) == 0 {
            return Err(format!(
                "Не удалось зарегистрировать класс окна настроек (код {}).",
                GetLastError().0
            ));
        }
    }
    CLASS_REGISTERED.store(true, Ordering::SeqCst);
    Ok(())
}

fn window_icon(hwnd: HWND) -> Option<HICON> {
    unsafe {
        let mut result = 0usize;
        let _ = SendMessageTimeoutW(
            hwnd,
            WM_GETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(0),
            SMTO_ABORTIFHUNG,
            30,
            Some(&mut result),
        );
        if result != 0 {
            return Some(HICON(result as *mut c_void));
        }
        for index in [GCLP_HICONSM, GCLP_HICON] {
            let raw = GetClassLongPtrW(hwnd, index);
            if raw != 0 {
                return Some(HICON(raw as *mut c_void));
            }
        }
        None
    }
}

fn slider_knob_x(width: i32) -> f32 {
    let width = width.clamp(MIN_WIDTH, MAX_WIDTH);
    let progress = (width - MIN_WIDTH) as f32 / (MAX_WIDTH - MIN_WIDTH) as f32;
    SLIDER_LEFT as f32 + progress * SLIDER_GAP
}

fn width_from_slider_x(x: i32) -> i32 {
    let progress = ((x - SLIDER_LEFT) as f32 / SLIDER_GAP).clamp(0.0, 1.0);
    let width = MIN_WIDTH + (progress * (MAX_WIDTH - MIN_WIDTH) as f32).round() as i32;
    width.clamp(MIN_WIDTH, MAX_WIDTH)
}

fn tracked_raw_handles() -> Vec<isize> {
    state::open_window_handles()
        .into_iter()
        .map(|hwnd| hwnd.0 as isize)
        .collect()
}

fn quick_widget_width(widget: QuickWidget) -> i32 {
    match widget {
        QuickWidget::ActiveWindow => 146,
        QuickWidget::Border => 94,
        QuickWidget::UnpinAll => 150,
        QuickWidget::Windows => 108,
        QuickWidget::Taskbar => 146,
    }
}

fn quick_widget_bounds(mask: u32, widget: QuickWidget) -> Option<Bounds> {
    if mask & widget.bit() == 0 {
        return None;
    }
    let mut left = QUICK_WIDGET_START_X;
    for candidate in ALL_QUICK_WIDGETS {
        if mask & candidate.bit() == 0 {
            continue;
        }
        let bounds = Bounds::new(
            left,
            QUICK_WIDGET_Y,
            quick_widget_width(candidate),
            QUICK_WIDGET_HEIGHT,
        );
        if candidate == widget {
            return Some(bounds);
        }
        left += bounds.w + QUICK_WIDGET_GAP;
    }
    None
}

fn quick_footer_hit(x: i32, y: i32, mask: u32, pinned_count: usize) -> Option<Hit> {
    if QUICK_ACCESS_BUTTON_BOUNDS.contains(x, y) {
        return Some(Hit::QuickAccessButton);
    }
    for widget in ALL_QUICK_WIDGETS {
        if quick_widget_bounds(mask, widget).is_some_and(|bounds| bounds.contains(x, y)) {
            if widget == QuickWidget::UnpinAll && pinned_count == 0 {
                return None;
            }
            return Some(Hit::QuickWidget(widget));
        }
    }
    None
}

fn quick_panel_row_bounds(index: usize) -> Bounds {
    Bounds::new(
        QUICK_PANEL_BOUNDS.x + 8,
        QUICK_PANEL_BOUNDS.y + QUICK_PANEL_HEADER_HEIGHT + index as i32 * QUICK_PANEL_ROW_HEIGHT,
        QUICK_PANEL_WIDTH - 16,
        QUICK_PANEL_ROW_HEIGHT - 2,
    )
}

fn hit_test_at(
    x: i32,
    y: i32,
    page: Page,
    scroll_row: usize,
    handles: &[isize],
    pinned_count: usize,
) -> Hit {
    if MINIMIZE_BOUNDS.contains(x, y) {
        return Hit::Minimize;
    }
    if CLOSE_BOUNDS.contains(x, y) {
        return Hit::Close;
    }
    if TAB_WINDOWS_BOUNDS.contains(x, y) {
        return Hit::TabWindows;
    }
    if TAB_SETTINGS_BOUNDS.contains(x, y) {
        return Hit::TabSettings;
    }

    match page {
        Page::Settings => {
            if BORDER_TOGGLE_BOUNDS.contains(x, y) {
                Hit::BorderToggle
            } else if MINUS_BOUNDS.contains(x, y) {
                Hit::WidthMinus
            } else if PLUS_BOUNDS.contains(x, y) {
                Hit::WidthPlus
            } else if SLIDER_HIT_BOUNDS.contains(x, y) {
                Hit::WidthSlider
            } else if let Some(theme) = Theme::ALL
                .iter()
                .find(|theme| theme_bounds(**theme).contains(x, y))
            {
                Hit::Theme(*theme)
            } else if AVOID_TASKBAR_BOUNDS.contains(x, y) {
                Hit::AvoidTaskbar
            } else if autostart::AVAILABLE && AUTOSTART_BOUNDS.contains(x, y) {
                Hit::Autostart
            } else if HOTKEY_FIELD_BOUNDS.contains(x, y) {
                Hit::HotkeyField
            } else {
                Hit::None
            }
        }
        Page::Windows => {
            if UNPIN_ALL_BOUNDS.contains(x, y) && pinned_count > 0 {
                return Hit::UnpinAll;
            }
            if (LIST_X + 12..LIST_X + LIST_WIDTH - 12).contains(&x)
                && y >= LIST_BODY_Y
                && y < LIST_BODY_Y + VISIBLE_ROWS as i32 * ROW_HEIGHT
            {
                let visible_index = ((y - LIST_BODY_Y) / ROW_HEIGHT) as usize;
                let row = scroll_row + visible_index;
                if row < handles.len() {
                    let row_y = LIST_BODY_Y + visible_index as i32 * ROW_HEIGHT;
                    let raw = handles[row];
                    if ROW_ACTION_BOUNDS.contains(x, y - row_y) {
                        return Hit::WindowToggle(raw);
                    }
                    return Hit::WindowRow(raw);
                }
            }
            Hit::None
        }
    }
}

fn current_hit_test(x: i32, y: i32) -> Hit {
    let (page, scroll_row, quick_access_open) = GUI.with(|gui| {
        let gui = gui.borrow();
        (gui.page, gui.scroll_row, gui.quick_access_open)
    });
    if quick_access_open && QUICK_PANEL_BOUNDS.contains(x, y) {
        for (index, widget) in ALL_QUICK_WIDGETS.iter().enumerate() {
            if quick_panel_row_bounds(index).contains(x, y) {
                return Hit::QuickPanelWidget(*widget);
            }
        }
        return Hit::None;
    }
    let mask = state::settings_snapshot().quick_widgets;
    let pinned = state::pinned_count();
    if let Some(hit) = quick_footer_hit(x, y, mask, pinned) {
        return hit;
    }
    let handles = tracked_raw_handles();
    let scroll_row = scroll_row.min(handles.len().saturating_sub(VISIBLE_ROWS));
    hit_test_at(x, y, page, scroll_row, &handles, pinned)
}

fn pointer_position(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam.0 & 0xFFFF) as u16 as i16 as i32,
        ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
    )
}

fn apply_cursor(hover: Option<Hit>) {
    let cursor_id = if hover.is_some_and(Hit::is_action) {
        IDC_HAND
    } else {
        IDC_ARROW
    };
    if let Ok(cursor) = unsafe { LoadCursorW(None, cursor_id) } {
        unsafe {
            SetCursor(Some(cursor));
        }
    }
}

fn set_hover(hwnd: HWND, hover: Option<Hit>) {
    let changed = GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        let changed = gui.hover != hover;
        gui.hover = hover;
        changed
    });
    if changed {
        apply_cursor(hover);
        invalidate(hwnd);
    }
}

fn drag_slider_to(x: i32) {
    let width = width_from_slider_x(x);
    if state::settings_snapshot().border_width != width {
        state::set_border_width(width);
    }
}

fn adjust_width(delta: i32) {
    let width = state::settings_snapshot().border_width;
    let width = (width + delta).clamp(MIN_WIDTH, MAX_WIDTH);
    state::set_border_width(width);
}

fn sync_tracking_signature() {
    let signature = state::tracking_signature();
    GUI.with(|gui| gui.borrow_mut().tracking_signature = signature);
}

fn activate(hwnd: HWND, hit: Hit) {
    if hit != Hit::HotkeyField {
        GUI.with(|gui| {
            let mut gui = gui.borrow_mut();
            if gui.hotkey_capturing {
                gui.hotkey_capturing = false;
                gui.hotkey_notice = None;
            }
        });
    }
    match hit {
        Hit::TabWindows => {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.page = Page::Windows;
                gui.scroll_row = 0;
                gui.hover = Some(Hit::TabWindows);
                gui.focus = Hit::TabWindows;
            });
        }
        Hit::TabSettings => {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.page = Page::Settings;
                gui.hover = Some(Hit::TabSettings);
                gui.focus = Hit::TabSettings;
            });
        }
        Hit::BorderToggle => {
            let enabled = state::border_enabled();
            state::set_border_enabled(!enabled);
        }
        Hit::WidthMinus => adjust_width(-1),
        Hit::WidthPlus => adjust_width(1),
        Hit::Theme(theme) => {
            state::set_theme(theme);
            apply_window_style(hwnd, effective_light(theme));
        }
        Hit::AvoidTaskbar => {
            let enabled = state::avoid_taskbar();
            state::set_avoid_taskbar(!enabled);
        }
        Hit::Autostart => {
            if !autostart::AVAILABLE {
                return;
            }
            let enabled = autostart::is_enabled();
            if let Err(err) = autostart::set_enabled(!enabled) {
                show_error(Some(hwnd), &err);
            }
        }
        Hit::HotkeyField => {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.hotkey_capturing = true;
                gui.hotkey_notice = None;
                gui.focus = Hit::HotkeyField;
                gui.focus_visible = true;
                gui.hover = Some(Hit::HotkeyField);
                gui.pressed = None;
            });
        }
        Hit::UnpinAll => {
            if let Err(err) = state::unpin_all() {
                show_error(Some(hwnd), &err);
            }
            sync_tracking_signature();
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.focus = Hit::TabWindows;
                gui.hover = None;
                gui.pressed = None;
            });
        }
        Hit::WindowToggle(raw) => {
            if let Some(info) = state::open_windows()
                .into_iter()
                .find(|info| info.hwnd.0 as isize == raw)
                && let Err(err) = state::set_pinned(info.hwnd, !info.pinned)
            {
                show_error(Some(hwnd), &err);
            }
            sync_tracking_signature();
        }
        Hit::QuickWidget(widget) => match widget {
            QuickWidget::ActiveWindow => {
                crate::toggle_remembered_target(hwnd);
                sync_tracking_signature();
            }
            QuickWidget::Border => {
                let enabled = state::border_enabled();
                state::set_border_enabled(!enabled);
            }
            QuickWidget::UnpinAll => {
                if state::pinned_count() > 0
                    && let Err(err) = state::unpin_all()
                {
                    show_error(Some(hwnd), &err);
                }
                sync_tracking_signature();
            }
            QuickWidget::Windows => {
                GUI.with(|gui| {
                    let mut gui = gui.borrow_mut();
                    gui.page = Page::Windows;
                    gui.scroll_row = 0;
                    gui.focus = Hit::QuickWidget(QuickWidget::Windows);
                    gui.focus_visible = true;
                });
            }
            QuickWidget::Taskbar => {
                let enabled = state::avoid_taskbar();
                state::set_avoid_taskbar(!enabled);
            }
        },
        Hit::QuickAccessButton => {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                let open = !gui.quick_access_open;
                gui.quick_access_open = open;
                gui.quick_panel_focus = if open && gui.focus_visible {
                    Some(0)
                } else {
                    None
                };
                gui.focus = Hit::QuickAccessButton;
            });
        }
        Hit::QuickPanelWidget(widget) => {
            state::toggle_quick_widget(widget);
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.quick_panel_focus = ALL_QUICK_WIDGETS
                    .iter()
                    .position(|candidate| *candidate == widget);
            });
        }
        Hit::Close => {
            hide_window(hwnd);
            return;
        }
        Hit::Minimize => unsafe {
            let _ = ShowWindow(hwnd, SW_MINIMIZE);
        },
        Hit::WidthSlider | Hit::WindowRow(_) | Hit::None => {}
    }
    invalidate(hwnd);
}

fn hide_window(hwnd: HWND) {
    unsafe {
        let _ = ReleaseCapture();
    }
    GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        gui.hover = None;
        gui.pressed = None;
        gui.dragging_slider = false;
        gui.hotkey_capturing = false;
        gui.quick_access_open = false;
        gui.quick_panel_focus = None;
        unregister_thumbnails(&mut gui);
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn focus_order() -> Vec<Hit> {
    let page = GUI.with(|gui| gui.borrow().page);
    let mask = state::settings_snapshot().quick_widgets;
    let mut order = vec![Hit::TabWindows, Hit::TabSettings];
    if page == Page::Windows {
        if state::pinned_count() > 0 {
            order.push(Hit::UnpinAll);
        }
        order.extend(tracked_raw_handles().into_iter().map(Hit::WindowToggle));
    } else {
        order.extend([
            Hit::BorderToggle,
            Hit::WidthMinus,
            Hit::WidthSlider,
            Hit::WidthPlus,
            Hit::Theme(Theme::Dark),
            Hit::Theme(Theme::Light),
            Hit::Theme(Theme::System),
            Hit::AvoidTaskbar,
        ]);
        if autostart::AVAILABLE {
            order.push(Hit::Autostart);
        }
        order.push(Hit::HotkeyField);
    }
    let pinned = state::pinned_count();
    for widget in ALL_QUICK_WIDGETS {
        if mask & widget.bit() != 0 && (widget != QuickWidget::UnpinAll || pinned > 0) {
            order.push(Hit::QuickWidget(widget));
        }
    }
    order.push(Hit::QuickAccessButton);
    order
}

fn move_focus(backward: bool) {
    let order = focus_order();
    if order.is_empty() {
        return;
    }
    let chosen = GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        let next = match order.iter().position(|hit| *hit == gui.focus) {
            Some(current) if backward => (current + order.len() - 1) % order.len(),
            Some(current) => (current + 1) % order.len(),
            None if backward => order.len() - 1,
            None => 0,
        };
        gui.focus = order[next];
        gui.focus_visible = true;
        gui.focus
    });
    if let Hit::WindowToggle(raw) = chosen {
        let handles = tracked_raw_handles();
        if let Some(index) = handles.iter().position(|handle| *handle == raw) {
            let first = index.saturating_sub(VISIBLE_ROWS - 1);
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                if index < gui.scroll_row {
                    gui.scroll_row = index;
                } else if index >= gui.scroll_row + VISIBLE_ROWS {
                    gui.scroll_row = first;
                }
            });
        }
    }
}

fn cycle_theme_focus(hwnd: HWND, forward: bool) {
    let focus = GUI.with(|gui| gui.borrow().focus);
    let Hit::Theme(current) = focus else {
        return;
    };
    let index = Theme::ALL
        .iter()
        .position(|theme| *theme == current)
        .unwrap_or(0);
    let next = if forward {
        (index + 1) % Theme::ALL.len()
    } else {
        (index + Theme::ALL.len() - 1) % Theme::ALL.len()
    };
    let theme = Theme::ALL[next];
    state::set_theme(theme);
    apply_window_style(hwnd, effective_light(theme));
    GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        gui.focus = Hit::Theme(theme);
        gui.focus_visible = true;
        gui.hover = None;
    });
    invalidate(hwnd);
}

fn focus_is_width_control(focus: Hit) -> bool {
    matches!(focus, Hit::WidthMinus | Hit::WidthSlider | Hit::WidthPlus)
}

fn pressed_hotkey_modifiers() -> u32 {
    let pressed = |key| unsafe { GetKeyState(key) } < 0;
    let mut modifiers = 0;
    if pressed(VK_CONTROL.0 as i32) {
        modifiers |= HOTKEY_MOD_CONTROL;
    }
    if pressed(VK_MENU.0 as i32) {
        modifiers |= HOTKEY_MOD_ALT;
    }
    if pressed(VK_SHIFT.0 as i32) {
        modifiers |= HOTKEY_MOD_SHIFT;
    }
    modifiers
}

fn is_modifier_key(key: u16) -> bool {
    matches!(key, 0x10..=0x12 | 0x5B | 0x5C)
}

fn capture_hotkey(hwnd: HWND, key: u16) -> bool {
    if key == VK_ESCAPE.0 {
        GUI.with(|gui| {
            let mut gui = gui.borrow_mut();
            gui.hotkey_capturing = false;
            gui.hotkey_notice = None;
        });
        invalidate(hwnd);
        return true;
    }
    if is_modifier_key(key) {
        return true;
    }
    let Some(hotkey) = Hotkey::new(pressed_hotkey_modifiers(), key as u32) else {
        GUI.with(|gui| {
            gui.borrow_mut().hotkey_notice = Some((
                false,
                "Нужны Ctrl или Alt (или клавиша F1–F24).".to_string(),
            ));
        });
        invalidate(hwnd);
        return true;
    };
    match crate::change_hotkey(hotkey) {
        Ok(()) => {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.hotkey_capturing = false;
                gui.hotkey_notice = Some((true, format!("Назначено: {}", hotkey.label())));
            });
        }
        Err(_) => {
            GUI.with(|gui| {
                gui.borrow_mut().hotkey_notice = Some((
                    false,
                    "Сочетание уже занято. Попробуйте другое.".to_string(),
                ));
            });
        }
    }
    invalidate(hwnd);
    true
}

fn move_quick_panel_focus(forward: bool) {
    GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        let count = ALL_QUICK_WIDGETS.len();
        let next = match gui.quick_panel_focus {
            Some(current) if forward => (current + 1) % count,
            Some(current) => (current + count - 1) % count,
            None if forward => 0,
            None => count - 1,
        };
        gui.quick_panel_focus = Some(next);
        gui.focus_visible = true;
    });
}

fn toggle_quick_panel_focus() -> bool {
    let index = GUI.with(|gui| gui.borrow().quick_panel_focus);
    let Some(index) = index else {
        return false;
    };
    if let Some(widget) = ALL_QUICK_WIDGETS.get(index) {
        state::toggle_quick_widget(*widget);
        return true;
    }
    false
}

fn handle_key(hwnd: HWND, key: u16) -> bool {
    let (focus, hotkey_capturing, quick_access_open) = GUI.with(|gui| {
        let gui = gui.borrow();
        (gui.focus, gui.hotkey_capturing, gui.quick_access_open)
    });
    if hotkey_capturing {
        return capture_hotkey(hwnd, key);
    }
    if quick_access_open {
        if key == VK_ESCAPE.0 {
            GUI.with(|gui| {
                let mut gui = gui.borrow_mut();
                gui.quick_access_open = false;
                gui.quick_panel_focus = None;
            });
        } else if key == VK_TAB.0 {
            let backward = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            move_quick_panel_focus(!backward);
        } else if key == VK_UP.0 || key == VK_DOWN.0 {
            move_quick_panel_focus(key == VK_DOWN.0);
        } else if key == VK_SPACE.0 || key == VK_RETURN.0 {
            if !toggle_quick_panel_focus() {
                return false;
            }
        } else {
            return false;
        }
        invalidate(hwnd);
        return true;
    }
    if key == VK_TAB.0 {
        let backward = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        move_focus(backward);
        invalidate(hwnd);
        true
    } else if key == VK_ESCAPE.0 {
        hide_window(hwnd);
        true
    } else if (key == VK_LEFT.0 || key == VK_DOWN.0) && focus_is_width_control(focus) {
        GUI.with(|gui| gui.borrow_mut().focus_visible = true);
        adjust_width(-1);
        invalidate(hwnd);
        true
    } else if (key == VK_RIGHT.0 || key == VK_UP.0) && focus_is_width_control(focus) {
        GUI.with(|gui| gui.borrow_mut().focus_visible = true);
        adjust_width(1);
        invalidate(hwnd);
        true
    } else if key == VK_HOME.0 || key == VK_END.0 {
        if focus_is_width_control(focus) {
            GUI.with(|gui| gui.borrow_mut().focus_visible = true);
            let width = if key == VK_HOME.0 {
                MIN_WIDTH
            } else {
                MAX_WIDTH
            };
            state::set_border_width(width);
            invalidate(hwnd);
            true
        } else {
            false
        }
    } else if matches!(focus, Hit::Theme(_)) && (key == VK_LEFT.0 || key == VK_RIGHT.0) {
        cycle_theme_focus(hwnd, key == VK_RIGHT.0);
        true
    } else if key == VK_SPACE.0 || key == VK_RETURN.0 {
        if matches!(focus, Hit::WidthSlider | Hit::WindowRow(_) | Hit::None) {
            return false;
        }
        GUI.with(|gui| gui.borrow_mut().focus_visible = true);
        activate(hwnd, focus);
        true
    } else {
        false
    }
}

fn scroll_windows(hwnd: HWND, x: i32, y: i32, delta: i32) {
    let page_and_total = GUI.with(|gui| gui.borrow().page);
    if page_and_total != Page::Windows {
        return;
    }
    if !(LIST_X..LIST_X + LIST_WIDTH).contains(&x) || !(LIST_Y..LIST_Y + LIST_HEIGHT).contains(&y) {
        return;
    }
    let total = state::open_window_handles().len();
    let max_scroll = total.saturating_sub(VISIBLE_ROWS);
    if max_scroll == 0 {
        return;
    }
    let steps = (delta / 120) * 2;
    let changed = GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        let previous = gui.scroll_row.min(max_scroll);
        let next = (previous as i32 - steps).clamp(0, max_scroll as i32) as usize;
        gui.scroll_row = next;
        previous != next
    });
    if changed {
        let hit = current_hit_test(x, y);
        set_hover(hwnd, (hit != Hit::None).then_some(hit));
        invalidate(hwnd);
    }
}

unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        match message {
            WM_PAINT => paint_window(hwnd),
            WM_ERASEBKGND => LRESULT(1),
            WM_MOUSEMOVE => {
                let (x, y) = pointer_position(lparam);
                let dragging = GUI.with(|gui| gui.borrow().dragging_slider);
                if dragging {
                    drag_slider_to(x);
                    set_hover(hwnd, Some(Hit::WidthSlider));
                    invalidate(hwnd);
                } else {
                    let hit = current_hit_test(x, y);
                    set_hover(hwnd, (hit != Hit::None).then_some(hit));
                }
                let mut tracking = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tracking);
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                let dragging = GUI.with(|gui| gui.borrow().dragging_slider);
                if !dragging {
                    set_hover(hwnd, None);
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = pointer_position(lparam);
                let (was_capturing, panel_was_open) = GUI.with(|gui| {
                    let gui = gui.borrow();
                    (gui.hotkey_capturing, gui.quick_access_open)
                });
                if was_capturing && !HOTKEY_FIELD_BOUNDS.contains(x, y) {
                    GUI.with(|gui| {
                        let mut gui = gui.borrow_mut();
                        gui.hotkey_capturing = false;
                        gui.hotkey_notice = None;
                    });
                }
                if panel_was_open
                    && !QUICK_PANEL_BOUNDS.contains(x, y)
                    && !QUICK_ACCESS_BUTTON_BOUNDS.contains(x, y)
                {
                    GUI.with(|gui| {
                        let mut gui = gui.borrow_mut();
                        gui.quick_access_open = false;
                        gui.quick_panel_focus = None;
                    });
                }
                let hit = current_hit_test(x, y);
                let _ = SetFocus(Some(hwnd));
                if hit == Hit::WidthSlider {
                    GUI.with(|gui| {
                        let mut gui = gui.borrow_mut();
                        gui.focus = Hit::WidthSlider;
                        gui.focus_visible = false;
                        gui.hover = Some(Hit::WidthSlider);
                        gui.pressed = None;
                        gui.dragging_slider = true;
                    });
                    SetCapture(hwnd);
                    apply_cursor(Some(Hit::WidthSlider));
                    drag_slider_to(x);
                } else {
                    GUI.with(|gui| {
                        let mut gui = gui.borrow_mut();
                        gui.focus_visible = false;
                        gui.hover = (hit != Hit::None).then_some(hit);
                        gui.pressed = (hit != Hit::None).then_some(hit);
                        if hit.is_focusable() {
                            gui.focus = hit;
                        }
                    });
                    apply_cursor((hit != Hit::None).then_some(hit));
                }
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = pointer_position(lparam);
                let dragging = GUI.with(|gui| {
                    let mut gui = gui.borrow_mut();
                    let dragging = gui.dragging_slider;
                    gui.dragging_slider = false;
                    dragging
                });
                if dragging {
                    drag_slider_to(x);
                    let _ = ReleaseCapture();
                } else {
                    let pressed = GUI.with(|gui| gui.borrow_mut().pressed.take());
                    if let Some(target) = pressed
                        && current_hit_test(x, y) == target
                    {
                        activate(hwnd, target);
                    }
                }
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                GUI.with(|gui| {
                    let mut gui = gui.borrow_mut();
                    gui.dragging_slider = false;
                    gui.pressed = None;
                });
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let mut point = POINT {
                    x: (lparam.0 & 0xFFFF) as u16 as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut point);
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                scroll_windows(hwnd, point.x, point.y, delta);
                LRESULT(0)
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                if message == WM_KILLFOCUS {
                    GUI.with(|gui| {
                        let mut gui = gui.borrow_mut();
                        gui.focus_visible = false;
                        gui.pressed = None;
                        gui.dragging_slider = false;
                        gui.hotkey_capturing = false;
                        gui.hotkey_notice = None;
                        gui.quick_access_open = false;
                        gui.quick_panel_focus = None;
                    });
                }
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                if handle_key(hwnd, wparam.0 as u16) {
                    LRESULT(0)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_SETCURSOR => {
                let hit_area = (lparam.0 & 0xFFFF) as u32;
                if hit_area == HTCLIENT {
                    let hover = GUI.with(|gui| gui.borrow().hover);
                    apply_cursor(hover);
                    LRESULT(1)
                } else {
                    set_hover(hwnd, None);
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_SETTINGCHANGE => {
                let theme = state::settings_snapshot().theme;
                if theme == Theme::System {
                    apply_window_style(hwnd, effective_light(theme));
                    invalidate(hwnd);
                }
                LRESULT(0)
            }
            WM_DWMCOLORIZATIONCOLORCHANGED => {
                invalidate(hwnd);
                LRESULT(0)
            }
            WM_NCCALCSIZE => {
                if wparam.0 != 0 {
                    LRESULT(0)
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_NCACTIVATE => LRESULT(1),
            WM_NCHITTEST => {
                let screen_x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let screen_y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                let mut point = POINT {
                    x: screen_x,
                    y: screen_y,
                };
                let _ = ScreenToClient(hwnd, &mut point);
                let over_button = MINIMIZE_BOUNDS.contains(point.x, point.y)
                    || CLOSE_BOUNDS.contains(point.x, point.y);
                if !over_button && point.y < TITLEBAR_HEIGHT {
                    LRESULT(2)
                } else {
                    LRESULT(1)
                }
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                let size = POINT {
                    x: WINDOW_WIDTH,
                    y: WINDOW_HEIGHT,
                };
                info.ptMinTrackSize = size;
                info.ptMaxTrackSize = size;
                LRESULT(0)
            }
            WM_CLOSE => {
                hide_window(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                GUI.with(|gui| {
                    let mut gui = gui.borrow_mut();
                    unregister_thumbnails(&mut gui);
                    gui.hwnd = None;
                    gui.fonts = None;
                });
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn paint_window(hwnd: HWND) -> LRESULT {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut paint);
        if hdc.0.is_null() {
            return LRESULT(0);
        }
        let memory = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, WINDOW_WIDTH, WINDOW_HEIGHT);
        if memory.0.is_null() || bitmap.0.is_null() {
            if !bitmap.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
            }
            if !memory.0.is_null() {
                let _ = DeleteDC(memory);
            }
            let _ = EndPaint(hwnd, &paint);
            return LRESULT(0);
        }
        let previous = SelectObject(memory, HGDIOBJ(bitmap.0));
        let painted = GUI.with(|gui| {
            let gui = gui.borrow();
            let Some(fonts) = gui.fonts.as_ref() else {
                return false;
            };
            let Some(canvas) = Canvas::new(memory) else {
                return false;
            };
            draw_ui(&canvas, fonts, &gui);
            true
        });
        if painted {
            let _ = BitBlt(
                hdc,
                0,
                0,
                WINDOW_WIDTH,
                WINDOW_HEIGHT,
                Some(memory),
                0,
                0,
                SRCCOPY,
            );
        }
        let _ = SelectObject(memory, previous);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory);
        let _ = EndPaint(hwnd, &paint);
    }
    sync_thumbnails();
    LRESULT(0)
}

fn unregister_thumbnails(gui: &mut GuiState) {
    for binding in gui.thumbnails.drain(..) {
        unsafe {
            let _ = DwmUnregisterThumbnail(binding.id);
        }
    }
}

fn sync_thumbnails() {
    GUI.with(|gui| {
        let mut gui = gui.borrow_mut();
        let Some(hwnd) = gui.hwnd else {
            unregister_thumbnails(&mut gui);
            return;
        };
        let mut desired: Vec<(HWND, gp::RectF)> = Vec::new();
        if gui.page == Page::Windows && !gui.quick_access_open {
            let windows = state::open_windows();
            let max_scroll = windows.len().saturating_sub(VISIBLE_ROWS);
            let first = gui.scroll_row.min(max_scroll);
            for (visible_index, info) in windows.iter().skip(first).take(VISIBLE_ROWS).enumerate() {
                if info.minimized {
                    continue;
                }
                desired.push((
                    info.hwnd,
                    gp::RectF {
                        X: ROW_PREVIEW_X as f32,
                        Y: (LIST_BODY_Y + visible_index as i32 * ROW_HEIGHT + ROW_PREVIEW_Y) as f32,
                        Width: ROW_PREVIEW_WIDTH as f32,
                        Height: ROW_PREVIEW_HEIGHT as f32,
                    },
                ));
            }
        }
        gui.thumbnails.retain(|binding| {
            let keep = desired.iter().any(|(source, _)| *source == binding.source);
            if !keep {
                unsafe {
                    let _ = DwmUnregisterThumbnail(binding.id);
                }
            }
            keep
        });
        for (source, rect) in desired {
            let properties = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION
                    | DWM_TNP_VISIBLE
                    | DWM_TNP_OPACITY
                    | DWM_TNP_SOURCECLIENTAREAONLY,
                rcDestination: windows::Win32::Foundation::RECT {
                    left: rect.X as i32,
                    top: rect.Y as i32,
                    right: (rect.X + rect.Width) as i32,
                    bottom: (rect.Y + rect.Height) as i32,
                },
                opacity: 255,
                fVisible: BOOL(1),
                fSourceClientAreaOnly: BOOL(1),
                ..Default::default()
            };
            if let Some(binding) = gui
                .thumbnails
                .iter()
                .find(|binding| binding.source == source)
            {
                let _ = unsafe { DwmUpdateThumbnailProperties(binding.id, &properties) };
            } else if let Ok(id) = unsafe { DwmRegisterThumbnail(hwnd, source) } {
                if unsafe { DwmUpdateThumbnailProperties(id, &properties) }.is_ok() {
                    gui.thumbnails.push(ThumbnailBinding { source, id });
                } else {
                    let _ = unsafe { DwmUnregisterThumbnail(id) };
                }
            }
        }
    });
}

fn draw_card_outline(canvas: &Canvas, bounds: Bounds, colors: &Palette) {
    canvas.stroke_round_rect(
        bounds.x as f32 + 0.5,
        bounds.y as f32 + 0.5,
        bounds.w as f32 - 1.0,
        bounds.h as f32 - 1.0,
        CARD_RADIUS - 0.5,
        1.0,
        colors.card_border,
    );
}

fn draw_card_heading(
    canvas: &Canvas,
    fonts: &Fonts,
    title: &str,
    x: i32,
    y: i32,
    colors: &Palette,
) {
    canvas.circle((x + 3) as f32, (y + 11) as f32, 3.0, colors.accent);
    canvas.text(
        title,
        fonts.section,
        gp::RectF {
            X: (x + 13) as f32,
            Y: y as f32,
            Width: 320.0,
            Height: 22.0,
        },
        colors.section,
        TextAlign::Left,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_toggle(
    canvas: &Canvas,
    bounds: Bounds,
    on: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
    colors: &Palette,
) {
    let x = bounds.x as f32;
    let y = bounds.y as f32;
    let w = bounds.w as f32;
    let h = bounds.h as f32;
    let track_color = if on {
        if pressed && hovered {
            colors.accent_pressed
        } else if hovered {
            colors.accent_hover
        } else {
            colors.accent
        }
    } else if pressed && hovered {
        colors.off_track_pressed
    } else if hovered {
        colors.off_track_hover
    } else {
        colors.off_track
    };
    canvas.round_rect(x, y, w, h, h / 2.0, track_color);
    let center_x = if on { x + w - 13.0 } else { x + 13.0 };
    let center_y = y + h / 2.0;
    canvas.circle(
        center_x,
        center_y,
        10.0,
        if on { colors.knob } else { colors.knob_off },
    );
    if focused {
        canvas.stroke_round_rect(
            x - 3.5,
            y - 3.5,
            w + 7.0,
            h + 7.0,
            h / 2.0 + 3.5,
            1.6,
            colors.focus_ring,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_step_button(
    canvas: &Canvas,
    bounds: Bounds,
    minus: bool,
    enabled: bool,
    hovered: bool,
    pressed: bool,
    focused: bool,
    colors: &Palette,
) {
    let x = bounds.x as f32;
    let y = bounds.y as f32;
    let w = bounds.w as f32;
    let h = bounds.h as f32;
    let (fill, border, icon) = if !enabled {
        (
            colors.control_disabled,
            colors.control_disabled_border,
            colors.icon_disabled,
        )
    } else if pressed && hovered {
        (colors.control_pressed, colors.control_border, colors.icon)
    } else if hovered {
        (
            colors.control_hover,
            colors.control_border_hover,
            colors.icon_active,
        )
    } else {
        (colors.control, colors.control_border, colors.icon)
    };
    canvas.round_rect(x, y, w, h, 8.0, border);
    canvas.round_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 7.0, fill);
    let center_x = x + w / 2.0;
    let center_y = y + h / 2.0;
    canvas.line(
        center_x - 5.0,
        center_y,
        center_x + 5.0,
        center_y,
        1.7,
        icon,
    );
    if !minus {
        canvas.line(
            center_x,
            center_y - 5.0,
            center_x,
            center_y + 5.0,
            1.7,
            icon,
        );
    }
    if focused {
        canvas.stroke_round_rect(
            x - 3.0,
            y - 3.0,
            w + 6.0,
            h + 6.0,
            11.0,
            1.6,
            colors.focus_ring,
        );
    }
}

fn draw_slider(
    canvas: &Canvas,
    width: i32,
    hovered: bool,
    dragging: bool,
    focused: bool,
    colors: &Palette,
) {
    let y = SLIDER_CENTER_Y as f32;
    let left = SLIDER_LEFT as f32;
    let right = SLIDER_RIGHT as f32;
    canvas.round_rect(
        left - 3.0,
        y - 3.0,
        right - left + 6.0,
        6.0,
        3.0,
        colors.track,
    );
    let knob_x = slider_knob_x(width);
    if knob_x > left {
        canvas.round_rect(
            left - 3.0,
            y - 3.0,
            knob_x - left + 6.0,
            6.0,
            3.0,
            colors.accent,
        );
    }
    if dragging {
        canvas.circle(knob_x, y, 14.0, colors.slider_halo);
    }
    let active = hovered || dragging;
    canvas.circle(
        knob_x,
        y,
        if active { 9.0 } else { 8.0 },
        if active {
            colors.accent_hover
        } else {
            colors.accent
        },
    );
    canvas.circle(knob_x, y, 3.0, colors.accent_dark);
    if focused {
        canvas.stroke_round_rect(
            knob_x - 12.5,
            y - 12.5,
            25.0,
            25.0,
            12.5,
            1.6,
            colors.focus_ring,
        );
    }
}

fn draw_theme_icon(
    canvas: &Canvas,
    theme: Theme,
    center_x: f32,
    center_y: f32,
    color: u32,
    backdrop: u32,
) {
    match theme {
        Theme::Dark => {
            canvas.circle(center_x - 0.6, center_y, 4.6, color);
            canvas.circle(center_x + 1.9, center_y - 1.4, 3.8, backdrop);
        }
        Theme::Light => {
            canvas.circle(center_x, center_y, 2.8, color);
            for index in 0..8 {
                let angle = index as f32 * std::f32::consts::PI / 4.0;
                let (sin, cos) = angle.sin_cos();
                canvas.line(
                    center_x + cos * 4.8,
                    center_y + sin * 4.8,
                    center_x + cos * 6.3,
                    center_y + sin * 6.3,
                    1.4,
                    color,
                );
            }
        }
        Theme::System => {
            canvas.stroke_round_rect(center_x - 6.5, center_y - 5.5, 13.0, 9.2, 2.0, 1.4, color);
            canvas.line(
                center_x,
                center_y + 3.7,
                center_x,
                center_y + 6.0,
                1.4,
                color,
            );
            canvas.line(
                center_x - 4.0,
                center_y + 6.5,
                center_x + 4.0,
                center_y + 6.5,
                1.4,
                color,
            );
        }
    }
}

fn draw_theme_control(canvas: &Canvas, fonts: &Fonts, gui: &GuiState, colors: &Palette) {
    let bounds = Bounds::new(
        THEME_CONTROL_X,
        THEME_CONTROL_Y,
        THEME_CONTROL_WIDTH,
        THEME_CONTROL_HEIGHT,
    );
    canvas.round_rect(
        bounds.x as f32,
        bounds.y as f32,
        bounds.w as f32,
        bounds.h as f32,
        9.0,
        colors.control_border,
    );
    canvas.round_rect(
        (bounds.x + 1) as f32,
        (bounds.y + 1) as f32,
        (bounds.w - 2) as f32,
        (bounds.h - 2) as f32,
        8.0,
        colors.control,
    );
    let selected = state::settings_snapshot().theme;
    for theme in Theme::ALL {
        let segment = theme_bounds(theme);
        let hovered = gui.hover == Some(Hit::Theme(theme));
        let pressed = hovered && gui.pressed == Some(Hit::Theme(theme));
        let is_selected = theme == selected;
        let fill = if is_selected {
            if pressed {
                colors.accent_pressed
            } else if hovered {
                colors.accent_hover
            } else {
                colors.accent
            }
        } else if pressed {
            colors.control_pressed
        } else if hovered {
            colors.control_hover
        } else {
            colors.control
        };
        if is_selected || hovered {
            canvas.round_rect(
                segment.x as f32,
                segment.y as f32,
                segment.w as f32,
                segment.h as f32,
                7.0,
                fill,
            );
        }
        let foreground = if is_selected {
            colors.accent_text
        } else if hovered {
            colors.text
        } else {
            colors.text_secondary
        };
        draw_theme_icon(
            canvas,
            theme,
            segment.x as f32 + 20.0,
            segment.y as f32 + segment.h as f32 / 2.0,
            foreground,
            fill,
        );
        canvas.text(
            theme_label(theme),
            fonts.button,
            gp::RectF {
                X: (segment.x + 32) as f32,
                Y: segment.y as f32,
                Width: (segment.w - 35) as f32,
                Height: segment.h as f32,
            },
            foreground,
            TextAlign::Left,
        );
        if gui.focus_visible && gui.focus == Hit::Theme(theme) {
            canvas.stroke_round_rect(
                segment.x as f32 - 1.0,
                segment.y as f32 - 1.0,
                segment.w as f32 + 2.0,
                segment.h as f32 + 2.0,
                8.0,
                1.5,
                colors.focus_ring,
            );
        }
    }
}

fn draw_theme_preview_window(
    canvas: &Canvas,
    bounds: Bounds,
    border_width: i32,
    border_color: u32,
    colors: &Palette,
) {
    let x = bounds.x as f32;
    let y = bounds.y as f32;
    let w = bounds.w as f32;
    let h = bounds.h as f32;
    let border = border_width.clamp(0, 20) as f32;

    if border_width > 0 {
        canvas.round_rect(x, y, w, h, 10.0, border_color);
        let inner_radius = (10.0 - border * 0.55).max(1.5);
        canvas.round_rect(
            x + border,
            y + border,
            w - border * 2.0,
            h - border * 2.0,
            inner_radius,
            colors.preview_window,
        );
    } else {
        canvas.round_rect(x, y, w, h, 10.0, colors.preview_window);
        canvas.stroke_round_rect(
            x + 0.5,
            y + 0.5,
            w - 1.0,
            h - 1.0,
            9.5,
            1.0,
            colors.control_border,
        );
    }

    let inset = border.max(1.0);
    let inner_x = x + inset;
    let inner_y = y + inset;
    let inner_w = w - inset * 2.0;
    let inner_h = h - inset * 2.0;
    let left = inner_x + 12.0;
    let right = inner_x + inner_w - 12.0;

    for (index, color) in [colors.accent, colors.scroll_thumb, colors.preview_line]
        .into_iter()
        .enumerate()
    {
        canvas.circle(left + index as f32 * 9.0, inner_y + 13.0, 2.0, color);
    }
    canvas.fill_rect(
        inner_x as i32 + 1,
        (inner_y + 26.0) as i32,
        (inner_w - 2.0).max(1.0) as i32,
        1,
        colors.preview_line,
    );

    let content_y = inner_y + 27.0;
    let content_bottom = inner_y + inner_h - 7.0;
    let content_height = content_bottom - content_y;
    if content_height < 16.0 {
        return;
    }

    let avatar = 18.0;
    let avatar_y = content_y + 9.0;
    canvas.round_rect(left, avatar_y, avatar, avatar, 5.0, colors.accent_tint);
    canvas.line(
        left + 5.0,
        avatar_y + 9.0,
        left + 13.0,
        avatar_y + 9.0,
        1.4,
        colors.accent,
    );
    let bar_left = left + avatar + 8.0;
    let bar_width = (right - bar_left).max(8.0);
    canvas.round_rect(
        bar_left,
        avatar_y + 2.0,
        bar_width * 0.58,
        5.0,
        2.5,
        colors.scroll_thumb,
    );
    if content_height > 32.0 {
        canvas.round_rect(
            bar_left,
            avatar_y + 11.0,
            bar_width * 0.38,
            4.0,
            2.0,
            colors.preview_line,
        );
    }

    let cards_y = content_y + 38.0;
    let cards_h = content_bottom - cards_y;
    if cards_h > 16.0 {
        let gap = 8.0;
        let card_w = (right - left - gap) / 2.0;
        for index in 0..2 {
            let card_x = left + index as f32 * (card_w + gap);
            canvas.round_rect(card_x, cards_y, card_w, cards_h, 6.0, colors.preview_bg);
            canvas.stroke_round_rect(
                card_x + 0.5,
                cards_y + 0.5,
                card_w - 1.0,
                cards_h - 1.0,
                5.5,
                1.0,
                colors.preview_line,
            );
            if cards_h > 24.0 {
                canvas.round_rect(
                    card_x + 8.0,
                    cards_y + 9.0,
                    (card_w - 16.0) * 0.52,
                    4.0,
                    2.0,
                    if index == 0 {
                        colors.accent
                    } else {
                        colors.scroll_thumb
                    },
                );
                canvas.round_rect(
                    card_x + 8.0,
                    cards_y + 19.0,
                    (card_w - 16.0) * 0.76,
                    3.0,
                    1.5,
                    colors.preview_line,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_windows_page(
    canvas: &Canvas,
    fonts: &Fonts,
    gui: &GuiState,
    colors: &Palette,
    windows: &[state::OpenWindowInfo],
    hotkey_label: &str,
) {
    let total = windows.len();
    let pinned = windows.iter().filter(|info| info.pinned).count();

    canvas.text(
        "Открытые окна",
        fonts.heading,
        gp::RectF {
            X: CONTENT_X as f32,
            Y: PAGE_TITLE_Y as f32,
            Width: 600.0,
            Height: 38.0,
        },
        colors.text,
        TextAlign::Left,
    );
    let summary = format!("Открыто: {total}   ·   Закреплено: {pinned}");
    canvas.text(
        &summary,
        fonts.body,
        gp::RectF {
            X: CONTENT_X as f32,
            Y: 154.0,
            Width: 420.0,
            Height: 20.0,
        },
        colors.text_secondary,
        TextAlign::Left,
    );

    let unpin_hovered = gui.hover == Some(Hit::UnpinAll);
    let unpin_pressed = unpin_hovered && gui.pressed == Some(Hit::UnpinAll);
    let unpin_enabled = pinned > 0;
    let (button_fill, button_border, button_text) = if !unpin_enabled {
        (
            colors.control_disabled,
            colors.control_disabled_border,
            colors.icon_disabled,
        )
    } else if unpin_pressed {
        (colors.danger_pressed, colors.danger, colors.danger)
    } else if unpin_hovered {
        (colors.danger_hover, colors.danger, colors.danger)
    } else {
        (colors.danger_tint, colors.danger_border, colors.danger)
    };
    canvas.round_rect(
        UNPIN_ALL_BOUNDS.x as f32,
        UNPIN_ALL_BOUNDS.y as f32,
        UNPIN_ALL_BOUNDS.w as f32,
        UNPIN_ALL_BOUNDS.h as f32,
        9.0,
        button_border,
    );
    canvas.round_rect(
        (UNPIN_ALL_BOUNDS.x + 1) as f32,
        (UNPIN_ALL_BOUNDS.y + 1) as f32,
        (UNPIN_ALL_BOUNDS.w - 2) as f32,
        (UNPIN_ALL_BOUNDS.h - 2) as f32,
        8.0,
        button_fill,
    );
    canvas.text(
        "Открепить все",
        fonts.button,
        UNPIN_ALL_BOUNDS.rect_f(),
        button_text,
        TextAlign::Center,
    );
    if gui.focus_visible && gui.focus == Hit::UnpinAll && unpin_enabled {
        canvas.stroke_round_rect(
            (UNPIN_ALL_BOUNDS.x - 3) as f32,
            (UNPIN_ALL_BOUNDS.y - 3) as f32,
            (UNPIN_ALL_BOUNDS.w + 6) as f32,
            (UNPIN_ALL_BOUNDS.h + 6) as f32,
            12.0,
            1.5,
            colors.focus_ring,
        );
    }

    draw_card_outline(
        canvas,
        Bounds::new(LIST_X, LIST_Y, LIST_WIDTH, LIST_HEIGHT),
        colors,
    );
    for (label, x, width) in [
        ("Окно", LIST_COLUMN_LEFT, 100),
        ("Цвет", ROW_SWATCH_X - 4, 44),
        ("Состояние", ROW_STATUS_X, 100),
        ("Действие", ROW_ACTION_BOUNDS.x, 100),
    ] {
        canvas.text(
            label,
            fonts.section,
            gp::RectF {
                X: x as f32,
                Y: (LIST_Y + 11) as f32,
                Width: width as f32,
                Height: 22.0,
            },
            colors.text_muted,
            TextAlign::Left,
        );
    }
    canvas.fill_rect(
        LIST_COLUMN_LEFT,
        LIST_BODY_Y - 1,
        LIST_COLUMN_RIGHT - LIST_COLUMN_LEFT,
        1,
        colors.divider,
    );

    if windows.is_empty() {
        draw_window_fallback(canvas, 502, LIST_BODY_Y + 150, 40, colors);
        canvas.text(
            "Открытых окон пока нет",
            fonts.row,
            gp::RectF {
                X: LIST_X as f32,
                Y: (LIST_BODY_Y + 204) as f32,
                Width: LIST_WIDTH as f32,
                Height: 28.0,
            },
            colors.text_soft,
            TextAlign::Center,
        );
        canvas.text(
            &format!("Закрепить окно можно сочетанием {hotkey_label}"),
            fonts.body,
            gp::RectF {
                X: LIST_X as f32,
                Y: (LIST_BODY_Y + 234) as f32,
                Width: LIST_WIDTH as f32,
                Height: 22.0,
            },
            colors.text_muted,
            TextAlign::Center,
        );
        return;
    }

    let max_scroll = total.saturating_sub(VISIBLE_ROWS);
    let first = gui.scroll_row.min(max_scroll);
    for (visible_index, info) in windows
        .iter()
        .enumerate()
        .skip(first)
        .take(VISIBLE_ROWS)
        .map(|(index, info)| (index - first, info))
    {
        let row_y = LIST_BODY_Y + visible_index as i32 * ROW_HEIGHT;
        let raw = info.hwnd.0 as isize;
        let toggle_hit = Hit::WindowToggle(raw);
        let row_hovered = matches!(gui.hover, Some(Hit::WindowRow(value)) if value == raw)
            || gui.hover == Some(toggle_hit);
        if row_hovered {
            canvas.round_rect(
                40.0,
                (row_y + 2) as f32,
                958.0,
                (ROW_HEIGHT - 3) as f32,
                10.0,
                colors.row_hover,
            );
        }

        let preview_x = ROW_PREVIEW_X;
        let preview_y = row_y + ROW_PREVIEW_Y;
        canvas.round_rect(
            preview_x as f32,
            preview_y as f32,
            ROW_PREVIEW_WIDTH as f32,
            ROW_PREVIEW_HEIGHT as f32,
            8.0,
            colors.preview_bg,
        );
        canvas.stroke_round_rect(
            preview_x as f32 + 0.5,
            preview_y as f32 + 0.5,
            ROW_PREVIEW_WIDTH as f32 - 1.0,
            ROW_PREVIEW_HEIGHT as f32 - 1.0,
            7.5,
            1.0,
            colors.preview_line,
        );

        let fallback_size = 28;
        if let Some(hicon) = window_icon(info.hwnd) {
            canvas.draw_icon(
                hicon,
                preview_x + (ROW_PREVIEW_WIDTH - fallback_size) / 2,
                preview_y + (ROW_PREVIEW_HEIGHT - fallback_size) / 2,
                fallback_size,
            );
        } else {
            draw_window_fallback(
                canvas,
                preview_x + (ROW_PREVIEW_WIDTH - fallback_size) / 2,
                preview_y + (ROW_PREVIEW_HEIGHT - fallback_size) / 2,
                fallback_size,
                colors,
            );
        }

        let title = if info.title.trim().is_empty() {
            "Без названия"
        } else {
            info.title.trim()
        };
        canvas.text(
            title,
            fonts.row,
            gp::RectF {
                X: ROW_TEXT_X as f32,
                Y: (row_y + 15) as f32,
                Width: ROW_TEXT_WIDTH as f32,
                Height: 24.0,
            },
            colors.text,
            TextAlign::Left,
        );
        let mut meta = if info.process.is_empty() {
            "Приложение".to_string()
        } else {
            info.process.clone()
        };
        if info.minimized {
            meta.push_str("  ·  свёрнуто");
        }
        canvas.text(
            &meta,
            fonts.small,
            gp::RectF {
                X: ROW_TEXT_X as f32,
                Y: (row_y + 41) as f32,
                Width: ROW_TEXT_WIDTH as f32,
                Height: 20.0,
            },
            colors.text_muted,
            TextAlign::Left,
        );

        let swatch_y = row_y + (ROW_HEIGHT - ROW_SWATCH_SIZE) / 2;
        canvas.round_rect(
            ROW_SWATCH_X as f32,
            swatch_y as f32,
            ROW_SWATCH_SIZE as f32,
            ROW_SWATCH_SIZE as f32,
            6.0,
            info.color.map_or(colors.control, rgb_argb),
        );
        canvas.stroke_round_rect(
            ROW_SWATCH_X as f32 + 0.5,
            swatch_y as f32 + 0.5,
            ROW_SWATCH_SIZE as f32 - 1.0,
            ROW_SWATCH_SIZE as f32 - 1.0,
            5.5,
            1.0,
            colors.card_border,
        );
        if info.color.is_none() {
            canvas.line(
                (ROW_SWATCH_X + 7) as f32,
                (swatch_y + 10) as f32,
                (ROW_SWATCH_X + 13) as f32,
                (swatch_y + 10) as f32,
                1.3,
                colors.text_muted,
            );
        }

        let status_bounds = Bounds::new(
            ROW_STATUS_X,
            row_y + ROW_STATUS_Y,
            ROW_STATUS_WIDTH,
            ROW_STATUS_HEIGHT,
        );
        let (status_bg, status_fg, status_text) = if info.pinned {
            (colors.accent_tint, colors.accent, "Закреплено")
        } else {
            (colors.control, colors.text_secondary, "Откреплено")
        };
        canvas.round_rect(
            status_bounds.x as f32,
            status_bounds.y as f32,
            status_bounds.w as f32,
            status_bounds.h as f32,
            status_bounds.h as f32 / 2.0,
            status_bg,
        );
        canvas.circle(
            status_bounds.x as f32 + 16.0,
            status_bounds.y as f32 + status_bounds.h as f32 / 2.0,
            3.0,
            status_fg,
        );
        canvas.text(
            status_text,
            fonts.section,
            gp::RectF {
                X: (status_bounds.x + 25) as f32,
                Y: status_bounds.y as f32,
                Width: (status_bounds.w - 30) as f32,
                Height: status_bounds.h as f32,
            },
            status_fg,
            TextAlign::Left,
        );

        let action_bounds = Bounds::new(
            ROW_ACTION_BOUNDS.x,
            row_y + ROW_ACTION_BOUNDS.y,
            ROW_ACTION_BOUNDS.w,
            ROW_ACTION_BOUNDS.h,
        );
        let action_hovered = gui.hover == Some(toggle_hit);
        let action_pressed = action_hovered && gui.pressed == Some(toggle_hit);
        let action_focused = gui.focus_visible && gui.focus == toggle_hit;
        if info.pinned {
            let fill = if action_pressed {
                colors.control_pressed
            } else if action_hovered {
                colors.control_hover
            } else {
                colors.control
            };
            let border = if action_hovered {
                colors.control_border_hover
            } else {
                colors.control_border
            };
            canvas.round_rect(
                action_bounds.x as f32,
                action_bounds.y as f32,
                action_bounds.w as f32,
                action_bounds.h as f32,
                9.0,
                border,
            );
            canvas.round_rect(
                (action_bounds.x + 1) as f32,
                (action_bounds.y + 1) as f32,
                (action_bounds.w - 2) as f32,
                (action_bounds.h - 2) as f32,
                8.0,
                fill,
            );
            canvas.text(
                "Открепить",
                fonts.button,
                action_bounds.rect_f(),
                colors.text,
                TextAlign::Center,
            );
        } else {
            let fill = if action_pressed {
                colors.accent_pressed
            } else if action_hovered {
                colors.accent_hover
            } else {
                colors.accent
            };
            canvas.round_rect(
                action_bounds.x as f32,
                action_bounds.y as f32,
                action_bounds.w as f32,
                action_bounds.h as f32,
                9.0,
                fill,
            );
            canvas.text(
                "Закрепить",
                fonts.button,
                action_bounds.rect_f(),
                colors.accent_text,
                TextAlign::Center,
            );
        }
        if action_focused {
            canvas.stroke_round_rect(
                (action_bounds.x - 3) as f32,
                (action_bounds.y - 3) as f32,
                (action_bounds.w + 6) as f32,
                (action_bounds.h + 6) as f32,
                12.0,
                1.5,
                colors.focus_ring,
            );
        }

        canvas.fill_rect(
            LIST_COLUMN_LEFT,
            row_y + ROW_HEIGHT - 1,
            LIST_COLUMN_RIGHT - LIST_COLUMN_LEFT,
            1,
            colors.divider,
        );
    }

    if total > VISIBLE_ROWS {
        canvas.round_rect(
            SCROLLBAR_X as f32,
            SCROLLBAR_Y as f32,
            4.0,
            SCROLLBAR_HEIGHT as f32,
            2.0,
            colors.scrollbar,
        );
        let thumb_height = ((SCROLLBAR_HEIGHT as f32) * (VISIBLE_ROWS as f32 / total as f32))
            .max(38.0)
            .min(SCROLLBAR_HEIGHT as f32);
        let travel = SCROLLBAR_HEIGHT as f32 - thumb_height;
        let position = if max_scroll == 0 {
            0.0
        } else {
            travel * (first as f32 / max_scroll as f32)
        };
        canvas.round_rect(
            SCROLLBAR_X as f32,
            SCROLLBAR_Y as f32 + position,
            4.0,
            thumb_height,
            2.0,
            colors.scroll_thumb,
        );
    }
}

fn draw_settings_page(
    canvas: &Canvas,
    fonts: &Fonts,
    gui: &GuiState,
    colors: &Palette,
    settings: settings::Settings,
    autostart_enabled: bool,
    tracked_colors: &[settings::Rgb],
) {
    let width = settings.border_width.clamp(MIN_WIDTH, MAX_WIDTH);

    canvas.text(
        "Настройки",
        fonts.heading,
        gp::RectF {
            X: CONTENT_X as f32,
            Y: PAGE_TITLE_Y as f32,
            Width: 500.0,
            Height: 38.0,
        },
        colors.text,
        TextAlign::Left,
    );

    draw_card_outline(canvas, APPEARANCE_BOUNDS, colors);
    draw_card_heading(canvas, fonts, "Оформление", LEFT_INNER_LEFT, 197, colors);

    canvas.text(
        "Показывать рамку у закреплённых окон",
        fonts.row,
        gp::RectF {
            X: LEFT_INNER_LEFT as f32,
            Y: 220.0,
            Width: 500.0,
            Height: 46.0,
        },
        colors.text,
        TextAlign::Left,
    );
    draw_toggle(
        canvas,
        BORDER_TOGGLE_BOUNDS,
        settings.border_enabled,
        gui.hover == Some(Hit::BorderToggle),
        gui.hover == Some(Hit::BorderToggle) && gui.pressed == Some(Hit::BorderToggle),
        gui.focus_visible && gui.focus == Hit::BorderToggle,
        colors,
    );
    canvas.fill_rect(LEFT_INNER_LEFT, 272, LEFT_INNER_WIDTH, 1, colors.divider);

    canvas.text(
        "Толщина обводки",
        fonts.row,
        gp::RectF {
            X: LEFT_INNER_LEFT as f32,
            Y: 282.0,
            Width: 320.0,
            Height: 28.0,
        },
        colors.text,
        TextAlign::Left,
    );
    canvas.round_rect(
        VALUE_CHIP_BOUNDS.x as f32,
        VALUE_CHIP_BOUNDS.y as f32,
        VALUE_CHIP_BOUNDS.w as f32,
        VALUE_CHIP_BOUNDS.h as f32,
        8.0,
        colors.accent_tint,
    );
    canvas.text(
        &format!("{width} px"),
        fonts.value,
        VALUE_CHIP_BOUNDS.rect_f(),
        colors.accent,
        TextAlign::Center,
    );
    let minus_hovered = gui.hover == Some(Hit::WidthMinus);
    let plus_hovered = gui.hover == Some(Hit::WidthPlus);
    draw_step_button(
        canvas,
        MINUS_BOUNDS,
        true,
        width > MIN_WIDTH,
        minus_hovered,
        minus_hovered && gui.pressed == Some(Hit::WidthMinus),
        gui.focus_visible && gui.focus == Hit::WidthMinus,
        colors,
    );
    draw_step_button(
        canvas,
        PLUS_BOUNDS,
        false,
        width < MAX_WIDTH,
        plus_hovered,
        plus_hovered && gui.pressed == Some(Hit::WidthPlus),
        gui.focus_visible && gui.focus == Hit::WidthPlus,
        colors,
    );
    draw_slider(
        canvas,
        width,
        gui.hover == Some(Hit::WidthSlider) || gui.dragging_slider,
        gui.dragging_slider,
        gui.focus_visible && gui.focus == Hit::WidthSlider,
        colors,
    );
    canvas.fill_rect(LEFT_INNER_LEFT, 368, LEFT_INNER_WIDTH, 1, colors.divider);

    canvas.text(
        "Палитра",
        fonts.row,
        gp::RectF {
            X: LEFT_INNER_LEFT as f32,
            Y: 382.0,
            Width: 300.0,
            Height: 28.0,
        },
        colors.text,
        TextAlign::Left,
    );
    let pitch = (LEFT_INNER_WIDTH - SWATCH_SIZE) as f32 / (PASTEL_COLORS.len() - 1) as f32;
    for (index, pastel) in PASTEL_COLORS.iter().enumerate() {
        let x = LEFT_INNER_LEFT as f32 + index as f32 * pitch;
        canvas.round_rect(
            x,
            SWATCH_Y as f32,
            SWATCH_SIZE as f32,
            SWATCH_SIZE as f32,
            SWATCH_RADIUS,
            rgb_argb(pastel.rgb),
        );
    }
    canvas.fill_rect(LEFT_INNER_LEFT, 459, LEFT_INNER_WIDTH, 1, colors.divider);

    canvas.text(
        "Тема",
        fonts.row,
        gp::RectF {
            X: LEFT_INNER_LEFT as f32,
            Y: 469.0,
            Width: 220.0,
            Height: 34.0,
        },
        colors.text,
        TextAlign::Left,
    );
    draw_theme_control(canvas, fonts, gui, colors);

    draw_card_outline(canvas, BEHAVIOR_BOUNDS, colors);
    draw_card_heading(canvas, fonts, "Поведение", LEFT_INNER_LEFT, 563, colors);

    canvas.text(
        "Не перекрывать панель задач",
        fonts.row,
        gp::RectF {
            X: LEFT_INNER_LEFT as f32,
            Y: 584.0,
            Width: 500.0,
            Height: 28.0,
        },
        colors.text,
        TextAlign::Left,
    );
    draw_toggle(
        canvas,
        AVOID_TASKBAR_BOUNDS,
        settings.avoid_taskbar,
        gui.hover == Some(Hit::AvoidTaskbar),
        gui.hover == Some(Hit::AvoidTaskbar) && gui.pressed == Some(Hit::AvoidTaskbar),
        gui.focus_visible && gui.focus == Hit::AvoidTaskbar,
        colors,
    );
    canvas.fill_rect(LEFT_INNER_LEFT, 620, LEFT_INNER_WIDTH, 1, colors.divider);
    if autostart::AVAILABLE {
        canvas.text(
            "Запускать UPin при входе в Windows",
            fonts.row,
            gp::RectF {
                X: LEFT_INNER_LEFT as f32,
                Y: 631.0,
                Width: 500.0,
                Height: 28.0,
            },
            colors.text,
            TextAlign::Left,
        );
        draw_toggle(
            canvas,
            AUTOSTART_BOUNDS,
            autostart_enabled,
            gui.hover == Some(Hit::Autostart),
            gui.hover == Some(Hit::Autostart) && gui.pressed == Some(Hit::Autostart),
            gui.focus_visible && gui.focus == Hit::Autostart,
            colors,
        );
    } else {
        canvas.text(
            "Настройки хранятся рядом с upin.exe",
            fonts.row,
            gp::RectF {
                X: LEFT_INNER_LEFT as f32,
                Y: 628.0,
                Width: 500.0,
                Height: 28.0,
            },
            colors.text,
            TextAlign::Left,
        );
        canvas.text(
            "Автозапуск в портативной версии недоступен",
            fonts.small,
            gp::RectF {
                X: LEFT_INNER_LEFT as f32,
                Y: 651.0,
                Width: 500.0,
                Height: 20.0,
            },
            colors.text_muted,
            TextAlign::Left,
        );
    }

    draw_card_outline(canvas, PREVIEW_BOUNDS, colors);
    draw_card_heading(canvas, fonts, "Предпросмотр", RIGHT_INNER_LEFT, 197, colors);
    canvas.round_rect(
        PREVIEW_SCENE_BOUNDS.x as f32,
        PREVIEW_SCENE_BOUNDS.y as f32,
        PREVIEW_SCENE_BOUNDS.w as f32,
        PREVIEW_SCENE_BOUNDS.h as f32,
        12.0,
        colors.preview_bg,
    );
    canvas.stroke_round_rect(
        PREVIEW_SCENE_BOUNDS.x as f32 + 0.5,
        PREVIEW_SCENE_BOUNDS.y as f32 + 0.5,
        PREVIEW_SCENE_BOUNDS.w as f32 - 1.0,
        PREVIEW_SCENE_BOUNDS.h as f32 - 1.0,
        11.5,
        1.0,
        colors.card_border,
    );

    let preview_rgb = {
        let mut next = settings.next_color % PASTEL_COLORS.len();
        let used: Vec<settings::Rgb> = tracked_colors.to_vec();
        next_pastel(&mut next, &used).rgb
    };
    let preview_window = Bounds::new(
        PREVIEW_SCENE_BOUNDS.x + 26,
        PREVIEW_SCENE_BOUNDS.y + 24,
        236,
        144,
    );
    draw_theme_preview_window(
        canvas,
        preview_window,
        if settings.border_enabled { width } else { 0 },
        rgb_argb(preview_rgb),
        colors,
    );

    canvas.text(
        "Тема",
        fonts.small,
        gp::RectF {
            X: RIGHT_INNER_LEFT as f32,
            Y: 443.0,
            Width: 130.0,
            Height: 18.0,
        },
        colors.text_muted,
        TextAlign::Left,
    );
    canvas.text(
        theme_label(settings.theme),
        fonts.button,
        gp::RectF {
            X: RIGHT_INNER_LEFT as f32,
            Y: 462.0,
            Width: 140.0,
            Height: 24.0,
        },
        colors.text,
        TextAlign::Left,
    );
    canvas.fill_rect(RIGHT_INNER_LEFT + 156, 445, 1, 50, colors.divider);
    canvas.text(
        "Обводка",
        fonts.small,
        gp::RectF {
            X: (RIGHT_INNER_LEFT + 178) as f32,
            Y: 443.0,
            Width: 100.0,
            Height: 18.0,
        },
        colors.text_muted,
        TextAlign::Left,
    );
    canvas.text(
        &if settings.border_enabled {
            format!("{width} px")
        } else {
            "Выключена".to_string()
        },
        fonts.button,
        gp::RectF {
            X: (RIGHT_INNER_LEFT + 178) as f32,
            Y: 462.0,
            Width: 120.0,
            Height: 24.0,
        },
        colors.text,
        TextAlign::Left,
    );

    draw_card_outline(canvas, SHORTCUTS_BOUNDS, colors);
    draw_card_heading(
        canvas,
        fonts,
        "Горячая клавиша",
        RIGHT_INNER_LEFT,
        563,
        colors,
    );
    canvas.text(
        "Закрепить или открепить активное окно",
        fonts.small,
        gp::RectF {
            X: RIGHT_INNER_LEFT as f32,
            Y: 590.0,
            Width: (RIGHT_WIDTH - 44) as f32,
            Height: 18.0,
        },
        colors.text_muted,
        TextAlign::Left,
    );
    let field = HOTKEY_FIELD_BOUNDS;
    let hovered = gui.hover == Some(Hit::HotkeyField);
    let pressed = hovered && gui.pressed == Some(Hit::HotkeyField);
    let (fill, border, foreground) = if gui.hotkey_capturing {
        (colors.accent_tint, colors.accent, colors.text)
    } else if pressed {
        (
            colors.control_pressed,
            colors.control_border_hover,
            colors.text,
        )
    } else if hovered {
        (
            colors.control_hover,
            colors.control_border_hover,
            colors.text,
        )
    } else {
        (colors.control, colors.control_border, colors.text_soft)
    };
    canvas.round_rect(
        field.x as f32,
        field.y as f32,
        field.w as f32,
        field.h as f32,
        10.0,
        border,
    );
    canvas.round_rect(
        (field.x + 1) as f32,
        (field.y + 1) as f32,
        (field.w - 2) as f32,
        (field.h - 2) as f32,
        9.0,
        fill,
    );
    let chord = if gui.hotkey_capturing {
        "Нажмите сочетание…".to_string()
    } else {
        settings.hotkey.label()
    };
    canvas.text(
        &chord,
        fonts.button,
        gp::RectF {
            X: (field.x + 14) as f32,
            Y: field.y as f32,
            Width: (field.w - 86) as f32,
            Height: field.h as f32,
        },
        foreground,
        TextAlign::Left,
    );
    if !gui.hotkey_capturing {
        canvas.text(
            "Изменить",
            fonts.small,
            gp::RectF {
                X: (field.x + field.w - 82) as f32,
                Y: field.y as f32,
                Width: 68.0,
                Height: field.h as f32,
            },
            if hovered {
                colors.accent
            } else {
                colors.text_muted
            },
            TextAlign::Center,
        );
    }
    if gui.focus_visible && gui.focus == Hit::HotkeyField {
        canvas.stroke_round_rect(
            (field.x - 3) as f32,
            (field.y - 3) as f32,
            (field.w + 6) as f32,
            (field.h + 6) as f32,
            13.0,
            1.5,
            colors.focus_ring,
        );
    }
    if let Some((success, notice)) = &gui.hotkey_notice {
        canvas.text(
            notice,
            fonts.small,
            gp::RectF {
                X: RIGHT_INNER_LEFT as f32,
                Y: 651.0,
                Width: (RIGHT_WIDTH - 44) as f32,
                Height: 18.0,
            },
            if *success {
                colors.accent
            } else {
                colors.danger
            },
            TextAlign::Left,
        );
    } else if gui.hotkey_capturing {
        canvas.text(
            "Esc — отмена",
            fonts.small,
            gp::RectF {
                X: RIGHT_INNER_LEFT as f32,
                Y: 651.0,
                Width: (RIGHT_WIDTH - 44) as f32,
                Height: 18.0,
            },
            colors.text_muted,
            TextAlign::Left,
        );
    }
}

fn draw_window_fallback(canvas: &Canvas, x: i32, y: i32, size: i32, colors: &Palette) {
    canvas.round_rect(
        x as f32,
        y as f32,
        size as f32,
        size as f32,
        size as f32 * 0.24,
        colors.accent_tint,
    );
    let icon_w = size as f32 * 0.51;
    let icon_h = size as f32 * 0.41;
    let left = x as f32 + (size as f32 - icon_w) / 2.0;
    let top = y as f32 + (size as f32 - icon_h) / 2.0;
    canvas.stroke_round_rect(
        left,
        top,
        icon_w,
        icon_h,
        2.6,
        (size as f32 * 0.045).max(1.2),
        colors.accent,
    );
    canvas.line(
        left + 2.0,
        top + icon_h * 0.36,
        left + icon_w - 2.0,
        top + icon_h * 0.36,
        (size as f32 * 0.04).max(1.0),
        colors.accent,
    );
}

fn draw_topbar(
    canvas: &Canvas,
    fonts: &Fonts,
    gui: &GuiState,
    colors: &Palette,
    window_count: usize,
) {
    canvas.fill_rect(0, TITLEBAR_HEIGHT - 1, WINDOW_WIDTH, 1, colors.topbar_line);
    if let Ok(hicon) = icon::load(32, 32) {
        canvas.draw_icon(hicon, 18, 12, 32);
    }
    canvas.text(
        "UPin",
        fonts.brand,
        gp::RectF {
            X: 57.0,
            Y: 12.0,
            Width: 72.0,
            Height: 32.0,
        },
        colors.text,
        TextAlign::Left,
    );
    canvas.fill_rect(112, 19, 1, 18, colors.divider);
    canvas.text(
        "Диспетчер окон",
        fonts.body,
        gp::RectF {
            X: 124.0,
            Y: 12.0,
            Width: 220.0,
            Height: 32.0,
        },
        colors.text_muted,
        TextAlign::Left,
    );

    for (bounds, close) in [(MINIMIZE_BOUNDS, false), (CLOSE_BOUNDS, true)] {
        let hit = if close { Hit::Close } else { Hit::Minimize };
        let hovered = gui.hover == Some(hit);
        let pressed = hovered && gui.pressed == Some(hit);
        if hovered {
            let fill = if close {
                if pressed {
                    colors.close_pressed
                } else {
                    colors.close_hover
                }
            } else if pressed {
                colors.min_pressed
            } else {
                colors.min_hover
            };
            canvas.round_rect(
                bounds.x as f32,
                bounds.y as f32,
                bounds.w as f32,
                bounds.h as f32,
                9.0,
                fill,
            );
        }
        let center_x = bounds.x as f32 + bounds.w as f32 / 2.0;
        let center_y = bounds.y as f32 + bounds.h as f32 / 2.0;
        let icon_color = if hovered {
            if close {
                colors.icon_active
            } else {
                colors.icon
            }
        } else {
            colors.text_soft
        };
        if close {
            canvas.line(
                center_x - 5.0,
                center_y - 5.0,
                center_x + 5.0,
                center_y + 5.0,
                1.7,
                icon_color,
            );
            canvas.line(
                center_x + 5.0,
                center_y - 5.0,
                center_x - 5.0,
                center_y + 5.0,
                1.7,
                icon_color,
            );
        } else {
            canvas.line(
                center_x - 5.5,
                center_y,
                center_x + 5.5,
                center_y,
                1.7,
                icon_color,
            );
        }
    }

    canvas.fill_rect(
        0,
        TITLEBAR_HEIGHT + TABBAR_HEIGHT - 1,
        WINDOW_WIDTH,
        1,
        colors.topbar_line,
    );
    draw_tabs(canvas, fonts, gui, colors, window_count);
}

fn draw_tabs(
    canvas: &Canvas,
    fonts: &Fonts,
    gui: &GuiState,
    colors: &Palette,
    window_count: usize,
) {
    for (hit, bounds, label_x, label, underline_x, underline_w, active) in [
        (
            Hit::TabWindows,
            TAB_WINDOWS_BOUNDS,
            WINDOWS_TAB_LABEL_X,
            "Окна",
            WINDOWS_TAB_LABEL_X,
            43,
            gui.page == Page::Windows,
        ),
        (
            Hit::TabSettings,
            TAB_SETTINGS_BOUNDS,
            SETTINGS_TAB_LABEL_X,
            "Настройки",
            SETTINGS_TAB_LABEL_X,
            88,
            gui.page == Page::Settings,
        ),
    ] {
        let hovered = gui.hover == Some(hit);
        let label_color = if active {
            colors.text
        } else if hovered {
            colors.text_soft
        } else {
            colors.text_secondary
        };
        let label_width = if hit == Hit::TabWindows { 44 } else { 96 };
        canvas.text(
            label,
            fonts.tab,
            gp::RectF {
                X: label_x as f32,
                Y: TITLEBAR_HEIGHT as f32,
                Width: label_width as f32,
                Height: TABBAR_HEIGHT as f32,
            },
            label_color,
            TextAlign::Left,
        );
        if hit == Hit::TabWindows {
            let count = window_count.to_string();
            let badge_width = (22 + count.len() as i32 * 3).max(26);
            let badge = Bounds::new(WINDOWS_TAB_BADGE_X, TITLEBAR_HEIGHT + 12, badge_width, 20);
            canvas.round_rect(
                badge.x as f32,
                badge.y as f32,
                badge.w as f32,
                badge.h as f32,
                10.0,
                if active {
                    colors.accent_tint
                } else {
                    colors.control
                },
            );
            canvas.text(
                &count,
                fonts.small,
                badge.rect_f(),
                if active {
                    colors.accent
                } else {
                    colors.text_secondary
                },
                TextAlign::Center,
            );
        }
        if active {
            canvas.round_rect(
                underline_x as f32,
                TAB_UNDERLINE_Y as f32,
                underline_w as f32,
                3.0,
                1.5,
                colors.accent,
            );
        }
        if gui.focus_visible && gui.focus == hit {
            canvas.stroke_round_rect(
                (bounds.x + 4) as f32,
                (bounds.y + 7) as f32,
                (bounds.w - 8) as f32,
                (bounds.h - 14) as f32,
                8.0,
                1.4,
                colors.focus_ring,
            );
        }
    }
}

fn draw_quick_widget_icon(
    canvas: &Canvas,
    widget: QuickWidget,
    x: i32,
    y: i32,
    color: u32,
    colors: &Palette,
) {
    let x = x as f32;
    let y = y as f32;
    match widget {
        QuickWidget::ActiveWindow => {
            canvas.line(x + 8.0, y + 2.0, x + 8.0, y + 10.0, 1.5, color);
            canvas.line(x + 3.0, y + 5.0, x + 13.0, y + 5.0, 1.5, color);
            canvas.line(x + 8.0, y + 10.0, x + 4.0, y + 14.0, 1.5, color);
            canvas.line(x + 8.0, y + 10.0, x + 12.0, y + 14.0, 1.5, color);
        }
        QuickWidget::Border => {
            canvas.stroke_round_rect(x + 2.0, y + 2.0, 12.0, 12.0, 2.5, 1.5, color);
        }
        QuickWidget::UnpinAll => {
            canvas.line(x + 4.0, y + 4.0, x + 12.0, y + 12.0, 1.6, color);
            canvas.line(x + 12.0, y + 4.0, x + 4.0, y + 12.0, 1.6, color);
        }
        QuickWidget::Windows => {
            canvas.stroke_round_rect(x + 1.5, y + 4.5, 9.0, 9.0, 2.0, 1.4, color);
            canvas.stroke_round_rect(x + 5.5, y + 1.5, 9.0, 9.0, 2.0, 1.4, colors.accent);
        }
        QuickWidget::Taskbar => {
            canvas.stroke_round_rect(x + 1.5, y + 2.5, 13.0, 11.0, 2.0, 1.4, color);
            canvas.line(x + 2.5, y + 10.0, x + 13.5, y + 10.0, 1.4, color);
        }
    }
}

fn quick_widget_description(widget: QuickWidget) -> &'static str {
    match widget {
        QuickWidget::ActiveWindow => "Закрепить или открепить активное окно",
        QuickWidget::Border => "Показывать обводку закреплённых окон",
        QuickWidget::UnpinAll => "Снять закрепление со всех окон",
        QuickWidget::Windows => "Список приложений с миниатюрами",
        QuickWidget::Taskbar => "Не перекрывать панель задач",
    }
}

fn draw_footer(
    canvas: &Canvas,
    fonts: &Fonts,
    gui: &GuiState,
    colors: &Palette,
    settings: settings::Settings,
    pinned_count: usize,
) {
    canvas.fill_rect(0, FOOTER_Y, WINDOW_WIDTH, 1, colors.topbar_line);
    canvas.text(
        "Быстрый доступ",
        fonts.small,
        gp::RectF {
            X: CONTENT_X as f32,
            Y: QUICK_WIDGET_Y as f32,
            Width: 112.0,
            Height: QUICK_WIDGET_HEIGHT as f32,
        },
        colors.text_muted,
        TextAlign::Left,
    );
    let mask = settings.quick_widgets;
    if mask == 0 {
        canvas.text(
            "Добавьте виджет",
            fonts.small,
            gp::RectF {
                X: QUICK_WIDGET_START_X as f32,
                Y: QUICK_WIDGET_Y as f32,
                Width: 240.0,
                Height: QUICK_WIDGET_HEIGHT as f32,
            },
            colors.text_muted,
            TextAlign::Left,
        );
    }
    for widget in ALL_QUICK_WIDGETS {
        let Some(bounds) = quick_widget_bounds(mask, widget) else {
            continue;
        };
        let enabled = widget != QuickWidget::UnpinAll || pinned_count > 0;
        let hovered = enabled && gui.hover == Some(Hit::QuickWidget(widget));
        let pressed = hovered && gui.pressed == Some(Hit::QuickWidget(widget));
        let active_state = match widget {
            QuickWidget::Border => settings.border_enabled,
            QuickWidget::Taskbar => settings.avoid_taskbar,
            _ => false,
        };
        let (fill, border, foreground, icon_color) = if !enabled {
            (
                colors.control_disabled,
                colors.control_disabled_border,
                colors.icon_disabled,
                colors.icon_disabled,
            )
        } else if pressed {
            (
                colors.control_pressed,
                colors.control_border_hover,
                colors.text,
                colors.accent,
            )
        } else if hovered {
            (
                colors.control_hover,
                colors.control_border_hover,
                colors.text,
                colors.accent,
            )
        } else {
            (
                colors.control,
                colors.control_border,
                colors.text_soft,
                if active_state {
                    colors.accent
                } else {
                    colors.icon
                },
            )
        };
        canvas.round_rect(
            bounds.x as f32,
            bounds.y as f32,
            bounds.w as f32,
            bounds.h as f32,
            10.0,
            border,
        );
        canvas.round_rect(
            (bounds.x + 1) as f32,
            (bounds.y + 1) as f32,
            (bounds.w - 2) as f32,
            (bounds.h - 2) as f32,
            9.0,
            fill,
        );
        draw_quick_widget_icon(
            canvas,
            widget,
            bounds.x + 12,
            bounds.y + 7,
            icon_color,
            colors,
        );
        canvas.text(
            widget.label(),
            fonts.body,
            gp::RectF {
                X: (bounds.x + 34) as f32,
                Y: bounds.y as f32,
                Width: (bounds.w
                    - if matches!(widget, QuickWidget::Border | QuickWidget::Taskbar) {
                        54
                    } else {
                        42
                    }) as f32,
                Height: bounds.h as f32,
            },
            foreground,
            TextAlign::Left,
        );
        if let QuickWidget::Border | QuickWidget::Taskbar = widget {
            canvas.circle(
                (bounds.x + bounds.w - 11) as f32,
                bounds.y as f32 + bounds.h as f32 / 2.0,
                3.0,
                if active_state {
                    colors.accent
                } else {
                    colors.control_border_hover
                },
            );
        }
        if gui.focus_visible && gui.focus == Hit::QuickWidget(widget) && enabled {
            canvas.stroke_round_rect(
                (bounds.x - 3) as f32,
                (bounds.y - 3) as f32,
                (bounds.w + 6) as f32,
                (bounds.h + 6) as f32,
                13.0,
                1.5,
                colors.focus_ring,
            );
        }
    }
    let button = QUICK_ACCESS_BUTTON_BOUNDS;
    let hovered = gui.hover == Some(Hit::QuickAccessButton);
    let pressed = hovered && gui.pressed == Some(Hit::QuickAccessButton);
    let open = gui.quick_access_open;
    let (fill, border, foreground) = if pressed {
        (
            colors.accent_pressed,
            colors.accent_pressed,
            colors.accent_text,
        )
    } else if open || hovered {
        (colors.accent_hover, colors.accent_hover, colors.accent_text)
    } else {
        (colors.accent, colors.accent, colors.accent_text)
    };
    canvas.round_rect(
        button.x as f32,
        button.y as f32,
        button.w as f32,
        button.h as f32,
        10.0,
        border,
    );
    canvas.round_rect(
        (button.x + 1) as f32,
        (button.y + 1) as f32,
        (button.w - 2) as f32,
        (button.h - 2) as f32,
        9.0,
        fill,
    );
    let plus_x = button.x as f32 + 16.0;
    let plus_y = button.y as f32 + button.h as f32 / 2.0;
    canvas.line(plus_x - 4.0, plus_y, plus_x + 4.0, plus_y, 1.6, foreground);
    canvas.line(plus_x, plus_y - 4.0, plus_x, plus_y + 4.0, 1.6, foreground);
    canvas.text(
        "Виджеты",
        fonts.button,
        gp::RectF {
            X: (button.x + 28) as f32,
            Y: button.y as f32,
            Width: (button.w - 34) as f32,
            Height: button.h as f32,
        },
        foreground,
        TextAlign::Left,
    );
    if gui.focus_visible && gui.focus == Hit::QuickAccessButton {
        canvas.stroke_round_rect(
            (button.x - 3) as f32,
            (button.y - 3) as f32,
            (button.w + 6) as f32,
            (button.h + 6) as f32,
            13.0,
            1.5,
            colors.focus_ring,
        );
    }
}

fn draw_quick_panel(
    canvas: &Canvas,
    fonts: &Fonts,
    gui: &GuiState,
    colors: &Palette,
    settings: settings::Settings,
) {
    canvas.round_rect(
        QUICK_PANEL_BOUNDS.x as f32 + 1.0,
        QUICK_PANEL_BOUNDS.y as f32 + 1.0,
        QUICK_PANEL_BOUNDS.w as f32 - 2.0,
        QUICK_PANEL_BOUNDS.h as f32 - 2.0,
        CARD_RADIUS - 1.0,
        colors.bg,
    );
    canvas.stroke_round_rect(
        QUICK_PANEL_BOUNDS.x as f32 + 0.5,
        QUICK_PANEL_BOUNDS.y as f32 + 0.5,
        QUICK_PANEL_BOUNDS.w as f32 - 1.0,
        QUICK_PANEL_BOUNDS.h as f32 - 1.0,
        CARD_RADIUS - 0.5,
        1.0,
        colors.card_border,
    );
    canvas.text(
        "Виджеты быстрого доступа",
        fonts.row,
        gp::RectF {
            X: (QUICK_PANEL_BOUNDS.x + 18) as f32,
            Y: (QUICK_PANEL_BOUNDS.y + 12) as f32,
            Width: (QUICK_PANEL_WIDTH - 36) as f32,
            Height: 26.0,
        },
        colors.text,
        TextAlign::Left,
    );
    canvas.fill_rect(
        QUICK_PANEL_BOUNDS.x + 16,
        QUICK_PANEL_BOUNDS.y + QUICK_PANEL_HEADER_HEIGHT - 1,
        QUICK_PANEL_WIDTH - 32,
        1,
        colors.divider,
    );
    for (index, widget) in ALL_QUICK_WIDGETS.iter().enumerate() {
        let row = quick_panel_row_bounds(index);
        let hovered = gui.hover == Some(Hit::QuickPanelWidget(*widget));
        let selected = settings.quick_widgets & widget.bit() != 0;
        if hovered {
            canvas.round_rect(
                row.x as f32,
                row.y as f32,
                row.w as f32,
                row.h as f32,
                9.0,
                colors.row_hover,
            );
        }
        let check_x = row.x + 14;
        let check_y = row.y + 13;
        canvas.round_rect(
            check_x as f32,
            check_y as f32,
            22.0,
            22.0,
            7.0,
            if selected {
                colors.accent
            } else {
                colors.control_border
            },
        );
        if !selected {
            canvas.round_rect(
                (check_x + 1) as f32,
                (check_y + 1) as f32,
                20.0,
                20.0,
                6.0,
                colors.control,
            );
        }
        if selected {
            canvas.line(
                (check_x + 6) as f32,
                (check_y + 11) as f32,
                (check_x + 10) as f32,
                (check_y + 15) as f32,
                1.8,
                colors.accent_text,
            );
            canvas.line(
                (check_x + 10) as f32,
                (check_y + 15) as f32,
                (check_x + 17) as f32,
                (check_y + 7) as f32,
                1.8,
                colors.accent_text,
            );
        }
        draw_quick_widget_icon(
            canvas,
            *widget,
            row.x + 47,
            row.y + 17,
            if selected { colors.accent } else { colors.icon },
            colors,
        );
        canvas.text(
            widget.label(),
            fonts.button,
            gp::RectF {
                X: (row.x + 76) as f32,
                Y: (row.y + 5) as f32,
                Width: (row.w - 88) as f32,
                Height: 23.0,
            },
            colors.text,
            TextAlign::Left,
        );
        canvas.text(
            quick_widget_description(*widget),
            fonts.small,
            gp::RectF {
                X: (row.x + 76) as f32,
                Y: (row.y + 24) as f32,
                Width: (row.w - 88) as f32,
                Height: 20.0,
            },
            colors.text_muted,
            TextAlign::Left,
        );
        if gui.focus_visible && gui.quick_panel_focus == Some(index) {
            canvas.stroke_round_rect(
                (row.x + 1) as f32,
                (row.y + 1) as f32,
                (row.w - 2) as f32,
                (row.h - 2) as f32,
                10.0,
                1.5,
                colors.focus_ring,
            );
        }
    }
}

fn draw_ui(canvas: &Canvas, fonts: &Fonts, gui: &GuiState) {
    let settings = state::settings_snapshot();
    let tracked_colors = state::tracked_colors();
    let windows = state::open_windows();
    let pinned = windows.iter().filter(|window| window.pinned).count();
    let hotkey_label = settings.hotkey.label();
    let colors = &palette_for(settings.theme);
    let autostart_enabled = autostart::is_enabled();

    canvas.gradient_rect(0, 0, WINDOW_WIDTH, WINDOW_HEIGHT, colors.bg, colors.bg_tint);
    draw_topbar(canvas, fonts, gui, colors, windows.len());
    match gui.page {
        Page::Windows => draw_windows_page(canvas, fonts, gui, colors, &windows, &hotkey_label),
        Page::Settings => draw_settings_page(
            canvas,
            fonts,
            gui,
            colors,
            settings,
            autostart_enabled,
            &tracked_colors,
        ),
    }
    draw_footer(canvas, fonts, gui, colors, settings, pinned);
    if gui.quick_access_open {
        draw_quick_panel(canvas, fonts, gui, colors, settings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: u32) -> f32 {
        let components = [
            ((color >> 16) & 0xFF) as f32 / 255.0,
            ((color >> 8) & 0xFF) as f32 / 255.0,
            (color & 0xFF) as f32 / 255.0,
        ];
        let linear: Vec<f32> = components
            .into_iter()
            .map(|component| {
                if component <= 0.04045 {
                    component / 12.92
                } else {
                    ((component + 0.055) / 1.055).powf(2.4)
                }
            })
            .collect();
        0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]
    }

    fn contrast(first: u32, second: u32) -> f32 {
        let a = luminance(first);
        let b = luminance(second);
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn slider_maps_every_pixel_width_to_its_own_position_and_back() {
        let mut previous = f32::NEG_INFINITY;
        for width in MIN_WIDTH..=MAX_WIDTH {
            let position = slider_knob_x(width);
            assert!(position > previous);
            assert_eq!(width_from_slider_x(position.round() as i32), width);
            previous = position;
        }
    }

    #[test]
    fn slider_clamps_pointer_outside_the_track() {
        assert_eq!(width_from_slider_x(SLIDER_LEFT - 1000), MIN_WIDTH);
        assert_eq!(width_from_slider_x(SLIDER_RIGHT + 1000), MAX_WIDTH);

        assert_eq!(width_from_slider_x((SLIDER_LEFT + SLIDER_RIGHT) / 2), 9);
    }

    #[test]
    fn every_settings_control_has_a_hit_at_its_centre() {
        for (bounds, hit) in [
            (MINIMIZE_BOUNDS, Hit::Minimize),
            (CLOSE_BOUNDS, Hit::Close),
            (TAB_WINDOWS_BOUNDS, Hit::TabWindows),
            (TAB_SETTINGS_BOUNDS, Hit::TabSettings),
            (BORDER_TOGGLE_BOUNDS, Hit::BorderToggle),
            (MINUS_BOUNDS, Hit::WidthMinus),
            (PLUS_BOUNDS, Hit::WidthPlus),
            (SLIDER_HIT_BOUNDS, Hit::WidthSlider),
            (AVOID_TASKBAR_BOUNDS, Hit::AvoidTaskbar),
            (HOTKEY_FIELD_BOUNDS, Hit::HotkeyField),
        ] {
            let (x, y) = bounds.center();
            assert_eq!(
                hit_test_at(x, y, Page::Settings, 0, &[], 0),
                hit,
                "{bounds:?}"
            );
        }
        let (autostart_x, autostart_y) = AUTOSTART_BOUNDS.center();
        assert_eq!(
            hit_test_at(autostart_x, autostart_y, Page::Settings, 0, &[], 0),
            if autostart::AVAILABLE {
                Hit::Autostart
            } else {
                Hit::None
            }
        );
        for theme in Theme::ALL {
            let (x, y) = theme_bounds(theme).center();
            assert_eq!(
                hit_test_at(x, y, Page::Settings, 0, &[], 0),
                Hit::Theme(theme)
            );
        }
        assert_eq!(hit_test_at(300, 27, Page::Settings, 0, &[], 0), Hit::None);
        assert_eq!(hit_test_at(520, 140, Page::Settings, 0, &[], 0), Hit::None);
    }

    #[test]
    fn window_rows_and_actions_follow_the_scroll_offset() {
        let handles = [101isize, 202, 303];
        let action_center = ROW_ACTION_BOUNDS.center();
        let action_y = LIST_BODY_Y + ROW_HEIGHT + action_center.1;
        assert_eq!(
            hit_test_at(action_center.0, action_y, Page::Windows, 0, &handles, 2),
            Hit::WindowToggle(202)
        );
        assert_eq!(
            hit_test_at(
                300,
                LIST_BODY_Y + ROW_HEIGHT + 10,
                Page::Windows,
                0,
                &handles,
                2
            ),
            Hit::WindowRow(202)
        );
        assert_eq!(
            hit_test_at(
                action_center.0,
                LIST_BODY_Y + action_center.1,
                Page::Windows,
                1,
                &handles,
                2
            ),
            Hit::WindowToggle(202)
        );
        assert_eq!(
            hit_test_at(300, LIST_BODY_Y + 10, Page::Windows, 0, &[], 0),
            Hit::None
        );

        assert_eq!(
            hit_test_at(
                300,
                LIST_BODY_Y + VISIBLE_ROWS as i32 * ROW_HEIGHT,
                Page::Windows,
                0,
                &handles,
                2
            ),
            Hit::None
        );
    }

    #[test]
    fn unpin_all_is_available_only_when_some_window_is_pinned() {
        let (x, y) = UNPIN_ALL_BOUNDS.center();
        assert_eq!(hit_test_at(x, y, Page::Windows, 0, &[], 1), Hit::UnpinAll);
        assert_eq!(hit_test_at(x, y, Page::Windows, 0, &[], 0), Hit::None);

        assert_eq!(hit_test_at(x, y, Page::Settings, 0, &[], 1), Hit::None);
    }

    #[test]
    fn layout_stays_inside_the_window_and_cards_do_not_overlap() {
        const {
            assert!(CONTENT_X > 0);
            assert!(CONTENT_X + CONTENT_WIDTH < WINDOW_WIDTH);
            assert!(APPEARANCE_BOUNDS.y + APPEARANCE_BOUNDS.h < BEHAVIOR_BOUNDS.y);
            assert!(BEHAVIOR_BOUNDS.y + BEHAVIOR_BOUNDS.h < FOOTER_Y);
            assert!(SHORTCUTS_BOUNDS.y + SHORTCUTS_BOUNDS.h < FOOTER_Y);
            assert!(LIST_Y + LIST_HEIGHT < FOOTER_Y);
            assert!(LIST_BODY_Y + VISIBLE_ROWS as i32 * ROW_HEIGHT <= LIST_Y + LIST_HEIGHT);
            assert!(SWATCH_Y + SWATCH_SIZE < THEME_CONTROL_Y);
            assert!(
                THEME_CONTROL_Y + THEME_CONTROL_HEIGHT < APPEARANCE_BOUNDS.y + APPEARANCE_BOUNDS.h
            );
            assert!(PREVIEW_SCENE_BOUNDS.y + PREVIEW_SCENE_BOUNDS.h < 443);
            assert!(UNPIN_ALL_BOUNDS.y + UNPIN_ALL_BOUNDS.h < LIST_Y);
            assert!(ROW_ACTION_BOUNDS.x + ROW_ACTION_BOUNDS.w == LIST_COLUMN_RIGHT);
            assert!(ROW_STATUS_X + ROW_STATUS_WIDTH < ROW_ACTION_BOUNDS.x);
            assert!(ROW_TEXT_X + ROW_TEXT_WIDTH < ROW_SWATCH_X);
            assert!(SCROLLBAR_X + 4 < LIST_X + LIST_WIDTH);
            assert!(ROW_PREVIEW_Y + ROW_PREVIEW_HEIGHT < ROW_HEIGHT);
            assert!(HOTKEY_FIELD_BOUNDS.x >= RIGHT_INNER_LEFT);
            assert!(
                HOTKEY_FIELD_BOUNDS.x + HOTKEY_FIELD_BOUNDS.w
                    <= RIGHT_INNER_LEFT + RIGHT_WIDTH - 44
            );
            assert!(
                HOTKEY_FIELD_BOUNDS.y + HOTKEY_FIELD_BOUNDS.h
                    < SHORTCUTS_BOUNDS.y + SHORTCUTS_BOUNDS.h
            );
            assert!(QUICK_ACCESS_BUTTON_BOUNDS.y + QUICK_ACCESS_BUTTON_BOUNDS.h <= WINDOW_HEIGHT);
            assert!(QUICK_PANEL_BOUNDS.y >= PAGE_CARD_TOP);
            assert!(QUICK_PANEL_BOUNDS.y + QUICK_PANEL_HEIGHT <= FOOTER_Y - 8);
        }
    }

    #[test]
    fn quick_widgets_fit_the_footer_in_every_selection() {
        let masks = [
            0,
            settings::DEFAULT_QUICK_WIDGETS,
            settings::QUICK_WIDGET_MASK,
            QuickWidget::UnpinAll.bit() | QuickWidget::Windows.bit(),
        ];
        for mask in masks {
            let mut previous_right = QUICK_WIDGET_START_X;
            for widget in ALL_QUICK_WIDGETS {
                match quick_widget_bounds(mask, widget) {
                    Some(bounds) => {
                        assert!(bounds.x >= previous_right);
                        assert!(bounds.y == QUICK_WIDGET_Y);
                        assert!(bounds.h == QUICK_WIDGET_HEIGHT);
                        assert!(bounds.x + bounds.w < QUICK_ACCESS_BUTTON_BOUNDS.x);
                        previous_right = bounds.x + bounds.w;
                    }
                    None => assert_eq!(mask & widget.bit(), 0),
                }
            }
        }
        let mask = settings::QUICK_WIDGET_MASK;
        for widget in ALL_QUICK_WIDGETS {
            let bounds = quick_widget_bounds(mask, widget).unwrap();
            let (x, y) = bounds.center();
            assert_eq!(
                quick_footer_hit(x, y, mask, 1),
                Some(Hit::QuickWidget(widget))
            );
            if widget == QuickWidget::UnpinAll {
                assert_eq!(quick_footer_hit(x, y, mask, 0), None);
            }
        }
        let (x, y) = QUICK_ACCESS_BUTTON_BOUNDS.center();
        assert_eq!(
            quick_footer_hit(x, y, mask, 1),
            Some(Hit::QuickAccessButton)
        );
    }

    #[test]
    fn quick_panel_rows_stay_inside_the_panel_and_do_not_overlap() {
        let mut previous_bottom = QUICK_PANEL_BOUNDS.y + QUICK_PANEL_HEADER_HEIGHT;
        for index in 0..ALL_QUICK_WIDGETS.len() {
            let row = quick_panel_row_bounds(index);
            assert!(row.x >= QUICK_PANEL_BOUNDS.x);
            assert!(row.x + row.w <= QUICK_PANEL_BOUNDS.x + QUICK_PANEL_WIDTH);
            assert!(row.y >= previous_bottom);
            assert!(row.y + row.h <= QUICK_PANEL_BOUNDS.y + QUICK_PANEL_HEIGHT);
            previous_bottom = row.y + row.h;
        }
    }

    #[test]
    fn both_themes_keep_main_text_and_controls_readable() {
        for colors in [DARK, LIGHT] {
            assert!(contrast(colors.text, colors.bg) >= 7.0);
            assert!(contrast(colors.text_secondary, colors.bg) >= 4.5);
            assert!(contrast(colors.text_muted, colors.bg) >= 4.5);
            assert!(contrast(colors.section, colors.bg) >= 4.5);
            assert!(contrast(colors.accent, colors.bg) >= 4.5);
            assert!(contrast(colors.accent, colors.accent_tint) >= 4.5);
            assert!(contrast(colors.accent_text, colors.accent) >= 4.5);
            assert!(contrast(colors.accent_text, colors.accent_hover) >= 4.5);
            assert!(contrast(colors.danger, colors.danger_tint) >= 4.5);
            assert!(contrast(colors.danger, colors.danger_hover) >= 4.5);
        }
    }

    #[test]
    fn theme_palettes_are_distinct() {
        assert_ne!(DARK.bg, LIGHT.bg);
        for colors in [DARK, LIGHT] {
            for color in [colors.bg, colors.control, colors.row_hover] {
                assert_eq!(color >> 24, 0xFF);
            }
        }
    }

    #[test]
    fn system_accent_makes_a_subtle_washed_gradient() {
        let sample = settings::Rgb::new(0x7A, 0x4D, 0xD2);
        assert_eq!(wash_color(DARK.bg, sample, 0), DARK.bg);
        assert_eq!(wash_color(DARK.bg, sample, 100), rgb_argb(sample));
        for accent in [
            settings::Rgb::new(0x00, 0x00, 0x00),
            settings::Rgb::new(0xFF, 0xFF, 0xFF),
            sample,
        ] {
            for theme in [Theme::Dark, Theme::Light] {
                let base = if effective_light(theme) { LIGHT } else { DARK };
                let colors = palette_for_accent(theme, accent);
                assert_ne!(base.bg, colors.bg_tint);
                assert_eq!(colors.bg_tint >> 24, 0xFF);
                for shift in [0, 8, 16] {
                    let before = ((base.bg >> shift) & 0xFF) as i32;
                    let after = ((colors.bg_tint >> shift) & 0xFF) as i32;
                    assert!((before - after).abs() <= 24);
                }
                for background in [colors.bg, colors.bg_tint] {
                    for (role, minimum) in [
                        (colors.text, 7.0),
                        (colors.text_secondary, 4.5),
                        (colors.text_muted, 4.5),
                        (colors.section, 4.5),
                        (colors.accent, 4.5),
                    ] {
                        assert!(contrast(role, background) >= minimum);
                    }
                }
                assert!(contrast(colors.accent_text, colors.accent) >= 4.5);
                assert!(contrast(colors.accent_text, colors.accent_hover) >= 4.5);
            }
        }
    }
}
