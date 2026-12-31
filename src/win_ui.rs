//! 100% pure Rust Windows 11 Fluent 2 & Airy Glass native UI:
//! 1. Compact System Tray Flyout (`DWMSBT_TRANSIENTWINDOW` Desktop Acrylic + `Shell_NotifyIconGetRect`)
//! 2. Full Resizable Main Window (`WS_OVERLAPPEDWINDOW` + `DWMSBT_MAINWINDOW` Mica: List-Details `Displays` & `Settings`)
//! 3. Click-Through Auto-Sizing OSD HUD (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`)
//!
//! Strictly implements `/Users/whyso/.config/design-system/windows-fluent2.md`:
//! - Official WinRT `UISettings` (`GetColorValue`, `AdvancedEffectsEnabled`, `AnimationsEnabled`, `TextScaleFactor`)
//! - Automated WCAG 2.2 contrast palette (`src/theme.rs`), High Contrast, Power Saver & `DynamicScrollbars`
//! - Exact Fluent 2 motion durations (`83 / 167 / 250 / 200 / 120 ms`), interruptible `PopupState` & 0% idle wait
//! - Full keyboard navigation (`Tab`, `Arrows`, `Enter/Space`, `Esc`, `F5`, `Ctrl+,`, `Alt+F4`, `Win+Z`) & UI Automation (`src/win_uia.rs`).

#![cfg(target_os = "windows")]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::UI::Color as WinUiColor;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{
    COLORREF, CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HWND, LPARAM,
    LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1CreateFactory, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_RANGE,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
    IDWriteTypography,
};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_MAINWINDOW, DWMSBT_NONE,
    DWMSBT_TRANSIENTWINDOW, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_BITFIELDS, BITMAPINFO, BITMAPV5HEADER, BLACKNESS, BeginPaint, COLOR_BTNFACE, COLOR_BTNTEXT,
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateBitmap,
    CreateDIBSection, DIB_RGB_COLORS, DeleteObject, EndPaint, EnumDisplayMonitors, GetDC,
    GetMonitorInfoW, GetSysColor, HDC, HMONITOR, InvalidateRect, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow, PAINTSTRUCT, PatBlt, ReleaseDC, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, RegisterPowerSettingNotification, SYSTEM_POWER_STATUS,
    UnregisterPowerSettingNotification,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemServices::GUID_POWER_SAVING_STATUS;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW, UiaRootObjectId};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, MOD_ALT, MOD_CONTROL, RegisterHotKey, ReleaseCapture,
    SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VK_APPS,
    VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_F5, VK_F10, VK_HOME, VK_LEFT, VK_NEXT,
    VK_OEM_COMMA, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
    Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_HREDRAW, CS_VREDRAW, CopyIcon, CreateIconIndirect, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect,
    HICON, HWND_TOPMOST, ICONINFO, IDC_ARROW, IDI_APPLICATION, IsIconic, IsWindow, IsWindowVisible,
    IsZoomed, KillTimer, LWA_ALPHA, LoadCursorW, LoadIconW, MF_CHECKED, MF_SEPARATOR, MF_STRING,
    MINMAXINFO, MSG, PM_REMOVE, PeekMessageW, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SM_CXSMICON, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SW_HIDE,
    SW_RESTORE, SW_SHOW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WA_INACTIVE, WHEEL_DELTA, WM_ACTIVATE,
    WM_APP, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND,
    WM_EXITSIZEMOVE, WM_GETMINMAXINFO, WM_GETOBJECT, WM_HOTKEY, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_PAINT,
    WM_POWERBROADCAST, WM_QUIT, WM_RBUTTONUP, WM_SETFOCUS, WM_SETTINGCHANGE, WM_SIZE,
    WM_SYSCOLORCHANGE, WM_THEMECHANGED, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_OVERLAPPEDWINDOW,
    WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows_core::{BOOL, GUID, PCWSTR, PWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::anim::{
    ContactGlow, DURATION_FLYOUT_IN, DURATION_FLYOUT_OUT, DURATION_OSD_IN, DURATION_OSD_OUT,
    Smooth, Spring,
};
use crate::config::{AppConfig, MotionStyle, PresetKind, ThemeMode, WallpaperFit};
use crate::engine::{DisplaySnapshot, EngineSnapshot, LumaEngine, OsdKind, OsdMessage};
use crate::i18n::{is_russian, tr};
use crate::layout::{
    ButtonGrid, MainLayout, OsdLayout, RectI, SlideEdge, TypeScale, dip_to_px, place_tray_flyout,
    restore_window_bounds, truncate_middle_path,
};
use crate::theme::{AccentShades, Color, HighContrastColors, ThemeInputs, ThemePalette};
use crate::ui_state::{
    FrameClock, PopupState, UiCell, is_precision_wheel, next_focus, popup_slide_px,
    refresh_choices, scrollbar_thumb,
};
use crate::win_display::{
    WinDisplayBackend, get_monitor_under_cursor, open_config_folder, to_wide_null,
    wide_slice_to_string,
};
use crate::win_surface::{Layer, Surface};
use crate::win_uia::{UiaCommand, UiaNode, UiaRole, UiaTree, WM_UIA_CMD};

const WM_TRAYICON: u32 = WM_APP + 1;
const WM_UI_SETTINGS: u32 = WM_APP + 2;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

const TIMER_AUTOPAUSE: usize = 1;
const TIMER_OSD_HIDE: usize = 2;
const TIMER_TOAST_HIDE: usize = 3;
const TIMER_DISPLAY: usize = 4;
const TIMER_SETTINGS: usize = 5;
const TIMER_SCROLL_FLYOUT: usize = 6;
const TIMER_SCROLL_MAIN: usize = 7;

const HK_BRIGHT_UP: i32 = 101;
const HK_BRIGHT_DN: i32 = 102;
const HK_PRESET_DAY: i32 = 103;
const HK_PRESET_EVE: i32 = 104;
const HK_PRESET_GAME: i32 = 105;
const HK_TOGGLE_UI: i32 = 106;

const MENU_SHOW_FLYOUT: usize = 2001;
const MENU_OPEN_MAIN: usize = 2002;
const MENU_OPEN_SETTINGS: usize = 2003;
const MENU_DAY: usize = 2004;
const MENU_EVENING: usize = 2005;
const MENU_GAMING: usize = 2006;
const MENU_THEME_SYS: usize = 2007;
const MENU_THEME_LIGHT: usize = 2008;
const MENU_THEME_DARK: usize = 2009;
const MENU_MOTION_FLUID: usize = 2010;
const MENU_MOTION_CALM: usize = 2011;
const MENU_MOTION_OFF: usize = 2012;
const MENU_AUTOSTART: usize = 2013;
const MENU_QUIT: usize = 2014;

// Segoe Fluent Icons codepoints (fallback-safe with Segoe MDL2 Assets on Windows 10)
const ICON_SUN: &str = "\u{E706}";
const ICON_MOON: &str = "\u{E708}";
const ICON_GAME: &str = "\u{E7FC}";
const ICON_MONITOR: &str = "\u{E7F4}";
const ICON_REFRESH: &str = "\u{E72C}";
const ICON_SETTINGS: &str = "\u{E713}";
const ICON_BACK: &str = "\u{E72B}";
const ICON_CHEVRON_DOWN: &str = "\u{E70D}";
const ICON_CHEVRON_UP: &str = "\u{E70E}";
const ICON_CHEVRON_RIGHT: &str = "\u{E76C}";
const ICON_CHECK: &str = "\u{E73E}";
const ICON_WARNING: &str = "\u{E7BA}";
const ICON_VOLUME: &str = "\u{E767}";
const ICON_VIDEO: &str = "\u{E714}";
const ICON_FOLDER: &str = "\u{E8B7}";
const ICON_POWER: &str = "\u{E7E8}";
const ICON_DISMISS: &str = "\u{E711}";

const fn rect_f(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

const fn pt_f(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn colorref_to_color(c: u32) -> Color {
    Color::from_rgb_u8(
        (c & 0xFF) as u8,
        ((c >> 8) & 0xFF) as u8,
        ((c >> 16) & 0xFF) as u8,
    )
}

fn read_reg_dword(subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut key = HKEY::default();
    if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey, None, KEY_QUERY_VALUE, &mut key) }
        != ERROR_SUCCESS
    {
        return None;
    }
    let mut kind = REG_VALUE_TYPE(0);
    let mut val = 0u32;
    let mut sz = size_of::<u32>() as u32;
    let rc = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            Some(&mut kind),
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut sz),
        )
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    if rc == ERROR_SUCCESS && kind == REG_DWORD && sz == size_of::<u32>() as u32 {
        Some(val)
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct SystemEnv {
    apps_light: bool,
    taskbar_light: bool,
    sys_transparency: bool,
    sys_animations: bool,
    text_scale: f32,
    high_contrast: Option<HighContrastColors>,
    power_saver: bool,
    always_show_scrollbars: bool,
    shell_accent_prevalence: bool,
    border_accent_prevalence: bool,
    accents: Option<AccentShades>,
}

// WinRT can notify from a background thread. Only post a wakeup here; the
// existing settings timer coalesces these with WM_SETTINGCHANGE on the STA.
fn settings_handler<T: windows_core::RuntimeType + 'static>(
    hwnd: HWND,
) -> TypedEventHandler<UISettings, T> {
    let target = hwnd.0 as usize;
    TypedEventHandler::new(move |_, _| unsafe {
        PostMessageW(
            Some(HWND(target as *mut _)),
            WM_UI_SETTINGS,
            WPARAM(0),
            LPARAM(0),
        )
    })
}

fn subscribe_settings(hwnd: HWND) -> Option<impl FnOnce()> {
    let ui = UISettings::new().ok()?;
    let colors = ui.ColorValuesChanged(&settings_handler(hwnd)).ok();
    let effects = ui
        .AdvancedEffectsEnabledChanged(&settings_handler(hwnd))
        .ok();
    let motion = ui.AnimationsEnabledChanged(&settings_handler(hwnd)).ok();
    let scale = ui.TextScaleFactorChanged(&settings_handler(hwnd)).ok();
    let scroll = ui.AutoHideScrollBarsChanged(&settings_handler(hwnd)).ok();
    Some(move || {
        if let Some(t) = colors {
            let _ = ui.RemoveColorValuesChanged(t);
        }
        if let Some(t) = effects {
            let _ = ui.RemoveAdvancedEffectsEnabledChanged(t);
        }
        if let Some(t) = motion {
            let _ = ui.RemoveAnimationsEnabledChanged(t);
        }
        if let Some(t) = scale {
            let _ = ui.RemoveTextScaleFactorChanged(t);
        }
        if let Some(t) = scroll {
            let _ = ui.RemoveAutoHideScrollBarsChanged(t);
        }
    })
}

fn query_system_env() -> SystemEnv {
    let apps_light = read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(true);

    let taskbar_light = read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(false);

    let reg_transparency = read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("EnableTransparency"),
    )
    .map(|v| v != 0)
    .unwrap_or(true);

    let shell_accent_prevalence = read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("ColorPrevalence"),
    )
    .map(|v| v != 0)
    .unwrap_or(false);

    let border_accent_prevalence = read_reg_dword(
        w!("Software\\Microsoft\\Windows\\DWM"),
        w!("ColorPrevalence"),
    )
    .map(|v| v != 0)
    .unwrap_or(false);

    let mut always_show_scrollbars =
        read_reg_dword(w!("Control Panel\\Accessibility"), w!("DynamicScrollbars"))
            .map(|v| v == 0)
            .unwrap_or(false);

    let mut spi_anim = BOOL(1);
    let spi_animations = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut spi_anim as *mut BOOL as *mut c_void),
            Default::default(),
        )
    }
    .is_err()
        || spi_anim.as_bool();

    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    let high_contrast = if unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut HIGHCONTRASTW as *mut c_void),
            Default::default(),
        )
    }
    .is_ok()
        && (hc.dwFlags & HCF_HIGHCONTRASTON) != Default::default()
    {
        Some(HighContrastColors {
            window: colorref_to_color(unsafe { GetSysColor(COLOR_WINDOW) }),
            window_text: colorref_to_color(unsafe { GetSysColor(COLOR_WINDOWTEXT) }),
            btn_face: colorref_to_color(unsafe { GetSysColor(COLOR_BTNFACE) }),
            btn_text: colorref_to_color(unsafe { GetSysColor(COLOR_BTNTEXT) }),
            highlight: colorref_to_color(unsafe { GetSysColor(COLOR_HIGHLIGHT) }),
            highlight_text: colorref_to_color(unsafe { GetSysColor(COLOR_HIGHLIGHTTEXT) }),
        })
    } else {
        None
    };

    let mut pwr = SYSTEM_POWER_STATUS::default();
    let power_saver =
        unsafe { GetSystemPowerStatus(&mut pwr) }.is_ok() && pwr.SystemStatusFlag != 0;

    let mut ui_transparency = true;
    let mut ui_animations = true;
    let mut text_scale = read_reg_dword(
        w!("Software\\Microsoft\\Accessibility"),
        w!("TextScaleFactor"),
    )
    .unwrap_or(100)
    .clamp(100, 225) as f32
        / 100.0;
    let mut accents = None;

    if let Ok(ui) = UISettings::new() {
        if let Ok(auto_hide) = ui.AutoHideScrollBars() {
            always_show_scrollbars |= !auto_hide;
        }
        if let Ok(v) = ui.AdvancedEffectsEnabled() {
            ui_transparency = v;
        }
        if let Ok(v) = ui.AnimationsEnabled() {
            ui_animations = v;
        }
        if let Ok(v) = ui.TextScaleFactor()
            && v.is_finite()
        {
            text_scale = (v as f32).clamp(1.0, 2.25);
        }
        let conv = |c: WinUiColor| Color::from_rgb_u8(c.R, c.G, c.B);
        if let Ok(base) = ui.GetColorValue(UIColorType::Accent) {
            let fallback = AccentShades::derive_from_base(conv(base));
            let shade = |kind, default| ui.GetColorValue(kind).map(conv).unwrap_or(default);
            accents = Some(AccentShades {
                base: fallback.base,
                light1: shade(UIColorType::AccentLight1, fallback.light1),
                light2: shade(UIColorType::AccentLight2, fallback.light2),
                light3: shade(UIColorType::AccentLight3, fallback.light3),
                dark1: shade(UIColorType::AccentDark1, fallback.dark1),
                dark2: shade(UIColorType::AccentDark2, fallback.dark2),
            });
        }
    }

    if accents.is_none()
        && let Some(abgr) =
            read_reg_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))
    {
        accents = Some(AccentShades::derive_from_base(colorref_to_color(abgr)));
    }

    SystemEnv {
        apps_light,
        taskbar_light,
        sys_transparency: reg_transparency && ui_transparency,
        sys_animations: spi_animations && ui_animations,
        text_scale,
        high_contrast,
        power_saver,
        always_show_scrollbars,
        shell_accent_prevalence,
        border_accent_prevalence,
        accents,
    }
}

fn build_palette(
    env: &SystemEnv,
    theme: ThemeMode,
    app_transparency: bool,
    allow_glass: bool,
) -> ThemePalette {
    let dark = match theme {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => !env.apps_light,
    };
    let transparent =
        allow_glass && app_transparency && env.sys_transparency && env.high_contrast.is_none();
    ThemePalette::build(ThemeInputs {
        dark,
        transparent,
        high_contrast: env.high_contrast,
        accents: env.accents,
        shell_accent_prevalence: env.shell_accent_prevalence,
        border_accent_prevalence: env.border_accent_prevalence,
    })
}

fn apply_dwm_backdrop(
    hwnd: HWND,
    pal: &ThemePalette,
    backdrop_kind: DWM_SYSTEMBACKDROP_TYPE,
) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let dark_mode = BOOL::from(pal.dark);
    let backdrop = if pal.transparent {
        backdrop_kind
    } else {
        DWMSBT_NONE
    };
    let border_col: u32 = pal.dwm_border.unwrap_or(DWMWA_COLOR_DEFAULT);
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
            &dark_mode as *const _ as *const c_void,
            size_of::<BOOL>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_col as *const _ as *const c_void,
            size_of::<u32>() as u32,
        );
        let res = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const c_void,
            size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
        );
        let margins = if pal.transparent && res.is_ok() {
            MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            }
        } else {
            MARGINS::default()
        };
        DwmExtendFrameIntoClientArea(hwnd, &margins).is_ok() && res.is_ok()
    }
}

fn add_tray_icon(nid: &mut NOTIFYICONDATAW) -> bool {
    if !unsafe { Shell_NotifyIconW(NIM_ADD, nid) }.as_bool() {
        return false;
    }
    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_SETVERSION, nid);
    }
    true
}

fn get_tray_icon_rect(hwnd: HWND) -> Option<RectI> {
    let id = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: 1,
        guidItem: GUID::zeroed(),
    };
    if let Ok(rc) = unsafe { Shell_NotifyIconGetRect(&id) }
        && rc.right > rc.left
        && rc.bottom > rc.top
    {
        Some(RectI::new(rc.left, rc.top, rc.right, rc.bottom))
    } else {
        None
    }
}

fn enumerate_work_areas() -> Vec<RectI> {
    unsafe extern "system" fn cb(hmon: HMONITOR, _hdc: HDC, _rc: *mut RECT, data: LPARAM) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<RectI>) };
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
            list.push(RectI::new(
                mi.rcWork.left,
                mi.rcWork.top,
                mi.rcWork.right,
                mi.rcWork.bottom,
            ));
        }
        BOOL(1)
    }
    let mut areas = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(cb), LPARAM(&mut areas as *mut _ as isize));
    }
    areas
}

fn create_tray_icon(env: &SystemEnv) -> HICON {
    let sz = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let bi = BITMAPV5HEADER {
        bV5Size: size_of::<BITMAPV5HEADER>() as u32,
        bV5Width: sz,
        bV5Height: -sz,
        bV5Planes: 1,
        bV5BitCount: 32,
        bV5Compression: BI_BITFIELDS,
        bV5RedMask: 0x00FF_0000,
        bV5GreenMask: 0x0000_FF00,
        bV5BlueMask: 0x0000_00FF,
        bV5AlphaMask: 0xFF00_0000,
        ..Default::default()
    };

    let mut bits: *mut c_void = std::ptr::null_mut();
    let hdc = unsafe { GetDC(None) };
    let color_bmp = unsafe {
        CreateDIBSection(
            Some(hdc),
            &bi as *const BITMAPV5HEADER as *const BITMAPINFO,
            DIB_RGB_COLORS,
            &mut bits,
            None,
            0,
        )
    };
    unsafe {
        let _ = ReleaseDC(None, hdc);
    }

    let Ok(color_bmp) = color_bmp else {
        return unsafe {
            LoadIconW(None, IDI_APPLICATION)
                .and_then(|h| CopyIcon(h))
                .unwrap_or_default()
        };
    };
    if bits.is_null() {
        unsafe {
            let _ = DeleteObject(color_bmp.into());
        }
        return unsafe {
            LoadIconW(None, IDI_APPLICATION)
                .and_then(|h| CopyIcon(h))
                .unwrap_or_default()
        };
    }

    let (cr, cg, cb) = if let Some(hc) = env.high_contrast {
        (
            (hc.window_text.r * 255.0).round() as u8,
            (hc.window_text.g * 255.0).round() as u8,
            (hc.window_text.b * 255.0).round() as u8,
        )
    } else if env.taskbar_light {
        (25u8, 25u8, 31u8)
    } else {
        (247u8, 247u8, 250u8)
    };

    let px = unsafe { std::slice::from_raw_parts_mut(bits as *mut u32, (sz * sz) as usize) };
    let fsz = sz as f32;
    let step = 2.0 / fsz;
    for y in 0..sz {
        for x in 0..sz {
            let u = ((x as f32 + 0.5) / fsz) * 2.0 - 1.0;
            let v = ((y as f32 + 0.5) / fsz) * 2.0 - 1.0;
            let dist = u.hypot(v);
            let d_ring = (dist - 0.72).abs() - 0.13;
            let a_ring = 1.0 - ((d_ring + step * 0.6) / (step * 1.2)).clamp(0.0, 1.0);
            let d_core = dist - 0.34;
            let a_core = 1.0 - ((d_core + step * 0.6) / (step * 1.2)).clamp(0.0, 1.0);
            let a = (a_ring * 0.90).max(a_core).clamp(0.0, 1.0);
            let aa = (a * 255.0).round() as u8;
            let pr = ((cr as u16 * aa as u16 + 127) / 255) as u8;
            let pg = ((cg as u16 * aa as u16 + 127) / 255) as u8;
            let pb = ((cb as u16 * aa as u16 + 127) / 255) as u8;
            px[(y * sz + x) as usize] =
                ((aa as u32) << 24) | ((pr as u32) << 16) | ((pg as u32) << 8) | (pb as u32);
        }
    }

    let mask_bmp = unsafe { CreateBitmap(sz, sz, 1, 1, None) };
    let ii = ICONINFO {
        fIcon: BOOL(1),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask_bmp,
        hbmColor: color_bmp,
    };
    let hicon = unsafe { CreateIconIndirect(&ii) };
    unsafe {
        let _ = DeleteObject(color_bmp.into());
        let _ = DeleteObject(mask_bmp.into());
    }
    hicon.unwrap_or_else(|_| unsafe {
        LoadIconW(None, IDI_APPLICATION)
            .and_then(|h| CopyIcon(h))
            .unwrap_or_default()
    })
}

fn monitor_dpi(hmon: HMONITOR, hwnd: HWND, pt: POINT) -> u32 {
    unsafe {
        if MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) != hmon
            && let Ok(probe) = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                None,
                WS_POPUP,
                pt.x,
                pt.y,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        {
            let dpi = GetDpiForWindow(probe);
            let _ = DestroyWindow(probe);
            if dpi != 0 {
                return dpi;
            }
        }
        GetDpiForWindow(hwnd).max(96)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SurfaceId {
    Flyout,
    Main,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MainPage {
    Displays,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlKind {
    Button,
    Toggle,
    Slider,
    ListItem,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionId {
    // Shared / Display control
    RefreshDisplays,
    SelectDisplay,
    ToggleFlyoutPicker,
    OpenMainDisplays,
    OpenMainSettings,
    BackToDisplays,
    BackToNarrowList,
    SliderBrightness,
    StepBrightness,
    ToggleSyncBrightness,
    ApplyPreset,
    ToggleHdr,
    SetRefreshRate,
    SetRotation,
    MakePrimary,
    ToggleDimOnLock,
    SliderDdcContrast,
    SliderDdcVolume,
    SetDdcInput,
    RequestStandby,
    ConfirmStandby,
    CancelStandby,
    SliderLutContrast,
    SliderLutGain,
    SliderLutGamma,
    SliderLutWarmth,
    ResetLut,
    SliderRgbR,
    SliderRgbG,
    SliderRgbB,
    ResetRgb,
    ChooseWallpaper,
    ClearWallpaper,
    SetWallpaperFit,
    SetWallpaperSpeed,
    ToggleWallpaperMute,
    SliderWallpaperVol,
    // Settings
    SetTheme,
    ToggleTransparency,
    SetMotionStyle,
    TogglePauseFs,
    TogglePauseBat,
    TogglePauseLock,
    ToggleOsd,
    ToggleAutostart,
    OpenConfig,
    DismissToast,
    QuitApp,
}

fn uia_factor(action: ActionId) -> f64 {
    if matches!(
        action,
        ActionId::SliderBrightness | ActionId::SliderWallpaperVol
    ) {
        100.
    } else {
        1.
    }
}

#[inline]
fn control_key(action: ActionId, param: i32) -> u64 {
    ((action as u64) << 32) | (param as u32 as u64)
}

#[derive(Clone)]
struct HitRegion {
    rect: D2D_RECT_F,
    full: D2D_RECT_F,
    kind: ControlKind,
    action: ActionId,
    param: i32,
    enabled: bool,
    checked: bool,
    min_v: f32,
    max_v: f32,
    cur_v: f32,
    display_id: Option<String>,
    scroll_pane: u8, // 0 = fixed, 1 = primary scroll, 2 = secondary scroll (main list)
    name: String,
    help_text: String,
}

#[derive(Default)]
struct TextFormats {
    scale_key: u32,
    // Keep repeated measurements out of hover/scroll animation frames. Values contain no COM handles.
    measurements: RefCell<
        HashMap<(usize, u32, String), windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS>,
    >,
    title: Option<IDWriteTextFormat>,
    title_right: Option<IDWriteTextFormat>,
    subtitle: Option<IDWriteTextFormat>,
    subtitle_wrap: Option<IDWriteTextFormat>,
    body_large: Option<IDWriteTextFormat>,
    body_strong: Option<IDWriteTextFormat>,
    body: Option<IDWriteTextFormat>,
    body_wrap: Option<IDWriteTextFormat>,
    caption: Option<IDWriteTextFormat>,
    caption_wrap: Option<IDWriteTextFormat>,
    caption_strong: Option<IDWriteTextFormat>,
    center_body: Option<IDWriteTextFormat>,
    center_caption: Option<IDWriteTextFormat>,
    right_body: Option<IDWriteTextFormat>,
    icon_16: Option<IDWriteTextFormat>,
    icon_20: Option<IDWriteTextFormat>,
    tabular: Option<IDWriteTypography>,
}

/// Interactive state shared by one custom-drawn surface (Tray Flyout or Main Window).
struct PaneState {
    hits: Vec<HitRegion>,
    clip_pane: u8,
    clip_rect: D2D_RECT_F,
    hover_index: Option<usize>,
    focus_index: Option<usize>,
    pending_click: Option<HitRegion>,
    pressed_key: Option<u64>,
    mouse_x: f32,
    mouse_y: f32,
    mouse_inside: bool,
    tracking_mouse: bool,
    dragging_slider: bool,
    dragging_display_id: Option<String>,
    active_slider: Option<HitRegion>,
    scroll_y: f32,
    scroll_target: f32,
    content_height: f32,
    max_scroll: f32,
    scroll_recent: bool,
    scrollbar_alpha: Smooth,
    scrollbar_width: Smooth,
    hover_anim: HashMap<u64, Smooth>,
    press_anim: HashMap<u64, Smooth>,
    toggle_anim: HashMap<u64, Spring>,
    slider_anim: HashMap<u64, Smooth>,
    glows: Vec<ContactGlow>,
}

impl PaneState {
    fn new() -> Self {
        Self {
            hits: Vec::new(),
            clip_pane: 0,
            clip_rect: D2D_RECT_F::default(),
            hover_index: None,
            focus_index: None,
            pending_click: None,
            pressed_key: None,
            mouse_x: -1000.0,
            mouse_y: -1000.0,
            mouse_inside: false,
            tracking_mouse: false,
            dragging_slider: false,
            dragging_display_id: None,
            active_slider: None,
            scroll_y: 0.0,
            scroll_target: 0.0,
            content_height: 0.0,
            max_scroll: 0.0,
            scroll_recent: false,
            scrollbar_alpha: Smooth::new(0.0, 14.0, 0.005),
            scrollbar_width: Smooth::new(3.0, 18.0, 0.02),
            hover_anim: HashMap::new(),
            press_anim: HashMap::new(),
            toggle_anim: HashMap::new(),
            slider_anim: HashMap::new(),
            glows: Vec::new(),
        }
    }

    fn is_animating(&self, always_show_sb: bool) -> bool {
        if self.scroll_y != self.scroll_target
            || (!always_show_sb && self.scrollbar_alpha.is_active())
            || self.scrollbar_width.is_active()
            || !self.glows.is_empty()
        {
            return true;
        }
        self.hover_anim.values().any(Smooth::is_active)
            || self.press_anim.values().any(Smooth::is_active)
            || self.toggle_anim.values().any(Spring::is_active)
            || self.slider_anim.values().any(Smooth::is_active)
    }

    fn snap_all(&mut self) {
        self.scroll_y = self.scroll_target.clamp(0.0, self.max_scroll);
        self.glows.clear();
        self.hover_anim.clear();
        self.press_anim.clear();
        self.toggle_anim.clear();
        self.slider_anim.clear();
    }

    fn clear_pointer(&mut self) {
        self.hover_index = None;
        self.pending_click = None;
        self.pressed_key = None;
        self.mouse_inside = false;
        self.tracking_mouse = false;
        self.dragging_slider = false;
        self.dragging_display_id = None;
        self.active_slider = None;
        self.glows.clear();
    }

    fn near_scrollbar(&self, view_w: f32) -> bool {
        self.mouse_inside && self.mouse_x >= view_w - 18.0 && self.max_scroll > 1.0
    }

    // Set targets during painting. A precise wheel event or hide timer can
    // arrive while the animation loop is asleep, or with all motion disabled.
    fn sync_scrollbar(&mut self, view_w: f32, always_show: bool, motion: MotionStyle) {
        let near = self.near_scrollbar(view_w);
        let visible = self.max_scroll > 1.0 && (always_show || self.scroll_recent || near);
        self.scrollbar_alpha
            .set_target(if visible { 1.0 } else { 0.0 });
        self.scrollbar_width
            .set_target(if near || always_show { 6.0 } else { 3.0 });
        if always_show || motion == MotionStyle::Off || self.max_scroll <= 1.0 {
            self.scrollbar_alpha.snap(self.scrollbar_alpha.target);
            self.scrollbar_width.snap(self.scrollbar_width.target);
        }
    }

    fn step(&mut self, dt: f32, motion: MotionStyle, always_show_sb: bool) -> bool {
        let mut dirty = self.is_animating(always_show_sb);

        self.scroll_target = self.scroll_target.clamp(0.0, self.max_scroll);
        if self.scroll_y != self.scroll_target {
            if motion == MotionStyle::Off {
                self.scroll_y = self.scroll_target;
            } else {
                let a = 1.0 - (-20.0 * dt.clamp(0.0, 0.05)).exp();
                self.scroll_y += (self.scroll_target - self.scroll_y) * a;
                if (self.scroll_y - self.scroll_target).abs() <= 0.25 {
                    self.scroll_y = self.scroll_target;
                }
            }
            dirty = true;
        }

        dirty |= self.scrollbar_alpha.step(dt, motion);
        dirty |= self.scrollbar_width.step(dt, motion);

        let hovered_key = self
            .hover_index
            .and_then(|i| self.hits.get(i))
            .map(|h| control_key(h.action, h.param));
        for (&k, s) in &mut self.hover_anim {
            s.set_target(if hovered_key == Some(k) { 1.0 } else { 0.0 });
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        for (&k, s) in &mut self.press_anim {
            s.set_target(if self.pressed_key == Some(k) {
                1.0
            } else {
                0.0
            });
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        for s in self.toggle_anim.values_mut() {
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        for s in self.slider_anim.values_mut() {
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        if !self.glows.is_empty() {
            self.glows.retain_mut(|g| g.step(dt, motion));
            dirty = true;
        }
        dirty
    }
}

#[derive(Default)]
struct WindowAnimUpdate {
    generation: u64,
    x: i32,
    y: i32,
    alpha: u8,
    hide: bool,
}

#[derive(Default)]
struct FrameUpdates {
    flyout: Option<WindowAnimUpdate>,
    osd: Option<WindowAnimUpdate>,
    repaint_flyout: bool,
    repaint_main: bool,
    repaint_osd: bool,
}

struct AppState {
    engine: LumaEngine<WinDisplayBackend>,
    snap: EngineSnapshot,
    env: SystemEnv,
    pal: ThemePalette,
    pal_from: ThemePalette,
    pal_target: ThemePalette,
    pal_blend: Smooth,
    solid_pal: ThemePalette,

    flyout_hwnd: HWND,
    main_hwnd: HWND,
    osd_hwnd: HWND,
    prev_foreground: HWND,
    tray_icon: HICON,
    nid: NOTIFYICONDATAW,
    tray_added: bool,

    d2d_factory: Option<ID2D1Factory>,
    dwrite_factory: Option<IDWriteFactory>,
    flyout_rt: Option<Rc<Surface>>,
    main_rt: Option<Rc<Surface>>,
    osd_rt: Option<Rc<Surface>>,
    flyout_comp_failed: bool,
    main_comp_failed: bool,
    palette_key: Option<(ThemeMode, bool, bool, bool)>,
    polling: bool,
    flyout_backdrop_ok: bool,
    main_backdrop_ok: bool,
    tf: TextFormats,

    flyout_uia: Rc<RefCell<UiaTree>>,
    main_uia: Rc<RefCell<UiaTree>>,

    // Navigation & selection state (shared seamlessly across Tray Flyout & Main Window!)
    selected_display: usize,
    flyout_picker_open: bool,
    main_visible: bool,
    main_page: MainPage,
    other_page_scroll: f32,
    focus_after_navigation: Option<ActionId>,
    display_change_pending: bool,
    interrupted_drag: Option<String>,
    narrow_show_details: bool,
    standby_confirm_display: Option<String>,
    modal_dialog_open: bool,

    // Geometry & DPI
    flyout_dpi: u32,
    flyout_w_dip: f32,
    flyout_h_dip: f32,
    flyout_anchor_x: i32,
    flyout_anchor_y: i32,
    flyout_last_anchor: Option<POINT>,
    flyout_restore_focus: bool,
    flyout_pop: PopupState,

    main_dpi: u32,
    main_w_dip: f32,
    main_h_dip: f32,
    main_list_scroll: f32,
    main_list_max_scroll: f32,
    main_list_rect: D2D_RECT_F,
    main_list_marker: Spring,

    osd_dpi: u32,
    osd_w_dip: f32,
    osd_h_dip: f32,
    osd_anchor_x: i32,
    osd_anchor_y: i32,
    osd_pop: PopupState,
    osd: Option<OsdMessage>,
    osd_hide_at: Option<Instant>,
    osd_progress_anim: Smooth,

    // Interactive pane states
    flyout_pane: PaneState,
    main_pane: PaneState,

    // Inline feedback (errors / actionable notifications)
    toast_visible: bool,
    toast_is_warning: bool,
    toast_text: String,
    toast_deadline: Option<Instant>,
}

thread_local! {
    static TASKBAR_CREATED: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    static APP: UiCell<AppState> = const { UiCell::new() };
}

fn with_app<R>(f: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    APP.with(|app| app.update(f))
}

fn when_free(job: impl FnOnce() + 'static) {
    APP.with(|app| app.when_free(job));
}

fn choose_wallpaper(owner: HWND, target_id: String) {
    let mut file_buf = vec![0u16; 32768];
    let filter: Vec<u16> =
        "Video Files (*.mp4;*.mov;*.m4v;*.wmv;*.mkv)\0*.mp4;*.mov;*.m4v;*.wmv;*.mkv\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };

    let picked = unsafe { GetOpenFileNameW(&mut ofn) }.as_bool();
    let failed = !picked && unsafe { CommDlgExtendedError() }.0 != 0;
    with_app(|app| {
        app.modal_dialog_open = false;
        app.main_pane.pressed_key = None;
        app.flyout_pane.pressed_key = None;
        if picked {
            let chosen = wide_slice_to_string(&file_buf);
            if app.display_change_pending
                || !app.snap.displays.iter().any(|d| d.physical.id == target_id)
            {
                app.show_toast(
                    tr(
                        "Монитор отключён — выбор видео отменён",
                        "Display disconnected — video selection cancelled",
                    ),
                    true,
                );
            } else if !chosen.is_empty() {
                app.engine.set_wallpaper(&target_id, Some(chosen));
            }
        } else if failed {
            app.show_toast(
                tr(
                    "Не удалось открыть диалог выбора видео",
                    "File dialog failed",
                ),
                true,
            );
        }
        app.refresh_snapshot_and_theme();
        app.invalidate_visible();
    });
}

// Shared by placement and painting so wrapped lines and stacked presets reserve the same space.
#[derive(Default)]
struct FlyoutLayout {
    desired_h: f32,
    footer_h: f32,
    switcher_w: f32,
    picker_row_h: f32,
    name_h: f32,
    meta: String,
    meta_h: f32,
    sync_h: f32,
    label_h: f32,
    empty_h: f32,
    refresh_h: f32,
    hdr_h: f32,
}

fn measure_flyout(app: &AppState, width: f32) -> FlyoutLayout {
    let ts = TypeScale::for_factor(app.env.text_scale);
    let mut m = FlyoutLayout::default();
    let w = width - 32.0;
    let multi = app.snap.displays.len() > 1;
    let mut h = 16.0;
    if let Some(d) = app.snap.displays.get(app.selected_display) {
        let phys = &d.physical;
        if multi {
            let count = app.snap.displays.len();
            m.switcher_w = (44.0
                + app.text_width(app.tf.body.as_ref(), &format!("{count}/{count}")))
            .min(w * 0.5);
            m.sync_h = app.toggle_height(
                w - 28.0,
                tr("Синхронизировать все дисплеи", "Sync all displays"),
                None,
            );
        }
        m.name_h = app.text_height(
            app.tf.subtitle_wrap.as_ref(),
            &phys.friendly_name,
            w - m.switcher_w - 8.0,
            ts.subtitle_lh,
        );
        let tag = if phys.is_builtin && phys.hardware_brightness.is_some() {
            "LCD"
        } else if phys.ddc_available && d.profile.ddc_enabled {
            "DDC/CI"
        } else if phys.hdr_enabled {
            "HDR"
        } else {
            "LUT"
        };
        m.meta = format!("{} · {tag}", phys.current_mode.label());
        m.meta_h = app.caption_height(&m.meta, w);
        h += m.name_h + 4.0 + m.meta_h + 12.0;
        if app.flyout_picker_open && multi {
            let name_w = w - 38.0 - ts.percent_width();
            m.picker_row_h = app
                .snap
                .displays
                .iter()
                .map(|d| app.body_height(&d.physical.friendly_name, name_w))
                .fold(ts.body_lh, f32::max)
                + 16.0;
            h += app.snap.displays.len() as f32 * m.picker_row_h + 8.0 + 12.0;
        }
        // Reserve the longest brightness label even before dragging through zero.
        let longest = tr("Яркость · Ночное LUT", "Brightness · Night LUT");
        if w - 28.0 < ts.brightness_width() + 8.0 + app.text_width(app.tf.body.as_ref(), longest) {
            m.label_h = app.body_height(longest, w - 28.0) + 4.0;
        }
        h += 12.0 + m.label_h + ts.title_lh + 4.0 + 34.0 + 12.0 + 12.0;
        if multi {
            h += 8.0 + m.sync_h;
        }
        let p_h = ts.body_lh + 18.0;
        h += ts.body_lh
            + 8.0
            + if ts.stack_presets(w) {
                3.0 * p_h + 12.0
            } else {
                p_h
            }
            + 12.0;
        if phys.hdr_supported {
            m.hdr_h = app.toggle_height(w - 28.0, "Windows HDR", None);
        }
        if phys.hdr_supported || d.profile.wallpaper_path.is_some() {
            h += 18.0 + m.hdr_h + 12.0;
            if d.profile.wallpaper_path.is_some() {
                h += ts.caption_lh + 14.0;
            }
        }
    } else {
        m.empty_h = app.body_height(
            tr("Дисплеи не обнаружены", "No displays detected"),
            w - 24.0,
        );
        m.refresh_h =
            (app.body_height(tr("Проверить снова", "Check again"), w - 68.0) + 12.0).max(36.0);
        h += 12.0 + m.empty_h + 8.0 + m.refresh_h + 12.0 + 12.0;
    }
    if app.toast_visible {
        h += app.toast_height(w) + 10.0;
    }
    m.footer_h = (app.body_height(tr("Все дисплеи", "All displays"), w - 92.0) + 16.0).max(40.0);
    m.desired_h = (h + 10.0 + m.footer_h + 16.0).ceil();
    m
}

fn show_flyout_popup(hwnd: HWND, anchor: Option<POINT>) {
    let (saved_anchor, reflow) = with_app(|app| {
        if let Some(a) = anchor {
            app.flyout_last_anchor = Some(a);
        }
        (
            app.flyout_last_anchor,
            app.flyout_pop.visible && !app.flyout_pop.closing,
        )
    })
    .unwrap_or_default();
    // Overflow icons can disappear after activation. Hold the resolved
    // anchor for this opening, even if Explorer changes the icon rectangle.
    let saved_anchor = saved_anchor.filter(|_| reflow);
    let icon_rect = if reflow && saved_anchor.is_some() && anchor.is_none() {
        None
    } else {
        get_tray_icon_rect(hwnd)
    };
    let mut pt = anchor.or(saved_anchor).unwrap_or_default();
    if let Some(ir) = icon_rect {
        let (cx, cy) = ir.center();
        pt = POINT { x: cx, y: cy };
    } else if anchor.is_none()
        && saved_anchor.is_none()
        && unsafe { GetCursorPos(&mut pt) }.is_err()
    {
        return;
    }

    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        return;
    }
    let dpi = monitor_dpi(hmon, hwnd, pt);
    let work = RectI::new(
        mi.rcWork.left,
        mi.rcWork.top,
        mi.rcWork.right,
        mi.rcWork.bottom,
    );
    let mon = RectI::new(
        mi.rcMonitor.left,
        mi.rcMonitor.top,
        mi.rcMonitor.right,
        mi.rcMonitor.bottom,
    );

    let prev_fg = unsafe { GetForegroundWindow() };
    let placement = with_app(|app| {
        app.flyout_last_anchor = Some(pt);
        if !reflow && prev_fg != hwnd && !prev_fg.0.is_null() {
            app.prev_foreground = prev_fg;
        }
        app.ensure_d2d_factories();
        let width = place_tray_flyout(work, mon, icon_rect, (pt.x, pt.y), 220.0, dpi).width_dip;
        let desired_h = measure_flyout(app, width).desired_h;
        let p = place_tray_flyout(work, mon, icon_rect, (pt.x, pt.y), desired_h, dpi);
        let motion = app.effective_motion();
        let already_open = app.flyout_pop.visible && !app.flyout_pop.closing;
        app.flyout_dpi = dpi;
        app.flyout_w_dip = p.width_dip;
        app.flyout_h_dip = p.height_dip;
        app.flyout_anchor_x = p.rect_px.left;
        app.flyout_anchor_y = p.rect_px.top;
        app.flyout_restore_focus = false;
        if already_open {
            app.flyout_pop.edge = p.edge;
        } else {
            app.flyout_pop.begin_open(p.edge, motion);
        }
        let (dx, dy) = popup_slide_px(app.flyout_pop.transition.eased(), p.scale, p.edge, motion);
        (p, dx, dy)
    });

    let Some((p, dx, dy)) = placement else {
        return;
    };
    let sx = p.rect_px.left.saturating_add(dx);
    let sy = p.rect_px.top.saturating_add(dy);
    if unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            sx,
            sy,
            p.rect_px.width(),
            p.rect_px.height(),
            if reflow {
                SWP_SHOWWINDOW | SWP_NOACTIVATE
            } else {
                SWP_SHOWWINDOW
            },
        )
    }
    .is_err()
    {
        with_app(|app| {
            app.flyout_pop.visible = false;
            app.flyout_pop.closing = false;
            app.flyout_pop.transition.snap(0.0);
        });
        return;
    }

    sync_surface(hwnd, SurfaceId::Flyout);
    if !reflow && with_app(|app| app.flyout_pop.visible && !app.flyout_pop.closing) == Some(true) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn show_osd_popup(hwnd: HWND, reflow: bool) {
    if reflow && with_app(|app| app.osd_pop.visible && !app.osd_pop.closing) != Some(true) {
        return;
    }
    let mut pt = POINT::default();
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut mi) }.as_bool() {
        return;
    }
    let dpi = monitor_dpi(hmon, hwnd, pt);
    let scale = dpi as f32 / 96.0;
    let work = mi.rcWork;
    let margin = (12.0 * scale).round() as i32;
    let max_w = (work.right - work.left - 2 * margin).max(1);
    let max_h = (work.bottom - work.top - 2 * margin).max(1);

    let result = with_app(|app| {
        app.ensure_d2d_factories();
        let w_dip = app.osd_layout(max_w as f32 / scale).width;
        let pw = ((w_dip * scale).ceil() as i32).clamp(1, max_w);
        let h_dip = app.osd_layout(pw as f32 / scale).height();
        let ph = ((h_dip * scale).ceil() as i32).clamp(1, max_h);
        let x = work.left + margin + (max_w - pw) / 2;
        let y = (work.bottom - ph - (44.0 * scale).round() as i32).max(work.top + margin);

        let motion = app.effective_motion();
        let already = app.osd_pop.visible;
        app.osd_dpi = dpi;
        app.osd_w_dip = pw as f32 / scale;
        app.osd_h_dip = ph as f32 / scale;
        app.osd_anchor_x = x;
        app.osd_anchor_y = y;
        if !reflow {
            app.osd_hide_at = Some(Instant::now() + Duration::from_millis(1600));
        }
        if let Some(msg) = &app.osd
            && let Some(p) = msg.progress
        {
            if already && motion != MotionStyle::Off {
                app.osd_progress_anim.set_target(p.clamp(0.0, 1.0));
            } else {
                app.osd_progress_anim.snap(p.clamp(0.0, 1.0));
            }
        }
        app.osd_pop.begin_open(SlideEdge::Bottom, motion);
        let eased = app.osd_pop.transition.eased();
        let (_, dy) = popup_slide_px(eased, scale, SlideEdge::Bottom, motion);
        let alpha = (eased * 255.0).round().clamp(1.0, 255.0) as u8;
        (x, y.saturating_add(dy), pw, ph, alpha)
    });

    let Some((x, sy, pw, ph, alpha)) = result else {
        return;
    };
    if unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA) }.is_err() {
        with_app(|app| app.hide_osd());
        return;
    }
    if unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            sy,
            pw,
            ph,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        )
    }
    .is_ok()
    {
        sync_osd_surface(hwnd);
        if !reflow && unsafe { SetTimer(Some(hwnd), TIMER_OSD_HIDE, 1600, None) } == 0 {
            with_app(|app| app.hide_osd());
        }
    } else {
        with_app(|app| app.hide_osd());
    }
}

fn min_outer_size(dpi: u32) -> (i32, i32) {
    // Minimums describe client space. Include native caption and sizing borders.
    let w = (MainLayout::MIN_WINDOW_W_DIP * dpi as f32 / 96.).ceil() as i32;
    let h = (MainLayout::MIN_WINDOW_H_DIP * dpi as f32 / 96.).ceil() as i32;
    let mut rc = RECT {
        right: w,
        bottom: h,
        ..Default::default()
    };
    unsafe {
        let _ =
            AdjustWindowRectExForDpi(&mut rc, WS_OVERLAPPEDWINDOW, false, Default::default(), dpi);
    }
    ((rc.right - rc.left).max(w), (rc.bottom - rc.top).max(h))
}

fn show_main_window(hwnd: HWND, page: MainPage, focus_selected: bool) {
    let areas = enumerate_work_areas();
    let saved = with_app(|app| app.engine.config.window_bounds).flatten();
    let candidate = restore_window_bounds(saved, &areas, 960, 680, 330, 420);
    let (x, y) = candidate.center();
    let point = POINT { x, y };
    let dpi = monitor_dpi(
        unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) },
        hwnd,
        point,
    );
    let def_w = dip_to_px(MainLayout::DEFAULT_WINDOW_W_DIP, dpi);
    let def_h = dip_to_px(MainLayout::DEFAULT_WINDOW_H_DIP, dpi);
    let (min_w, min_h) = min_outer_size(dpi);

    let (need_place, bounds) = with_app(|app| {
        app.switch_page(page);
        app.standby_confirm_display = None;
        if page == MainPage::Displays {
            app.narrow_show_details = false;
        }
        let was_visible = app.main_visible;
        app.main_visible = true;
        if focus_selected && page == MainPage::Displays {
            app.focus_after_navigation = None;
            app.main_pane.focus_index = None;
        }
        let b = restore_window_bounds(saved, &areas, def_w, def_h, min_w, min_h);
        (!was_visible, b)
    })
    .unwrap_or((false, RectI::new(100, 100, 1060, 780)));

    unsafe {
        if need_place && !IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
            let _ = SetWindowPos(
                hwnd,
                None,
                bounds.left,
                bounds.top,
                bounds.width(),
                bounds.height(),
                SWP_NOZORDER | SWP_SHOWWINDOW,
            );
        } else if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    sync_surface(hwnd, SurfaceId::Main);
    with_app(|app| {
        app.refresh_snapshot_and_theme();
        app.paint_main();
        if focus_selected && page == MainPage::Displays {
            let sel = app.selected_display as i32;
            if let Some(i) = app
                .main_pane
                .hits
                .iter()
                .position(|h| h.action == ActionId::SelectDisplay && h.param == sel)
            {
                app.focus_hit(SurfaceId::Main, i);
                app.paint_main();
            }
        }
    });
}

fn sync_surface(hwnd: HWND, id: SurfaceId) {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let size = D2D_SIZE_U {
        width: rc.right.max(1) as u32,
        height: rc.bottom.max(1) as u32,
    };
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let scale = dpi as f32 / 96.0;
    with_app(|app| match id {
        SurfaceId::Flyout => {
            app.flyout_dpi = dpi;
            app.flyout_w_dip = size.width as f32 / scale;
            app.flyout_h_dip = size.height as f32 / scale;
            if let Some(rt) = &app.flyout_rt {
                unsafe {
                    if rt.resize(size).is_err() {
                        app.flyout_rt = None;
                    } else {
                        rt.SetDpi(dpi as f32, dpi as f32);
                    }
                }
            }
        }
        SurfaceId::Main => {
            app.main_dpi = dpi;
            app.main_w_dip = size.width as f32 / scale;
            app.main_h_dip = size.height as f32 / scale;
            if let Some(rt) = &app.main_rt {
                unsafe {
                    if rt.resize(size).is_err() {
                        app.main_rt = None;
                    } else {
                        rt.SetDpi(dpi as f32, dpi as f32);
                    }
                }
            }
        }
    });
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn sync_osd_surface(hwnd: HWND) {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let size = D2D_SIZE_U {
        width: rc.right.max(1) as u32,
        height: rc.bottom.max(1) as u32,
    };
    let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
    let scale = dpi as f32 / 96.0;
    with_app(|app| {
        app.osd_dpi = dpi;
        app.osd_w_dip = size.width as f32 / scale;
        app.osd_h_dip = size.height as f32 / scale;
        if let Some(rt) = &app.osd_rt {
            unsafe {
                if rt.resize(size).is_err() {
                    app.osd_rt = None;
                } else {
                    rt.SetDpi(dpi as f32, dpi as f32);
                }
            }
        }
    });
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

impl AppState {
    fn effective_motion(&self) -> MotionStyle {
        if !self.env.sys_animations || self.env.high_contrast.is_some() {
            MotionStyle::Off
        } else {
            self.snap.motion_style
        }
    }

    fn decorative_motion_allowed(&self) -> bool {
        self.effective_motion() == MotionStyle::Fluid && !self.env.power_saver
    }

    fn invalidate_visible(&self) {
        unsafe {
            if self.flyout_pop.visible && !self.flyout_hwnd.0.is_null() {
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
            }
            if self.main_visible && !self.main_hwnd.0.is_null() {
                let _ = InvalidateRect(Some(self.main_hwnd), None, false);
            }
            if self.osd_pop.visible && !self.osd_hwnd.0.is_null() {
                let _ = InvalidateRect(Some(self.osd_hwnd), None, false);
            }
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>, warning: bool) {
        self.toast_text = msg.into();
        self.toast_is_warning = warning;
        self.toast_visible = true;
        if warning {
            self.toast_deadline = None;
            unsafe {
                let _ = KillTimer(Some(self.flyout_hwnd), TIMER_TOAST_HIDE);
            }
            self.invalidate_visible();
            return;
        }
        let ms = 4500;
        self.toast_deadline = Some(Instant::now() + Duration::from_millis(ms as u64));
        if !self.flyout_hwnd.0.is_null() {
            unsafe {
                let _ = SetTimer(Some(self.flyout_hwnd), TIMER_TOAST_HIDE, ms, None);
            }
        }
        self.invalidate_visible();
    }

    fn dismiss_toast(&mut self) {
        self.toast_visible = false;
        self.toast_deadline = None;
        if !self.flyout_hwnd.0.is_null() {
            unsafe {
                let _ = KillTimer(Some(self.flyout_hwnd), TIMER_TOAST_HIDE);
            }
        }
        self.invalidate_visible();
    }

    fn update_poll_timer(&mut self) {
        if self.flyout_hwnd.0.is_null() {
            return;
        }
        let needs_poll = !self.tray_added
            || self
                .snap
                .displays
                .iter()
                .any(|d| d.profile.wallpaper_path.is_some());
        if self.polling == needs_poll {
            return;
        }
        unsafe {
            if needs_poll {
                self.polling = SetTimer(Some(self.flyout_hwnd), TIMER_AUTOPAUSE, 1200, None) != 0;
            } else {
                self.polling = false;
                let _ = KillTimer(Some(self.flyout_hwnd), TIMER_AUTOPAUSE);
            }
        }
    }

    fn ensure_d2d_factories(&mut self) {
        if self.d2d_factory.is_none() {
            self.d2d_factory =
                unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.ok();
        }
        if self.dwrite_factory.is_none() {
            self.dwrite_factory =
                unsafe { DWriteCreateFactory::<IDWriteFactory>(DWRITE_FACTORY_TYPE_SHARED) }.ok();
        }
        let scale_key = (self.env.text_scale * 100.0).round() as u32;
        if let Some(dw) = &self.dwrite_factory
            && (self.tf.body.is_none() || self.tf.scale_key != scale_key)
        {
            let ts = TypeScale::for_factor(self.env.text_scale);
            let make = |family: PCWSTR,
                        weight: DWRITE_FONT_WEIGHT,
                        size: f32,
                        align: DWRITE_TEXT_ALIGNMENT,
                        wrap: bool|
             -> Option<IDWriteTextFormat> {
                let fmt = unsafe {
                    dw.CreateTextFormat(
                        family,
                        None,
                        weight,
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!(""),
                    )
                }
                .ok()?;
                unsafe {
                    let _ = fmt.SetTextAlignment(align);
                    let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let _ = fmt.SetWordWrapping(if wrap {
                        DWRITE_WORD_WRAPPING_WRAP
                    } else {
                        DWRITE_WORD_WRAPPING_NO_WRAP
                    });
                    if !wrap && let Ok(ellipsis) = dw.CreateEllipsisTrimmingSign(&fmt) {
                        let trim = DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            delimiter: 0,
                            delimiterCount: 0,
                        };
                        let _ = fmt.SetTrimming(&trim, &ellipsis);
                    }
                }
                Some(fmt)
            };

            let font = w!("Segoe UI Variable");
            let icon_font = w!("Segoe Fluent Icons");
            self.tf.measurements.get_mut().clear();
            self.tf.scale_key = scale_key;
            self.tf.title = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.title_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.title_right = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.title_sz,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                false,
            );
            self.tf.subtitle = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.subtitle_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.subtitle_wrap = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.subtitle_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            );
            self.tf.body_large = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                ts.body_large_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.body_strong = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.body_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.body = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                ts.body_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.body_wrap = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                ts.body_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            );
            self.tf.caption = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                ts.caption_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.caption_wrap = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                ts.caption_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                true,
            );
            self.tf.caption_strong = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.caption_sz,
                DWRITE_TEXT_ALIGNMENT_LEADING,
                false,
            );
            self.tf.center_body = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.body_sz,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                true,
            );
            self.tf.center_caption = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.caption_sz,
                DWRITE_TEXT_ALIGNMENT_CENTER,
                false,
            );
            self.tf.right_body = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                ts.body_sz,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
                false,
            );
            self.tf.icon_16 = make(
                icon_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                15.0 * ts.factor.min(1.4),
                DWRITE_TEXT_ALIGNMENT_CENTER,
                false,
            );
            self.tf.icon_20 = make(
                icon_font,
                DWRITE_FONT_WEIGHT_REGULAR,
                19.0 * ts.factor.min(1.4),
                DWRITE_TEXT_ALIGNMENT_CENTER,
                false,
            );

            if self.tf.tabular.is_none()
                && let Ok(typo) = unsafe { dw.CreateTypography() }
            {
                let feat = DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                };
                if unsafe { typo.AddFontFeature(feat) }.is_ok() {
                    self.tf.tabular = Some(typo);
                }
            }
        }
    }

    fn create_surface(&mut self, hwnd: HWND, dpi: u32, compose: bool) -> Option<Rc<Surface>> {
        let factory = self.d2d_factory.as_ref()?;
        if hwnd.0.is_null() {
            return None;
        }
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let sz = D2D_SIZE_U {
            width: (rc.right - rc.left).max(1) as u32,
            height: (rc.bottom - rc.top).max(1) as u32,
        };
        let rt = Surface::new(factory, hwnd, sz, compose).ok()?;
        unsafe {
            rt.SetDpi(dpi as f32, dpi as f32);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Some(Rc::new(rt))
    }

    fn cancel_pointer_inputs(&mut self) {
        self.flyout_pane.clear_pointer();
        self.main_pane.clear_pointer();
        let fh = self.flyout_hwnd;
        let mh = self.main_hwnd;
        when_free(move || unsafe {
            let cap = GetCapture();
            if cap == fh || cap == mh {
                let _ = ReleaseCapture();
            }
        });
    }

    fn select_monitor(&mut self, index: usize) {
        if index != self.selected_display {
            self.cancel_pointer_inputs();
            self.main_pane.slider_anim.clear();
            self.flyout_pane.slider_anim.clear();
        }
        self.selected_display = index;
        self.standby_confirm_display = None;
    }

    fn switch_page(&mut self, page: MainPage) {
        if self.main_page != page {
            self.main_page = page;
            std::mem::swap(&mut self.main_pane.scroll_y, &mut self.other_page_scroll);
            self.main_pane.scroll_target = self.main_pane.scroll_y;
            self.main_pane.focus_index = None;
            self.focus_after_navigation = Some(if page == MainPage::Settings {
                ActionId::BackToDisplays
            } else {
                ActionId::OpenMainSettings
            });
            self.standby_confirm_display = None;
        }
    }

    fn back_to_list(&mut self) {
        self.narrow_show_details = false;
        self.focus_after_navigation = Some(ActionId::SelectDisplay);
        self.main_pane.focus_index = None;
        self.standby_confirm_display = None;
    }

    fn refresh_snapshot_and_theme(&mut self) {
        let selected = self
            .snap
            .displays
            .get(self.selected_display)
            .map(|d| d.physical.id.clone());
        self.snap = self.engine.snapshot();
        if let Some(id) = selected {
            let next = self.snap.displays.iter().position(|d| d.physical.id == id);
            if next != Some(self.selected_display) {
                let was_dragging_lost = next.is_none()
                    && (self.flyout_pane.dragging_display_id.as_deref() == Some(id.as_str())
                        || self.main_pane.dragging_display_id.as_deref() == Some(id.as_str()));
                self.cancel_pointer_inputs();
                self.flyout_pane.slider_anim.clear();
                self.main_pane.slider_anim.clear();
                self.flyout_pane.focus_index = None;
                self.main_pane.focus_index = None;
                self.standby_confirm_display = None;
                self.selected_display = next.unwrap_or(0);
                if was_dragging_lost {
                    self.show_toast(
                        tr(
                            "Выбранный дисплей отключён",
                            "Selected display disconnected",
                        ),
                        true,
                    );
                }
            }
        }
        if let Some(err) = self.engine.last_error.take() {
            self.show_toast(err, true);
        }
        if self.snap.displays.is_empty() || self.selected_display >= self.snap.displays.len() {
            self.selected_display = 0;
        }
        if self.snap.displays.len() <= 1 {
            self.flyout_picker_open = false;
        }

        // A slider update must not reset DWM attributes or restart the wallpaper timer.
        let key = (
            self.snap.theme,
            self.snap.use_transparency,
            self.flyout_comp_failed,
            self.main_comp_failed,
        );
        if self.palette_key != Some(key) {
            self.palette_key = Some(key);
            self.update_palette();
        }
        if self.effective_motion() == MotionStyle::Off || self.env.power_saver {
            self.pal = self.pal_target;
            self.pal_blend.snap(1.);
        }
        self.update_motion();
    }

    fn update_palette(&mut self) {
        let next_flyout_pal = build_palette(
            &self.env,
            self.snap.theme,
            self.snap.use_transparency,
            !self.flyout_comp_failed,
        );
        let next_main_pal = build_palette(
            &self.env,
            self.snap.theme,
            self.snap.use_transparency,
            !self.main_comp_failed,
        );
        self.solid_pal = build_palette(&self.env, self.snap.theme, false, false);

        let flyout_glass =
            apply_dwm_backdrop(self.flyout_hwnd, &next_flyout_pal, DWMSBT_TRANSIENTWINDOW);
        let main_glass = apply_dwm_backdrop(self.main_hwnd, &next_main_pal, DWMSBT_MAINWINDOW);
        apply_dwm_backdrop(self.osd_hwnd, &self.solid_pal, DWMSBT_NONE);
        self.flyout_backdrop_ok = flyout_glass;
        self.main_backdrop_ok = main_glass;

        let next_pal = build_palette(
            &self.env,
            self.snap.theme,
            self.snap.use_transparency,
            flyout_glass || main_glass,
        );

        let theme_changed = self.pal_target != next_pal;
        let can_blend = (self.flyout_pop.visible || self.main_visible)
            && self.effective_motion() != MotionStyle::Off
            && !self.env.power_saver
            && self.pal_target.can_blend(&next_pal);

        if theme_changed && can_blend {
            self.pal_from = self.pal;
            self.pal_target = next_pal;
            self.pal_blend.snap(0.0);
            self.pal_blend.set_target(1.0);
        } else if !can_blend || !self.pal_blend.is_active() {
            self.pal = next_pal;
            self.pal_from = next_pal;
            self.pal_target = next_pal;
            self.pal_blend.snap(1.0);
        }
    }

    fn update_motion(&mut self) {
        if !self.decorative_motion_allowed() {
            self.flyout_pane.glows.clear();
            self.main_pane.glows.clear();
        }
        if self.effective_motion() == MotionStyle::Off {
            self.flyout_pane.snap_all();
            self.main_pane.snap_all();
            self.main_list_marker.snap(self.selected_display as f32);
            self.osd_progress_anim.snap(self.osd_progress_anim.target);
        } else {
            self.main_list_marker
                .set_target(self.selected_display as f32);
        }

        self.update_poll_timer();
        self.invalidate_visible();
    }

    fn update_tray_icon_for_taskbar(&mut self) {
        let next = create_tray_icon(&self.env);
        self.nid.hIcon = next;
        let ok = self.tray_added && unsafe { Shell_NotifyIconW(NIM_MODIFY, &self.nid) }.as_bool();
        if !ok {
            self.tray_added = add_tray_icon(&mut self.nid);
        }
        if !self.tray_icon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(self.tray_icon);
            }
        }
        self.tray_icon = next;
        self.update_poll_timer();
    }

    fn poll_and_show_osd(&mut self) {
        let Some(msg) = self.engine.last_osd.take() else {
            return;
        };
        if self.osd_hwnd.0.is_null() {
            return;
        }
        self.osd = Some(msg);
        let hwnd = self.osd_hwnd;
        when_free(move || show_osd_popup(hwnd, false));
    }

    fn reflow_flyout(&self) {
        let hwnd = self.flyout_hwnd;
        let generation = self.flyout_pop.generation;
        when_free(move || {
            if with_app(|app| {
                app.flyout_pop.visible
                    && !app.flyout_pop.closing
                    && app.flyout_pop.generation == generation
            }) == Some(true)
            {
                show_flyout_popup(hwnd, None);
            }
        });
    }

    fn open_flyout(&mut self, anchor: Option<POINT>) {
        if !self.flyout_pop.visible || self.flyout_pop.closing {
            self.flyout_picker_open = false;
            self.flyout_pane.scroll_y = 0.;
            self.flyout_pane.scroll_target = 0.;
        }
        self.refresh_snapshot_and_theme();
        let hwnd = self.flyout_hwnd;
        when_free(move || show_flyout_popup(hwnd, anchor));
    }

    fn hide_flyout(&mut self, restore_prev_focus: bool) {
        let motion = self.effective_motion();
        let Some(generation) = self.flyout_pop.begin_close(motion) else {
            return;
        };
        // Preserve the expanded layout through the final visible close frame.
        self.flyout_restore_focus = restore_prev_focus;
        self.flyout_pane.clear_pointer();
        let tree = self.flyout_uia.clone();
        when_free(move || crate::win_uia::publish(&tree, Vec::new()));
        self.flyout_pane.focus_index = None;
        let hwnd = self.flyout_hwnd;
        when_free(move || unsafe {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
        });
        if motion == MotionStyle::Off {
            when_free(move || {
                apply_popup_frame(
                    hwnd,
                    false,
                    WindowAnimUpdate {
                        generation,
                        hide: true,
                        x: 0,
                        y: 0,
                        alpha: 0,
                    },
                )
            });
        } else {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn hide_osd(&mut self) {
        let motion = self.effective_motion();
        let Some(generation) = self.osd_pop.begin_close(motion) else {
            return;
        };
        unsafe {
            let _ = KillTimer(Some(self.osd_hwnd), TIMER_OSD_HIDE);
        }
        self.osd_hide_at = None;
        if motion == MotionStyle::Off {
            let hwnd = self.osd_hwnd;
            when_free(move || {
                apply_popup_frame(
                    hwnd,
                    true,
                    WindowAnimUpdate {
                        generation,
                        hide: true,
                        x: 0,
                        y: 0,
                        alpha: 0,
                    },
                )
            });
        }
    }

    fn hide_main_window(&mut self) {
        if !self.main_visible {
            return;
        }
        self.save_main_bounds();
        self.main_visible = false;
        self.standby_confirm_display = None;
        self.main_pane.clear_pointer();
        let tree = self.main_uia.clone();
        when_free(move || crate::win_uia::publish(&tree, Vec::new()));
        let hwnd = self.main_hwnd;
        when_free(move || unsafe {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
        });
    }

    fn save_main_bounds(&mut self) {
        if self.main_hwnd.0.is_null()
            || unsafe { IsIconic(self.main_hwnd).as_bool() || IsZoomed(self.main_hwnd).as_bool() }
        {
            return;
        }
        let mut rc = RECT::default();
        if unsafe { GetWindowRect(self.main_hwnd, &mut rc) }.is_ok() {
            let w = rc.right - rc.left;
            let h = rc.bottom - rc.top;
            if w >= 320 && h >= 240 {
                self.engine.set_window_bounds([rc.left, rc.top, w, h]);
                self.snap.window_bounds = self.engine.config.window_bounds;
            }
        }
    }

    fn has_active_animations(&self) -> bool {
        let motion = self.effective_motion();
        if self.flyout_pop.is_animating() || self.osd_pop.is_animating() {
            return true;
        }
        if self.osd_pop.visible && self.osd_progress_anim.is_active() {
            return true;
        }
        if motion == MotionStyle::Off {
            return false;
        }
        if self.pal_blend.is_active() {
            return true;
        }
        if self.flyout_pop.visible
            && self
                .flyout_pane
                .is_animating(self.env.always_show_scrollbars)
        {
            return true;
        }
        if self.main_visible
            && !unsafe { IsIconic(self.main_hwnd).as_bool() }
            && (self.main_pane.is_animating(self.env.always_show_scrollbars)
                || self.main_list_marker.is_active())
        {
            return true;
        }
        false
    }

    fn step_animations(&mut self, dt: f32) -> FrameUpdates {
        if self.toast_deadline.is_some_and(|t| Instant::now() >= t) {
            self.dismiss_toast();
        }
        let mut out = FrameUpdates::default();
        let motion = self.effective_motion();

        // 1. Flyout open/close (200ms in / 120ms out, <= 8 DIP slide, unified opacity = 1.0)
        if self.flyout_pop.is_animating() {
            let generation = self.flyout_pop.generation;
            let hide = self.flyout_pop.step(dt, motion);
            let scale = self.flyout_dpi as f32 / 96.0;
            let (dx, dy) = popup_slide_px(
                self.flyout_pop.transition.eased(),
                scale,
                self.flyout_pop.edge,
                motion,
            );
            out.flyout = Some(WindowAnimUpdate {
                generation,
                x: self.flyout_anchor_x.saturating_add(dx),
                y: self.flyout_anchor_y.saturating_add(dy),
                alpha: if hide { 0 } else { 255 },
                hide,
            });
            if !hide {
                out.repaint_flyout = true;
            }
        }

        // 2. OSD open/close + progress bar
        if self.osd_pop.is_animating()
            || (self.osd_pop.visible && self.osd_progress_anim.is_active())
        {
            let was_pop = self.osd_pop.is_animating();
            let generation = self.osd_pop.generation;
            let hide = if was_pop {
                self.osd_pop.step(dt, motion)
            } else {
                false
            };
            let prog_moved = self.osd_progress_anim.is_active();
            self.osd_progress_anim.step(dt, motion);
            if was_pop {
                let eased = self.osd_pop.transition.eased();
                let scale = self.osd_dpi as f32 / 96.0;
                let (dx, dy) = popup_slide_px(eased, scale, SlideEdge::Bottom, motion);
                if hide {
                    self.osd_hide_at = None;
                }
                out.osd = Some(WindowAnimUpdate {
                    generation,
                    x: self.osd_anchor_x.saturating_add(dx),
                    y: self.osd_anchor_y.saturating_add(dy),
                    alpha: if hide {
                        0
                    } else {
                        (eased * 255.0).round().clamp(1.0, 255.0) as u8
                    },
                    hide,
                });
                if !hide {
                    out.repaint_osd = true;
                }
            }
            if prog_moved && self.osd_pop.visible {
                out.repaint_osd = true;
            }
        }

        // 3. Smooth palette crossfade
        if self.pal_blend.is_active() {
            self.pal_blend.step(dt, motion);
            self.pal = self.pal_from.lerp(&self.pal_target, self.pal_blend.value);
            if self.flyout_pop.visible {
                out.repaint_flyout = true;
            }
            if self.main_visible {
                out.repaint_main = true;
            }
            if self.osd_pop.visible {
                out.repaint_osd = true;
            }
        }

        // 4. Flyout & Main Window interactive micro-states
        if self.flyout_pop.visible
            && self
                .flyout_pane
                .step(dt, motion, self.env.always_show_scrollbars)
        {
            out.repaint_flyout = true;
        }
        if self.main_visible {
            let marker = self.main_list_marker.step(dt, motion);
            let pane = self
                .main_pane
                .step(dt, motion, self.env.always_show_scrollbars);
            if marker || pane {
                out.repaint_main = true;
            }
        }
        out
    }

    fn pane_mut(&mut self, id: SurfaceId) -> &mut PaneState {
        match id {
            SurfaceId::Flyout => &mut self.flyout_pane,
            SurfaceId::Main => &mut self.main_pane,
        }
    }

    fn action_display_id(&self, action: ActionId, param: i32) -> Option<&str> {
        use ActionId::*;
        let index = match action {
            SelectDisplay => param as usize,
            SliderBrightness | StepBrightness | ToggleHdr | SetRefreshRate | SetRotation
            | MakePrimary | ToggleDimOnLock | SliderDdcContrast | SliderDdcVolume | SetDdcInput
            | RequestStandby | ConfirmStandby | CancelStandby | SliderLutContrast
            | SliderLutGain | SliderLutGamma | SliderLutWarmth | ResetLut | SliderRgbR
            | SliderRgbG | SliderRgbB | ResetRgb | ChooseWallpaper | ClearWallpaper
            | SetWallpaperFit | SetWallpaperSpeed | ToggleWallpaperMute | SliderWallpaperVol => {
                self.selected_display
            }
            _ => return None,
        };
        self.snap
            .displays
            .get(index)
            .map(|d| d.physical.id.as_str())
    }

    fn accepts_input(&self, id: SurfaceId) -> bool {
        !self.modal_dialog_open
            && !self.display_change_pending
            && match id {
                SurfaceId::Flyout => self.flyout_pop.visible && !self.flyout_pop.closing,
                SurfaceId::Main => {
                    self.main_visible && !unsafe { IsIconic(self.main_hwnd).as_bool() }
                }
            }
    }

    #[allow(clippy::too_many_arguments)]
    fn register_hit(
        &mut self,
        id: SurfaceId,
        r: D2D_RECT_F,
        kind: ControlKind,
        action: ActionId,
        param: i32,
        enabled: bool,
        checked: bool,
        min_v: f32,
        max_v: f32,
        cur_v: f32,
        name: impl Into<String>,
        help_text: impl Into<String>,
    ) -> usize {
        let display_id = self.action_display_id(action, param).map(str::to_owned);
        let pane = self.pane_mut(id);
        let mut eff = r;
        if pane.clip_pane != 0 {
            eff.left = eff.left.max(pane.clip_rect.left);
            eff.top = eff.top.max(pane.clip_rect.top);
            eff.right = eff.right.min(pane.clip_rect.right);
            eff.bottom = eff.bottom.min(pane.clip_rect.bottom);
        }
        let idx = pane.hits.len();
        pane.hits.push(HitRegion {
            rect: eff,
            full: r,
            kind,
            action,
            param,
            enabled,
            checked,
            min_v,
            max_v,
            cur_v,
            display_id,
            scroll_pane: pane.clip_pane,
            name: name.into(),
            help_text: help_text.into(),
        });
        idx
    }

    fn sync_uia_tree(&self, id: SurfaceId) {
        let (pane, dpi, tree) = match id {
            SurfaceId::Flyout => (&self.flyout_pane, self.flyout_dpi, &self.flyout_uia),
            SurfaceId::Main => (&self.main_pane, self.main_dpi, &self.main_uia),
        };
        let scale = dpi as f32 / 96.0;
        let hwnd = if id == SurfaceId::Main {
            self.main_hwnd
        } else {
            self.flyout_hwnd
        };
        let has_focus = unsafe { GetFocus() } == hwnd;
        let mut nodes = Vec::with_capacity(pane.hits.len());
        let shown = !self.display_change_pending
            && if id == SurfaceId::Main {
                self.main_visible && !unsafe { IsIconic(hwnd).as_bool() }
            } else {
                self.flyout_pop.visible && !self.flyout_pop.closing
            };
        for (i, h) in pane.hits.iter().enumerate() {
            if !shown {
                continue;
            }
            let role = match h.kind {
                ControlKind::Button if h.action == ActionId::ToggleFlyoutPicker => UiaRole::Picker,
                ControlKind::Button => UiaRole::Button,
                ControlKind::Toggle => UiaRole::Toggle,
                ControlKind::Slider => UiaRole::Slider,
                ControlKind::ListItem => UiaRole::ListItem,
            };
            let is_pct = h.max_v <= 1.0 && h.min_v >= -1.0;
            let factor = uia_factor(h.action);
            nodes.push(UiaNode {
                display_id: h.display_id.clone(),
                action_key: control_key(h.action, h.param),
                role,
                name: h.name.clone(),
                help_text: h.help_text.clone(),
                enabled: h.enabled,
                checked: h.checked,
                focused: has_focus && pane.focus_index == Some(i),
                min_v: f64::from(h.min_v) * factor,
                max_v: f64::from(h.max_v) * factor,
                cur_v: f64::from(h.cur_v * factor as f32),
                small_step: if is_pct { 0.05 * factor } else { 1.0 },
                large_step: if is_pct { 0.10 * factor } else { 10.0 },
                client_px: RECT {
                    left: (h.rect.left * scale).round() as i32,
                    top: (h.rect.top * scale).round() as i32,
                    right: (h.rect.right * scale).round() as i32,
                    bottom: (h.rect.bottom * scale).round() as i32,
                },
            });
        }
        let tree = tree.clone();
        when_free(move || crate::win_uia::publish(&tree, nodes));
    }

    fn apply_slider_raw_value(&mut self, display_id: Option<&str>, action: ActionId, val: f32) {
        let Some(target_id) = display_id else {
            return;
        };
        if self.display_change_pending || self.action_display_id(action, 0) != Some(target_id) {
            self.cancel_pointer_inputs();
            return;
        }
        let Some(disp) = self.snap.displays.get(self.selected_display) else {
            return;
        };
        let id = disp.physical.id.as_str();
        let prof = &disp.profile;

        match action {
            ActionId::SliderBrightness => self.engine.set_brightness(id, val, false),
            ActionId::SliderDdcContrast => {
                self.engine.set_ddc_contrast(id, val.round() as u8);
            }
            ActionId::SliderDdcVolume => {
                self.engine.set_ddc_volume(id, val.round() as u8, false);
            }
            ActionId::SliderLutContrast => {
                self.engine
                    .set_lut(id, val, prof.lut_gain, prof.lut_gamma, prof.lut_warmth);
            }
            ActionId::SliderLutGain => {
                self.engine
                    .set_lut(id, prof.lut_contrast, val, prof.lut_gamma, prof.lut_warmth);
            }
            ActionId::SliderLutGamma => {
                self.engine
                    .set_lut(id, prof.lut_contrast, prof.lut_gain, val, prof.lut_warmth);
            }
            ActionId::SliderLutWarmth => {
                self.engine
                    .set_lut(id, prof.lut_contrast, prof.lut_gain, prof.lut_gamma, val);
            }
            ActionId::SliderRgbR => {
                self.engine.set_ddc_rgb_gain(
                    id,
                    [
                        val.round() as u8,
                        prof.ddc_rgb_gain[1],
                        prof.ddc_rgb_gain[2],
                    ],
                );
            }
            ActionId::SliderRgbG => {
                self.engine.set_ddc_rgb_gain(
                    id,
                    [
                        prof.ddc_rgb_gain[0],
                        val.round() as u8,
                        prof.ddc_rgb_gain[2],
                    ],
                );
            }
            ActionId::SliderRgbB => {
                self.engine.set_ddc_rgb_gain(
                    id,
                    [
                        prof.ddc_rgb_gain[0],
                        prof.ddc_rgb_gain[1],
                        val.round() as u8,
                    ],
                );
            }
            ActionId::SliderWallpaperVol => {
                self.engine.set_wallpaper_options(
                    id,
                    prof.wallpaper_fit,
                    prof.wallpaper_speed,
                    prof.wallpaper_mute,
                    val,
                );
            }
            _ => {}
        }
        self.refresh_snapshot_and_theme();
    }

    fn apply_slider_at_x(&mut self, display_id: Option<&str>, hr: &HitRegion, x_dip: f32) {
        if !hr.enabled || display_id.is_none() || display_id != hr.display_id.as_deref() {
            return;
        }
        let span = (hr.full.right - hr.full.left).max(1.0);
        let t = ((x_dip - hr.full.left) / span).clamp(0.0, 1.0);
        let val = hr.min_v + t * (hr.max_v - hr.min_v);
        self.apply_slider_raw_value(display_id, hr.action, val);
    }

    fn trigger_action(&mut self, src: SurfaceId, hr: &HitRegion) {
        if self.display_change_pending
            || !hr.enabled
            || self.action_display_id(hr.action, hr.param) != hr.display_id.as_deref()
        {
            return;
        }
        let disp = self.snap.displays.get(self.selected_display).cloned();
        match hr.action {
            ActionId::RefreshDisplays => {
                self.engine.refresh_displays();
                self.engine.apply_all_saved();
                self.standby_confirm_display = None;
            }
            ActionId::ToggleFlyoutPicker => {
                self.flyout_picker_open = !self.flyout_picker_open;
                self.reflow_flyout();
                return;
            }
            ActionId::SelectDisplay => {
                let idx = hr.param as usize;
                if idx < self.snap.displays.len() {
                    self.select_monitor(idx);
                    self.standby_confirm_display = None;
                    if src == SurfaceId::Flyout {
                        self.flyout_picker_open = false;
                        self.flyout_pane.scroll_y = 0.0;
                        self.flyout_pane.scroll_target = 0.0;
                        if self.flyout_pane.focus_index.is_some() {
                            self.flyout_pane.focus_index = self
                                .flyout_pane
                                .hits
                                .iter()
                                .position(|h| h.action == ActionId::ToggleFlyoutPicker);
                        }
                        self.refresh_snapshot_and_theme();
                        self.reflow_flyout();
                        return;
                    } else {
                        self.main_pane.scroll_y = 0.0;
                        self.main_pane.scroll_target = 0.0;
                        let lay = MainLayout::compute(
                            self.main_w_dip,
                            self.main_h_dip,
                            self.env.text_scale,
                        );
                        if !lay.two_column {
                            self.narrow_show_details = true;
                            self.focus_after_navigation = Some(ActionId::BackToNarrowList);
                        }
                    }
                }
            }
            ActionId::OpenMainDisplays => {
                if self.flyout_pop.visible {
                    self.hide_flyout(false);
                }
                let hwnd = self.main_hwnd;
                when_free(move || show_main_window(hwnd, MainPage::Displays, true));
                return;
            }
            ActionId::OpenMainSettings => {
                if self.flyout_pop.visible {
                    self.hide_flyout(false);
                }
                let hwnd = self.main_hwnd;
                when_free(move || show_main_window(hwnd, MainPage::Settings, false));
                return;
            }
            ActionId::BackToDisplays => self.switch_page(MainPage::Displays),
            ActionId::BackToNarrowList => self.back_to_list(),
            ActionId::StepBrightness => {
                if let Some(d) = &disp {
                    let next = (d.profile.brightness + hr.param as f32 * 0.05).clamp(-0.5, 1.0);
                    self.engine.set_brightness(&d.physical.id, next, false);
                }
            }
            ActionId::ToggleSyncBrightness => {
                self.engine.config.sync_brightness = !self.snap.sync_brightness;
                self.engine.persist();
            }
            ActionId::ApplyPreset => {
                let preset = match hr.param {
                    0 => PresetKind::Day,
                    1 => PresetKind::Evening,
                    _ => PresetKind::Gaming,
                };
                self.engine.apply_preset(preset);
                self.poll_and_show_osd();
            }
            ActionId::ToggleHdr => {
                if let Some(d) = &disp
                    && d.physical.hdr_supported
                {
                    let ok = self.engine.set_hdr(&d.physical.id, !d.physical.hdr_enabled);
                    unsafe {
                        let _ = SetTimer(Some(self.flyout_hwnd), TIMER_DISPLAY, 500, None);
                    }
                    if ok {
                        self.poll_and_show_osd();
                    } else {
                        self.show_toast(
                            tr("Смена HDR не подтверждена", "HDR change not confirmed"),
                            true,
                        );
                    }
                }
            }
            ActionId::SetRefreshRate => {
                if let Some(d) = &disp {
                    let mut mode = d.physical.current_mode;
                    mode.refresh_hz = hr.param as u32;
                    if !self.engine.set_mode(&d.physical.id, mode) {
                        self.show_toast(
                            tr(
                                "Не удалось сменить частоту обновления",
                                "Failed to change refresh rate",
                            ),
                            true,
                        );
                    }
                }
            }
            ActionId::SetRotation => {
                if let Some(d) = &disp
                    && !self.engine.set_rotation(&d.physical.id, hr.param as u32)
                {
                    self.show_toast(
                        tr("Не удалось повернуть экран", "Failed to rotate display"),
                        true,
                    );
                }
            }
            ActionId::MakePrimary => {
                if let Some(d) = &disp
                    && !self.engine.make_primary(&d.physical.id)
                {
                    self.show_toast(
                        tr(
                            "Не удалось назначить основным",
                            "Failed to set main display",
                        ),
                        true,
                    );
                }
            }
            ActionId::ToggleDimOnLock => {
                if let Some(d) = &disp {
                    if let Some(p) = self.engine.config.displays.get_mut(&d.physical.id) {
                        p.dim_on_lock = !d.profile.dim_on_lock;
                    }
                    self.engine.persist();
                }
            }
            ActionId::SetDdcInput => {
                if let Some(d) = &disp {
                    self.engine.set_ddc_input(&d.physical.id, hr.param as u8);
                }
            }
            ActionId::RequestStandby => {
                if let Some(d) = &disp {
                    self.standby_confirm_display = Some(d.physical.id.clone());
                    self.focus_after_navigation = Some(ActionId::CancelStandby);
                }
            }
            ActionId::CancelStandby => {
                self.standby_confirm_display = None;
                self.focus_after_navigation = Some(ActionId::RequestStandby);
            }
            ActionId::ConfirmStandby => {
                self.focus_after_navigation = Some(ActionId::RequestStandby);
                let confirmed = self.standby_confirm_display.take();
                if let Some(d) = &disp
                    && confirmed.as_deref() == Some(d.physical.id.as_str())
                    && !self.engine.standby_display(&d.physical.id)
                {
                    self.show_toast(
                        tr(
                            "Монитор отклонил команду Standby",
                            "Display rejected standby",
                        ),
                        true,
                    );
                }
            }
            ActionId::ResetLut => {
                if let Some(d) = &disp {
                    self.engine.reset_lut(&d.physical.id);
                }
            }
            ActionId::ResetRgb => {
                if let Some(d) = &disp {
                    self.engine
                        .set_ddc_rgb_gain(&d.physical.id, [100, 100, 100]);
                }
            }
            ActionId::ChooseWallpaper => {
                if let Some(d) = disp {
                    let owner = if src == SurfaceId::Main {
                        self.main_hwnd
                    } else {
                        self.flyout_hwnd
                    };
                    self.modal_dialog_open = true;
                    when_free(move || choose_wallpaper(owner, d.physical.id));
                }
                return;
            }
            ActionId::ClearWallpaper => {
                if let Some(d) = &disp {
                    self.engine.set_wallpaper(&d.physical.id, None);
                }
            }
            ActionId::SetWallpaperFit => {
                if let Some(d) = &disp {
                    let fit = if hr.param == 1 {
                        WallpaperFit::Fit
                    } else {
                        WallpaperFit::Fill
                    };
                    self.engine.set_wallpaper_options(
                        &d.physical.id,
                        fit,
                        d.profile.wallpaper_speed,
                        d.profile.wallpaper_mute,
                        d.profile.wallpaper_volume,
                    );
                }
            }
            ActionId::SetWallpaperSpeed => {
                if let Some(d) = &disp {
                    self.engine.set_wallpaper_options(
                        &d.physical.id,
                        d.profile.wallpaper_fit,
                        hr.param as f32 / 100.0,
                        d.profile.wallpaper_mute,
                        d.profile.wallpaper_volume,
                    );
                }
            }
            ActionId::ToggleWallpaperMute => {
                if let Some(d) = &disp {
                    self.engine.set_wallpaper_options(
                        &d.physical.id,
                        d.profile.wallpaper_fit,
                        d.profile.wallpaper_speed,
                        !d.profile.wallpaper_mute,
                        d.profile.wallpaper_volume,
                    );
                }
            }
            ActionId::SetTheme => {
                let theme = match hr.param {
                    1 => ThemeMode::Light,
                    2 => ThemeMode::Dark,
                    _ => ThemeMode::System,
                };
                self.engine.set_theme(theme);
            }
            ActionId::ToggleTransparency => {
                self.engine
                    .set_use_transparency(!self.snap.use_transparency);
            }
            ActionId::SetMotionStyle => {
                let m = match hr.param {
                    1 => MotionStyle::Calm,
                    2 => MotionStyle::Off,
                    _ => MotionStyle::Fluid,
                };
                self.engine.set_motion_style(m);
            }
            ActionId::TogglePauseFs => {
                self.engine.config.pause_on_fullscreen = !self.snap.pause_on_fullscreen;
                self.engine.persist();
                self.engine.tick_auto_pause();
            }
            ActionId::TogglePauseBat => {
                self.engine.config.pause_on_battery = !self.snap.pause_on_battery;
                self.engine.persist();
                self.engine.tick_auto_pause();
            }
            ActionId::TogglePauseLock => {
                self.engine.config.pause_on_lock = !self.snap.pause_on_lock;
                self.engine.persist();
                self.engine.tick_auto_pause();
            }
            ActionId::ToggleOsd => {
                self.engine.config.show_osd = !self.snap.show_osd;
                if !self.engine.config.show_osd {
                    self.engine.last_osd = None;
                    self.hide_osd();
                }
                self.engine.persist();
            }
            ActionId::ToggleAutostart => {
                if !self.engine.set_launch_at_login(!self.snap.launch_at_login) {
                    self.show_toast(
                        tr(
                            "Не удалось изменить автозапуск",
                            "Failed to update autostart",
                        ),
                        true,
                    );
                }
            }
            ActionId::OpenConfig => {
                when_free(|| {
                    if let Some(dir) = AppConfig::config_path().parent() {
                        open_config_folder(dir);
                    }
                });
            }
            ActionId::DismissToast => {
                self.dismiss_toast();
                return;
            }
            ActionId::QuitApp => {
                self.save_main_bounds();
                unsafe { PostQuitMessage(0) };
                return;
            }
            _ => {}
        }

        self.refresh_snapshot_and_theme();
    }

    fn process_uia_commands(&mut self, id: SurfaceId) {
        let (tree, hwnd) = match id {
            SurfaceId::Flyout => (&self.flyout_uia, self.flyout_hwnd),
            SurfaceId::Main => (&self.main_uia, self.main_hwnd),
        };
        // One posted message per command. Refresh hits before dispatching the next one.
        let Some((cmd, target)) = crate::win_uia::pop_command(tree) else {
            return;
        };
        if !self.accepts_input(id) || !unsafe { IsWindowVisible(hwnd).as_bool() } {
            return;
        }
        let key = match cmd {
            UiaCommand::Invoke(k)
            | UiaCommand::Toggle(k)
            | UiaCommand::Focus(k)
            | UiaCommand::SetRange(k, _)
            | UiaCommand::SetExpanded(k, _) => k,
        };
        let Some((idx, hr)) = self
            .pane_mut(id)
            .hits
            .iter()
            .enumerate()
            .find(|(_, h)| {
                h.enabled && control_key(h.action, h.param) == key && h.display_id == target
            })
            .map(|(i, h)| (i, h.clone()))
        else {
            return;
        };
        if target.as_deref() != self.action_display_id(hr.action, hr.param) {
            return;
        }
        match cmd {
            UiaCommand::Invoke(_) | UiaCommand::Toggle(_) => self.trigger_action(id, &hr),
            UiaCommand::SetExpanded(_, expanded) => {
                if hr.action == ActionId::ToggleFlyoutPicker && self.flyout_picker_open != expanded
                {
                    self.trigger_action(id, &hr)
                }
            }
            UiaCommand::SetRange(_, value) => {
                let value = (value / uia_factor(hr.action)) as f32;
                if hr.kind == ControlKind::Slider && (hr.min_v..=hr.max_v).contains(&value) {
                    self.apply_slider_raw_value(target.as_deref(), hr.action, value);
                }
            }
            UiaCommand::Focus(_) => {
                self.focus_hit(id, idx);
                when_free(move || unsafe {
                    let _ = SetFocus(Some(hwnd));
                });
            }
        }
    }

    fn show_tray_context_menu(&mut self, owner: HWND, anchor: Option<POINT>) {
        self.refresh_snapshot_and_theme();
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        let add = |flags, id, label: &str| {
            let w = to_wide_null(label);
            unsafe {
                let _ = AppendMenuW(menu, flags, id, PCWSTR(w.as_ptr()));
            }
        };
        let chk = |cond: bool| {
            if cond {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            }
        };

        add(
            MF_STRING,
            MENU_SHOW_FLYOUT,
            tr("Быстрая панель", "Quick Panel"),
        );
        add(
            MF_STRING,
            MENU_OPEN_MAIN,
            tr("Все дисплеи…", "All Displays…"),
        );
        add(MF_STRING, MENU_OPEN_SETTINGS, tr("Настройки…", "Settings…"));
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add(
            chk(self.snap.active_preset == Some(PresetKind::Day)),
            MENU_DAY,
            tr("Профиль: День", "Preset: Day"),
        );
        add(
            chk(self.snap.active_preset == Some(PresetKind::Evening)),
            MENU_EVENING,
            tr("Профиль: Вечер", "Preset: Evening"),
        );
        add(
            chk(self.snap.active_preset == Some(PresetKind::Gaming)),
            MENU_GAMING,
            tr("Профиль: Игра", "Preset: Gaming"),
        );
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add(
            chk(self.snap.theme == ThemeMode::System),
            MENU_THEME_SYS,
            tr("Тема: Системная", "Theme: System"),
        );
        add(
            chk(self.snap.theme == ThemeMode::Light),
            MENU_THEME_LIGHT,
            tr("Тема: Светлая", "Theme: Light"),
        );
        add(
            chk(self.snap.theme == ThemeMode::Dark),
            MENU_THEME_DARK,
            tr("Тема: Тёмная", "Theme: Dark"),
        );
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add(
            chk(self.snap.motion_style == MotionStyle::Fluid),
            MENU_MOTION_FLUID,
            tr("Движение: Плавное", "Motion: Fluid"),
        );
        add(
            chk(self.snap.motion_style == MotionStyle::Calm),
            MENU_MOTION_CALM,
            tr("Движение: Спокойное", "Motion: Calm"),
        );
        add(
            chk(self.snap.motion_style == MotionStyle::Off),
            MENU_MOTION_OFF,
            tr("Движение: Выкл", "Motion: Off"),
        );
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add(
            chk(self.snap.launch_at_login),
            MENU_AUTOSTART,
            tr("Запускать с Windows", "Launch at Login"),
        );
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add(MF_STRING, MENU_QUIT, tr("Выход", "Quit LumaWin"));

        let cmd_hwnd = self.flyout_hwnd;
        let menu_owner = if owner.0.is_null() { cmd_hwnd } else { owner };
        self.modal_dialog_open = true;
        when_free(move || {
            let mut pt = anchor.unwrap_or_default();
            let command = unsafe {
                if anchor.is_none() {
                    let _ = GetCursorPos(&mut pt);
                }
                let _ = SetForegroundWindow(menu_owner);
                let id = TrackPopupMenu(
                    menu,
                    TPM_RIGHTBUTTON
                        | TPM_BOTTOMALIGN
                        | TPM_RIGHTALIGN
                        | TPM_RETURNCMD
                        | TPM_NONOTIFY,
                    pt.x,
                    pt.y,
                    None,
                    menu_owner,
                    None,
                )
                .0;
                let _ = DestroyMenu(menu);
                let _ = PostMessageW(Some(menu_owner), WM_NULL, WPARAM(0), LPARAM(0));
                id
            };
            let lost_flyout_focus = unsafe { GetForegroundWindow() } != cmd_hwnd;
            with_app(|app| {
                app.modal_dialog_open = false;
                if menu_owner == cmd_hwnd && lost_flyout_focus {
                    app.hide_flyout(false);
                }
            });
            if command > 0 {
                unsafe {
                    let _ = PostMessageW(
                        Some(cmd_hwnd),
                        WM_COMMAND,
                        WPARAM(command as usize),
                        LPARAM(0),
                    );
                }
            }
        });
    }

    // --- Shared Direct2D Primitives (Fluent 2 & Airy Glass) ---

    fn fill_round(rt: &Surface, br: &ID2D1SolidColorBrush, r: D2D_RECT_F, rad: f32, c: Color) {
        if c.a <= 0.001 {
            return;
        }
        let d2d = c.to_d2d();
        unsafe {
            br.SetColor(&d2d);
            rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: rad,
                    radiusY: rad,
                },
                br,
            );
        }
    }

    fn stroke_round(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        rad: f32,
        c: Color,
        w: f32,
    ) {
        if c.a <= 0.001 {
            return;
        }
        let half = w * 0.5;
        let inset = rect_f(r.left + half, r.top + half, r.right - half, r.bottom - half);
        let d2d = c.to_d2d();
        unsafe {
            br.SetColor(&d2d);
            rt.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: inset,
                    radiusX: rad,
                    radiusY: rad,
                },
                br,
                w,
                None,
            );
        }
    }

    fn fill_grad_round(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        rad: f32,
        top_c: Color,
        bot_c: Color,
    ) {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: top_c.to_d2d(),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: bot_c.to_d2d(),
            },
        ];
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: pt_f(r.left, r.top),
            endPoint: pt_f(r.left, r.bottom),
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: rad,
            radiusY: rad,
        };
        if let Ok(grad) = rt.linear(&props, &stops) {
            unsafe {
                rt.FillRoundedRectangle(&rr, &grad);
            }
        } else {
            Self::fill_round(rt, br, r, rad, top_c);
        }
    }

    // Measure with exactly the same DirectWrite format and available width used by DrawText.
    fn text_metrics(
        &self,
        fmt: Option<&IDWriteTextFormat>,
        text: &str,
        width: f32,
    ) -> Option<windows::Win32::Graphics::DirectWrite::DWRITE_TEXT_METRICS> {
        let fmt = fmt?;
        let key = (
            windows_core::Interface::as_raw(fmt) as usize,
            width.to_bits(),
            text.to_owned(),
        );
        if let Some(metrics) = self.tf.measurements.borrow().get(&key).copied() {
            return Some(metrics);
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = Default::default();
        unsafe {
            let layout = self
                .dwrite_factory
                .as_ref()?
                .CreateTextLayout(&wide, fmt, width.max(1.0), 65536.0)
                .ok()?;
            layout.GetMetrics(&mut metrics).ok()?;
        }
        if text.len() <= 1024 {
            let mut cache = self.tf.measurements.borrow_mut();
            if cache.len() >= 256 {
                cache.clear();
            }
            cache.insert(key, metrics);
        }
        Some(metrics)
    }

    fn text_width(&self, fmt: Option<&IDWriteTextFormat>, text: &str) -> f32 {
        self.text_metrics(fmt, text, 65536.0)
            .map_or(0.0, |m| m.width.ceil() + 2.0)
    }

    fn text_height(
        &self,
        fmt: Option<&IDWriteTextFormat>,
        text: &str,
        width: f32,
        min: f32,
    ) -> f32 {
        self.text_metrics(fmt, text, width)
            .map_or(min, |m| min.max(m.height.ceil() + 2.0))
    }

    fn body_height(&self, text: &str, width: f32) -> f32 {
        self.text_height(
            self.tf.body_wrap.as_ref(),
            text,
            width,
            TypeScale::for_factor(self.env.text_scale).body_lh,
        )
    }

    fn caption_height(&self, text: &str, width: f32) -> f32 {
        self.text_height(
            self.tf.caption_wrap.as_ref(),
            text,
            width,
            TypeScale::for_factor(self.env.text_scale).caption_lh,
        )
    }

    fn wallpaper_label(&self, path: &str, width: f32) -> String {
        let mut lo = 6;
        let mut hi = path.chars().count().min(96);
        while lo < hi {
            let n = (lo + hi).div_ceil(2);
            if self.text_width(self.tf.caption.as_ref(), &truncate_middle_path(path, n)) <= width {
                lo = n;
            } else {
                hi = n - 1;
            }
        }
        truncate_middle_path(path, lo)
    }

    fn toast_height(&self, width: f32) -> f32 {
        (self.caption_height(&self.toast_text, width - 70.0) + 14.0).max(42.0)
    }

    fn toggle_height(&self, width: f32, label: &str, description: Option<&str>) -> f32 {
        let tw = (width - 56.0).max(40.0);
        let title = self.body_height(label, tw);
        if let Some(desc) = description {
            (title + 2.0 + self.caption_height(desc, tw) + 24.0).max(64.0)
        } else {
            (title + 16.0).max(38.0)
        }
    }

    fn draw_text(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        fmt: Option<&IDWriteTextFormat>,
        text: &str,
        r: D2D_RECT_F,
        c: Color,
    ) {
        let Some(fmt) = fmt else {
            return;
        };
        if text.is_empty() || r.right <= r.left || r.bottom <= r.top {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let d2d = c.to_d2d();
        unsafe {
            br.SetColor(&d2d);
            rt.DrawText(
                &wide,
                fmt,
                &r,
                br,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Draw numeric readouts with OpenType `tnum` tabular figures (Section 6.2).
    fn draw_tabular_text(
        &self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        fmt: Option<&IDWriteTextFormat>,
        text: &str,
        r: D2D_RECT_F,
        c: Color,
    ) {
        let (Some(dw), Some(fmt)) = (self.dwrite_factory.as_ref(), fmt) else {
            return;
        };
        if text.is_empty() || r.right <= r.left || r.bottom <= r.top {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        let w = (r.right - r.left).max(1.0);
        let h = (r.bottom - r.top).max(1.0);
        if let Ok(layout) = unsafe { dw.CreateTextLayout(&wide, fmt, w, h) } {
            if let Some(typo) = &self.tf.tabular {
                let range = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: wide.len() as u32,
                };
                unsafe {
                    let _ = layout.SetTypography(typo, range);
                }
            }
            let d2d = c.to_d2d();
            unsafe {
                br.SetColor(&d2d);
                rt.DrawTextLayout(
                    pt_f(r.left, r.top),
                    &layout,
                    br,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        } else {
            Self::draw_text(rt, br, Some(fmt), text, r, c);
        }
    }

    /// Calm Fluent 2 grouped surface (Section 4 & 6.1: radius 8 DIP, subtle tone difference,
    /// clean 1px border, subtle top light edge in dark/glass mode — no noisy double borders).
    fn draw_group_surface(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        pal: &ThemePalette,
        rad: f32,
    ) {
        let bg = if pal.transparent {
            pal.surface_glass
        } else {
            pal.surface
        };
        Self::fill_round(rt, br, r, rad, bg);
        let border = if pal.high_contrast {
            pal.edge
        } else {
            pal.divider
        };
        Self::stroke_round(rt, br, r, rad, border, 1.0);
        if !pal.high_contrast && (pal.transparent || pal.dark) {
            let d2d = pal.top_highlight.to_d2d();
            unsafe {
                br.SetColor(&d2d);
                rt.DrawLine(
                    pt_f(r.left + rad, r.top + 0.75),
                    pt_f(r.right - rad, r.top + 0.75),
                    br,
                    1.0,
                    None,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_contact_glows(
        &self,
        id: SurfaceId,
        rt: &Surface,
        r: D2D_RECT_F,
        rad: f32,
        key: u64,
        pal: &ThemePalette,
        on_accent: bool,
    ) {
        if pal.high_contrast || !self.decorative_motion_allowed() {
            return;
        }
        let pane = match id {
            SurfaceId::Flyout => &self.flyout_pane,
            SurfaceId::Main => &self.main_pane,
        };
        let glows: Vec<ContactGlow> = pane
            .glows
            .iter()
            .copied()
            .filter(|g| g.key == key)
            .collect();
        if glows.is_empty() {
            return;
        }
        let Some(factory) = self.d2d_factory.as_ref() else {
            return;
        };
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: rad,
            radiusY: rad,
        };
        let Ok(geom) = (unsafe { factory.CreateRoundedRectangleGeometry(&rr) }) else {
            return;
        };
        let Some(_layer) = Layer::push(rt, r, 1.0, Some(geom.into())) else {
            return;
        };
        let max_r = (r.right - r.left).hypot(r.bottom - r.top).max(36.0);
        let peak = if on_accent || pal.dark { 0.22 } else { 0.16 };
        for g in glows {
            let a = g.alpha(peak);
            if a <= 0.002 {
                continue;
            }
            // Strengthen the existing foreground contrast, even if several
            // contact effects overlap on the same button.
            let base = if on_accent == pal.dark {
                Color::rgba(1.0, 1.0, 1.0, a)
            } else {
                Color::rgba(0.0, 0.0, 0.0, a)
            };
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: base.to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.55,
                    color: base.with_alpha(a * 0.35).to_d2d(),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: base.with_alpha(0.0).to_d2d(),
                },
            ];
            let radius = g.radius(max_r);
            let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                center: pt_f(r.left + g.x, r.top + g.y),
                gradientOriginOffset: pt_f(0.0, 0.0),
                radiusX: radius,
                radiusY: radius,
            };
            if let Ok(grad) = rt.radial(&props, &stops) {
                unsafe {
                    rt.FillRectangle(&r, &grad);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_button(
        &mut self,
        id: SurfaceId,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        r: D2D_RECT_F,
        icon: Option<&str>,
        label: &str,
        accent_primary: bool,
        selected: bool,
        enabled: bool,
        action: ActionId,
        param: i32,
        a11y_name: Option<&str>,
    ) {
        let name = a11y_name.unwrap_or(label).to_string();
        let idx = self.register_hit(
            id,
            r,
            ControlKind::Button,
            action,
            param,
            enabled,
            selected,
            0.0,
            1.0,
            0.0,
            name,
            "",
        );
        let key = control_key(action, param);
        let motion = self.effective_motion();
        let (ht, pt) = {
            let pane = self.pane_mut(id);
            let hovered = enabled && pane.hover_index == Some(idx);
            let pressed = enabled && pane.pressed_key == Some(key);
            let h = pane
                .hover_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
            h.set_target(if hovered { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                h.snap(h.target);
            }
            let p = pane
                .press_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(0.0, 36.0, 0.002));
            p.set_target(if pressed { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                p.snap(p.target);
            }
            (h.value, p.value)
        };

        let rad = 4.0;
        let (bg, fg, border) = if !enabled && pal.high_contrast {
            (pal.surface, pal.text, pal.edge)
        } else if !enabled {
            (
                pal.surface
                    .with_alpha(if pal.transparent { 0.35 } else { 0.6 }),
                pal.muted,
                pal.divider,
            )
        } else if pal.high_contrast {
            if accent_primary || selected || ht > 0.5 || pt > 0.5 {
                (pal.accent, pal.on_accent, pal.edge)
            } else {
                (pal.raised, pal.button_text, pal.edge)
            }
        } else if accent_primary {
            let c = pal.accent_fill(ht, pt);
            (c, pal.on_accent, pal.top_highlight.with_alpha(0.20))
        } else if selected {
            let c = pal
                .selected
                .lerp(pal.hover, ht * 0.35)
                .lerp(pal.pressed, pt * 0.4);
            (c, pal.text, pal.accent)
        } else {
            let rest = if pal.transparent {
                pal.raised_glass
            } else {
                pal.raised
            };
            let hov = if pal.transparent {
                pal.hover_glass.over(rest)
            } else {
                pal.hover
            };
            let prs = if pal.transparent {
                pal.pressed_glass.over(rest)
            } else {
                pal.pressed
            };
            (rest.lerp(hov, ht).lerp(prs, pt), pal.text, pal.divider)
        };

        Self::fill_round(rt, br, r, rad, bg);
        self.draw_contact_glows(id, rt, r, rad, key, pal, accent_primary);
        Self::stroke_round(rt, br, r, rad, border, 1.0);

        // Selection marker (recognizable even in grayscale per Section 1 & 5.2!)
        if selected && !accent_primary {
            let ind_w = ((r.right - r.left) * 0.32).clamp(16.0, 28.0);
            let cx = (r.left + r.right) * 0.5;
            let bar = rect_f(cx - ind_w * 0.5, r.bottom - 3.0, cx + ind_w * 0.5, r.bottom);
            Self::fill_round(rt, br, bar, 1.5, pal.selection_marker());
        }

        if let Some(glyph) = icon {
            if label.is_empty() {
                Self::draw_text(rt, br, self.tf.icon_16.as_ref(), glyph, r, fg);
            } else {
                let icon_w = 22.0;
                let pad_l = 10.0;
                let ir = rect_f(r.left + pad_l, r.top, r.left + pad_l + icon_w, r.bottom);
                let tr_r = rect_f(ir.right + 4.0, r.top, r.right - 8.0, r.bottom);
                Self::draw_text(rt, br, self.tf.icon_16.as_ref(), glyph, ir, fg);
                Self::draw_text(rt, br, self.tf.body_wrap.as_ref(), label, tr_r, fg);
            }
        } else {
            Self::draw_text(rt, br, self.tf.center_caption.as_ref(), label, r, fg);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row(
        &mut self,
        id: SurfaceId,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        row_h: f32,
        label: &str,
        description: Option<&str>,
        checked: bool,
        enabled: bool,
        action: ActionId,
        param: i32,
    ) {
        let row_r = rect_f(x, y, x + w, y + row_h);
        let idx = self.register_hit(
            id,
            row_r,
            ControlKind::Toggle,
            action,
            param,
            enabled,
            checked,
            0.0,
            1.0,
            if checked { 1.0 } else { 0.0 },
            label,
            description.unwrap_or(""),
        );
        let key = control_key(action, param);
        let motion = self.effective_motion();
        let (ht, pt, tt) = {
            let pane = self.pane_mut(id);
            let hovered = enabled && pane.hover_index == Some(idx);
            let pressed = enabled && pane.pressed_key == Some(key);
            let h = pane
                .hover_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
            h.set_target(if hovered { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                h.snap(h.target);
            }
            let p = pane
                .press_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(0.0, 36.0, 0.002));
            p.set_target(if pressed { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                p.snap(p.target);
            }
            let t = pane
                .toggle_anim
                .entry(key)
                .or_insert_with(|| Spring::snappy_control(if checked { 1.0 } else { 0.0 }));
            t.set_target(if checked { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                t.snap(t.target);
            }
            (h.value, p.value, t.value.clamp(0.0, 1.0))
        };

        if enabled && ht > 0.01 && (!pal.high_contrast || ht > 0.5) {
            let hc = if pal.high_contrast {
                pal.hover
            } else if pal.transparent {
                pal.hover_glass.with_alpha(pal.hover_glass.a * ht)
            } else {
                pal.hover.with_alpha(ht)
            };
            Self::fill_round(rt, br, rect_f(x - 6.0, y, x + w + 6.0, y + row_h), 4.0, hc);
        }

        let text_w = (w - 56.0).max(40.0);
        let fg = if !enabled {
            pal.muted
        } else if pal.high_contrast && ht > 0.5 {
            pal.on_accent
        } else {
            pal.text
        };
        let sub_fg = if pal.high_contrast && ht > 0.5 {
            pal.on_accent
        } else {
            pal.muted
        };
        let title_h = self.body_height(label, text_w);
        let desc_h = description.map_or(0.0, |desc| self.caption_height(desc, text_w) + 2.0);
        let ty = y + (row_h - title_h - desc_h) * 0.5;
        Self::draw_text(
            rt,
            br,
            self.tf.body_wrap.as_ref(),
            label,
            rect_f(x, ty, x + text_w, ty + title_h),
            fg,
        );
        if let Some(desc) = description {
            Self::draw_text(
                rt,
                br,
                self.tf.caption_wrap.as_ref(),
                desc,
                rect_f(x, ty + title_h + 2.0, x + text_w, ty + title_h + desc_h),
                sub_fg,
            );
        }

        // Standard Windows 11 ToggleSwitch capsule (40x20 DIP, edge contrast >= 3:1 when off)
        let sw = 40.0;
        let sh = 20.0;
        let cy = y + row_h * 0.5;
        let tr = rect_f(x + w - sw, cy - sh * 0.5, x + w, cy + sh * 0.5);
        let (track, thumb_col, border) = pal.switch_colors(enabled, tt >= 0.5, ht > 0.5);
        Self::fill_round(rt, br, tr, sh * 0.5, track);
        Self::stroke_round(rt, br, tr, sh * 0.5, border, 1.0);
        let thumb_x = tr.left + 10.0 + (sw - 20.0) * tt;
        let base_r = 5.4 + 0.6 * tt + 0.4 * ht;
        let rx = base_r * (1.0 + 0.25 * pt);
        let d2d = thumb_col.to_d2d();
        unsafe {
            br.SetColor(&d2d);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(thumb_x, cy),
                    radiusX: rx,
                    radiusY: base_r,
                },
                br,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider(
        &mut self,
        id: SurfaceId,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        min_v: f32,
        max_v: f32,
        cur_v: f32,
        enabled: bool,
        show_zero_tick: bool,
        action: ActionId,
        a11y_name: &str,
        help_text: &str,
    ) {
        let hit_r = rect_f(x, y, x + w, y + 32.0);
        let idx = self.register_hit(
            id,
            hit_r,
            ControlKind::Slider,
            action,
            0,
            enabled,
            false,
            min_v,
            max_v,
            cur_v,
            a11y_name,
            help_text,
        );
        let key = control_key(action, 0);
        let motion = self.effective_motion();
        let target_t = if max_v > min_v {
            ((cur_v - min_v) / (max_v - min_v)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (t, ht, dragging) = {
            let pane = self.pane_mut(id);
            let drag = enabled
                && pane.dragging_slider
                && pane
                    .active_slider
                    .as_ref()
                    .is_some_and(|s| s.action == action);
            let hovered = enabled && (pane.hover_index == Some(idx) || drag);
            let val_s = pane
                .slider_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(target_t, 24.0, 0.001));
            if drag || motion == MotionStyle::Off {
                val_s.snap(target_t);
            } else {
                val_s.set_target(target_t);
            }
            let h = pane
                .hover_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
            h.set_target(if hovered { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                h.snap(h.target);
            }
            (val_s.value.clamp(0.0, 1.0), h.value, drag)
        };

        let cy = y + 16.0;
        let fill_x = x + t * w;
        // Track uses meaningful `edge` token (>= 3:1 contrast per Section 5.1 & 5.3!)
        Self::fill_round(
            rt,
            br,
            rect_f(x, cy - 2.0, x + w, cy + 2.0),
            2.0,
            if enabled { pal.edge } else { pal.divider },
        );
        if show_zero_tick && min_v < 0.0 && max_v > 0.0 {
            let zx = x + ((0.0 - min_v) / (max_v - min_v)) * w;
            let d2d = pal.edge.to_d2d();
            unsafe {
                br.SetColor(&d2d);
                rt.DrawLine(pt_f(zx, cy - 7.0), pt_f(zx, cy + 7.0), br, 1.0, None);
            }
        }
        if fill_x > x + 2.0 {
            Self::fill_round(
                rt,
                br,
                rect_f(x, cy - 2.0, fill_x, cy + 2.0),
                2.0,
                if enabled { pal.accent } else { pal.muted },
            );
        }

        let outer_r = 9.0 + 1.0 * ht;
        let inner_r = if dragging { 3.6 } else { 4.5 + 1.3 * ht };
        let thumb_bg = if pal.high_contrast {
            pal.surface
        } else {
            pal.raised
        };
        unsafe {
            let tb = thumb_bg.to_d2d();
            br.SetColor(&tb);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(fill_x, cy),
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                br,
            );
            let bd = pal.edge.to_d2d();
            br.SetColor(&bd);
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(fill_x, cy),
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                br,
                1.0,
                None,
            );
            let ac = (if enabled { pal.accent } else { pal.muted }).to_d2d();
            br.SetColor(&ac);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(fill_x, cy),
                    radiusX: inner_r,
                    radiusY: inner_r,
                },
                br,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_labeled_slider(
        &mut self,
        id: SurfaceId,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value_str: &str,
        min_v: f32,
        max_v: f32,
        cur_v: f32,
        enabled: bool,
        show_zero_tick: bool,
        action: ActionId,
        a11y_name: &str,
        help_text: &str,
    ) -> f32 {
        let ts = TypeScale::for_factor(self.env.text_scale);
        let value_w = ts.percent_width();
        let lbl_h = self.body_height(label, w - value_w - 8.0);
        Self::draw_text(
            rt,
            br,
            self.tf.body_wrap.as_ref(),
            label,
            rect_f(x, y, x + w - value_w - 8.0, y + lbl_h),
            if enabled { pal.text } else { pal.muted },
        );
        self.draw_tabular_text(
            rt,
            br,
            self.tf.right_body.as_ref(),
            value_str,
            rect_f(x + w - value_w, y, x + w, y + lbl_h),
            if enabled { pal.text } else { pal.muted },
        );
        self.draw_slider(
            id,
            rt,
            br,
            pal,
            x,
            y + lbl_h,
            w,
            min_v,
            max_v,
            cur_v,
            enabled,
            show_zero_tick,
            action,
            a11y_name,
            help_text,
        );
        lbl_h + 34.0
    }

    fn draw_focus_ring(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        hit: &HitRegion,
        clip_opt: Option<D2D_RECT_F>,
    ) {
        if hit.rect.right <= hit.rect.left || hit.rect.bottom <= hit.rect.top {
            return;
        }
        if let Some(clip) = clip_opt {
            unsafe {
                rt.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
            }
        }
        // Section 7.2: 2 DIP outer ring with 2 DIP gap in `focus` role (>= 3:1 contrast!)
        Self::stroke_round(
            rt,
            br,
            rect_f(
                hit.rect.left - 3.0,
                hit.rect.top - 3.0,
                hit.rect.right + 3.0,
                hit.rect.bottom + 3.0,
            ),
            6.0,
            pal.focus,
            2.0,
        );
        if clip_opt.is_some() {
            unsafe {
                rt.PopAxisAlignedClip();
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_scrollbar(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        motion: MotionStyle,
        pane: &mut PaneState,
        right_edge: f32,
        top: f32,
        bottom: f32,
        always_show: bool,
    ) {
        pane.sync_scrollbar(right_edge, always_show, motion);
        if pane.max_scroll <= 1.0 {
            return;
        }
        let a = if always_show {
            1.0
        } else {
            pane.scrollbar_alpha.value.clamp(0.0, 1.0)
        };
        if a <= 0.01 {
            return;
        }
        let view_h = (bottom - top).max(1.0);
        let thumb_h = scrollbar_thumb(view_h, pane.content_height);
        let ratio = (pane.scroll_y / pane.max_scroll.max(1.0)).clamp(0.0, 1.0);
        let thumb_y = top + 4.0 + ratio * (view_h - thumb_h - 8.0).max(0.0);
        let sb_w = pane.scrollbar_width.value.clamp(3.0, 6.0);
        let sb_r = rect_f(
            right_edge - 4.0 - sb_w,
            thumb_y,
            right_edge - 4.0,
            thumb_y + thumb_h,
        );
        Self::fill_round(rt, br, sb_r, sb_w * 0.5, pal.edge.with_alpha(a));
    }

    fn draw_inline_toast(
        &mut self,
        id: SurfaceId,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        r: D2D_RECT_F,
    ) {
        Self::draw_group_surface(rt, br, r, pal, 8.0);
        let (icon, col) = if self.toast_is_warning {
            (ICON_WARNING, pal.warning)
        } else {
            (ICON_CHECK, pal.success)
        };
        Self::draw_text(
            rt,
            br,
            self.tf.icon_16.as_ref(),
            icon,
            rect_f(r.left + 8.0, r.top, r.left + 32.0, r.bottom),
            col,
        );
        let msg = self.toast_text.clone();
        Self::draw_text(
            rt,
            br,
            self.tf.caption_wrap.as_ref(),
            &msg,
            rect_f(r.left + 34.0, r.top + 4.0, r.right - 36.0, r.bottom - 4.0),
            pal.text,
        );
        self.draw_button(
            id,
            rt,
            br,
            pal,
            rect_f(r.right - 34.0, r.top + 4.0, r.right - 4.0, r.bottom - 4.0),
            Some(ICON_DISMISS),
            "",
            false,
            false,
            true,
            ActionId::DismissToast,
            0,
            Some(tr("Скрыть уведомление", "Dismiss notification")),
        );
    }

    // =========================================================================
    // SURFACE 1: COMPACT SYSTEM TRAY FLYOUT (Section 3.3 — Object-first!)
    // =========================================================================

    fn paint_flyout(&mut self) {
        self.ensure_d2d_factories();
        let want_compose =
            !self.flyout_comp_failed && self.flyout_backdrop_ok && self.pal_target.transparent;
        if let Some(rt) = &self.flyout_rt
            && rt.composed() != want_compose
        {
            self.flyout_rt = None;
        }
        if self.flyout_rt.is_none() {
            let created = self.create_surface(self.flyout_hwnd, self.flyout_dpi, want_compose);
            if want_compose && created.as_ref().is_none_or(|rt| !rt.composed()) {
                self.flyout_comp_failed = true;
                apply_dwm_backdrop(self.flyout_hwnd, &self.solid_pal, DWMSBT_NONE);
                unsafe {
                    let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
                }
            }
            self.flyout_rt = created;
        }
        let Some(rt) = self.flyout_rt.clone() else {
            return;
        };
        let Ok(br) =
            (unsafe { rt.CreateSolidColorBrush(&Color::from_hex(0xFFFFFF).to_d2d(), None) })
        else {
            return;
        };

        let pal = if rt.composed() {
            self.pal
        } else {
            self.solid_pal
        };
        let snap = self.snap.clone();
        let ts = TypeScale::for_factor(self.env.text_scale);
        let size = unsafe { rt.GetSize() };
        let fw = size.width;
        let fh = size.height;
        let m = measure_flyout(self, fw);
        let pad = 16.0;
        let w = (fw - pad * 2.0).max(160.0);

        let focused = self
            .flyout_pane
            .focus_index
            .and_then(|i| self.flyout_pane.hits.get(i).cloned());
        self.flyout_pane.hits.clear();
        self.flyout_pane.clip_pane = 0;

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&pal.backdrop_clear.to_d2d()));
        }
        if !pal.high_contrast && pal.transparent {
            Self::fill_grad_round(
                &rt,
                &br,
                rect_f(0.0, 0.0, fw, fh),
                0.0,
                pal.wash_top,
                pal.wash_bottom,
            );
        }

        let footer_btn_h = m.footer_h;
        let footer_h = footer_btn_h + pad;
        let pinned = fh >= footer_h + 10.0 + pad + 96.0;
        let scroll_top = pad;
        let scroll_bottom = if pinned { fh - footer_h - 10.0 } else { fh };
        let pane = &mut self.flyout_pane;
        pane.max_scroll = (m.desired_h - fh).max(0.0);
        pane.scroll_y = pane.scroll_y.min(pane.max_scroll);
        pane.scroll_target = pane.scroll_target.min(pane.max_scroll);
        let clip_r = rect_f(0.0, scroll_top, fw, scroll_bottom);

        unsafe {
            rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        self.flyout_pane.clip_pane = 1;
        self.flyout_pane.clip_rect = clip_r;

        let mut y = scroll_top - self.flyout_pane.scroll_y;
        let disp: Option<&DisplaySnapshot> = snap.displays.get(self.selected_display);

        if let Some(d) = disp {
            let phys = &d.physical;
            let prof = &d.profile;

            // 1. Object Header: Display Name + Mode + Switcher (NO redundant app logo/title!)
            let hdr_h = m.name_h + 4.0 + m.meta_h;
            let switcher_w = m.switcher_w;
            let title_r = rect_f(pad, y, pad + w - switcher_w - 8.0, y + m.name_h);
            Self::draw_text(
                &rt,
                &br,
                self.tf.subtitle_wrap.as_ref(),
                &phys.friendly_name,
                title_r,
                pal.text,
            );
            Self::draw_text(
                &rt,
                &br,
                self.tf.caption_wrap.as_ref(),
                &m.meta,
                rect_f(pad, y + m.name_h + 4.0, pad + w, y + hdr_h),
                pal.muted,
            );

            if snap.displays.len() > 1 {
                let sw_r = rect_f(
                    pad + w - switcher_w,
                    y,
                    pad + w,
                    y + ts.subtitle_lh.max(32.0),
                );
                let sw_lbl = format!("{}/{}", self.selected_display + 1, snap.displays.len());
                self.draw_button(
                    SurfaceId::Flyout,
                    &rt,
                    &br,
                    &pal,
                    sw_r,
                    Some(if self.flyout_picker_open {
                        ICON_CHEVRON_UP
                    } else {
                        ICON_CHEVRON_DOWN
                    }),
                    &sw_lbl,
                    false,
                    self.flyout_picker_open,
                    true,
                    ActionId::ToggleFlyoutPicker,
                    0,
                    Some(tr("Выбрать другой дисплей", "Switch display")),
                );
            }
            y += hdr_h + 12.0;

            // Optional expandable Display Switcher (inside Flyout, anchored to tray edge!)
            if self.flyout_picker_open && snap.displays.len() > 1 {
                let row_h = m.picker_row_h;
                let box_h = snap.displays.len() as f32 * row_h + 8.0;
                Self::draw_group_surface(&rt, &br, rect_f(pad, y, pad + w, y + box_h), &pal, 8.0);
                let mut py = y + 4.0;
                for (i, item) in snap.displays.iter().enumerate() {
                    let rr = rect_f(pad + 4.0, py, pad + w - 4.0, py + row_h);
                    let sel = i == self.selected_display;
                    let bpct = (item.profile.brightness * 100.0).round() as i32;
                    let idx_hit = self.register_hit(
                        SurfaceId::Flyout,
                        rr,
                        ControlKind::ListItem,
                        ActionId::SelectDisplay,
                        i as i32,
                        true,
                        sel,
                        0.0,
                        1.0,
                        0.0,
                        format!("{}, {}%", item.physical.friendly_name, bpct),
                        "",
                    );
                    let hovered = self.flyout_pane.hover_index == Some(idx_hit);
                    if sel {
                        Self::fill_round(&rt, &br, rr, 4.0, pal.selected);
                        Self::fill_round(
                            &rt,
                            &br,
                            rect_f(rr.left + 2.0, rr.top + 7.0, rr.left + 5.0, rr.bottom - 7.0),
                            1.5,
                            pal.selection_marker(),
                        );
                    } else if hovered {
                        Self::fill_round(
                            &rt,
                            &br,
                            rr,
                            4.0,
                            if pal.transparent {
                                pal.hover_glass
                            } else {
                                pal.hover
                            },
                        );
                    }
                    let fg = if pal.high_contrast && (sel || hovered) {
                        pal.on_accent
                    } else {
                        pal.text
                    };
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.body_wrap.as_ref(),
                        &item.physical.friendly_name,
                        rect_f(
                            rr.left + 12.0,
                            rr.top,
                            rr.right - ts.percent_width() - 18.0,
                            rr.bottom,
                        ),
                        fg,
                    );
                    self.draw_tabular_text(
                        &rt,
                        &br,
                        self.tf.right_body.as_ref(),
                        &format!("{bpct} %"),
                        rect_f(
                            rr.right - ts.percent_width() - 10.0,
                            rr.top,
                            rr.right - 10.0,
                            rr.bottom,
                        ),
                        fg,
                    );
                    py += row_h;
                }
                y += box_h + 12.0;
            }

            // 2. Primary Group — Brightness (Hero tabular readout + slider + optional Sync)
            let bpct = (prof.brightness * 100.0).round() as i32;
            let sync_h = if snap.displays.len() > 1 {
                8.0 + m.sync_h
            } else {
                0.0
            };
            let card_h = 12.0 + m.label_h + ts.title_lh + 4.0 + 34.0 + sync_h + 12.0;
            Self::draw_group_surface(&rt, &br, rect_f(pad, y, pad + w, y + card_h), &pal, 8.0);
            let mut iy = y + 12.0;
            let lbl = if bpct < 0 {
                tr("Яркость · Ночное LUT", "Brightness · Night LUT")
            } else {
                tr("Яркость", "Brightness")
            };
            let value_x = pad + w - 14.0 - ts.brightness_width();
            let label_rect = if m.label_h > 0.0 {
                rect_f(pad + 14.0, iy, pad + w - 14.0, iy + m.label_h - 4.0)
            } else {
                rect_f(pad + 14.0, iy, value_x - 8.0, iy + ts.title_lh)
            };
            Self::draw_text(
                &rt,
                &br,
                self.tf.body_wrap.as_ref(),
                lbl,
                label_rect,
                pal.text,
            );
            iy += m.label_h;
            // Expressive hero value (`Title` 28/36 tabular-nums per Section 1 & 3.3!)
            self.draw_tabular_text(
                &rt,
                &br,
                self.tf.title_right.as_ref(),
                &format!("{bpct} %"),
                rect_f(value_x, iy, pad + w - 14.0, iy + ts.title_lh),
                pal.text,
            );
            iy += ts.title_lh + 4.0;
            let b_a11y = format!("{}, {}", tr("Яркость", "Brightness"), phys.friendly_name);
            self.draw_slider(
                SurfaceId::Flyout,
                &rt,
                &br,
                &pal,
                pad + 14.0,
                iy,
                w - 28.0,
                -0.5,
                1.0,
                prof.brightness,
                true,
                true,
                ActionId::SliderBrightness,
                &b_a11y,
                "",
            );
            iy += 34.0;
            if snap.displays.len() > 1 {
                let div_c = pal.divider.to_d2d();
                unsafe {
                    br.SetColor(&div_c);
                    rt.DrawLine(
                        pt_f(pad + 14.0, iy + 2.0),
                        pt_f(pad + w - 14.0, iy + 2.0),
                        &br,
                        1.0,
                        None,
                    );
                }
                iy += 8.0;
                self.draw_toggle_row(
                    SurfaceId::Flyout,
                    &rt,
                    &br,
                    &pal,
                    pad + 14.0,
                    iy,
                    w - 28.0,
                    m.sync_h,
                    tr("Синхронизировать все дисплеи", "Sync all displays"),
                    None,
                    snap.sync_brightness,
                    true,
                    ActionId::ToggleSyncBrightness,
                    0,
                );
            }
            y += card_h + 12.0;

            // 3. One Row of 3 Presets + explicit "Вручную" state (Section 3.3!)
            Self::draw_text(
                &rt,
                &br,
                self.tf.caption_strong.as_ref(),
                tr("Профиль", "Preset"),
                rect_f(pad, y, pad + w * 0.55, y + ts.body_lh),
                pal.muted,
            );
            if snap.active_preset.is_none() {
                Self::draw_text(
                    &rt,
                    &br,
                    self.tf.right_body.as_ref(),
                    tr("Вручную", "Manual"),
                    rect_f(pad + w * 0.55, y, pad + w, y + ts.body_lh),
                    pal.muted,
                );
            }
            y += ts.body_lh + 8.0;
            let p_h = (ts.body_lh + 18.0).max(38.0);
            let stack_presets = ts.stack_presets(w);
            let pw = (w - 16.0) / 3.0;
            let presets = [
                (PresetKind::Day, ICON_SUN, tr("День", "Day")),
                (PresetKind::Evening, ICON_MOON, tr("Вечер", "Evening")),
                (PresetKind::Gaming, ICON_GAME, tr("Игра", "Gaming")),
            ];
            for (i, (kind, icon, name)) in presets.iter().enumerate() {
                let pr = if stack_presets {
                    let py = y + i as f32 * (p_h + 6.0);
                    rect_f(pad, py, pad + w, py + p_h)
                } else {
                    rect_f(
                        pad + i as f32 * (pw + 8.0),
                        y,
                        pad + i as f32 * (pw + 8.0) + pw,
                        y + p_h,
                    )
                };
                self.draw_button(
                    SurfaceId::Flyout,
                    &rt,
                    &br,
                    &pal,
                    pr,
                    Some(icon),
                    name,
                    false,
                    snap.active_preset == Some(*kind),
                    true,
                    ActionId::ApplyPreset,
                    i as i32,
                    None,
                );
            }
            y += if stack_presets {
                p_h * 3.0 + 12.0 + 12.0
            } else {
                p_h + 12.0
            };

            // 4. Compact Quick Status (HDR toggle / Active Wallpaper summary — only when relevant)
            let has_hdr = phys.hdr_supported;
            let has_wp = prof.wallpaper_path.is_some();
            if has_hdr || has_wp {
                let hdr_h = m.hdr_h;
                let wp_h = if has_wp {
                    (ts.caption_lh + 14.0).max(28.0)
                } else {
                    0.0
                };
                let qh = 10.0 + hdr_h + wp_h + 8.0;
                Self::draw_group_surface(&rt, &br, rect_f(pad, y, pad + w, y + qh), &pal, 8.0);
                let mut qy = y + 8.0;
                if has_hdr {
                    self.draw_toggle_row(
                        SurfaceId::Flyout,
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        qy,
                        w - 28.0,
                        hdr_h,
                        "Windows HDR",
                        None,
                        phys.hdr_enabled,
                        true,
                        ActionId::ToggleHdr,
                        0,
                    );
                    qy += hdr_h;
                }
                if let Some(wp) = &prof.wallpaper_path {
                    let short = self.wallpaper_label(wp, w - 52.0);
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.icon_16.as_ref(),
                        ICON_VIDEO,
                        rect_f(pad + 14.0, qy, pad + 34.0, qy + wp_h),
                        pal.muted,
                    );
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption.as_ref(),
                        &short,
                        rect_f(pad + 38.0, qy, pad + w - 14.0, qy + wp_h),
                        pal.muted,
                    );
                }
                y += qh + 12.0;
            }
        } else {
            // Empty state (Section 7.3)
            let eh = 12.0 + m.empty_h + 8.0 + m.refresh_h + 12.0;
            Self::draw_group_surface(&rt, &br, rect_f(pad, y, pad + w, y + eh), &pal, 8.0);
            Self::draw_text(
                &rt,
                &br,
                self.tf.body_wrap.as_ref(),
                tr("Дисплеи не обнаружены", "No displays detected"),
                rect_f(pad + 12.0, y + 12.0, pad + w - 12.0, y + 12.0 + m.empty_h),
                pal.muted,
            );
            self.draw_button(
                SurfaceId::Flyout,
                &rt,
                &br,
                &pal,
                rect_f(
                    pad + 12.0,
                    y + 20.0 + m.empty_h,
                    pad + w - 12.0,
                    y + eh - 12.0,
                ),
                Some(ICON_REFRESH),
                tr("Проверить снова", "Check again"),
                false,
                false,
                true,
                ActionId::RefreshDisplays,
                0,
                None,
            );
            y += eh + 12.0;
        }

        if self.toast_visible {
            let th = self.toast_height(w);
            self.draw_inline_toast(
                SurfaceId::Flyout,
                &rt,
                &br,
                &pal,
                rect_f(pad, y, pad + w, y + th),
            );
            y += th + 10.0;
        }

        let footer_y = if pinned {
            self.flyout_pane.clip_pane = 0;
            unsafe {
                rt.PopAxisAlignedClip();
            }
            fh - footer_h
        } else {
            y + 10.0
        };
        self.flyout_pane.content_height = self.flyout_pane.max_scroll + scroll_bottom - scroll_top;

        // 5. Bottom Footer Command Bar ("Все дисплеи" + Settings gear)
        let div_c = pal.divider.to_d2d();
        unsafe {
            br.SetColor(&div_c);
            rt.DrawLine(
                pt_f(pad, footer_y - 4.0),
                pt_f(fw - pad, footer_y - 4.0),
                &br,
                1.0,
                None,
            );
        }
        let gear_w = 40.0;
        self.draw_button(
            SurfaceId::Flyout,
            &rt,
            &br,
            &pal,
            rect_f(
                pad,
                footer_y + 2.0,
                fw - pad - gear_w - 8.0,
                footer_y + 2.0 + footer_btn_h,
            ),
            Some(ICON_MONITOR),
            tr("Все дисплеи", "All displays"),
            false,
            false,
            true,
            ActionId::OpenMainDisplays,
            0,
            None,
        );
        self.draw_button(
            SurfaceId::Flyout,
            &rt,
            &br,
            &pal,
            rect_f(
                fw - pad - gear_w,
                footer_y + 2.0,
                fw - pad,
                footer_y + 2.0 + footer_btn_h,
            ),
            Some(ICON_SETTINGS),
            "",
            false,
            false,
            true,
            ActionId::OpenMainSettings,
            0,
            Some(tr("Настройки", "Settings")),
        );

        if !pinned {
            self.flyout_pane.clip_pane = 0;
            unsafe {
                rt.PopAxisAlignedClip();
            }
        }
        Self::draw_scrollbar(
            &rt,
            &br,
            &pal,
            self.effective_motion(),
            &mut self.flyout_pane,
            fw,
            scroll_top,
            scroll_bottom,
            self.env.always_show_scrollbars,
        );

        // Restore keyboard focus by identity
        self.flyout_pane.focus_index = focused.and_then(|old| {
            self.flyout_pane.hits.iter().position(|h| {
                h.enabled
                    && h.action == old.action
                    && h.param == old.param
                    && h.display_id == old.display_id
            })
        });
        if unsafe { GetFocus() } == self.flyout_hwnd
            && let Some(fi) = self.flyout_pane.focus_index
            && let Some(hit) = self.flyout_pane.hits.get(fi).cloned()
        {
            Self::draw_focus_ring(
                &rt,
                &br,
                &pal,
                &hit,
                (hit.scroll_pane != 0).then_some(clip_r),
            );
        }

        // Always commit foreground opacity 1.0 over Acrylic so text never separates from backdrop!
        if rt.finish(1.0).is_err() {
            self.flyout_rt = None;
            if rt.composed() {
                self.flyout_comp_failed = true;
                apply_dwm_backdrop(self.flyout_hwnd, &self.solid_pal, DWMSBT_NONE);
                unsafe {
                    let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
                }
            }
        }
        self.sync_uia_tree(SurfaceId::Flyout);
    }

    // =========================================================================
    // SURFACE 2: FULL RESIZABLE MAIN WINDOW (Mica, List-Details & Settings)
    // =========================================================================

    fn paint_main(&mut self) {
        self.ensure_d2d_factories();
        let want_compose =
            !self.main_comp_failed && self.main_backdrop_ok && self.pal_target.transparent;
        if let Some(rt) = &self.main_rt
            && rt.composed() != want_compose
        {
            self.main_rt = None;
        }
        if self.main_rt.is_none() {
            let created = self.create_surface(self.main_hwnd, self.main_dpi, want_compose);
            if want_compose && created.as_ref().is_none_or(|rt| !rt.composed()) {
                self.main_comp_failed = true;
                apply_dwm_backdrop(self.main_hwnd, &self.solid_pal, DWMSBT_NONE);
                unsafe {
                    let _ = InvalidateRect(Some(self.main_hwnd), None, false);
                }
            }
            self.main_rt = created;
        }
        let Some(rt) = self.main_rt.clone() else {
            return;
        };
        let Ok(br) =
            (unsafe { rt.CreateSolidColorBrush(&Color::from_hex(0xFFFFFF).to_d2d(), None) })
        else {
            return;
        };

        let pal = if rt.composed() {
            self.pal
        } else {
            self.solid_pal
        };
        let snap = self.snap.clone();
        let ts = TypeScale::for_factor(self.env.text_scale);
        let size = unsafe { rt.GetSize() };
        let mw = size.width;
        let mh = size.height;
        let lay = MainLayout::compute(mw, mh, self.env.text_scale);

        let focused = self
            .main_pane
            .focus_index
            .and_then(|i| self.main_pane.hits.get(i).cloned());
        self.main_pane.hits.clear();
        self.main_list_rect = D2D_RECT_F::default();
        self.main_pane.clip_pane = 0;

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&pal.backdrop_clear.to_d2d()));
        }
        if !pal.high_contrast && pal.transparent {
            Self::fill_grad_round(
                &rt,
                &br,
                rect_f(0.0, 0.0, mw, mh),
                0.0,
                pal.wash_top,
                pal.wash_bottom,
            );
        }

        // --- Top Shared Header (Section 3.1: Refresh on the exact same line as Page Title!) ---
        let hy = lay.pad * 0.75;
        let btn_h = (ts.body_lh + 14.0).max(34.0);
        let btn_y = hy + (lay.header_h - btn_h) * 0.5;
        let labeled_w = 44.0
            + [
                tr("Дисплеи", "Displays"),
                tr("Обновить", "Refresh"),
                tr("Настройки", "Settings"),
            ]
            .iter()
            .map(|label| self.text_width(self.tf.body.as_ref(), label))
            .fold(72.0, f32::max);
        let compact = mw - 2.0 * lay.pad < 2.0 * labeled_w + 16.0 + 5.3 * ts.title_sz;
        let back_w = if compact { 38.0 } else { labeled_w };
        let back_name = tr("Дисплеи", "Displays");
        let back_label = if compact { "" } else { back_name };
        let page_font = |text: &str, width: f32| {
            if self.text_width(self.tf.title.as_ref(), text) <= width {
                self.tf.title.clone()
            } else {
                self.tf.subtitle.clone()
            }
        };
        let display_font = page_font(back_name, mw - 2.0 * (lay.pad + back_w) - 16.0);
        let settings_font = page_font(
            tr("Настройки", "Settings"),
            mw - 2.0 * lay.pad - back_w - 16.0,
        );
        match self.main_page {
            MainPage::Displays => {
                if !lay.two_column && self.narrow_show_details {
                    self.draw_button(
                        SurfaceId::Main,
                        &rt,
                        &br,
                        &pal,
                        rect_f(lay.pad, btn_y, lay.pad + back_w, btn_y + btn_h),
                        Some(ICON_BACK),
                        back_label,
                        false,
                        false,
                        true,
                        ActionId::BackToNarrowList,
                        0,
                        Some(back_name),
                    );
                    let title = snap
                        .displays
                        .get(self.selected_display)
                        .map_or(tr("Дисплей", "Display"), |d| {
                            d.physical.friendly_name.as_str()
                        });
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.subtitle.as_ref(),
                        title,
                        rect_f(
                            lay.pad + back_w + 12.0,
                            hy,
                            mw - lay.pad - 46.0,
                            hy + lay.header_h,
                        ),
                        pal.text,
                    );
                    self.draw_button(
                        SurfaceId::Main,
                        &rt,
                        &br,
                        &pal,
                        rect_f(mw - lay.pad - 38.0, btn_y, mw - lay.pad, btn_y + btn_h),
                        Some(ICON_SETTINGS),
                        "",
                        false,
                        false,
                        true,
                        ActionId::OpenMainSettings,
                        0,
                        Some(tr("Настройки", "Settings")),
                    );
                } else {
                    let ref_w = if compact { 38.0 } else { labeled_w };
                    let set_w = if compact { 38.0 } else { labeled_w };
                    let right_reserve = ref_w + set_w + 16.0;
                    Self::draw_text(
                        &rt,
                        &br,
                        display_font.as_ref(),
                        tr("Дисплеи", "Displays"),
                        rect_f(lay.pad, hy, mw - lay.pad - right_reserve, hy + lay.header_h),
                        pal.text,
                    );
                    self.draw_button(
                        SurfaceId::Main,
                        &rt,
                        &br,
                        &pal,
                        rect_f(
                            mw - lay.pad - set_w - 8.0 - ref_w,
                            btn_y,
                            mw - lay.pad - set_w - 8.0,
                            btn_y + btn_h,
                        ),
                        Some(ICON_REFRESH),
                        if compact {
                            ""
                        } else {
                            tr("Обновить", "Refresh")
                        },
                        false,
                        false,
                        true,
                        ActionId::RefreshDisplays,
                        0,
                        Some(tr("Обновить список дисплеев", "Refresh displays")),
                    );
                    self.draw_button(
                        SurfaceId::Main,
                        &rt,
                        &br,
                        &pal,
                        rect_f(mw - lay.pad - set_w, btn_y, mw - lay.pad, btn_y + btn_h),
                        Some(ICON_SETTINGS),
                        if compact {
                            ""
                        } else {
                            tr("Настройки", "Settings")
                        },
                        false,
                        false,
                        true,
                        ActionId::OpenMainSettings,
                        0,
                        Some(tr("Настройки", "Settings")),
                    );
                }
            }
            MainPage::Settings => {
                self.draw_button(
                    SurfaceId::Main,
                    &rt,
                    &br,
                    &pal,
                    rect_f(lay.pad, btn_y, lay.pad + back_w, btn_y + btn_h),
                    Some(ICON_BACK),
                    back_label,
                    false,
                    false,
                    true,
                    ActionId::BackToDisplays,
                    0,
                    Some(back_name),
                );
                Self::draw_text(
                    &rt,
                    &br,
                    settings_font.as_ref(),
                    tr("Настройки", "Settings"),
                    rect_f(lay.pad + back_w + 16.0, hy, mw - lay.pad, hy + lay.header_h),
                    pal.text,
                );
            }
        }

        // --- Body ---
        match self.main_page {
            MainPage::Displays => self.paint_main_displays(&rt, &br, &pal, &snap, &lay, &ts, mw),
            MainPage::Settings => self.paint_main_settings(&rt, &br, &pal, &snap, &lay, &ts, mw),
        }

        // Restore keyboard focus ring
        self.main_pane.focus_index = focused.and_then(|old| {
            self.main_pane.hits.iter().position(|h| {
                h.enabled
                    && h.action == old.action
                    && h.param == old.param
                    && h.display_id == old.display_id
            })
        });
        if let Some(action) = self.focus_after_navigation.take()
            && let Some(i) = self.main_pane.hits.iter().position(|h| {
                h.action == action
                    && h.enabled
                    && (action != ActionId::SelectDisplay
                        || h.param as usize == self.selected_display)
            })
        {
            self.focus_hit(SurfaceId::Main, i);
        }
        if unsafe { GetFocus() } == self.main_hwnd
            && let Some(fi) = self.main_pane.focus_index
            && let Some(hit) = self.main_pane.hits.get(fi).cloned()
        {
            let clip_opt = match hit.scroll_pane {
                1 => Some(rect_f(
                    if self.main_page == MainPage::Settings {
                        0.0
                    } else {
                        lay.details_x - 4.0
                    },
                    lay.content_top,
                    mw,
                    lay.content_top + lay.content_h,
                )),
                2 => Some(self.main_list_rect),
                _ => None,
            };
            Self::draw_focus_ring(&rt, &br, &pal, &hit, clip_opt);
        }

        if rt.finish(1.0).is_err() {
            self.main_rt = None;
            if rt.composed() {
                self.main_comp_failed = true;
                apply_dwm_backdrop(self.main_hwnd, &self.solid_pal, DWMSBT_NONE);
                unsafe {
                    let _ = InvalidateRect(Some(self.main_hwnd), None, false);
                }
            }
        }
        self.sync_uia_tree(SurfaceId::Main);
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_main_displays(
        &mut self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        snap: &EngineSnapshot,
        lay: &MainLayout,
        ts: &TypeScale,
        mw: f32,
    ) {
        let top = lay.content_top;
        let bottom = top + lay.content_h;

        // 1. Display List Column (shown in Two-Column mode OR Narrow List mode)
        if lay.two_column || !self.narrow_show_details {
            let lx = lay.pad;
            let lw = lay.list_w;
            let list_r = rect_f(lx, top, lx + lw, bottom);
            self.main_list_rect = list_r;
            Self::draw_group_surface(rt, br, list_r, pal, 8.0);

            unsafe {
                rt.PushAxisAlignedClip(&list_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            self.main_pane.clip_pane = 2;
            self.main_pane.clip_rect = list_r;

            // Keep a uniform stride for the animated selection marker, but give each label room to wrap.
            let value_w = ts.percent_width();
            let stacked = lw - value_w - 70.0 < 6.0 * ts.body_sz;
            let name_w = lw - 52.0 - if stacked { 12.0 } else { value_w + 18.0 };
            let sub_w = lw - 52.0 - if lay.two_column { 12.0 } else { 26.0 };
            let display_title = |d: &DisplaySnapshot| {
                if d.physical.is_primary {
                    format!("{} ★", d.physical.friendly_name)
                } else {
                    d.physical.friendly_name.clone()
                }
            };
            let display_status = |d: &DisplaySnapshot| {
                format!(
                    "{} · {}",
                    d.physical.current_mode.short_label(),
                    if d.physical.ddc_available {
                        "DDC/CI"
                    } else if d.physical.is_builtin {
                        "LCD"
                    } else {
                        "LUT"
                    }
                )
            };
            let name_h = snap
                .displays
                .iter()
                .map(|d| self.body_height(&display_title(d), name_w))
                .fold(ts.body_lh, f32::max);
            let sub_h = snap
                .displays
                .iter()
                .map(|d| self.caption_height(&display_status(d), sub_w))
                .fold(ts.caption_lh, f32::max);
            let row_h = name_h + sub_h + 22.0 + if stacked { ts.body_lh + 2.0 } else { 0.0 };
            let total_h = snap.displays.len() as f32 * (row_h + 4.0) + 12.0;
            self.main_list_max_scroll = (total_h - lay.content_h).max(0.0);
            self.main_list_scroll = self.main_list_scroll.clamp(0.0, self.main_list_max_scroll);
            if snap.displays.is_empty() {
                let empty = tr("Внешние дисплеи не подключены", "No displays detected");
                let empty_h = self.body_height(empty, lw - 32.0);
                let check_h =
                    self.body_height(tr("Проверить снова", "Check again"), lw - 76.0) + 14.0;
                Self::draw_text(
                    rt,
                    br,
                    self.tf.body_wrap.as_ref(),
                    empty,
                    rect_f(lx + 16.0, top + 20.0, lx + lw - 16.0, top + 20.0 + empty_h),
                    pal.muted,
                );
                self.draw_button(
                    SurfaceId::Main,
                    rt,
                    br,
                    pal,
                    rect_f(
                        lx + 16.0,
                        top + 28.0 + empty_h,
                        lx + lw - 16.0,
                        top + 28.0 + empty_h + check_h,
                    ),
                    Some(ICON_REFRESH),
                    tr("Проверить снова", "Check again"),
                    false,
                    false,
                    true,
                    ActionId::RefreshDisplays,
                    0,
                    None,
                );
                self.main_list_max_scroll = 0.0;
            } else {
                // Smoothly sliding 3 DIP vertical accent selection marker (Section 7.1 & 8)
                let ly0 = top + 6.0 - self.main_list_scroll;
                for (i, d) in snap.displays.iter().enumerate() {
                    let ry = ly0 + i as f32 * (row_h + 4.0);
                    let rr = rect_f(lx + 6.0, ry, lx + lw - 6.0, ry + row_h);
                    let sel = i == self.selected_display;
                    let bpct = (d.profile.brightness * 100.0).round() as i32;
                    let idx_hit = self.register_hit(
                        SurfaceId::Main,
                        rr,
                        ControlKind::ListItem,
                        ActionId::SelectDisplay,
                        i as i32,
                        true,
                        sel,
                        0.0,
                        1.0,
                        0.0,
                        format!(
                            "{}, {}, {}%",
                            d.physical.friendly_name,
                            d.physical.current_mode.label(),
                            bpct
                        ),
                        "",
                    );
                    let hovered = self.main_pane.hover_index == Some(idx_hit);
                    if sel {
                        Self::fill_round(rt, br, rr, 4.0, pal.selected);
                    } else if hovered {
                        Self::fill_round(
                            rt,
                            br,
                            rr,
                            4.0,
                            if pal.transparent {
                                pal.hover_glass
                            } else {
                                pal.hover
                            },
                        );
                    }
                    let fg = if pal.high_contrast && (sel || hovered) {
                        pal.on_accent
                    } else {
                        pal.text
                    };
                    let sub_fg = if pal.high_contrast && (sel || hovered) {
                        pal.on_accent
                    } else {
                        pal.muted
                    };

                    Self::draw_text(
                        rt,
                        br,
                        self.tf.icon_20.as_ref(),
                        ICON_MONITOR,
                        rect_f(rr.left + 10.0, rr.top, rr.left + 36.0, rr.bottom),
                        if sel && !pal.high_contrast {
                            pal.accent
                        } else {
                            fg
                        },
                    );
                    let title_top = rr.top + 9.0;
                    let status_top = title_top + name_h + 4.0;
                    let value_top = if stacked {
                        status_top + sub_h + 2.0
                    } else {
                        title_top
                    };
                    Self::draw_text(
                        rt,
                        br,
                        self.tf.body_wrap.as_ref(),
                        &display_title(d),
                        rect_f(
                            rr.left + 40.0,
                            title_top,
                            rr.left + 40.0 + name_w,
                            title_top + name_h,
                        ),
                        fg,
                    );
                    Self::draw_text(
                        rt,
                        br,
                        self.tf.caption_wrap.as_ref(),
                        &display_status(d),
                        rect_f(
                            rr.left + 40.0,
                            status_top,
                            rr.left + 40.0 + sub_w,
                            status_top + sub_h,
                        ),
                        sub_fg,
                    );
                    self.draw_tabular_text(
                        rt,
                        br,
                        self.tf.right_body.as_ref(),
                        &format!("{bpct} %"),
                        rect_f(
                            rr.right - value_w - 10.0,
                            value_top,
                            rr.right - 10.0,
                            value_top + ts.body_lh,
                        ),
                        fg,
                    );
                    if !lay.two_column {
                        Self::draw_text(
                            rt,
                            br,
                            self.tf.icon_16.as_ref(),
                            ICON_CHEVRON_RIGHT,
                            rect_f(
                                rr.right - 22.0,
                                status_top,
                                rr.right - 6.0,
                                status_top + sub_h,
                            ),
                            sub_fg,
                        );
                    }
                }
                // Flowing 3 DIP accent marker pill
                let mp = self
                    .main_list_marker
                    .value
                    .clamp(0.0, (snap.displays.len() - 1) as f32);
                let my = ly0 + mp * (row_h + 4.0);
                let marker = rect_f(lx + 8.0, my + 10.0, lx + 11.0, my + row_h - 10.0);
                Self::fill_round(rt, br, marker, 1.5, pal.selection_marker());
            }
            self.main_pane.clip_pane = 0;
            unsafe {
                rt.PopAxisAlignedClip();
            }
        }

        // 2. Right Details Column (Two-Column mode OR Narrow Details mode)
        if !lay.two_column && !self.narrow_show_details {
            self.main_pane.content_height = 0.0;
            self.main_pane.max_scroll = 0.0;
            self.main_pane.scroll_y = 0.;
            self.main_pane.scroll_target = 0.;
            return;
        }

        let dx = lay.details_x;
        let dw = lay.details_w;
        let clip_r = rect_f(dx - 4.0, top, mw, bottom);
        unsafe {
            rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        self.main_pane.clip_pane = 1;
        self.main_pane.clip_rect = clip_r;

        if snap.displays.get(self.selected_display).is_none() {
            self.main_pane.scroll_target = 0.0;
            self.main_pane.scroll_y = 0.0;
        }
        let mut y = top - self.main_pane.scroll_y;

        if self.toast_visible {
            let th = self.toast_height(dw);
            self.draw_inline_toast(SurfaceId::Main, rt, br, pal, rect_f(dx, y, dx + dw, y + th));
            y += th + 12.0;
        }

        let Some(d) = snap.displays.get(self.selected_display) else {
            let empty = tr(
                "Выберите дисплей для настройки",
                "Select a display to configure",
            );
            let h = self.text_height(self.tf.center_body.as_ref(), empty, dw - 32.0, 56.0) + 32.0;
            Self::draw_group_surface(rt, br, rect_f(dx, y, dx + dw, y + h), pal, 8.0);
            Self::draw_text(
                rt,
                br,
                self.tf.center_body.as_ref(),
                empty,
                rect_f(dx + 16.0, y, dx + dw - 16.0, y + h),
                pal.muted,
            );
            self.main_pane.content_height = y - top + h;
            self.main_pane.max_scroll = 0.0;
            self.main_pane.clip_pane = 0;
            unsafe {
                rt.PopAxisAlignedClip();
            }
            return;
        };

        let phys = &d.physical;
        let prof = &d.profile;
        let pad_in = 16.0;
        let iw = (dw - pad_in * 2.0).max(160.0);
        // --- Object Summary Bar ---
        let primary_w = self.text_width(
            self.tf.center_caption.as_ref(),
            tr("Сделать основным", "Make Main"),
        ) + 16.0;
        let stack_main_btn = !phys.is_primary && (dw < 204.0 + primary_w || ts.factor > 1.35);
        let main_btn_w = if phys.is_primary {
            0.0
        } else if stack_main_btn {
            dw.min(primary_w.max(156.0))
        } else {
            primary_w.max(156.0)
        };
        let sum_text_right = if !phys.is_primary && !stack_main_btn {
            dx + dw - main_btn_w - 8.0
        } else {
            dx + dw
        };
        let status_line = format!(
            "{} · {}{}",
            phys.current_mode.label(),
            if phys.is_primary {
                tr("Основной", "Main")
            } else if phys.is_builtin {
                tr("Встроенный", "Built-in")
            } else {
                tr("Внешний", "External")
            },
            if phys.hdr_enabled { " · HDR" } else { "" }
        );
        let name_h = self.text_height(
            self.tf.subtitle_wrap.as_ref(),
            &phys.friendly_name,
            sum_text_right - dx,
            ts.subtitle_lh,
        );
        let sum_base_h = name_h + 4.0 + self.caption_height(&status_line, sum_text_right - dx);
        let main_btn_h = ts.caption_lh + 18.0;
        let sum_h = sum_base_h
            + if stack_main_btn {
                main_btn_h + 8.0
            } else {
                0.0
            };
        Self::draw_text(
            rt,
            br,
            self.tf.subtitle_wrap.as_ref(),
            &phys.friendly_name,
            rect_f(dx, y, sum_text_right, y + name_h),
            pal.text,
        );
        Self::draw_text(
            rt,
            br,
            self.tf.caption_wrap.as_ref(),
            &status_line,
            rect_f(dx, y + name_h + 2.0, sum_text_right, y + sum_base_h),
            pal.muted,
        );
        if !phys.is_primary {
            let btn_r = if stack_main_btn {
                rect_f(
                    dx,
                    y + sum_base_h + 4.0,
                    dx + main_btn_w,
                    y + sum_base_h + 4.0 + main_btn_h,
                )
            } else {
                rect_f(dx + dw - main_btn_w, y + 6.0, dx + dw, y + 6.0 + main_btn_h)
            };
            self.draw_button(
                SurfaceId::Main,
                rt,
                br,
                pal,
                btn_r,
                None,
                tr("Сделать основным", "Make Main"),
                false,
                false,
                true,
                ActionId::MakePrimary,
                0,
                None,
            );
        }
        y += sum_h + 12.0;

        // --- Group 1: Brightness & Presets ---
        let bpct = (prof.brightness * 100.0).round() as i32;
        let p_btn_h = (ts.body_lh + 16.0).max(38.0);
        let value_w = ts.brightness_width();
        let readout_w = value_w + 80.0;
        let longest = tr("Яркость · Ночное LUT", "Brightness · Night LUT");
        let stack_b_hdr = iw < readout_w + self.text_width(self.tf.body.as_ref(), longest) + 8.0;
        let label_h = self.body_height(longest, iw);
        let b_hdr_h = if stack_b_hdr {
            label_h + 4.0 + ts.title_lh
        } else {
            ts.title_lh
        };
        let stack_presets = ts.stack_presets(iw);
        let presets_h = if stack_presets {
            p_btn_h * 3.0 + 12.0
        } else {
            p_btn_h
        };
        let sync_label = tr(
            "Синхронизировать яркость всех дисплеев",
            "Sync brightness across displays",
        );
        let sync_h = self.toggle_height(iw, sync_label, None);
        let sync_extra = if snap.displays.len() > 1 {
            sync_h + 6.0
        } else {
            0.0
        };
        let g1_h = pad_in
            + b_hdr_h
            + 8.0
            + 34.0
            + sync_extra
            + 14.0
            + ts.body_lh
            + 8.0
            + presets_h
            + pad_in;
        Self::draw_group_surface(rt, br, rect_f(dx, y, dx + dw, y + g1_h), pal, 8.0);
        let mut gy = y + pad_in;
        let b_lbl = if bpct < 0 {
            tr("Яркость · Ночное LUT", "Brightness · Night LUT")
        } else if phys.ddc_available && prof.ddc_enabled {
            tr("Яркость · DDC/CI", "Brightness · DDC/CI")
        } else if phys.is_builtin {
            tr("Яркость · LCD", "Brightness · LCD")
        } else {
            tr("Яркость", "Brightness")
        };
        let readout_y = if stack_b_hdr {
            Self::draw_text(
                rt,
                br,
                self.tf.body_wrap.as_ref(),
                b_lbl,
                rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + label_h),
                pal.text,
            );
            gy + label_h + 4.0
        } else {
            Self::draw_text(
                rt,
                br,
                self.tf.body_wrap.as_ref(),
                b_lbl,
                rect_f(
                    dx + pad_in,
                    gy,
                    dx + dw - pad_in - readout_w - 8.0,
                    gy + ts.title_lh,
                ),
                pal.text,
            );
            gy
        };
        // Precision -/+ buttons + Hero tabular readout
        let step_w = 32.0;
        let step_h = ts.caption_lh.max(32.0);
        let step_y = readout_y + (ts.title_lh - step_h) * 0.5;
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(
                dx + dw - pad_in - readout_w,
                step_y,
                dx + dw - pad_in - readout_w + step_w,
                step_y + step_h,
            ),
            None,
            "−",
            false,
            false,
            true,
            ActionId::StepBrightness,
            -1,
            Some(tr("Уменьшить яркость на 5%", "Decrease brightness 5%")),
        );
        self.draw_tabular_text(
            rt,
            br,
            self.tf.title_right.as_ref(),
            &format!("{bpct} %"),
            rect_f(
                dx + dw - pad_in - 40.0 - value_w,
                readout_y,
                dx + dw - pad_in - 40.0,
                readout_y + ts.title_lh,
            ),
            pal.text,
        );
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(
                dx + dw - pad_in - step_w,
                step_y,
                dx + dw - pad_in,
                step_y + step_h,
            ),
            None,
            "+",
            false,
            false,
            true,
            ActionId::StepBrightness,
            1,
            Some(tr("Увеличить яркость на 5%", "Increase brightness 5%")),
        );
        gy += b_hdr_h + 6.0;
        let b_a11y = format!("{}, {}", tr("Яркость", "Brightness"), phys.friendly_name);
        self.draw_slider(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            -0.5,
            1.0,
            prof.brightness,
            true,
            true,
            ActionId::SliderBrightness,
            &b_a11y,
            "",
        );
        gy += 34.0;
        if snap.displays.len() > 1 {
            gy += 4.0;
            self.draw_toggle_row(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                sync_h,
                sync_label,
                None,
                snap.sync_brightness,
                true,
                ActionId::ToggleSyncBrightness,
                0,
            );
            gy += sync_h + 2.0;
        }
        gy += 10.0;
        Self::draw_text(
            rt,
            br,
            self.tf.caption_strong.as_ref(),
            tr("Профиль", "Preset"),
            rect_f(dx + pad_in, gy, dx + pad_in + iw * 0.5, gy + ts.body_lh),
            pal.muted,
        );
        if snap.active_preset.is_none() {
            Self::draw_text(
                rt,
                br,
                self.tf.right_body.as_ref(),
                tr("Вручную", "Manual"),
                rect_f(
                    dx + pad_in + iw * 0.5,
                    gy,
                    dx + dw - pad_in,
                    gy + ts.body_lh,
                ),
                pal.muted,
            );
        }
        gy += ts.body_lh + 8.0;
        let pw = (iw - 16.0) / 3.0;
        for (i, (kind, icon, name)) in [
            (PresetKind::Day, ICON_SUN, tr("День", "Day")),
            (PresetKind::Evening, ICON_MOON, tr("Вечер", "Evening")),
            (PresetKind::Gaming, ICON_GAME, tr("Игра", "Gaming")),
        ]
        .iter()
        .enumerate()
        {
            let pr = if stack_presets {
                let py = gy + i as f32 * (p_btn_h + 6.0);
                rect_f(dx + pad_in, py, dx + pad_in + iw, py + p_btn_h)
            } else {
                rect_f(
                    dx + pad_in + i as f32 * (pw + 8.0),
                    gy,
                    dx + pad_in + i as f32 * (pw + 8.0) + pw,
                    gy + p_btn_h,
                )
            };
            self.draw_button(
                SurfaceId::Main,
                rt,
                br,
                pal,
                pr,
                Some(icon),
                name,
                false,
                snap.active_preset == Some(*kind),
                true,
                ActionId::ApplyPreset,
                i as i32,
                None,
            );
        }
        y += g1_h + 16.0;

        // --- Group 2: Display Mode (HDR, Refresh Rate, Rotation, Dim on Lock) ---
        let rates: Vec<u32> = phys
            .available_modes
            .iter()
            .filter(|m| {
                m.width == phys.current_mode.width
                    && m.height == phys.current_mode.height
                    && m.orientation == phys.current_mode.orientation
            })
            .map(|m| m.refresh_hz)
            .collect();
        let rates = refresh_choices(rates, phys.current_mode.refresh_hz);
        let hdr_desc = if phys.hdr_supported {
            None
        } else {
            Some(tr(
                "Переключение HDR не поддерживается этим дисплеем",
                "HDR toggle is not supported by this display",
            ))
        };
        let chip_h = (ts.caption_lh + 16.0).max(32.0);
        let rate_width = rates
            .iter()
            .map(|hz| {
                self.text_width(
                    self.tf.center_caption.as_ref(),
                    &format!("{hz} {}", tr("Гц", "Hz")),
                ) + 16.0
            })
            .fold(72.0, f32::max);
        let rate_cols = ButtonGrid::fit(iw, rates.len().min(5), rate_width, chip_h).cols;
        let rate_rows = rates.len().div_ceil(rate_cols).max(1);
        let orientation = ButtonGrid::fit(iw, 4, 2.5 * ts.caption_sz + 16.0, chip_h);
        let hdr_row_h = self.toggle_height(iw, "Windows HDR", hdr_desc);
        let dim_label = tr("Затемнять при блокировке экрана", "Dim on lock screen");
        let dim_h = self.toggle_height(iw, dim_label, None);
        let g2_h = pad_in
            + ts.body_lh
            + 8.0
            + hdr_row_h
            + 12.0
            + ts.caption_lh
            + 6.0
            + rate_rows as f32 * (chip_h + 8.0)
            + 8.0
            + ts.caption_lh
            + 6.0
            + orientation.height
            + 10.0
            + dim_h
            + pad_in;
        Self::draw_group_surface(rt, br, rect_f(dx, y, dx + dw, y + g2_h), pal, 8.0);
        let mut gy = y + pad_in;
        Self::draw_text(
            rt,
            br,
            self.tf.body_strong.as_ref(),
            tr("Режим экрана", "Display Mode"),
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.body_lh),
            pal.text,
        );
        gy += ts.body_lh + 8.0;
        self.draw_toggle_row(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            hdr_row_h,
            "Windows HDR",
            hdr_desc,
            phys.hdr_enabled,
            phys.hdr_supported,
            ActionId::ToggleHdr,
            0,
        );
        gy += hdr_row_h + 12.0;

        Self::draw_text(
            rt,
            br,
            self.tf.caption_strong.as_ref(),
            tr("Частота обновления", "Refresh Rate"),
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.caption_lh),
            pal.muted,
        );
        gy += ts.caption_lh + 6.0;
        if !rates.is_empty() {
            let cols = rates.len().min(rate_cols);
            let rw = (iw - 8.0 * (cols - 1) as f32) / cols as f32;
            for (i, &hz) in rates.iter().enumerate() {
                let rx = dx + pad_in + (i % cols) as f32 * (rw + 8.0);
                let ry = gy + (i / cols) as f32 * (chip_h + 8.0);
                self.draw_button(
                    SurfaceId::Main,
                    rt,
                    br,
                    pal,
                    rect_f(rx, ry, rx + rw, ry + chip_h),
                    None,
                    &format!("{hz} {}", tr("Гц", "Hz")),
                    false,
                    hz == phys.current_mode.refresh_hz,
                    true,
                    ActionId::SetRefreshRate,
                    hz as i32,
                    Some(&format!("{hz} Hz")),
                );
            }
        }
        gy += rate_rows as f32 * (chip_h + 8.0) + 8.0;

        Self::draw_text(
            rt,
            br,
            self.tf.caption_strong.as_ref(),
            tr("Ориентация", "Orientation"),
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.caption_lh),
            pal.muted,
        );
        gy += ts.caption_lh + 6.0;

        for (i, deg) in [0u32, 90, 180, 270].iter().enumerate() {
            let (x, y) = orientation.offset(i);
            self.draw_button(
                SurfaceId::Main,
                rt,
                br,
                pal,
                rect_f(
                    dx + pad_in + x,
                    gy + y,
                    dx + pad_in + x + orientation.cell_w,
                    gy + y + chip_h,
                ),
                None,
                &format!("{deg}°"),
                false,
                phys.current_mode.orientation == *deg,
                true,
                ActionId::SetRotation,
                *deg as i32,
                None,
            );
        }
        gy += orientation.height + 10.0;
        self.draw_toggle_row(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            dim_h,
            dim_label,
            None,
            prof.dim_on_lock,
            true,
            ActionId::ToggleDimOnLock,
            0,
        );
        y += g2_h + 16.0;

        let slider_h = |label: &str| self.body_height(label, iw - ts.percent_width() - 8.0) + 34.0;
        let wallpaper_slider_h = slider_h(tr("Громкость видео", "Video Volume"));
        let lut_sliders_h = [
            tr("LUT Контраст", "LUT Contrast"),
            tr("LUT Усиление", "LUT Gain"),
            tr("LUT Гамма", "LUT Gamma"),
            tr("Теплота (ночной свет)", "Warmth (Night Light)"),
        ]
        .map(slider_h)
        .iter()
        .sum::<f32>();
        // --- Group 3: Hardware DDC/CI (External monitors) ---
        if phys.ddc_available && prof.ddc_enabled && !phys.is_builtin {
            let confirm_open = self.standby_confirm_display.as_deref() == Some(phys.id.as_str());
            let heading = tr(
                "Аппаратное управление (DDC/CI)",
                "Hardware Control (DDC/CI)",
            );
            let heading_h = self.body_height(heading, iw);
            let ddc_sliders_h = [
                tr("Контраст монитора", "DDC Contrast"),
                tr("Громкость динамиков", "Monitor Volume"),
                "RGB Red Gain",
                "RGB Green Gain",
                "RGB Blue Gain",
            ]
            .map(slider_h)
            .iter()
            .sum::<f32>();
            let inputs_grid = ButtonGrid::fit(iw, 5, 3.8 * ts.caption_sz + 16.0, chip_h);
            let inp_cols = inputs_grid.cols;
            let inp_grid_h = inputs_grid.height;
            let warn = format!(
                "{} «{}»?",
                tr(
                    "Перевести монитор в режим ожидания",
                    "Put display into standby"
                ),
                phys.friendly_name
            );
            let warn_h = self.caption_height(&warn, iw);
            let confirm = tr("Подтвердить", "Confirm");
            let request = tr("Режим ожидания (Standby)", "Display Standby");
            let confirm_grid = ButtonGrid::fit(
                iw,
                2,
                self.text_width(self.tf.body.as_ref(), confirm) + 44.0,
                chip_h,
            );
            let standby_h = if confirm_open {
                warn_h + 8.0 + confirm_grid.height
            } else {
                self.body_height(request, iw - 44.0) + 16.0
            };
            let g3_h = pad_in
                + heading_h
                + 10.0
                + ddc_sliders_h
                + 24.0
                + ts.caption_lh
                + 6.0
                + inp_grid_h
                + 16.0
                + chip_h
                + 12.0
                + standby_h
                + pad_in;
            Self::draw_group_surface(rt, br, rect_f(dx, y, dx + dw, y + g3_h), pal, 8.0);
            let mut gy = y + pad_in;
            Self::draw_text(
                rt,
                br,
                self.tf.body_wrap.as_ref(),
                heading,
                rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + heading_h),
                pal.text,
            );
            gy += heading_h + 10.0;
            gy += self.draw_labeled_slider(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                tr("Контраст монитора", "DDC Contrast"),
                &format!("{} %", prof.ddc_contrast),
                0.0,
                100.0,
                prof.ddc_contrast as f32,
                true,
                false,
                ActionId::SliderDdcContrast,
                &format!("{}, {}", tr("Контраст", "Contrast"), phys.friendly_name),
                "",
            ) + 4.0;
            gy += self.draw_labeled_slider(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                tr("Громкость динамиков", "Monitor Volume"),
                &format!("{} %", prof.ddc_volume),
                0.0,
                100.0,
                prof.ddc_volume as f32,
                true,
                false,
                ActionId::SliderDdcVolume,
                &format!("{}, {}", tr("Громкость", "Volume"), phys.friendly_name),
                "",
            ) + 8.0;

            Self::draw_text(
                rt,
                br,
                self.tf.caption_strong.as_ref(),
                tr("Видеовход", "Input Source"),
                rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.caption_lh),
                pal.muted,
            );
            gy += ts.caption_lh + 6.0;
            let inputs = [
                ("DP1", 0x0F),
                ("DP2", 0x10),
                ("HDMI1", 0x11),
                ("HDMI2", 0x12),
                ("USB-C", 0x1B),
            ];
            let inp_w = (iw - 8.0 * (inp_cols - 1) as f32) / inp_cols as f32;
            for (i, (name, code)) in inputs.iter().enumerate() {
                let ix = dx + pad_in + (i % inp_cols) as f32 * (inp_w + 8.0);
                let iy = gy + (i / inp_cols) as f32 * (chip_h + 8.0);
                self.draw_button(
                    SurfaceId::Main,
                    rt,
                    br,
                    pal,
                    rect_f(ix, iy, ix + inp_w, iy + chip_h),
                    None,
                    name,
                    false,
                    prof.ddc_input == *code as u8,
                    true,
                    ActionId::SetDdcInput,
                    *code,
                    None,
                );
            }
            gy += inp_grid_h + 14.0;

            gy += self.draw_labeled_slider(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                "RGB Red Gain",
                &format!("{} %", prof.ddc_rgb_gain[0]),
                0.0,
                100.0,
                prof.ddc_rgb_gain[0] as f32,
                true,
                false,
                ActionId::SliderRgbR,
                "RGB Red Gain",
                "",
            ) + 2.0;
            gy += self.draw_labeled_slider(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                "RGB Green Gain",
                &format!("{} %", prof.ddc_rgb_gain[1]),
                0.0,
                100.0,
                prof.ddc_rgb_gain[1] as f32,
                true,
                false,
                ActionId::SliderRgbG,
                "RGB Green Gain",
                "",
            ) + 2.0;
            gy += self.draw_labeled_slider(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                "RGB Blue Gain",
                &format!("{} %", prof.ddc_rgb_gain[2]),
                0.0,
                100.0,
                prof.ddc_rgb_gain[2] as f32,
                true,
                false,
                ActionId::SliderRgbB,
                "RGB Blue Gain",
                "",
            ) + 6.0;
            self.draw_button(
                SurfaceId::Main,
                rt,
                br,
                pal,
                rect_f(
                    dx + pad_in,
                    gy,
                    dx + pad_in + iw.min(12.0 * ts.caption_sz + 16.0),
                    gy + chip_h,
                ),
                None,
                tr("Сбросить RGB Gain", "Reset RGB Gain"),
                false,
                false,
                true,
                ActionId::ResetRgb,
                0,
                None,
            );
            gy += chip_h + 12.0;

            // Confirmation for disruptive Standby action (Section 2!)
            if confirm_open {
                Self::draw_text(
                    rt,
                    br,
                    self.tf.caption_wrap.as_ref(),
                    &warn,
                    rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + warn_h),
                    pal.text,
                );
                gy += warn_h + 8.0;
                let bw = confirm_grid.cell_w;
                let (cx, cy) = confirm_grid.offset(1);
                self.draw_button(
                    SurfaceId::Main,
                    rt,
                    br,
                    pal,
                    rect_f(dx + pad_in, gy, dx + pad_in + bw, gy + chip_h),
                    Some(ICON_POWER),
                    confirm,
                    false,
                    false,
                    true,
                    ActionId::ConfirmStandby,
                    0,
                    None,
                );
                self.draw_button(
                    SurfaceId::Main,
                    rt,
                    br,
                    pal,
                    rect_f(
                        dx + pad_in + cx,
                        gy + cy,
                        dx + pad_in + cx + bw,
                        gy + cy + chip_h,
                    ),
                    None,
                    tr("Отмена", "Cancel"),
                    false,
                    false,
                    true,
                    ActionId::CancelStandby,
                    0,
                    None,
                );
            } else {
                self.draw_button(
                    SurfaceId::Main,
                    rt,
                    br,
                    pal,
                    rect_f(dx + pad_in, gy, dx + pad_in + iw, gy + standby_h),
                    Some(ICON_POWER),
                    request,
                    false,
                    false,
                    true,
                    ActionId::RequestStandby,
                    0,
                    None,
                );
            }
            y += g3_h + 16.0;
        }

        // --- Group 4: 16-bit Software Color LUT ---
        let lut_enabled = !phys.hdr_enabled;
        let hdr_help = tr(
            "Программный Color LUT недоступен, пока на этом мониторе включён Windows HDR.",
            "Software Color LUT is unavailable while Windows HDR is enabled on this display.",
        );
        let lut_heading = tr("Цвет и 16-бит LUT", "Color & 16-bit LUT");
        let lut_heading_h = self.body_height(lut_heading, iw);
        let hdr_note_h = if lut_enabled {
            0.0
        } else {
            self.caption_height(hdr_help, iw) + 8.0
        };
        let g4_h =
            pad_in + lut_heading_h + 8.0 + hdr_note_h + lut_sliders_h + 18.0 + chip_h + pad_in;
        Self::draw_group_surface(rt, br, rect_f(dx, y, dx + dw, y + g4_h), pal, 8.0);
        let mut gy = y + pad_in;
        Self::draw_text(
            rt,
            br,
            self.tf.body_wrap.as_ref(),
            lut_heading,
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + lut_heading_h),
            pal.text,
        );
        gy += lut_heading_h + 8.0;
        if !lut_enabled {
            Self::draw_text(
                rt,
                br,
                self.tf.caption_wrap.as_ref(),
                hdr_help,
                rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + hdr_note_h),
                pal.muted,
            );
            gy += hdr_note_h;
        }
        let help = if lut_enabled { "" } else { hdr_help };
        gy += self.draw_labeled_slider(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            tr("LUT Контраст", "LUT Contrast"),
            &format!("{:+} %", (prof.lut_contrast * 100.0).round() as i32),
            -0.5,
            0.5,
            prof.lut_contrast,
            lut_enabled,
            true,
            ActionId::SliderLutContrast,
            tr("LUT Контраст", "LUT Contrast"),
            help,
        ) + 2.0;
        gy += self.draw_labeled_slider(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            tr("LUT Усиление", "LUT Gain"),
            &format!("{:+} %", (prof.lut_gain * 100.0).round() as i32),
            -0.5,
            0.5,
            prof.lut_gain,
            lut_enabled,
            true,
            ActionId::SliderLutGain,
            tr("LUT Усиление", "LUT Gain"),
            help,
        ) + 2.0;
        gy += self.draw_labeled_slider(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            tr("LUT Гамма", "LUT Gamma"),
            &format!("{:+} %", (prof.lut_gamma * 100.0).round() as i32),
            -0.5,
            0.5,
            prof.lut_gamma,
            lut_enabled,
            true,
            ActionId::SliderLutGamma,
            tr("LUT Гамма", "LUT Gamma"),
            help,
        ) + 2.0;
        gy += self.draw_labeled_slider(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            tr("Теплота (ночной свет)", "Warmth (Night Light)"),
            &format!("{} %", (prof.lut_warmth * 100.0).round() as i32),
            0.0,
            1.0,
            prof.lut_warmth,
            lut_enabled,
            false,
            ActionId::SliderLutWarmth,
            tr("Теплота", "Warmth"),
            help,
        ) + 6.0;
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(
                dx + pad_in,
                gy,
                dx + pad_in + iw.min(12.0 * ts.caption_sz + 16.0),
                gy + chip_h,
            ),
            None,
            tr("Сбросить Color LUT", "Reset Color LUT"),
            false,
            false,
            lut_enabled,
            ActionId::ResetLut,
            0,
            None,
        );
        y += g4_h + 16.0;

        // --- Group 5: Live Wallpapers (ONE primary Accent CTA per view: "Выбрать видео…") ---
        let speeds_grid = ButtonGrid::fit(iw, 5, 3.1 * ts.caption_sz + 16.0, chip_h);
        let sp_cols = speeds_grid.cols;
        let sp_grid_h = speeds_grid.height;
        let vol_extra = if prof.wallpaper_mute {
            0.0
        } else {
            wallpaper_slider_h + 8.0
        };
        let choose_label = tr("Выбрать видео…", "Choose Video…");
        let choose_h = (self.body_height(choose_label, iw - 44.0) + 16.0).max(p_btn_h);
        let files = ButtonGrid::fit(
            iw,
            2,
            self.text_width(self.tf.body.as_ref(), choose_label) + 44.0,
            choose_h,
        );
        let fit = ButtonGrid::fit(
            iw,
            2,
            self.text_width(
                self.tf.center_caption.as_ref(),
                tr("Заполнить (Fill)", "Fill"),
            ) + 16.0,
            chip_h,
        );
        let mute_label = tr("Без звука (Mute)", "Mute audio");
        let mute_h = self.toggle_height(iw, mute_label, None);
        let speed_label = tr("Скорость воспроизведения", "Playback Speed");
        let speed_h = self.caption_height(speed_label, iw);
        let g5_h = pad_in
            + ts.body_lh
            + 6.0
            + ts.caption_lh
            + 10.0
            + files.height
            + 14.0
            + ts.caption_lh
            + 6.0
            + fit.height
            + 12.0
            + speed_h
            + 6.0
            + sp_grid_h
            + 10.0
            + mute_h
            + vol_extra
            + pad_in;
        Self::draw_group_surface(rt, br, rect_f(dx, y, dx + dw, y + g5_h), pal, 8.0);
        let mut gy = y + pad_in;
        Self::draw_text(
            rt,
            br,
            self.tf.body_strong.as_ref(),
            tr("Живые обои", "Live Wallpaper"),
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.body_lh),
            pal.text,
        );
        gy += ts.body_lh + 4.0;
        let wp_display = prof
            .wallpaper_path
            .as_deref()
            .map(|p| self.wallpaper_label(p, iw))
            .unwrap_or_else(|| tr("Видеофайл не выбран", "No video selected").to_string());
        Self::draw_text(
            rt,
            br,
            self.tf.caption.as_ref(),
            &wp_display,
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.caption_lh),
            pal.muted,
        );
        gy += ts.caption_lh + 10.0;
        let choose_w = files.cell_w;
        let (cx, cy) = files.offset(1);
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(dx + pad_in, gy, dx + pad_in + choose_w, gy + choose_h),
            Some(ICON_VIDEO),
            choose_label,
            true,
            false,
            true,
            ActionId::ChooseWallpaper,
            0,
            None,
        );
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(
                dx + pad_in + cx,
                gy + cy,
                dx + pad_in + cx + choose_w,
                gy + cy + choose_h,
            ),
            None,
            tr("Убрать", "Clear"),
            false,
            false,
            prof.wallpaper_path.is_some(),
            ActionId::ClearWallpaper,
            0,
            None,
        );
        gy += files.height + 14.0;

        Self::draw_text(
            rt,
            br,
            self.tf.caption_strong.as_ref(),
            tr("Масштабирование", "Scaling Mode"),
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + ts.caption_lh),
            pal.muted,
        );
        gy += ts.caption_lh + 6.0;
        let fw2 = fit.cell_w;
        let (fx, fy) = fit.offset(1);
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(dx + pad_in, gy, dx + pad_in + fw2, gy + chip_h),
            None,
            tr("Заполнить (Fill)", "Fill"),
            false,
            prof.wallpaper_fit == WallpaperFit::Fill,
            true,
            ActionId::SetWallpaperFit,
            0,
            None,
        );
        self.draw_button(
            SurfaceId::Main,
            rt,
            br,
            pal,
            rect_f(
                dx + pad_in + fx,
                gy + fy,
                dx + pad_in + fx + fw2,
                gy + fy + chip_h,
            ),
            None,
            tr("Вписать (Fit)", "Fit"),
            false,
            prof.wallpaper_fit == WallpaperFit::Fit,
            true,
            ActionId::SetWallpaperFit,
            1,
            None,
        );
        gy += fit.height + 12.0;
        Self::draw_text(
            rt,
            br,
            self.tf.caption_wrap.as_ref(),
            speed_label,
            rect_f(dx + pad_in, gy, dx + dw - pad_in, gy + speed_h),
            pal.muted,
        );
        gy += speed_h + 6.0;
        let speeds = [50, 75, 100, 125, 150];
        let spw = (iw - 8.0 * (sp_cols - 1) as f32) / sp_cols as f32;
        for (i, &sp) in speeds.iter().enumerate() {
            let lbl = match sp {
                50 => "0.5×",
                75 => "0.75×",
                100 => "1×",
                125 => "1.25×",
                _ => "1.5×",
            };
            let sel = (prof.wallpaper_speed - sp as f32 / 100.0).abs() < 0.05;
            let sx_p = dx + pad_in + (i % sp_cols) as f32 * (spw + 8.0);
            let sy_p = gy + (i / sp_cols) as f32 * (chip_h + 8.0);
            self.draw_button(
                SurfaceId::Main,
                rt,
                br,
                pal,
                rect_f(sx_p, sy_p, sx_p + spw, sy_p + chip_h),
                None,
                lbl,
                false,
                sel,
                true,
                ActionId::SetWallpaperSpeed,
                sp,
                None,
            );
        }
        gy += sp_grid_h + 10.0;
        self.draw_toggle_row(
            SurfaceId::Main,
            rt,
            br,
            pal,
            dx + pad_in,
            gy,
            iw,
            mute_h,
            mute_label,
            None,
            prof.wallpaper_mute,
            true,
            ActionId::ToggleWallpaperMute,
            0,
        );
        gy += mute_h;
        if !prof.wallpaper_mute {
            gy += 6.0;
            self.draw_labeled_slider(
                SurfaceId::Main,
                rt,
                br,
                pal,
                dx + pad_in,
                gy,
                iw,
                tr("Громкость видео", "Video Volume"),
                &format!("{} %", (prof.wallpaper_volume * 100.0).round() as i32),
                0.0,
                1.0,
                prof.wallpaper_volume,
                true,
                false,
                ActionId::SliderWallpaperVol,
                tr("Громкость видео", "Video Volume"),
                "",
            );
        }
        y += g5_h + 16.0;

        self.main_pane.content_height = (y + self.main_pane.scroll_y) - top;
        self.main_pane.max_scroll = (self.main_pane.content_height - lay.content_h).max(0.0);
        self.main_pane.scroll_target = self.main_pane.scroll_target.min(self.main_pane.max_scroll);
        if self.main_pane.scroll_y > self.main_pane.max_scroll {
            self.main_pane.scroll_y = self.main_pane.max_scroll;
            // The rows above used the old origin. Rebuild both drawing and hit testing after a shrink.
            unsafe {
                let _ = InvalidateRect(Some(self.main_hwnd), None, false);
            }
        }

        Self::draw_scrollbar(
            rt,
            br,
            pal,
            self.effective_motion(),
            &mut self.main_pane,
            mw,
            top,
            bottom,
            self.env.always_show_scrollbars,
        );
        self.main_pane.clip_pane = 0;
        unsafe {
            rt.PopAxisAlignedClip();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_main_settings(
        &mut self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &ThemePalette,
        snap: &EngineSnapshot,
        lay: &MainLayout,
        ts: &TypeScale,
        mw: f32,
    ) {
        let top = lay.content_top;
        let bottom = top + lay.content_h;
        let clip_r = rect_f(0.0, top, mw, bottom);
        unsafe {
            rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        self.main_pane.clip_pane = 1;
        self.main_pane.clip_rect = clip_r;

        let sx = lay.pad;
        let sw = (mw - lay.pad * 2.0).min(720.0);
        let pad_in = 16.0;
        let iw = (sw - pad_in * 2.0).max(180.0);
        let mut y = top - self.main_pane.scroll_y;
        if self.toast_visible {
            let th = self.toast_height(sw);
            self.draw_inline_toast(SurfaceId::Main, rt, br, pal, rect_f(sx, y, sx + sw, y + th));
            y += th + 16.0;
        }

        let theme_desc = tr(
            "«Системная» следует режиму приложений Windows 11",
            "System follows Windows 11 app color mode",
        );
        let trans_desc = if !self.env.sys_transparency {
            tr(
                "Эффекты прозрачности отключены в Windows",
                "Transparency effects are turned off in Windows",
            )
        } else if self.env.high_contrast.is_some() {
            tr(
                "Отключено при активной контрастной теме Windows",
                "Disabled while Windows High Contrast theme is active",
            )
        } else {
            tr(
                "Mica для главного окна и Desktop Acrylic для панели из трея",
                "Mica for main window and Desktop Acrylic for tray flyout",
            )
        };
        let motion_desc = if !self.env.sys_animations {
            tr(
                "Эффекты анимации отключены в Windows",
                "Animation effects are turned off in Windows",
            )
        } else if self.env.power_saver {
            tr(
                "Режим экономии энергии: декоративные отклики приостановлены",
                "Energy Saver active: decorative effects paused",
            )
        } else {
            tr(
                "Плавное — с пружинами; Спокойное — без отскока; Выкл — мгновенно",
                "Fluid — spring feel; Calm — no bounce; Off — immediate",
            )
        };

        let theme_labels = [
            tr("Система", "System"),
            tr("Светлая", "Light"),
            tr("Тёмная", "Dark"),
        ];
        let motion_labels = [
            tr("Плавное", "Fluid"),
            tr("Спокойное", "Calm"),
            tr("Выкл", "Off"),
        ];
        let button_min = theme_labels
            .iter()
            .chain(&motion_labels)
            .map(|s| self.text_width(self.tf.center_caption.as_ref(), s) + 18.0)
            .fold(80.0, f32::max);
        let ctrl_w = 3.0 * button_min + 16.0;
        let stacked = iw < ctrl_w + 16.0 + 15.0 * ts.body_sz;
        let label_w = if stacked { iw } else { iw - ctrl_w - 16.0 };
        let buttons = ButtonGrid::fit(
            if stacked { iw } else { ctrl_w },
            3,
            button_min,
            ts.caption_lh + 18.0,
        );
        let rows = [
            (
                tr("Тема приложения", "App Theme"),
                theme_desc,
                false,
                ActionId::SetTheme,
            ),
            (
                tr(
                    "Прозрачность (Mica и Acrylic)",
                    "Transparency (Mica & Acrylic)",
                ),
                trans_desc,
                snap.use_transparency,
                ActionId::ToggleTransparency,
            ),
            (
                tr("Движение и анимации", "Motion & Animations"),
                motion_desc,
                false,
                ActionId::SetMotionStyle,
            ),
            (
                tr(
                    "Пауза в полноэкранных играх и приложениях",
                    "Pause on fullscreen apps and games",
                ),
                tr(
                    "Освобождает GPU, когда поверх рабочего стола открыто полноэкранное окно",
                    "Frees GPU when a fullscreen window covers the desktop",
                ),
                snap.pause_on_fullscreen,
                ActionId::TogglePauseFs,
            ),
            (
                tr("Пауза при работе от батареи", "Pause on battery power"),
                tr(
                    "Экономит заряд ноутбука при отключении от сети",
                    "Saves laptop battery when unplugged",
                ),
                snap.pause_on_battery,
                ActionId::TogglePauseBat,
            ),
            (
                tr("Пауза при блокировке экрана", "Pause on lock screen"),
                tr(
                    "Приостанавливает декодирование видео при блокировке сеанса",
                    "Pauses video decoding when Windows session is locked",
                ),
                snap.pause_on_lock,
                ActionId::TogglePauseLock,
            ),
            (
                tr("Экранный индикатор (OSD)", "On-Screen Indicator (OSD)"),
                tr(
                    "Короткая сводка при нажатии Ctrl+Alt+↑/↓ и горячих клавиш профилей",
                    "Brief overlay on Ctrl+Alt+Up/Down and preset hotkeys",
                ),
                snap.show_osd,
                ActionId::ToggleOsd,
            ),
            (
                tr("Запускать вместе с Windows", "Launch at Windows login"),
                tr(
                    "Стартует в области уведомлений и применяет профили дисплеев",
                    "Starts in the system tray and applies saved display profiles",
                ),
                snap.launch_at_login,
                ActionId::ToggleAutostart,
            ),
        ];

        let heights = rows.map(|(title, desc, _, action)| {
            if matches!(action, ActionId::SetTheme | ActionId::SetMotionStyle) {
                let text_h =
                    self.body_height(title, label_w) + 2.0 + self.caption_height(desc, label_w);
                let content = if stacked {
                    text_h + 8.0 + buttons.height
                } else {
                    text_h.max(buttons.height)
                };
                (content + 24.0).max(64.0)
            } else {
                self.toggle_height(iw, title, Some(desc))
            }
        });
        let note = tr(
            "Кнопка закрытия окна сворачивает LumaWin в область уведомлений. Для полного завершения выберите «Выйти из LumaWin».",
            "Closing this window keeps LumaWin running in the system tray. Choose Quit LumaWin to exit completely.",
        );
        let note_h = self.caption_height(note, iw);
        let commands = [
            (
                ICON_FOLDER,
                tr("Папка конфигурации", "Open Config Folder"),
                ActionId::OpenConfig,
            ),
            (
                ICON_POWER,
                tr("Выйти из LumaWin", "Quit LumaWin"),
                ActionId::QuitApp,
            ),
        ];
        let command_min = commands
            .iter()
            .map(|(_, label, _)| 44.0 + self.text_width(self.tf.body.as_ref(), label))
            .fold(160.0, f32::max);
        let command_h = commands
            .iter()
            .map(|(_, label, _)| self.body_height(label, iw - 44.0) + 16.0)
            .fold(36.0, f32::max);
        let footer = ButtonGrid::fit(iw, commands.len(), command_min, command_h);
        let left = sx + pad_in;
        for (heading, range) in [
            (tr("Оформление", "Appearance"), 0..3),
            (
                tr("Живые обои и автопауза", "Live Wallpapers & Auto-Pause"),
                3..6,
            ),
            (tr("Система и поведение", "System & Behavior"), 6..8),
        ] {
            let heading_h =
                self.text_height(self.tf.subtitle_wrap.as_ref(), heading, sw, ts.subtitle_lh);
            Self::draw_text(
                rt,
                br,
                self.tf.subtitle_wrap.as_ref(),
                heading,
                rect_f(sx, y, sx + sw, y + heading_h),
                pal.text,
            );
            y += heading_h + 10.0;
            let last = range.end == rows.len();
            let extra = if last {
                note_h + 16.0 + footer.height
            } else {
                0.0
            };
            let group_h = heights[range.clone()].iter().sum::<f32>() + 16.0 + extra;
            Self::draw_group_surface(rt, br, rect_f(sx, y, sx + sw, y + group_h), pal, 8.0);
            let mut gy = y + 8.0;
            for index in range {
                let (title, desc, checked, action) = rows[index];
                let row_h = heights[index];
                if matches!(action, ActionId::SetTheme | ActionId::SetMotionStyle) {
                    let title_h = self.body_height(title, label_w);
                    let desc_h = self.caption_height(desc, label_w);
                    let ty = gy + 12.0;
                    let dy = ty + title_h + 2.0;
                    Self::draw_text(
                        rt,
                        br,
                        self.tf.body_wrap.as_ref(),
                        title,
                        rect_f(left, ty, left + label_w, ty + title_h),
                        pal.text,
                    );
                    Self::draw_text(
                        rt,
                        br,
                        self.tf.caption_wrap.as_ref(),
                        desc,
                        rect_f(left, dy, left + label_w, dy + desc_h),
                        pal.muted,
                    );
                    let (bx, by) = if stacked {
                        (left, dy + desc_h + 8.0)
                    } else {
                        (left + iw - ctrl_w, gy + (row_h - buttons.height) * 0.5)
                    };
                    let theme = action == ActionId::SetTheme;
                    let labels = if theme { theme_labels } else { motion_labels };
                    for (i, label) in labels.iter().enumerate() {
                        let (x, y) = buttons.offset(i);
                        let selected = if theme {
                            snap.theme == [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark][i]
                        } else {
                            snap.motion_style
                                == [MotionStyle::Fluid, MotionStyle::Calm, MotionStyle::Off][i]
                        };
                        self.draw_button(
                            SurfaceId::Main,
                            rt,
                            br,
                            pal,
                            rect_f(
                                bx + x,
                                by + y,
                                bx + x + buttons.cell_w,
                                by + y + buttons.cell_h,
                            ),
                            None,
                            label,
                            false,
                            selected,
                            true,
                            action,
                            i as i32,
                            None,
                        );
                    }
                } else {
                    self.draw_toggle_row(
                        SurfaceId::Main,
                        rt,
                        br,
                        pal,
                        left,
                        gy,
                        iw,
                        row_h,
                        title,
                        Some(desc),
                        checked,
                        true,
                        action,
                        0,
                    );
                }
                gy += row_h;
                if index < 2 {
                    unsafe {
                        br.SetColor(&pal.divider.to_d2d());
                        rt.DrawLine(pt_f(left, gy), pt_f(left + iw, gy), br, 1.0, None);
                    }
                }
            }
            if last {
                gy += 8.0;
                Self::draw_text(
                    rt,
                    br,
                    self.tf.caption_wrap.as_ref(),
                    note,
                    rect_f(left, gy, left + iw, gy + note_h),
                    pal.muted,
                );
                gy += note_h + 8.0;
                for (i, (icon, label, action)) in commands.into_iter().enumerate() {
                    let (x, y) = footer.offset(i);
                    self.draw_button(
                        SurfaceId::Main,
                        rt,
                        br,
                        pal,
                        rect_f(
                            left + x,
                            gy + y,
                            left + x + footer.cell_w,
                            gy + y + footer.cell_h,
                        ),
                        Some(icon),
                        label,
                        false,
                        false,
                        true,
                        action,
                        0,
                        None,
                    );
                }
            }
            y += group_h + 24.0;
        }

        self.main_pane.content_height = (y + self.main_pane.scroll_y) - top;
        self.main_pane.max_scroll = (self.main_pane.content_height - lay.content_h).max(0.0);
        self.main_pane.scroll_target = self.main_pane.scroll_target.min(self.main_pane.max_scroll);
        if self.main_pane.scroll_y > self.main_pane.max_scroll {
            self.main_pane.scroll_y = self.main_pane.max_scroll;
            // The rows above used the old origin. Rebuild both drawing and hit testing after a shrink.
            unsafe {
                let _ = InvalidateRect(Some(self.main_hwnd), None, false);
            }
        }

        Self::draw_scrollbar(
            rt,
            br,
            pal,
            self.effective_motion(),
            &mut self.main_pane,
            mw,
            top,
            bottom,
            self.env.always_show_scrollbars,
        );
        self.main_pane.clip_pane = 0;
        unsafe {
            rt.PopAxisAlignedClip();
        }
    }

    // =========================================================================
    // SURFACE 3: CLICK-THROUGH AUTO-SIZING OSD HUD (Section 3.4)
    // =========================================================================

    fn osd_layout(&self, available: f32) -> OsdLayout {
        let ts = TypeScale::for_factor(self.env.text_scale);
        let (title, value) = self
            .osd
            .as_ref()
            .map_or(("", ""), |m| (m.title.as_str(), m.value_text.as_str()));
        OsdLayout::fit(
            available,
            ts,
            self.text_width(self.tf.body.as_ref(), title),
            self.text_width(self.tf.right_body.as_ref(), value),
            |width| self.body_height(title, width),
        )
    }

    fn paint_osd(&mut self) {
        self.ensure_d2d_factories();
        if self.osd_rt.is_none() {
            self.osd_rt = self.create_surface(self.osd_hwnd, self.osd_dpi, false);
        }
        let Some(rt) = self.osd_rt.clone() else {
            return;
        };
        let Ok(br) =
            (unsafe { rt.CreateSolidColorBrush(&Color::from_hex(0xFFFFFF).to_d2d(), None) })
        else {
            return;
        };
        let pal = self.solid_pal;
        let size = unsafe { rt.GetSize() };
        let ow = size.width;
        let oh = size.height;
        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            let background = if pal.high_contrast {
                pal.canvas
            } else {
                pal.raised
            };
            rt.Clear(Some(&background.to_d2d()));
        }
        Self::stroke_round(
            &rt,
            &br,
            rect_f(0.5, 0.5, ow - 0.5, oh - 0.5),
            8.0,
            if pal.high_contrast {
                pal.edge
            } else {
                pal.divider
            },
            1.0,
        );

        if let Some(osd) = &self.osd {
            let (glyph, col) = match osd.accent_kind {
                OsdKind::Brightness => (ICON_SUN, pal.accent),
                OsdKind::Volume => (ICON_VOLUME, pal.accent),
                OsdKind::Preset => (ICON_CHECK, pal.success),
                OsdKind::Warning => (ICON_WARNING, pal.warning),
                OsdKind::Info => (ICON_MONITOR, pal.accent),
            };
            let layout = self.osd_layout(ow);
            let clipped_h = (oh - 26.0).max(1.0);
            let overflow = (layout.text_h - clipped_h).max(0.0);
            let top_h = (layout.title_h - overflow).max(0.0);
            let value_rect = rect_f(
                layout.value_left,
                6.0 + (layout.value_top - overflow).max(0.0),
                ow - 14.0,
                6.0 + layout.text_h.min(clipped_h),
            );
            Self::draw_text(
                &rt,
                &br,
                self.tf.icon_20.as_ref(),
                glyph,
                rect_f(10.0, 6.0, 36.0, 6.0 + top_h),
                if pal.high_contrast { pal.text } else { col },
            );
            Self::draw_text(
                &rt,
                &br,
                self.tf.body_wrap.as_ref(),
                &osd.title,
                rect_f(40.0, 6.0, layout.title_right, 6.0 + top_h),
                pal.text,
            );
            self.draw_tabular_text(
                &rt,
                &br,
                self.tf.right_body.as_ref(),
                &osd.value_text,
                value_rect,
                pal.text,
            );
            if osd.progress.is_some() {
                let px = 14.0;
                let pw = (ow - 28.0).max(16.0);
                let py = (oh - 14.0).max(top_h + 6.0);
                Self::stroke_round(
                    &rt,
                    &br,
                    rect_f(px, py, px + pw, py + 4.0),
                    2.0,
                    pal.edge,
                    1.0,
                );
                let fill = self.osd_progress_anim.value.clamp(0.0, 1.0) * pw;
                if fill > 2.0 {
                    Self::fill_round(
                        &rt,
                        &br,
                        rect_f(px, py, px + fill, py + 4.0),
                        2.0,
                        if pal.high_contrast {
                            pal.text
                        } else {
                            pal.accent
                        },
                    );
                }
            }
        }

        if rt.finish(1.0).is_err() {
            self.osd_rt = None;
        }
    }

    // --- Shared Input Handlers for Flyout & Main Window ---

    fn handle_mouse_move(&mut self, id: SurfaceId, hwnd: HWND, raw_x: i32, raw_y: i32) {
        if !self.accepts_input(id) {
            return;
        }
        let scale = match id {
            SurfaceId::Flyout => self.flyout_dpi as f32 / 96.0,
            SurfaceId::Main => self.main_dpi as f32 / 96.0,
        };
        let mx = raw_x as f32 / scale;
        let my = raw_y as f32 / scale;
        let view_w = match id {
            SurfaceId::Flyout => self.flyout_w_dip,
            SurfaceId::Main => self.main_w_dip,
        };
        let was_near_scrollbar = self.pane_mut(id).near_scrollbar(view_w);
        let drag_hr = {
            let pane = self.pane_mut(id);
            if !pane.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                    pane.tracking_mouse = true;
                }
            }
            pane.mouse_x = mx;
            pane.mouse_y = my;
            pane.mouse_inside = true;
            if pane.dragging_slider && unsafe { GetCapture() } != hwnd {
                pane.clear_pointer();
                return;
            }
            if pane.dragging_slider {
                pane.active_slider
                    .clone()
                    .map(|sl| (sl, pane.dragging_display_id.clone()))
            } else {
                None
            }
        };
        if let Some((sl, target_id)) = drag_hr {
            self.apply_slider_at_x(target_id.as_deref(), &sl, mx);
            return;
        }
        let pane = self.pane_mut(id);
        let found = pane.hits.iter().rposition(|h| {
            h.enabled
                && mx >= h.rect.left
                && mx <= h.rect.right
                && my >= h.rect.top
                && my <= h.rect.bottom
        });
        if found != pane.hover_index || was_near_scrollbar != pane.near_scrollbar(view_w) {
            pane.hover_index = found;
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
        }
    }

    fn handle_mouse_leave(&mut self, id: SurfaceId, hwnd: HWND) {
        let pane = self.pane_mut(id);
        pane.tracking_mouse = false;
        pane.mouse_inside = false;
        pane.pressed_key = None;
        pane.hover_index = None;
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn handle_lbutton_down(&mut self, id: SurfaceId, hwnd: HWND, raw_x: i32, raw_y: i32) {
        // Section 8.2: immediately ignore commands on a closing panel!
        if !self.accepts_input(id) {
            return;
        }
        let scale = match id {
            SurfaceId::Flyout => self.flyout_dpi as f32 / 96.0,
            SurfaceId::Main => self.main_dpi as f32 / 96.0,
        };
        let mx = raw_x as f32 / scale;
        let my = raw_y as f32 / scale;
        let decorative = self.decorative_motion_allowed();
        let hit = {
            let pane = self.pane_mut(id);
            pane.focus_index = None;
            pane.mouse_x = mx;
            pane.mouse_y = my;
            pane.hits
                .iter()
                .rev()
                .find(|h| {
                    h.enabled
                        && mx >= h.rect.left
                        && mx <= h.rect.right
                        && my >= h.rect.top
                        && my <= h.rect.bottom
                })
                .cloned()
        };
        let Some(hr) = hit else {
            return;
        };
        if hr.display_id.as_deref() != self.action_display_id(hr.action, hr.param) {
            return;
        }
        let key = control_key(hr.action, hr.param);
        self.pane_mut(id).pressed_key = Some(key);
        if hr.kind == ControlKind::Slider {
            let Some(target_id) = hr.display_id.clone() else {
                return;
            };
            let pane = self.pane_mut(id);
            pane.dragging_slider = true;
            pane.dragging_display_id = Some(target_id.clone());
            pane.active_slider = Some(hr.clone());
            when_free(move || {
                unsafe {
                    let _ = SetCapture(hwnd);
                }
                with_app(|app| {
                    if unsafe { GetCapture() } == hwnd
                        && app.accepts_input(id)
                        && app.pane_mut(id).dragging_display_id.as_deref() == Some(&target_id)
                    {
                        app.apply_slider_at_x(Some(&target_id), &hr, mx);
                    } else {
                        app.handle_lbutton_up(id, hwnd);
                    }
                });
            });
        } else {
            if decorative {
                let lx = (mx - hr.full.left).clamp(0.0, (hr.full.right - hr.full.left).max(1.0));
                let ly = (my - hr.full.top).clamp(0.0, (hr.full.bottom - hr.full.top).max(1.0));
                let pane = self.pane_mut(id);
                if pane.glows.len() >= 8 {
                    pane.glows.remove(0);
                }
                pane.glows.push(ContactGlow::new(key, lx, ly));
            }
            // Commit buttons on release over the same object. Capture loss cancels.
            let pane = self.pane_mut(id);
            pane.pending_click = Some(hr);
            when_free(move || unsafe {
                let _ = SetCapture(hwnd);
                if GetCapture() != hwnd {
                    with_app(|app| app.pane_mut(id).clear_pointer());
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
            });
        }
    }

    fn release_click(&mut self, id: SurfaceId, hwnd: HWND, lp: LPARAM) {
        let pending = self.pane_mut(id).pending_click.take();
        self.handle_lbutton_up(id, hwnd);
        let Some(old) = pending else { return };
        if !self.accepts_input(id) || unsafe { GetCapture() } != hwnd {
            return;
        }
        let (x, y) = lparam_xy(lp);
        let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.;
        let (x, y) = (x as f32 / scale, y as f32 / scale);
        let hit = self
            .pane_mut(id)
            .hits
            .iter()
            .rev()
            .find(|h| {
                h.enabled
                    && x >= h.rect.left
                    && x < h.rect.right
                    && y >= h.rect.top
                    && y < h.rect.bottom
            })
            .cloned();
        if let Some(h) = hit
            && h.action == old.action
            && h.param == old.param
            && h.display_id == old.display_id
        {
            self.trigger_action(id, &h);
        }
    }

    fn handle_lbutton_up(&mut self, id: SurfaceId, hwnd: HWND) {
        let pane = self.pane_mut(id);
        pane.pressed_key = None;
        pane.pending_click = None;
        if pane.dragging_slider || unsafe { GetCapture() } == hwnd {
            pane.dragging_slider = false;
            pane.dragging_display_id = None;
            pane.active_slider = None;
            when_free(move || unsafe {
                if GetCapture() == hwnd {
                    let _ = ReleaseCapture();
                }
            });
        }
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn handle_wheel(&mut self, id: SurfaceId, hwnd: HWND, delta: f32, lp: LPARAM) {
        let (x, y) = lparam_xy(lp);
        let mut point = POINT { x, y };
        if unsafe { windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point) }.as_bool() {
            let scale = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.;
            let pane = self.pane_mut(id);
            pane.mouse_x = point.x as f32 / scale;
            pane.mouse_y = point.y as f32 / scale;
        }
        if !self.accepts_input(id) {
            return;
        }
        if self.pane_mut(id).dragging_slider || self.pane_mut(id).pending_click.is_some() {
            return;
        }
        let step_px = delta * (48.0 / WHEEL_DELTA as f32);
        // If pointer is over the Main Window's left Display List, scroll the Display List!
        if id == SurfaceId::Main
            && self.main_page == MainPage::Displays
            && self.main_list_max_scroll > 0.0
            && self.main_pane.mouse_x >= self.main_list_rect.left
            && self.main_pane.mouse_x <= self.main_list_rect.right
            && self.main_pane.mouse_y >= self.main_list_rect.top
            && self.main_pane.mouse_y <= self.main_list_rect.bottom
        {
            self.main_pane.hover_index = None;
            self.main_list_scroll =
                (self.main_list_scroll - step_px).clamp(0.0, self.main_list_max_scroll);
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return;
        }

        let precision = is_precision_wheel(delta);
        let motion = self.effective_motion();
        let timer_id = match id {
            SurfaceId::Flyout => TIMER_SCROLL_FLYOUT,
            SurfaceId::Main => TIMER_SCROLL_MAIN,
        };
        let pane = self.pane_mut(id);
        pane.focus_index = None;
        let origin = if precision {
            pane.scroll_y
        } else {
            pane.scroll_target
        };
        let next = (origin - step_px).clamp(0.0, pane.max_scroll);
        pane.scroll_target = next;
        // Section 8.2: no secondary smoothing over precision touchpad!
        if precision || motion == MotionStyle::Off {
            pane.scroll_y = next;
        }
        pane.scroll_recent = unsafe { SetTimer(Some(hwnd), timer_id, 1200, None) } != 0;
        pane.hover_index = None;
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }

    fn focus_hit(&mut self, id: SurfaceId, index: usize) {
        let Some(hit) = self.pane_mut(id).hits.get(index).cloned() else {
            return;
        };
        self.pane_mut(id).focus_index = Some(index);
        let list = self.main_list_rect;
        let pane = self.pane_mut(id);
        if hit.scroll_pane == 1 {
            let clip = pane.clip_rect;
            pane.scroll_target = crate::ui_state::reveal(
                pane.scroll_y,
                pane.max_scroll,
                hit.full.top,
                hit.full.bottom,
                clip.top,
                clip.bottom,
            );
            pane.scroll_y = pane.scroll_target;
        } else if hit.scroll_pane == 2 {
            self.main_list_scroll = crate::ui_state::reveal(
                self.main_list_scroll,
                self.main_list_max_scroll,
                hit.full.top,
                hit.full.bottom,
                list.top,
                list.bottom,
            );
        }
        self.invalidate_visible();
    }

    fn handle_keydown(&mut self, id: SurfaceId, hwnd: HWND, vk: u16) {
        if !self.accepts_input(id) {
            return;
        }
        if self.pane_mut(id).dragging_slider || self.pane_mut(id).pending_click.is_some() {
            if vk == VK_ESCAPE.0 {
                self.handle_lbutton_up(id, hwnd);
            }
            return;
        }
        let ctrl = (unsafe { GetKeyState(VK_CONTROL.0 as i32) } as u16 & 0x8000) != 0;
        let shift = (unsafe { GetKeyState(VK_SHIFT.0 as i32) } as u16 & 0x8000) != 0;

        // Global window shortcuts (Section 9.3: Ctrl+, Settings, F5 Refresh, Shift+F10 Context menu)
        if vk == VK_APPS.0 || (shift && vk == VK_F10.0) {
            let mut rc = RECT::default();
            let anchor = if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
                Some(POINT {
                    x: (rc.left + rc.right) / 2,
                    y: (rc.top + rc.bottom) / 2,
                })
            } else {
                None
            };
            self.show_tray_context_menu(hwnd, anchor);
            return;
        }
        if ctrl && vk == VK_OEM_COMMA.0 {
            if id == SurfaceId::Flyout {
                self.hide_flyout(false);
            }
            let main_hwnd = self.main_hwnd;
            when_free(move || show_main_window(main_hwnd, MainPage::Settings, false));
            return;
        }
        if vk == VK_F5.0 {
            self.engine.refresh_displays();
            self.engine.apply_all_saved();
            self.refresh_snapshot_and_theme();
            return;
        }
        if vk == VK_BACK.0 && id == SurfaceId::Main {
            if self.main_page == MainPage::Settings {
                self.switch_page(MainPage::Displays);
                self.invalidate_visible();
                return;
            } else if self.narrow_show_details
                && !MainLayout::compute(self.main_w_dip, self.main_h_dip, self.env.text_scale)
                    .two_column
            {
                self.back_to_list();
                self.invalidate_visible();
                return;
            }
        }

        // Tab / Shift+Tab across enabled controls
        if vk == VK_TAB.0 {
            let pane = self.pane_mut(id);
            let enabled_indices: Vec<usize> = pane
                .hits
                .iter()
                .enumerate()
                .filter(|(_, h)| h.enabled)
                .map(|(i, _)| i)
                .collect();
            if enabled_indices.is_empty() {
                return;
            }
            let cur_pos = pane
                .focus_index
                .and_then(|fi| enabled_indices.iter().position(|&idx| idx == fi));
            if let Some(next_pos) = next_focus(cur_pos, enabled_indices.len(), shift) {
                let next_idx = enabled_indices[next_pos];
                self.focus_hit(id, next_idx);
            }
            return;
        }

        // PageUp / PageDown / Home / End when no slider focused
        let focused_hit = self
            .pane_mut(id)
            .focus_index
            .and_then(|fi| self.pane_mut(id).hits.get(fi).cloned());

        if let Some(hit) = focused_hit
            && hit.enabled
            && hit.display_id.as_deref() == self.action_display_id(hit.action, hit.param)
        {
            if hit.kind != ControlKind::Slider && (vk == VK_RETURN.0 || vk == VK_SPACE.0) {
                self.trigger_action(id, &hit);
                return;
            }
            if hit.kind == ControlKind::Slider
                && matches!(
                    vk,
                    x if x == VK_LEFT.0 || x == VK_UP.0 || x == VK_DOWN.0
                        || x == VK_RIGHT.0
                        || x == VK_HOME.0
                        || x == VK_END.0
                )
            {
                let step = if hit.max_v > 1.0 { 1.0 } else { 0.05 };
                let val = if vk == VK_HOME.0 {
                    hit.min_v
                } else if vk == VK_END.0 {
                    hit.max_v
                } else if vk == VK_LEFT.0 || vk == VK_DOWN.0 {
                    (hit.cur_v - step).clamp(hit.min_v, hit.max_v)
                } else {
                    (hit.cur_v + step).clamp(hit.min_v, hit.max_v)
                };
                self.apply_slider_raw_value(hit.display_id.as_deref(), hit.action, val);
                return;
            }
            if hit.kind == ControlKind::ListItem
                && [VK_UP.0, VK_DOWN.0, VK_HOME.0, VK_END.0].contains(&vk)
            {
                let len = self.snap.displays.len();
                if len > 0 {
                    let next = if vk == VK_HOME.0 {
                        0
                    } else if vk == VK_END.0 {
                        len - 1
                    } else if vk == VK_UP.0 {
                        (hit.param as usize).saturating_sub(1)
                    } else {
                        (hit.param as usize + 1).min(len - 1)
                    };
                    if let Some(i) = self.pane_mut(id).hits.iter().position(|h| {
                        h.action == ActionId::SelectDisplay && h.param as usize == next
                    }) {
                        self.select_monitor(next);
                        self.standby_confirm_display = None;
                        self.focus_hit(id, i);
                        self.refresh_snapshot_and_theme();
                    }
                }
                return;
            }
        }

        if matches!(
            vk,
            x if x == VK_PRIOR.0 || x == VK_NEXT.0 || x == VK_HOME.0 || x == VK_END.0
        ) {
            if id == SurfaceId::Main
                && self.main_page == MainPage::Displays
                && self.main_list_max_scroll > 0.
                && self.main_list_rect.bottom > self.main_list_rect.top
                && (self.main_pane.max_scroll == 0.
                    || self
                        .main_pane
                        .focus_index
                        .and_then(|i| self.main_pane.hits.get(i))
                        .is_some_and(|h| h.scroll_pane == 2))
            {
                let step = (self.main_list_rect.bottom - self.main_list_rect.top - 32.).max(48.);
                self.main_list_scroll = if vk == VK_HOME.0 {
                    0.
                } else if vk == VK_END.0 {
                    self.main_list_max_scroll
                } else if vk == VK_NEXT.0 {
                    self.main_list_scroll + step
                } else {
                    self.main_list_scroll - step
                }
                .clamp(0., self.main_list_max_scroll);
                self.invalidate_visible();
                return;
            }
            let instant_scroll = self.effective_motion() == MotionStyle::Off;
            let pane = self.pane_mut(id);
            let page = (pane.clip_rect.bottom - pane.clip_rect.top - 32.0).max(48.0);
            let next = if vk == VK_HOME.0 {
                0.0
            } else if vk == VK_END.0 {
                pane.max_scroll
            } else if vk == VK_NEXT.0 {
                pane.scroll_target + page
            } else {
                pane.scroll_target - page
            };
            pane.scroll_target = next.clamp(0.0, pane.max_scroll);
            if instant_scroll {
                pane.scroll_y = pane.scroll_target;
            }
            unsafe {
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            return;
        }

        // Section 9.3: Esc closes one level at a time!
        if vk == VK_ESCAPE.0 {
            if id == SurfaceId::Main
                && self.main_page == MainPage::Displays
                && self.standby_confirm_display.is_some()
            {
                self.standby_confirm_display = None;
                self.focus_after_navigation = Some(ActionId::RequestStandby);
                self.invalidate_visible();
            } else if self.toast_visible {
                self.dismiss_toast();
            } else if id == SurfaceId::Flyout {
                if self.flyout_picker_open {
                    self.flyout_picker_open = false;
                    // Section 7.1: when collapsing a group, return focus to its toggle button!
                    if let Some(i) = self
                        .flyout_pane
                        .hits
                        .iter()
                        .position(|h| h.action == ActionId::ToggleFlyoutPicker)
                    {
                        self.flyout_pane.focus_index = Some(i);
                    }
                    self.flyout_pane.scroll_y = 0.;
                    self.flyout_pane.scroll_target = 0.;
                    self.reflow_flyout();
                } else {
                    self.hide_flyout(true);
                }
            } else if self.main_page == MainPage::Settings {
                self.switch_page(MainPage::Displays);
                self.invalidate_visible();
            } else if self.narrow_show_details
                && !MainLayout::compute(self.main_w_dip, self.main_h_dip, self.env.text_scale)
                    .two_column
            {
                self.back_to_list();
                self.invalidate_visible();
            }
        }
    }
}

// =========================================================================
// WIN32 WINDOW PROCEDURES & MESSAGE LOOP
// =========================================================================

fn apply_popup_frame(hwnd: HWND, osd: bool, frame: WindowAnimUpdate) {
    let matches = with_app(|app| {
        if osd {
            app.osd_pop.generation == frame.generation
        } else {
            app.flyout_pop.generation == frame.generation
        }
    }) == Some(true);
    if !matches {
        return;
    }
    if frame.hide {
        let prev = if osd {
            HWND::default()
        } else {
            with_app(|app| {
                let fg = unsafe { GetForegroundWindow() };
                if app.flyout_restore_focus && fg == hwnd {
                    app.prev_foreground
                } else {
                    HWND::default()
                }
            })
            .unwrap_or_default()
        };
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
            if !prev.0.is_null()
                && IsWindow(Some(prev)).as_bool()
                && with_app(|app| app.flyout_pop.generation == frame.generation) == Some(true)
            {
                let _ = SetForegroundWindow(prev);
            }
        }
        return;
    }
    if osd {
        let _ = unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), frame.alpha, LWA_ALPHA) };
    }
    let mut pos = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut pos).is_err() || pos.left != frame.x || pos.top != frame.y {
            let _ = SetWindowPos(
                hwnd,
                None,
                frame.x,
                frame.y,
                0,
                0,
                SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let x = (lp.0 & 0xFFFF) as i16 as i32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

fn paint_hwnd(hwnd: HWND, which: u8) {
    let mut ps = PAINTSTRUCT::default();
    unsafe {
        let _ = BeginPaint(hwnd, &mut ps);
    }
    let busy = APP.with(UiCell::busy);
    if !busy {
        with_app(|app| match which {
            0 => app.paint_flyout(),
            1 => app.paint_main(),
            _ => app.paint_osd(),
        });
    }
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
    if busy {
        when_free(move || unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        });
    }
}

unsafe extern "system" fn osd_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_hwnd(hwnd, 2);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DPICHANGED => {
            if lp.0 != 0 {
                let suggested = unsafe { *(lp.0 as *const RECT) };
                when_free(move || {
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            suggested.right.saturating_sub(suggested.left).max(1),
                            suggested.bottom.saturating_sub(suggested.top).max(1),
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    sync_osd_surface(hwnd);
                });
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            when_free(|| {
                with_app(AppState::hide_osd);
            });
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_OSD_HIDE => {
            // A queued WM_TIMER may belong to a previous update. Do not
            // cancel the replacement timer while its deadline is in the future.
            when_free(move || {
                with_app(|app| {
                    if app.osd_hide_at.is_none_or(|t| Instant::now() >= t) {
                        unsafe {
                            let _ = KillTimer(Some(hwnd), TIMER_OSD_HIDE);
                        }
                        app.hide_osd();
                    }
                });
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if APP.with(UiCell::busy)
        && matches!(
            msg,
            WM_CLOSE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_CAPTURECHANGED
                | WM_CANCELMODE
                | WM_KEYDOWN
                | WM_UIA_CMD
        )
    {
        when_free(move || unsafe {
            main_wnd_proc(hwnd, msg, wp, lp);
        });
        return LRESULT(0);
    }

    match msg {
        WM_GETOBJECT if lp.0 as i32 == UiaRootObjectId => {
            crate::win_uia::handle_wm_getobject(hwnd, wp, lp)
        }
        WM_SETFOCUS | WM_KILLFOCUS => unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
            DefWindowProcW(hwnd, msg, wp, lp)
        },
        WM_UIA_CMD => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            with_app(|app| app.process_uia_commands(SurfaceId::Main));
            LRESULT(0)
        }
        WM_PAINT => {
            paint_hwnd(hwnd, 1);
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            let opaque =
                with_app(|app| !app.pal.transparent || app.main_comp_failed).unwrap_or(true);
            if !opaque && wp.0 != 0 {
                let mut rc = RECT::default();
                if unsafe { GetClientRect(hwnd, &mut rc) }.is_ok() {
                    unsafe {
                        let _ = PatBlt(
                            HDC(wp.0 as *mut c_void),
                            0,
                            0,
                            rc.right,
                            rc.bottom,
                            BLACKNESS,
                        );
                    }
                }
            }
            LRESULT(1)
        }
        WM_GETMINMAXINFO => {
            if lp.0 != 0 {
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                let mmi = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
                (mmi.ptMinTrackSize.x, mmi.ptMinTrackSize.y) = min_outer_size(dpi);
            }
            LRESULT(0)
        }
        WM_SIZE => {
            when_free(move || {
                if unsafe { IsIconic(hwnd).as_bool() } {
                    with_app(|app| {
                        app.handle_lbutton_up(SurfaceId::Main, hwnd);
                        app.sync_uia_tree(SurfaceId::Main);
                    });
                } else {
                    sync_surface(hwnd, SurfaceId::Main);
                }
            });
            LRESULT(0)
        }
        WM_EXITSIZEMOVE => {
            with_app(|app| app.save_main_bounds());
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if lp.0 != 0 {
                let suggested = unsafe { *(lp.0 as *const RECT) };
                when_free(move || {
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            suggested.right.saturating_sub(suggested.left).max(1),
                            suggested.bottom.saturating_sub(suggested.top).max(1),
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    sync_surface(hwnd, SurfaceId::Main);
                });
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            with_app(|app| app.handle_mouse_move(SurfaceId::Main, hwnd, x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| app.handle_mouse_leave(SurfaceId::Main, hwnd));
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            let (x, y) = lparam_xy(lp);
            with_app(|app| app.handle_lbutton_down(SurfaceId::Main, hwnd, x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            with_app(|app| app.release_click(SurfaceId::Main, hwnd, lp));
            LRESULT(0)
        }
        WM_CANCELMODE | WM_CAPTURECHANGED => {
            with_app(|app| app.handle_lbutton_up(SurfaceId::Main, hwnd));
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            with_app(|app| app.handle_wheel(SurfaceId::Main, hwnd, delta, lp));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            with_app(|app| app.handle_keydown(SurfaceId::Main, hwnd, wp.0 as u16));
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_SCROLL_MAIN => {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_SCROLL_MAIN);
            }
            with_app(|app| {
                app.main_pane.scroll_recent = false;
                app.invalidate_visible();
            });
            LRESULT(0)
        }
        WM_DESTROY => {
            crate::win_uia::destroyed(hwnd);
            LRESULT(0)
        }
        WM_CLOSE => {
            // Section 9.2: closing Main Window hides to System Tray cleanly; Quit is explicit.
            with_app(|app| app.hide_main_window());
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn flyout_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if APP.with(UiCell::busy)
        && matches!(
            msg,
            WM_ACTIVATE
                | WM_WTSSESSION_CHANGE
                | WM_CAPTURECHANGED
                | WM_CANCELMODE
                | WM_LBUTTONUP
                | WM_CLOSE
                | WM_HOTKEY
                | WM_COMMAND
                | WM_TRAYICON
                | WM_KEYDOWN
                | WM_LBUTTONDOWN
                | WM_UIA_CMD
        )
    {
        when_free(move || unsafe {
            flyout_wnd_proc(hwnd, msg, wp, lp);
        });
        return LRESULT(0);
    }
    if msg >= 0xc000 && TASKBAR_CREATED.with(|id| *id == msg) {
        when_free(|| {
            with_app(|app| {
                app.tray_added = false;
                app.update_tray_icon_for_taskbar();
            });
        });
        return LRESULT(0);
    }
    let intercepted = with_app(|app| {
        if app.modal_dialog_open
            && matches!(
                msg,
                WM_TRAYICON | WM_HOTKEY | WM_CLOSE | WM_LBUTTONDOWN | WM_KEYDOWN | WM_COMMAND
            )
        {
            return Some(LRESULT(0));
        }
        None
    })
    .flatten();
    if let Some(res) = intercepted {
        return res;
    }

    match msg {
        WM_GETOBJECT if lp.0 as i32 == UiaRootObjectId => {
            crate::win_uia::handle_wm_getobject(hwnd, wp, lp)
        }
        WM_SETFOCUS | WM_KILLFOCUS => unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
            DefWindowProcW(hwnd, msg, wp, lp)
        },
        WM_UIA_CMD => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            with_app(|app| app.process_uia_commands(SurfaceId::Flyout));
            LRESULT(0)
        }
        WM_PAINT => {
            paint_hwnd(hwnd, 0);
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            let opaque =
                with_app(|app| !app.pal.transparent || app.flyout_comp_failed).unwrap_or(true);
            if !opaque && wp.0 != 0 {
                let mut rc = RECT::default();
                if unsafe { GetClientRect(hwnd, &mut rc) }.is_ok() {
                    unsafe {
                        let _ = PatBlt(
                            HDC(wp.0 as *mut c_void),
                            0,
                            0,
                            rc.right,
                            rc.bottom,
                            BLACKNESS,
                        );
                    }
                }
            }
            LRESULT(1)
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
                with_app(|app| {
                    if !app.modal_dialog_open {
                        app.hide_flyout(false);
                    }
                });
            }
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
        WM_DPICHANGED => {
            if lp.0 != 0 {
                let suggested = unsafe { *(lp.0 as *const RECT) };
                when_free(move || {
                    unsafe {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            suggested.left,
                            suggested.top,
                            suggested.right.saturating_sub(suggested.left).max(1),
                            suggested.bottom.saturating_sub(suggested.top).max(1),
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    sync_surface(hwnd, SurfaceId::Flyout);
                });
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lp);
            with_app(|app| app.handle_mouse_move(SurfaceId::Flyout, hwnd, x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| app.handle_mouse_leave(SurfaceId::Flyout, hwnd));
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            let (x, y) = lparam_xy(lp);
            with_app(|app| app.handle_lbutton_down(SurfaceId::Flyout, hwnd, x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            with_app(|app| app.release_click(SurfaceId::Flyout, hwnd, lp));
            LRESULT(0)
        }
        WM_CANCELMODE | WM_CAPTURECHANGED => {
            with_app(|app| app.handle_lbutton_up(SurfaceId::Flyout, hwnd));
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            with_app(|app| app.handle_wheel(SurfaceId::Flyout, hwnd, delta, lp));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            with_app(|app| app.handle_keydown(SurfaceId::Flyout, hwnd, wp.0 as u16));
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lp.0 & 0xFFFF) as u32;
            let v4 = (lp.0 as u32 >> 16) == 1;
            let anchor = v4.then(|| {
                let (x, y) = lparam_xy(LPARAM(wp.0 as isize));
                POINT { x, y }
            });
            if (v4 && matches!(ev, NIN_SELECT | NIN_KEYSELECT)) || (!v4 && ev == WM_LBUTTONUP) {
                with_app(|app| {
                    if app.flyout_pop.visible && !app.flyout_pop.closing {
                        app.hide_flyout(false);
                    } else {
                        app.open_flyout(anchor);
                    }
                });
            } else if (!v4 && ev == WM_RBUTTONUP) || ev == WM_CONTEXTMENU {
                with_app(|app| app.show_tray_context_menu(hwnd, anchor));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wp.0 & 0xFFFF;
            with_app(|app| {
                if app.display_change_pending && matches!(id, MENU_DAY | MENU_EVENING | MENU_GAMING)
                {
                    return;
                }
                match id {
                    MENU_SHOW_FLYOUT => app.open_flyout(None),
                    MENU_OPEN_MAIN => {
                        app.hide_flyout(false);
                        let mhwnd = app.main_hwnd;
                        when_free(move || show_main_window(mhwnd, MainPage::Displays, true));
                    }
                    MENU_OPEN_SETTINGS => {
                        app.hide_flyout(false);
                        let mhwnd = app.main_hwnd;
                        when_free(move || show_main_window(mhwnd, MainPage::Settings, false));
                    }
                    MENU_DAY => {
                        app.engine.apply_preset(PresetKind::Day);
                        app.poll_and_show_osd();
                    }
                    MENU_EVENING => {
                        app.engine.apply_preset(PresetKind::Evening);
                        app.poll_and_show_osd();
                    }
                    MENU_GAMING => {
                        app.engine.apply_preset(PresetKind::Gaming);
                        app.poll_and_show_osd();
                    }
                    MENU_THEME_SYS => app.engine.set_theme(ThemeMode::System),
                    MENU_THEME_LIGHT => app.engine.set_theme(ThemeMode::Light),
                    MENU_THEME_DARK => app.engine.set_theme(ThemeMode::Dark),
                    MENU_MOTION_FLUID => app.engine.set_motion_style(MotionStyle::Fluid),
                    MENU_MOTION_CALM => app.engine.set_motion_style(MotionStyle::Calm),
                    MENU_MOTION_OFF => app.engine.set_motion_style(MotionStyle::Off),
                    MENU_AUTOSTART => {
                        let ok = app.engine.set_launch_at_login(!app.snap.launch_at_login);
                        app.engine.check_command(ok);
                    }
                    MENU_QUIT => {
                        app.save_main_bounds();
                        unsafe { PostQuitMessage(0) };
                        return;
                    }
                    _ => {}
                }
                app.refresh_snapshot_and_theme();
            });
            LRESULT(0)
        }
        WM_HOTKEY => {
            let dev = get_monitor_under_cursor().unwrap_or_default();
            with_app(|app| {
                if app.display_change_pending && wp.0 as i32 != HK_TOGGLE_UI {
                    return;
                }
                match wp.0 as i32 {
                    HK_BRIGHT_UP => {
                        app.engine.adjust_brightness_step(&dev, 0.05);
                        app.poll_and_show_osd();
                    }
                    HK_BRIGHT_DN => {
                        app.engine.adjust_brightness_step(&dev, -0.05);
                        app.poll_and_show_osd();
                    }
                    HK_PRESET_DAY => {
                        app.engine.apply_preset(PresetKind::Day);
                        app.poll_and_show_osd();
                    }
                    HK_PRESET_EVE => {
                        app.engine.apply_preset(PresetKind::Evening);
                        app.poll_and_show_osd();
                    }
                    HK_PRESET_GAME => {
                        app.engine.apply_preset(PresetKind::Gaming);
                        app.poll_and_show_osd();
                    }
                    HK_TOGGLE_UI => {
                        if app.flyout_pop.visible && !app.flyout_pop.closing {
                            app.hide_flyout(false);
                        } else {
                            app.open_flyout(None);
                        }
                    }
                    _ => {}
                }
                app.refresh_snapshot_and_theme();
            });
            LRESULT(0)
        }
        WM_TIMER => {
            with_app(|app| match wp.0 {
                TIMER_DISPLAY | TIMER_SETTINGS => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), wp.0);
                    }
                    if wp.0 == TIMER_DISPLAY {
                        app.cancel_pointer_inputs();
                        let mh = app.main_hwnd;
                        app.display_change_pending = false;
                        app.engine.refresh_displays();
                        app.engine.apply_all_saved();
                        if let Some(id) = app.interrupted_drag.take()
                            && !app.engine.displays.iter().any(|d| d.id == id)
                        {
                            app.show_toast(
                                tr(
                                    "Выбранный дисплей отключён",
                                    "Selected display disconnected",
                                ),
                                true,
                            );
                        }
                        // Re-clamp visible Main Window if a secondary monitor disconnected
                        if app.main_visible
                            && !unsafe { IsIconic(mh).as_bool() || IsZoomed(mh).as_bool() }
                        {
                            let areas = enumerate_work_areas();
                            let dpi = app.main_dpi;
                            let (min_w, min_h) = min_outer_size(dpi);
                            let mut rc = RECT::default();
                            if unsafe { GetWindowRect(mh, &mut rc) }.is_ok() {
                                let cur = [rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top];
                                let safe = restore_window_bounds(
                                    Some(cur),
                                    &areas,
                                    dip_to_px(MainLayout::DEFAULT_WINDOW_W_DIP, dpi),
                                    dip_to_px(MainLayout::DEFAULT_WINDOW_H_DIP, dpi),
                                    min_w,
                                    min_h,
                                );
                                if safe != RectI::new(rc.left, rc.top, rc.right, rc.bottom) {
                                    when_free(move || unsafe {
                                        let _ = SetWindowPos(
                                            mh,
                                            None,
                                            safe.left,
                                            safe.top,
                                            safe.width(),
                                            safe.height(),
                                            SWP_NOZORDER | SWP_NOACTIVATE,
                                        );
                                    });
                                }
                            }
                        }
                    } else {
                        app.env = query_system_env();
                        app.palette_key = None;
                        app.update_tray_icon_for_taskbar();
                    }
                    app.refresh_snapshot_and_theme();
                    if app.flyout_pop.visible && !app.flyout_pop.closing {
                        app.reflow_flyout();
                    }
                    if app.osd_pop.visible && !app.osd_pop.closing {
                        let osd = app.osd_hwnd;
                        when_free(move || show_osd_popup(osd, true));
                    }
                }
                TIMER_AUTOPAUSE => {
                    if !app.tray_added {
                        app.update_tray_icon_for_taskbar();
                    }
                    app.engine.tick_auto_pause();
                }
                TIMER_SCROLL_FLYOUT => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_SCROLL_FLYOUT);
                    }
                    app.flyout_pane.scroll_recent = false;
                    app.invalidate_visible();
                }
                TIMER_TOAST_HIDE if app.toast_deadline.is_some_and(|t| Instant::now() >= t) => {
                    app.dismiss_toast();
                }
                _ => {}
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            // GDI may recycle a display name before the debounced enumeration.
            when_free(move || {
                with_app(|app| {
                    if !app.display_change_pending {
                        app.display_change_pending = true;
                        app.standby_confirm_display = None;
                        app.sync_uia_tree(SurfaceId::Main);
                        app.sync_uia_tree(SurfaceId::Flyout);
                        app.interrupted_drag = app
                            .main_pane
                            .dragging_display_id
                            .clone()
                            .or_else(|| app.flyout_pane.dragging_display_id.clone());
                        app.cancel_pointer_inputs();
                    }
                });
                if unsafe { SetTimer(Some(hwnd), TIMER_DISPLAY, 200, None) } == 0 {
                    unsafe {
                        flyout_wnd_proc(hwnd, WM_TIMER, WPARAM(TIMER_DISPLAY), LPARAM(0));
                    }
                }
            });
            LRESULT(0)
        }
        WM_UI_SETTINGS
        | WM_THEMECHANGED
        | WM_SYSCOLORCHANGE
        | WM_SETTINGCHANGE
        | WM_DWMCOLORIZATIONCOLORCHANGED
        | WM_POWERBROADCAST => {
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_SETTINGS, 100, None);
            }
            LRESULT(isize::from(msg == WM_POWERBROADCAST))
        }
        WM_CLOSE => {
            with_app(|app| app.hide_flyout(false));
            LRESULT(0)
        }
        WM_WTSSESSION_CHANGE => {
            if wp.0 as u32 == WTS_SESSION_LOCK {
                with_app(|app| app.engine.on_session_lock_changed(true));
            } else if wp.0 as u32 == WTS_SESSION_UNLOCK {
                with_app(|app| app.engine.on_session_lock_changed(false));
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            crate::win_uia::destroyed(hwnd);
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

pub fn run_native_app() -> i32 {
    let Ok(mutex) = (unsafe { CreateMutexW(None, true, w!("Local\\LumaWin_SingleInstance_v1")) })
    else {
        return 1;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(mutex);
        }
        return 0;
    }

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    if unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.is_err() {
        unsafe {
            let _ = CloseHandle(mutex);
        }
        return 1;
    }

    let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let app_icon =
        unsafe { LoadIconW(Some(hinst.into()), PCWSTR(std::ptr::without_provenance(1))) }
            .ok()
            .unwrap_or_default();
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();

    for (name, proc_fn) in [
        (
            w!("LumaWinFlyout"),
            flyout_wnd_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        ),
        (
            w!("LumaWinMain"),
            main_wnd_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        ),
        (
            w!("LumaWinOsd"),
            osd_wnd_proc as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        ),
    ] {
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(proc_fn),
            hInstance: hinst.into(),
            hIcon: app_icon,
            hIconSm: app_icon,
            hCursor: cursor,
            lpszClassName: name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }
    }

    let flyout_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("LumaWinFlyout"),
            w!("LumaWin"),
            WS_POPUP,
            0,
            0,
            396,
            360,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    }
    .unwrap_or_default();

    let main_hwnd = unsafe {
        CreateWindowExW(
            Default::default(),
            w!("LumaWinMain"),
            w!("LumaWin"),
            WS_OVERLAPPEDWINDOW,
            100,
            100,
            960,
            680,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    }
    .unwrap_or_default();

    let osd_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            w!("LumaWinOsd"),
            w!("LumaWin OSD"),
            WS_POPUP,
            0,
            0,
            272,
            56,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    }
    .unwrap_or_default();

    if flyout_hwnd.0.is_null() || main_hwnd.0.is_null() || osd_hwnd.0.is_null() {
        for h in [osd_hwnd, main_hwnd, flyout_hwnd] {
            if !h.0.is_null() {
                unsafe {
                    let _ = DestroyWindow(h);
                }
            }
        }
        unsafe {
            RoUninitialize();
            let _ = CloseHandle(mutex);
        }
        return 1;
    }

    let mut engine = LumaEngine::new(WinDisplayBackend::default());
    engine.apply_all_saved();
    let snap = engine.snapshot();
    let unsubscribe_settings = subscribe_settings(flyout_hwnd);
    let power = unsafe {
        RegisterPowerSettingNotification(
            windows::Win32::Foundation::HANDLE(flyout_hwnd.0),
            &GUID_POWER_SAVING_STATUS,
            windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE,
        )
    };
    let env = query_system_env();
    let pal = build_palette(&env, snap.theme, snap.use_transparency, true);
    let solid_pal = build_palette(&env, snap.theme, false, false);
    let tray_icon = create_tray_icon(&env);

    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: flyout_hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: WM_TRAYICON,
        hIcon: tray_icon,
        ..Default::default()
    };
    let tip = to_wide_null(if is_russian() {
        "LumaWin — Дисплеи и живые обои"
    } else {
        "LumaWin — Display & Live Wallpapers"
    });
    let n = tip.len().min(nid.szTip.len() - 1);
    nid.szTip[..n].copy_from_slice(&tip[..n]);
    let tray_added = add_tray_icon(&mut nid);

    let flyout_uia = UiaTree::new(flyout_hwnd, tr("Панель LumaWin", "LumaWin Panel"));
    let main_uia = UiaTree::new(main_hwnd, "LumaWin");

    let state = AppState {
        engine,
        snap,
        env,
        pal,
        pal_from: pal,
        pal_target: pal,
        pal_blend: Smooth::new(1.0, 14.0, 0.002),
        solid_pal,
        flyout_hwnd,
        main_hwnd,
        osd_hwnd,
        prev_foreground: HWND::default(),
        tray_icon,
        nid,
        tray_added,
        d2d_factory: None,
        dwrite_factory: None,
        flyout_rt: None,
        main_rt: None,
        osd_rt: None,
        flyout_comp_failed: false,
        main_comp_failed: false,
        palette_key: None,
        polling: false,
        flyout_backdrop_ok: false,
        main_backdrop_ok: false,
        tf: TextFormats::default(),
        flyout_uia,
        main_uia,
        selected_display: 0,
        flyout_picker_open: false,
        main_visible: false,
        main_page: MainPage::Displays,
        other_page_scroll: 0.,
        focus_after_navigation: None,
        display_change_pending: false,
        interrupted_drag: None,
        narrow_show_details: false,
        standby_confirm_display: None,
        modal_dialog_open: false,
        flyout_dpi: 96,
        flyout_w_dip: 396.0,
        flyout_h_dip: 360.0,
        flyout_anchor_x: 0,
        flyout_anchor_y: 0,
        flyout_last_anchor: None,
        flyout_restore_focus: false,
        flyout_pop: PopupState::new(DURATION_FLYOUT_IN, DURATION_FLYOUT_OUT),
        main_dpi: 96,
        main_w_dip: 960.0,
        main_h_dip: 680.0,
        main_list_scroll: 0.0,
        main_list_max_scroll: 0.0,
        main_list_rect: D2D_RECT_F::default(),
        main_list_marker: Spring::smooth_layout(0.0),
        osd_dpi: 96,
        osd_w_dip: 272.0,
        osd_h_dip: 56.0,
        osd_anchor_x: 0,
        osd_anchor_y: 0,
        osd_pop: PopupState::new(DURATION_OSD_IN, DURATION_OSD_OUT),
        osd: None,
        osd_hide_at: None,
        osd_progress_anim: Smooth::new(0.0, 18.0, 0.001),
        flyout_pane: PaneState::new(),
        main_pane: PaneState::new(),
        toast_visible: false,
        toast_is_warning: false,
        toast_text: String::new(),
        toast_deadline: None,
    };

    APP.with(|cell| cell.replace(Some(state)));

    with_app(|app| {
        let _ = unsafe { WTSRegisterSessionNotification(flyout_hwnd, NOTIFY_FOR_THIS_SESSION) };
        if app.snap.hotkeys_enabled {
            let bindings = [
                (HK_BRIGHT_UP, VK_UP.0 as u32),
                (HK_BRIGHT_DN, VK_DOWN.0 as u32),
                (HK_PRESET_DAY, b'1' as u32),
                (HK_PRESET_EVE, b'2' as u32),
                (HK_PRESET_GAME, b'3' as u32),
                (HK_TOGGLE_UI, b'L' as u32),
            ];
            for (id, key) in bindings {
                let _ =
                    unsafe { RegisterHotKey(Some(flyout_hwnd), id, MOD_CONTROL | MOD_ALT, key) };
            }
        }
        app.open_flyout(None);
    });

    let mut msg: MSG = unsafe { zeroed() };
    let mut loop_err = false;
    let mut clock = FrameClock::default();
    'main: loop {
        let animating = with_app(|app| app.has_active_animations()).unwrap_or(false);
        if animating {
            for _ in 0..64 {
                if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                    break;
                }
                if msg.message == WM_QUIT {
                    break 'main;
                }
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let frame_start = Instant::now();
            let dt = clock.next(frame_start);
            let updates = with_app(|app| app.step_animations(dt));
            if let Some(upd) = updates {
                if let Some(frame) = upd.flyout {
                    apply_popup_frame(flyout_hwnd, false, frame);
                }
                if let Some(frame) = upd.osd {
                    apply_popup_frame(osd_hwnd, true, frame);
                }
                if upd.repaint_flyout {
                    with_app(|app| {
                        if app.flyout_pop.visible {
                            app.paint_flyout();
                        }
                    });
                }
                if upd.repaint_main {
                    with_app(|app| {
                        if app.main_visible
                            && unsafe {
                                IsWindowVisible(main_hwnd).as_bool()
                                    && !IsIconic(main_hwnd).as_bool()
                            }
                        {
                            app.paint_main();
                        }
                    });
                }
                if upd.repaint_osd {
                    with_app(|app| {
                        if app.osd_pop.visible {
                            app.paint_osd();
                        }
                    });
                }
            }
            let flush_start = Instant::now();
            let failed = unsafe { DwmFlush() }.is_err();
            let immediate = flush_start.elapsed() < Duration::from_micros(250);
            let floor = Duration::from_millis(
                if failed || (immediate && frame_start.elapsed() < Duration::from_millis(1)) {
                    8
                } else {
                    2
                },
            );
            if let Some(delay) = floor.checked_sub(frame_start.elapsed()) {
                std::thread::sleep(delay);
            }
        } else {
            clock.idle();
            let res = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
            if res == 0 {
                break 'main;
            }
            if res < 0 {
                loop_err = true;
                break 'main;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    // Clean teardown (disconnect UIA & drop COM before Destroying HWNDs and RoUninitialize)
    for id in [
        HK_BRIGHT_UP,
        HK_BRIGHT_DN,
        HK_PRESET_DAY,
        HK_PRESET_EVE,
        HK_PRESET_GAME,
        HK_TOGGLE_UI,
    ] {
        unsafe {
            let _ = UnregisterHotKey(Some(flyout_hwnd), id);
        }
    }
    if let Some(unsubscribe) = unsubscribe_settings {
        unsubscribe();
    }
    unsafe {
        if let Ok(power) = power {
            let _ = UnregisterPowerSettingNotification(power);
        }
        let _ = WTSUnRegisterSessionNotification(flyout_hwnd);
    }

    if let Some(mut app) = APP.with(|cell| cell.replace(None)) {
        crate::win_uia::disconnect(&app.flyout_uia);
        crate::win_uia::disconnect(&app.main_uia);
        if app.tray_added {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &app.nid);
            }
        }
        if !app.tray_icon.0.is_null() {
            unsafe {
                let _ = DestroyIcon(app.tray_icon);
            }
        }
        app.engine.shutdown();
        drop(app);
    }

    unsafe {
        let _ = DestroyWindow(osd_hwnd);
        let _ = DestroyWindow(main_hwnd);
        let _ = DestroyWindow(flyout_hwnd);
        RoUninitialize();
        let _ = CloseHandle(mutex);
    }
    if loop_err { 1 } else { 0 }
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    #[test]
    fn system_transparency_veto_is_temporary_and_independent_of_theme() {
        let mut env = SystemEnv {
            apps_light: false,
            taskbar_light: true,
            sys_transparency: false,
            sys_animations: true,
            text_scale: 2.25,
            high_contrast: None,
            power_saver: false,
            always_show_scrollbars: false,
            shell_accent_prevalence: false,
            border_accent_prevalence: false,
            accents: None,
        };
        let saved = true;
        let blocked = build_palette(&env, ThemeMode::System, saved, true);
        assert!(blocked.dark);
        assert!(!blocked.transparent);
        env.sys_transparency = true;
        assert!(build_palette(&env, ThemeMode::System, saved, true).transparent);
        assert!(!build_palette(&env, ThemeMode::System, false, true).transparent);
        assert!(!build_palette(&env, ThemeMode::System, saved, false).transparent);
        assert!(!build_palette(&env, ThemeMode::Light, saved, true).dark);
    }

    #[test]
    fn scrollbars_follow_preferences_and_wake_for_precision_input() {
        let mut pane = PaneState::new();
        pane.max_scroll = 90.0;
        pane.sync_scrollbar(330.0, true, MotionStyle::Fluid);
        assert_eq!(pane.scrollbar_alpha.value, 1.0);
        assert_eq!(pane.scrollbar_width.value, 6.0);
        pane.sync_scrollbar(330.0, false, MotionStyle::Off);
        assert_eq!(pane.scrollbar_alpha.value, 0.0);
        pane.scroll_recent = true;
        pane.sync_scrollbar(330.0, false, MotionStyle::Fluid);
        assert!(pane.is_animating(false));
        pane.sync_scrollbar(330.0, false, MotionStyle::Off);
        assert_eq!(pane.scrollbar_alpha.value, 1.0);
        pane.scroll_recent = false;
        pane.sync_scrollbar(330.0, false, MotionStyle::Fluid);
        assert!(pane.is_animating(false));
        for _ in 0..120 {
            pane.step(1.0 / 60.0, MotionStyle::Fluid, false);
        }
        assert!(!pane.is_animating(false));
        assert_eq!(pane.scrollbar_alpha.value, 0.0);
        pane.mouse_inside = true;
        pane.mouse_x = 329.0;
        pane.sync_scrollbar(330.0, false, MotionStyle::Off);
        assert_eq!(pane.scrollbar_width.value, 6.0);
        assert_eq!(pane.scrollbar_alpha.value, 1.0);
    }
}
