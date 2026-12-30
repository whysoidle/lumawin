//! 100% pure Rust Windows 11 Fluent 2 & Airy Glass System Tray UI + click-through OSD HUD.
//!
//! Powered directly by Microsoft's official `windows` crate (Direct2D + DirectWrite + DWM +
//! Shell_NotifyIconW + WTS Session Lock + Global Hotkeys) with ZERO C++ and ZERO C FFI glue.
//! Implements `/Users/whyso/.config/design-system/windows-fluent2.md`.

#![cfg(target_os = "windows")]

use crate::anim::{ContactGlow, MAX_DT, Smooth, Spring, attention_pulse, fluent_decelerate, lerp};
use crate::ui_state::{
    FrameClock, UiCell, content_x, next_focus, popup_active, popup_offset, refresh_choices,
    scrollbar_thumb,
};
use crate::win_surface::{Layer, Surface};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::UI::Color as WinUiColor;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{
    COLORREF, CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HWND, LPARAM,
    LRESULT, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F, D2D1_GRADIENT_STOP,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1CreateFactory, ID2D1Factory, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_REGULAR, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat,
};
use windows::Win32::Graphics::Dwm::{
    DWM_SYSTEMBACKDROP_TYPE, DWM_WINDOW_CORNER_PREFERENCE, DWMSBT_NONE, DWMSBT_TRANSIENTWINDOW,
    DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BI_BITFIELDS, BITMAPINFO, BITMAPV5HEADER, BLACKNESS, BeginPaint, COLOR_HIGHLIGHT,
    COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateBitmap, CreateDIBSection,
    DIB_RGB_COLORS, DeleteObject, EndPaint, GetDC, GetMonitorInfoW, GetSysColor, HDC, HMONITOR,
    InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow,
    PAINTSTRUCT, PatBlt, ReleaseDC, UpdateWindow,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, REG_DWORD, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetKeyState, MOD_ALT, MOD_CONTROL, RegisterHotKey, ReleaseCapture, SetCapture,
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VK_DOWN, VK_END, VK_ESCAPE,
    VK_F5, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB,
    VK_UP,
};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NIN_SELECT, NINF_KEY, NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CS_HREDRAW, CS_VREDRAW, CopyIcon, CreateIconIndirect, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetClientRect, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect,
    HICON, HWND_TOPMOST, ICONINFO, IDC_ARROW, IDI_APPLICATION, KillTimer, LWA_ALPHA, LoadCursorW,
    LoadIconW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, PM_REMOVE, PeekMessageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_CXSMICON,
    SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SW_HIDE, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetLayeredWindowAttributes, SetTimer,
    SetWindowPos, ShowWindow, SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WA_INACTIVE, WHEEL_DELTA,
    WM_ACTIVATE, WM_APP, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_DWMCOLORIZATIONCOLORCHANGED, WM_ERASEBKGND,
    WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL,
    WM_PAINT, WM_QUIT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED,
    WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows_core::{BOOL, PCWSTR, PWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{AppConfig, MotionStyle, PresetKind, ThemeMode, WallpaperFit};
use crate::engine::{DisplaySnapshot, EngineSnapshot, LumaEngine, OsdKind, OsdMessage};
use crate::i18n::{is_russian, tr};
use crate::win_display::{
    WinDisplayBackend, get_monitor_under_cursor, open_config_folder, to_wide_null,
    wide_slice_to_string,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | NINF_KEY;

fn add_tray_icon(nid: &mut NOTIFYICONDATAW) -> bool {
    if !unsafe { Shell_NotifyIconW(NIM_ADD, nid) }.as_bool() {
        return false;
    }
    // Explorer forgets the callback version after every removal/restart.
    nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_SETVERSION, nid);
    }
    true
}
const TIMER_AUTOPAUSE: usize = 1;
const TIMER_OSD_HIDE: usize = 2;
const TIMER_TOAST_HIDE: usize = 3;
const TIMER_DISPLAY: usize = 4;
const TIMER_SETTINGS: usize = 5;
const TIMER_SCROLL: usize = 6;

const HK_BRIGHT_UP: i32 = 101;
const HK_BRIGHT_DN: i32 = 102;
const HK_PRESET_DAY: i32 = 103;
const HK_PRESET_EVE: i32 = 104;
const HK_PRESET_GAME: i32 = 105;
const HK_TOGGLE_UI: i32 = 106;

const MENU_SHOW: usize = 2001;
const MENU_DAY: usize = 2002;
const MENU_EVENING: usize = 2003;
const MENU_GAMING: usize = 2004;
const MENU_THEME_SYS: usize = 2005;
const MENU_THEME_LIGHT: usize = 2006;
const MENU_THEME_DARK: usize = 2007;
const MENU_AUTOSTART: usize = 2008;
const MENU_QUIT: usize = 2009;
const MENU_MOTION_FLUID: usize = 2010;
const MENU_MOTION_CALM: usize = 2011;
const MENU_MOTION_OFF: usize = 2012;

const FLYOUT_W: f32 = 396.0;
const FLYOUT_H: f32 = 592.0;
const OSD_W: f32 = 272.0;
const OSD_H: f32 = 58.0;

const fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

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

fn colorref_rgb(c: u32) -> (u8, u8, u8) {
    (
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

fn is_apps_light_theme() -> bool {
    read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("AppsUseLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(true)
}

fn is_system_taskbar_light() -> bool {
    read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

fn is_transparency_enabled() -> bool {
    read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("EnableTransparency"),
    )
    .map(|v| v != 0)
    .unwrap_or(true)
}

fn is_high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut HIGHCONTRASTW as *mut c_void),
            Default::default(),
        )
    }
    .is_ok()
        && (hc.dwFlags & HCF_HIGHCONTRASTON) != Default::default()
}

fn is_system_animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    if unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut BOOL as *mut c_void),
            Default::default(),
        )
    }
    .is_ok()
    {
        enabled.as_bool()
    } else {
        true
    }
}

fn is_shell_accent_prevalence() -> bool {
    read_reg_dword(
        w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
        w!("ColorPrevalence"),
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

fn is_border_accent_prevalence() -> bool {
    read_reg_dword(
        w!("Software\\Microsoft\\Windows\\DWM"),
        w!("ColorPrevalence"),
    )
    .map(|v| v != 0)
    .unwrap_or(false)
}

#[derive(Clone, Copy)]
struct Win11AccentPalette {
    base: D2D1_COLOR_F,
    light1: D2D1_COLOR_F,
    light2: D2D1_COLOR_F,
    light3: D2D1_COLOR_F,
    dark1: D2D1_COLOR_F,
    dark2: D2D1_COLOR_F,
}

#[inline]
fn winui_color_to_d2d(c: WinUiColor) -> D2D1_COLOR_F {
    rgba(
        c.R as f32 / 255.0,
        c.G as f32 / 255.0,
        c.B as f32 / 255.0,
        1.0,
    )
}

#[inline]
fn d2d_to_colorref(c: D2D1_COLOR_F) -> u32 {
    let r = (c.r.clamp(0.0, 1.0) * 255.0).round() as u32;
    let g = (c.g.clamp(0.0, 1.0) * 255.0).round() as u32;
    let b = (c.b.clamp(0.0, 1.0) * 255.0).round() as u32;
    r | (g << 8) | (b << 16)
}

fn get_win11_accent_palette() -> Win11AccentPalette {
    if let Ok(ui) = UISettings::new()
        && let (Ok(base), Ok(l1), Ok(l2), Ok(l3), Ok(d1), Ok(d2)) = (
            ui.GetColorValue(UIColorType::Accent),
            ui.GetColorValue(UIColorType::AccentLight1),
            ui.GetColorValue(UIColorType::AccentLight2),
            ui.GetColorValue(UIColorType::AccentLight3),
            ui.GetColorValue(UIColorType::AccentDark1),
            ui.GetColorValue(UIColorType::AccentDark2),
        )
    {
        return Win11AccentPalette {
            base: winui_color_to_d2d(base),
            light1: winui_color_to_d2d(l1),
            light2: winui_color_to_d2d(l2),
            light3: winui_color_to_d2d(l3),
            dark1: winui_color_to_d2d(d1),
            dark2: winui_color_to_d2d(d2),
        };
    }

    // Fallback to DWM AccentColor registry DWORD if WinRT UISettings is unavailable.
    let base = if let Some(abgr) =
        read_reg_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor"))
    {
        rgba(
            (abgr & 0xFF) as f32 / 255.0,
            ((abgr >> 8) & 0xFF) as f32 / 255.0,
            ((abgr >> 16) & 0xFF) as f32 / 255.0,
            1.0,
        )
    } else {
        rgba(0.0, 0.471, 0.831, 1.0)
    };
    let white = rgba(1.0, 1.0, 1.0, 1.0);
    let black = rgba(0.0, 0.0, 0.0, 1.0);
    Win11AccentPalette {
        base,
        light1: lerp_color(base, white, 0.22),
        light2: lerp_color(base, white, 0.42),
        light3: lerp_color(base, white, 0.62),
        dark1: lerp_color(base, black, 0.14),
        dark2: lerp_color(base, black, 0.28),
    }
}

fn contrast_text_for(bg: D2D1_COLOR_F) -> D2D1_COLOR_F {
    let linear = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let lum = 0.2126 * linear(bg.r) + 0.7152 * linear(bg.g) + 0.0722 * linear(bg.b);
    if (lum + 0.05) / 0.05 > 1.05 / (lum + 0.05) {
        rgba(0.0, 0.0, 0.0, 1.0)
    } else {
        rgba(1.0, 1.0, 1.0, 1.0)
    }
}

#[inline]
fn lerp_color(a: D2D1_COLOR_F, b: D2D1_COLOR_F, t: f32) -> D2D1_COLOR_F {
    let k = t.clamp(0.0, 1.0);
    D2D1_COLOR_F {
        r: lerp(a.r, b.r, k),
        g: lerp(a.g, b.g, k),
        b: lerp(a.b, b.b, k),
        a: lerp(a.a, b.a, k),
    }
}

#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    transparent: bool,
    high_contrast: bool,
    backdrop_tint: D2D1_COLOR_F,
    bg_grad_top: D2D1_COLOR_F,
    bg_grad_bottom: D2D1_COLOR_F,
    window_rim: D2D1_COLOR_F,
    card_bg: D2D1_COLOR_F,
    card_bottom_bg: D2D1_COLOR_F,
    card_border: D2D1_COLOR_F,
    card_top_edge: D2D1_COLOR_F,
    card_hover_top_edge: D2D1_COLOR_F,
    card_shadow: D2D1_COLOR_F,
    ctrl_bg: D2D1_COLOR_F,
    ctrl_hover: D2D1_COLOR_F,
    ctrl_press: D2D1_COLOR_F,
    ctrl_border: D2D1_COLOR_F,
    pill_glass_bg: D2D1_COLOR_F,
    pill_glass_border: D2D1_COLOR_F,
    text_primary: D2D1_COLOR_F,
    text_secondary: D2D1_COLOR_F,
    text_muted: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    accent_hover: D2D1_COLOR_F,
    accent_press: D2D1_COLOR_F,
    accent_text: D2D1_COLOR_F,
    dwm_border: Option<u32>,
    track_bg: D2D1_COLOR_F,
    success: D2D1_COLOR_F,
    warning: D2D1_COLOR_F,
    glass_well_bg: D2D1_COLOR_F,
    divider: D2D1_COLOR_F,
    scrollbar_thumb: D2D1_COLOR_F,
}

fn lerp_palette(a: &Palette, b: &Palette, t: f32) -> Palette {
    if t >= 0.999 {
        return *b;
    }
    if t <= 0.001 {
        return *a;
    }
    Palette {
        dark: b.dark,
        transparent: b.transparent,
        high_contrast: b.high_contrast,
        backdrop_tint: lerp_color(a.backdrop_tint, b.backdrop_tint, t),
        bg_grad_top: lerp_color(a.bg_grad_top, b.bg_grad_top, t),
        bg_grad_bottom: lerp_color(a.bg_grad_bottom, b.bg_grad_bottom, t),
        window_rim: lerp_color(a.window_rim, b.window_rim, t),
        card_bg: lerp_color(a.card_bg, b.card_bg, t),
        card_bottom_bg: lerp_color(a.card_bottom_bg, b.card_bottom_bg, t),
        card_border: lerp_color(a.card_border, b.card_border, t),
        card_top_edge: lerp_color(a.card_top_edge, b.card_top_edge, t),
        card_hover_top_edge: lerp_color(a.card_hover_top_edge, b.card_hover_top_edge, t),
        card_shadow: lerp_color(a.card_shadow, b.card_shadow, t),
        ctrl_bg: lerp_color(a.ctrl_bg, b.ctrl_bg, t),
        ctrl_hover: lerp_color(a.ctrl_hover, b.ctrl_hover, t),
        ctrl_press: lerp_color(a.ctrl_press, b.ctrl_press, t),
        ctrl_border: lerp_color(a.ctrl_border, b.ctrl_border, t),
        pill_glass_bg: lerp_color(a.pill_glass_bg, b.pill_glass_bg, t),
        pill_glass_border: lerp_color(a.pill_glass_border, b.pill_glass_border, t),
        text_primary: lerp_color(a.text_primary, b.text_primary, t),
        text_secondary: lerp_color(a.text_secondary, b.text_secondary, t),
        text_muted: lerp_color(a.text_muted, b.text_muted, t),
        accent: lerp_color(a.accent, b.accent, t),
        accent_hover: lerp_color(a.accent_hover, b.accent_hover, t),
        accent_press: lerp_color(a.accent_press, b.accent_press, t),
        accent_text: lerp_color(a.accent_text, b.accent_text, t),
        dwm_border: b.dwm_border,
        track_bg: lerp_color(a.track_bg, b.track_bg, t),
        success: lerp_color(a.success, b.success, t),
        warning: lerp_color(a.warning, b.warning, t),
        glass_well_bg: lerp_color(a.glass_well_bg, b.glass_well_bg, t),
        divider: lerp_color(a.divider, b.divider, t),
        scrollbar_thumb: lerp_color(a.scrollbar_thumb, b.scrollbar_thumb, t),
    }
}

fn build_palette(theme: ThemeMode, allow_glass: bool) -> Palette {
    let high_contrast = is_high_contrast();
    let transparent = allow_glass && !high_contrast && is_transparency_enabled();
    let dark = match theme {
        ThemeMode::Light => false,
        ThemeMode::Dark => true,
        ThemeMode::System => !is_apps_light_theme(),
    };

    if high_contrast {
        let (wr, wg, wb) = colorref_rgb(unsafe { GetSysColor(COLOR_WINDOW) });
        let (tr, tg, tb) = colorref_rgb(unsafe { GetSysColor(COLOR_WINDOWTEXT) });
        let (hr, hg, hb) = colorref_rgb(unsafe { GetSysColor(COLOR_HIGHLIGHT) });
        let (htr, htg, htb) = colorref_rgb(unsafe { GetSysColor(COLOR_HIGHLIGHTTEXT) });
        let bg = rgba(wr as f32 / 255.0, wg as f32 / 255.0, wb as f32 / 255.0, 1.0);
        let fg = rgba(tr as f32 / 255.0, tg as f32 / 255.0, tb as f32 / 255.0, 1.0);
        let ac = rgba(hr as f32 / 255.0, hg as f32 / 255.0, hb as f32 / 255.0, 1.0);
        let act = rgba(
            htr as f32 / 255.0,
            htg as f32 / 255.0,
            htb as f32 / 255.0,
            1.0,
        );
        return Palette {
            dark: (wr as u32 + wg as u32 + wb as u32) < 384,
            transparent: false,
            high_contrast: true,
            backdrop_tint: bg,
            bg_grad_top: bg,
            bg_grad_bottom: bg,
            window_rim: fg,
            card_bg: bg,
            card_bottom_bg: bg,
            card_border: fg,
            card_top_edge: fg,
            card_hover_top_edge: ac,
            card_shadow: rgba(0.0, 0.0, 0.0, 0.0),
            ctrl_bg: bg,
            ctrl_hover: bg,
            ctrl_press: bg,
            ctrl_border: fg,
            pill_glass_bg: ac,
            pill_glass_border: fg,
            text_primary: fg,
            text_secondary: fg,
            text_muted: fg,
            accent: ac,
            accent_hover: ac,
            accent_press: ac,
            accent_text: act,
            dwm_border: None,
            track_bg: fg,
            success: fg,
            warning: fg,
            glass_well_bg: bg,
            divider: fg,
            scrollbar_thumb: fg,
        };
    }

    let win_acc = get_win11_accent_palette();
    let shell_tint = is_shell_accent_prevalence();
    let border_accent = is_border_accent_prevalence();
    let accent = if dark { win_acc.light2 } else { win_acc.dark1 };
    let accent_hover = if dark { win_acc.light1 } else { win_acc.base };
    let accent_press = if dark { win_acc.light3 } else { win_acc.dark2 };
    let accent_text = contrast_text_for(accent);
    let dwm_border = border_accent.then(|| d2d_to_colorref(win_acc.base));
    if dark {
        // Pure Windows 11 Dark Fluent 2 surfaces + optional Windows ColorPrevalence accent wash.
        let (bg_top, bg_bot) = if transparent {
            if shell_tint {
                (
                    rgba(win_acc.dark2.r, win_acc.dark2.g, win_acc.dark2.b, 0.24),
                    rgba(win_acc.dark2.r, win_acc.dark2.g, win_acc.dark2.b, 0.10),
                )
            } else {
                (rgba(1.0, 1.0, 1.0, 0.045), rgba(0.0, 0.0, 0.0, 0.0))
            }
        } else if shell_tint {
            (
                lerp_color(rgba(0.125, 0.125, 0.125, 1.0), win_acc.dark2, 0.28),
                lerp_color(rgba(0.115, 0.115, 0.115, 1.0), win_acc.dark2, 0.18),
            )
        } else {
            (
                rgba(0.125, 0.125, 0.125, 1.0),
                rgba(0.115, 0.115, 0.115, 1.0),
            )
        };
        let window_rim = if border_accent {
            rgba(
                accent.r,
                accent.g,
                accent.b,
                if transparent { 0.62 } else { 0.72 },
            )
        } else {
            rgba(1.0, 1.0, 1.0, if transparent { 0.14 } else { 0.09 })
        };
        Palette {
            dark: true,
            transparent,
            high_contrast: false,
            // Pure alpha 0 exposes full Windows 11 Desktop Acrylic; neutral/accent wash sits cleanly above.
            backdrop_tint: if transparent {
                rgba(0.0, 0.0, 0.0, 0.0)
            } else {
                rgba(0.125, 0.125, 0.125, 1.0)
            },
            bg_grad_top: bg_top,
            bg_grad_bottom: bg_bot,
            window_rim,
            card_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.078)
            } else {
                rgba(0.169, 0.169, 0.169, 1.0)
            },
            card_bottom_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.038)
            } else {
                rgba(0.157, 0.157, 0.157, 1.0)
            },
            card_border: rgba(1.0, 1.0, 1.0, 0.075),
            card_top_edge: rgba(1.0, 1.0, 1.0, 0.16),
            card_hover_top_edge: rgba(1.0, 1.0, 1.0, 0.28),
            card_shadow: rgba(0.0, 0.0, 0.0, if transparent { 0.18 } else { 0.14 }),
            ctrl_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.065)
            } else {
                rgba(0.212, 0.212, 0.212, 1.0)
            },
            ctrl_hover: rgba(1.0, 1.0, 1.0, 0.12),
            ctrl_press: rgba(1.0, 1.0, 1.0, 0.04),
            ctrl_border: rgba(1.0, 1.0, 1.0, 0.10),
            pill_glass_bg: rgba(1.0, 1.0, 1.0, if transparent { 0.13 } else { 0.17 }),
            pill_glass_border: rgba(1.0, 1.0, 1.0, 0.20),
            text_primary: rgba(1.0, 1.0, 1.0, 0.96),
            text_secondary: rgba(1.0, 1.0, 1.0, 0.78),
            text_muted: rgba(1.0, 1.0, 1.0, 0.54),
            accent,
            accent_hover,
            accent_press,
            accent_text,
            dwm_border,
            track_bg: rgba(1.0, 1.0, 1.0, 0.19),
            success: rgba(0.424, 0.796, 0.373, 1.0),
            warning: rgba(0.988, 0.882, 0.0, 1.0),
            glass_well_bg: rgba(1.0, 1.0, 1.0, if transparent { 0.12 } else { 0.09 }),
            divider: rgba(1.0, 1.0, 1.0, 0.08),
            scrollbar_thumb: rgba(1.0, 1.0, 1.0, 0.42),
        }
    } else {
        // Pure Windows 11 Light Fluent 2 surfaces + optional Windows ColorPrevalence accent wash.
        let (bg_top, bg_bot) = if transparent {
            if shell_tint {
                (
                    rgba(win_acc.light3.r, win_acc.light3.g, win_acc.light3.b, 0.24),
                    rgba(win_acc.light3.r, win_acc.light3.g, win_acc.light3.b, 0.09),
                )
            } else {
                (rgba(1.0, 1.0, 1.0, 0.20), rgba(1.0, 1.0, 1.0, 0.06))
            }
        } else if shell_tint {
            (
                lerp_color(rgba(0.953, 0.953, 0.953, 1.0), win_acc.light3, 0.18),
                lerp_color(rgba(0.945, 0.945, 0.945, 1.0), win_acc.light3, 0.10),
            )
        } else {
            (
                rgba(0.953, 0.953, 0.953, 1.0),
                rgba(0.945, 0.945, 0.945, 1.0),
            )
        };
        let window_rim = if border_accent {
            rgba(
                accent.r,
                accent.g,
                accent.b,
                if transparent { 0.58 } else { 0.72 },
            )
        } else {
            rgba(1.0, 1.0, 1.0, if transparent { 0.72 } else { 0.52 })
        };
        Palette {
            dark: false,
            transparent,
            high_contrast: false,
            backdrop_tint: if transparent {
                rgba(0.0, 0.0, 0.0, 0.0)
            } else {
                rgba(0.953, 0.953, 0.953, 1.0)
            },
            bg_grad_top: bg_top,
            bg_grad_bottom: bg_bot,
            window_rim,
            card_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.60)
            } else {
                rgba(1.0, 1.0, 1.0, 0.96)
            },
            card_bottom_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.42)
            } else {
                rgba(0.985, 0.985, 0.985, 0.96)
            },
            card_border: rgba(0.0, 0.0, 0.0, 0.065),
            card_top_edge: rgba(1.0, 1.0, 1.0, 0.90),
            card_hover_top_edge: rgba(1.0, 1.0, 1.0, 1.0),
            card_shadow: rgba(0.0, 0.0, 0.0, if transparent { 0.065 } else { 0.055 }),
            ctrl_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.62)
            } else {
                rgba(0.985, 0.985, 0.985, 1.0)
            },
            ctrl_hover: rgba(1.0, 1.0, 1.0, 0.85),
            ctrl_press: rgba(0.95, 0.95, 0.95, 0.48),
            ctrl_border: rgba(0.0, 0.0, 0.0, 0.085),
            pill_glass_bg: rgba(1.0, 1.0, 1.0, if transparent { 0.80 } else { 0.96 }),
            pill_glass_border: rgba(1.0, 1.0, 1.0, 0.92),
            text_primary: rgba(0.0, 0.0, 0.0, 0.895),
            text_secondary: rgba(0.0, 0.0, 0.0, 0.61),
            text_muted: rgba(0.0, 0.0, 0.0, 0.45),
            accent,
            accent_hover,
            accent_press,
            accent_text,
            dwm_border,
            track_bg: rgba(0.0, 0.0, 0.0, 0.14),
            success: rgba(0.059, 0.482, 0.059, 1.0),
            warning: rgba(0.616, 0.365, 0.0, 1.0),
            glass_well_bg: rgba(1.0, 1.0, 1.0, if transparent { 0.58 } else { 0.86 }),
            divider: rgba(0.0, 0.0, 0.0, 0.065),
            scrollbar_thumb: rgba(0.0, 0.0, 0.0, 0.36),
        }
    }
}

fn apply_dwm_airy_backdrop(hwnd: HWND, pal: &Palette) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let dark_mode = BOOL::from(pal.dark);
    let backdrop: DWM_SYSTEMBACKDROP_TYPE = if pal.transparent {
        DWMSBT_TRANSIENTWINDOW
    } else {
        DWMSBT_NONE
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
            &dark_mode as *const _ as *const c_void,
            size_of::<BOOL>() as u32,
        );
        let border_col: u32 = pal.dwm_border.unwrap_or(DWMWA_COLOR_DEFAULT);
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

fn create_tray_icon(taskbar_is_light: bool) -> HICON {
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

    let hc = is_high_contrast();
    let (tr, tg, tb) = colorref_rgb(unsafe { GetSysColor(COLOR_WINDOWTEXT) });
    let (cr, cg, cb) = if hc {
        (tr, tg, tb)
    } else if taskbar_is_light {
        (28u8, 32u8, 40u8)
    } else {
        (250u8, 252u8, 255u8)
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
            let a = (a_ring * 0.88).max(a_core).clamp(0.0, 1.0);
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

// GetDpiForMonitor is not PMv2-aware. A hidden 1px window on a different
// monitor gives its actual DPI without moving or flashing the live flyout.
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
enum ControlKind {
    Button,
    Toggle,
    Slider,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActionId {
    RefreshDisplays,
    SelectDisplay,
    NextDisplays,
    SelectTab,
    SliderBrightness,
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
    StandbyDisplay,
    SliderLutContrast,
    SliderLutGain,
    SliderLutGamma,
    SliderLutWarmth,
    ResetLut,
    SliderRgbR,
    SliderRgbG,
    SliderRgbB,
    ResetRgb,
    OpenConfig,
    ChooseWallpaper,
    ClearWallpaper,
    SetWallpaperFit,
    SetWallpaperSpeed,
    ToggleWallpaperMute,
    SliderWallpaperVol,
    TogglePauseFs,
    TogglePauseBat,
    TogglePauseLock,
    ToggleOsd,
    CycleTheme,
    CycleMotionStyle,
    ToggleAutostart,
    DismissToast,
    QuitApp,
}

#[inline]
fn control_key(action: ActionId, param: i32) -> u64 {
    ((action as u64) << 32) | (param as u32 as u64)
}

#[derive(Default)]
struct WindowAnimUpdate {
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
    repaint_osd: bool,
}

#[derive(Clone, Copy)]
struct HitRegion {
    rect: D2D_RECT_F,
    kind: ControlKind,
    action: ActionId,
    param: i32,
    min_v: f32,
    max_v: f32,
    cur_v: f32,
    full: D2D_RECT_F,
    scrollable: bool,
}

struct TextFormats {
    title: Option<IDWriteTextFormat>,
    strong: Option<IDWriteTextFormat>,
    body: Option<IDWriteTextFormat>,
    caption: Option<IDWriteTextFormat>,
    caption_bold: Option<IDWriteTextFormat>,
    center_body: Option<IDWriteTextFormat>,
    center_caption: Option<IDWriteTextFormat>,
    right_body: Option<IDWriteTextFormat>,
}

struct AppState {
    engine: LumaEngine<WinDisplayBackend>,
    snap: EngineSnapshot,
    pal: Palette,
    solid_pal: Palette,
    composition_failed: bool,
    pal_from: Palette,
    pal_target: Palette,
    pal_blend: Smooth,
    system_animations: bool,
    flyout_hwnd: HWND,
    osd_hwnd: HWND,
    tray_icon: HICON,
    nid: NOTIFYICONDATAW,
    tray_added: bool,
    flyout_visible: bool,
    flyout_closing: bool,
    flyout_open: Spring,
    flyout_anchor_x: i32,
    flyout_anchor_y: i32,

    d2d_factory: Option<ID2D1Factory>,
    dwrite_factory: Option<IDWriteFactory>,
    flyout_rt: Option<Rc<Surface>>,
    osd_rt: Option<Rc<Surface>>,
    tf: TextFormats,

    selected_display: usize,
    active_tab: usize,
    scroll_y: f32,
    scroll_target: f32,
    content_height: f32,
    max_scroll: f32,
    dpi_scale: f32,
    osd_scale: f32,

    hits: Vec<HitRegion>,
    hit_clip_active: bool,
    hit_clip_rect: D2D_RECT_F,
    hover_index: Option<usize>,
    focus_index: Option<usize>,
    pressed_key: Option<u64>,
    hit_transform: Matrix3x2,
    mouse_x: f32,
    mouse_y: f32,
    mouse_inside: bool,
    tracking_mouse: bool,
    modal_dialog_open: bool,
    dragging_slider: bool,
    active_slider: Option<HitRegion>,

    // Fluid 60/120+ Hz animation states
    anim_epoch: Instant,
    poll_timer: bool,
    hover_anim: HashMap<u64, Smooth>,
    press_anim: HashMap<u64, Spring>,
    toggle_anim: HashMap<u64, Spring>,
    slider_val_anim: HashMap<u64, Smooth>,
    slider_hover_anim: HashMap<u64, Smooth>,
    slider_drag_anim: HashMap<u64, Smooth>,
    card_hover_anim: HashMap<u32, Smooth>,
    glows: Vec<ContactGlow>,
    tab_pill: Spring,
    tab_slide_x: Spring,
    tab_fade: Smooth,
    display_pill: Spring,
    refresh_spin: Spring,
    logo_hop: Spring,
    scrollbar_alpha: Smooth,
    scrollbar_width: Smooth,
    scroll_recent: bool,

    toast_visible: bool,
    toast_is_warning: bool,
    toast_deadline: Option<Instant>,
    toast_text: String,
    toast_anim: Spring,

    osd: Option<OsdMessage>,
    osd_visible: bool,
    osd_closing: bool,
    osd_hide_at: Option<Instant>,
    osd_open: Spring,
    osd_anchor_x: i32,
    osd_anchor_y: i32,
    osd_progress_anim: Smooth,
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

// These calls can pump messages. Never retain a reference into APP here.
fn choose_wallpaper(hwnd: HWND, target_id: String) {
    let mut file_buf = vec![0u16; 32768];
    let filter: Vec<u16> =
                        "Video Files (*.mp4;*.mov;*.m4v;*.wmv;*.mkv)\0*.mp4;*.mov;*.m4v;*.wmv;*.mkv\0All Files (*.*)\0*.*\0\0"
                            .encode_utf16()
                            .collect();
    let mut ofn = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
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
        app.pressed_key = None;
        if picked {
            let chosen = wide_slice_to_string(&file_buf);
            if !app.snap.displays.iter().any(|d| d.physical.id == target_id) {
                app.show_toast(tr("Монитор отключён", "Display disconnected"), true);
            } else if !chosen.is_empty() {
                app.engine.set_wallpaper(&target_id, Some(chosen));
                app.show_toast(tr("Видео выбрано", "Video selected"), false);
            }
        } else if failed {
            app.show_toast(tr("Не удалось выбрать видео", "File dialog failed"), true);
        }
        app.refresh_snapshot_and_theme();
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    });
}

fn show_popup(hwnd: HWND, osd: bool, anchor: Option<POINT>) {
    let mut pt = anchor.unwrap_or_default();
    if anchor.is_none() && unsafe { GetCursorPos(&mut pt) }.is_err() {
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
    let mut scale = dpi as f32 / 96.0;
    let work = mi.rcWork;
    let margin = (12.0 * scale).round() as i32;
    let max_w = (work.right - work.left - 2 * margin).max(1);
    let max_h = (work.bottom - work.top - 2 * margin).max(1);
    let (width, height) = if osd {
        (OSD_W, OSD_H)
    } else {
        (FLYOUT_W, FLYOUT_H)
    };
    scale = scale
        .min(max_w as f32 / width)
        .min(max_h as f32 / if osd { height } else { 300.0 });
    let pw = ((width * scale).round() as i32).clamp(1, max_w);
    let ph = ((height * scale).round() as i32).clamp(1, max_h);
    let min_x = work.left + margin;
    let x = if osd {
        min_x + (max_w - pw) / 2
    } else {
        (pt.x - pw / 2).clamp(min_x, min_x + max_w - pw)
    };
    let offset = if osd {
        (44.0 * scale).round() as i32
    } else {
        margin
    };
    let y = (work.bottom - ph - offset).max(work.top + margin);
    let flags = if osd {
        SWP_NOACTIVATE | SWP_SHOWWINDOW
    } else {
        SWP_SHOWWINDOW
    };
    let (start_y, start_alpha) = with_app(|app| {
        let motion = app.effective_motion();
        if osd {
            let already_open = app.osd_visible;
            app.osd_visible = true;
            app.osd_closing = false;
            app.osd_hide_at = Some(Instant::now() + Duration::from_millis(1600));
            app.osd_scale = scale;
            app.osd_anchor_x = x;
            app.osd_anchor_y = y;
            if let Some(msg) = &app.osd
                && let Some(p) = msg.progress
            {
                if already_open && motion != MotionStyle::Off {
                    app.osd_progress_anim.set_target(p.clamp(0.0, 1.0));
                } else {
                    app.osd_progress_anim.snap(p.clamp(0.0, 1.0));
                }
            }
        } else {
            app.flyout_visible = true;
            app.flyout_closing = false;
            app.dpi_scale = scale;
            app.flyout_anchor_x = x;
            app.flyout_anchor_y = y;
        }
        let open = if osd {
            &mut app.osd_open
        } else {
            &mut app.flyout_open
        };
        if motion == MotionStyle::Off {
            open.snap(1.0);
        } else {
            open.set_target(1.0);
        }
        let offset = popup_offset(open.value, scale, osd, motion);
        (
            y.saturating_add(offset),
            (open.value * 255.0).round().clamp(1.0, 255.0) as u8,
        )
    })
    .unwrap_or((y, 255));
    if osd
        && unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), start_alpha, LWA_ALPHA) }.is_err()
    {
        with_app(|app| {
            app.osd_visible = false;
            app.osd_open.snap(0.0);
            app.show_toast(tr("OSD недоступен", "OSD unavailable"), true);
        });
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        return;
    }
    if unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), x, start_y, pw, ph, flags) }.is_err() {
        with_app(|app| {
            if osd {
                app.osd_visible = false;
                app.osd_closing = false;
                app.osd_open.snap(0.0);
            } else {
                app.flyout_visible = false;
                app.flyout_closing = false;
                app.flyout_open.snap(0.0);
            }
            app.show_toast(
                tr("Не удалось показать окно", "Unable to show window"),
                true,
            );
        });
        return;
    }
    // A nested WM_DPICHANGED can have accepted a different rectangle.
    sync_target(hwnd, osd, scale);
    if osd {
        if unsafe { SetTimer(Some(hwnd), TIMER_OSD_HIDE, 1600, None) } == 0 {
            with_app(|app| app.hide_osd());
        }
    } else if with_app(|app| app.flyout_visible && !app.flyout_closing) == Some(true) {
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

fn sync_target(hwnd: HWND, osd: bool, requested: f32) {
    let mut rc = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut rc) }.is_err() {
        return;
    }
    let size = D2D_SIZE_U {
        width: rc.right.max(1) as u32,
        height: rc.bottom.max(1) as u32,
    };
    let actual_dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if actual_dpi == 0 {
        requested
    } else {
        actual_dpi as f32 / 96.0
    }
    .min(size.width as f32 / if osd { OSD_W } else { FLYOUT_W })
    .min(size.height as f32 / if osd { OSD_H } else { 300.0 });
    with_app(|app| {
        let target = if osd {
            app.osd_scale = scale;
            &mut app.osd_rt
        } else {
            app.dpi_scale = scale;
            &mut app.flyout_rt
        };
        if let Some(rt) = target {
            unsafe {
                rt.SetDpi(scale * 96.0, scale * 96.0);
                if rt.GetPixelSize() != size {
                    *target = None;
                }
            }
        }
    });
    unsafe {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

fn dpi_changed(hwnd: HWND, osd: bool, dpi: u32, suggested: RECT) {
    if dpi == 0 {
        return;
    }
    // Copy the transient RECT before leaving WM_DPICHANGED.
    when_free(move || {
        let scale = dpi as f32 / 96.0;
        with_app(|app| {
            if osd {
                app.osd_scale = scale;
                app.osd_rt = None;
            } else {
                app.dpi_scale = scale;
                app.flyout_rt = None;
            }
        });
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
        sync_target(hwnd, osd, scale);
        // Suggested coordinates include the current animated displacement.
        // Query the accepted rectangle in case SetWindowPos pumped another DPI change.
        let mut actual = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut actual) }.is_ok() {
            with_app(|app| {
                let motion = app.effective_motion();
                if osd {
                    app.osd_anchor_x = actual.left;
                    app.osd_anchor_y = actual.top.saturating_sub(popup_offset(
                        app.osd_open.value,
                        app.osd_scale,
                        true,
                        motion,
                    ));
                } else {
                    app.flyout_anchor_x = actual.left;
                    app.flyout_anchor_y = actual.top.saturating_sub(popup_offset(
                        app.flyout_open.value,
                        app.dpi_scale,
                        false,
                        motion,
                    ));
                }
            });
        }
    });
}

impl AppState {
    fn pointer_dips(&self, x: i32, y: i32) -> (f32, f32) {
        // Hit regions include the tab translation. Undo only the flyout's
        // uniform opening scale and its pivot, as last drawn.
        let m = self.hit_transform;
        (
            (x as f32 / self.dpi_scale - m.M31) / m.M11,
            (y as f32 / self.dpi_scale - m.M32) / m.M22,
        )
    }

    fn tab_offset(&self) -> f32 {
        if self.effective_motion() == MotionStyle::Off || self.tab_slide_x.value.abs() <= 0.05 {
            0.0
        } else {
            self.tab_slide_x.value
        }
    }

    fn effective_motion(&self) -> MotionStyle {
        if !self.system_animations || self.pal_target.high_contrast {
            MotionStyle::Off
        } else {
            self.snap.motion_style
        }
    }

    fn frame_matches(&self, frame: &WindowAnimUpdate, osd: bool) -> bool {
        let (visible, x, y, open, scale) = if osd {
            (
                self.osd_visible,
                self.osd_anchor_x,
                self.osd_anchor_y,
                self.osd_open.value,
                self.osd_scale,
            )
        } else {
            (
                self.flyout_visible,
                self.flyout_anchor_x,
                self.flyout_anchor_y,
                self.flyout_open.value,
                self.dpi_scale,
            )
        };
        if frame.hide {
            return !visible;
        }
        visible
            && x == frame.x
            && y.saturating_add(popup_offset(open, scale, osd, self.effective_motion())) == frame.y
    }

    fn update_poll_timer(&mut self) {
        let needed = !self.tray_added
            || self
                .snap
                .displays
                .iter()
                .any(|d| d.profile.wallpaper_path.is_some());
        if self.poll_timer != needed {
            unsafe {
                if needed {
                    self.poll_timer =
                        SetTimer(Some(self.flyout_hwnd), TIMER_AUTOPAUSE, 1200, None) != 0;
                } else {
                    let _ = KillTimer(Some(self.flyout_hwnd), TIMER_AUTOPAUSE);
                    self.poll_timer = false;
                }
            }
        }
    }

    fn set_scrollbar_targets(&mut self) {
        let edge = self.mouse_inside && self.mouse_x >= FLYOUT_W - 18.0 && self.max_scroll > 1.0;
        let alpha = if edge || (self.scroll_recent && self.max_scroll > 1.0) {
            1.0
        } else {
            0.0
        };
        let width = if edge { 5.5 } else { 2.5 };
        if self.effective_motion() == MotionStyle::Off {
            self.scrollbar_alpha.snap(alpha);
            self.scrollbar_width.snap(width);
        } else {
            self.scrollbar_alpha.set_target(alpha);
            self.scrollbar_width.set_target(width);
        }
    }

    fn show_toast(&mut self, msg: impl Into<String>, warning: bool) {
        self.toast_text = msg.into();
        self.toast_is_warning = warning;
        self.toast_visible = true;
        let timeout = if warning { 7000 } else { 4500 };
        self.toast_deadline = Some(Instant::now() + Duration::from_millis(timeout));
        if self.effective_motion() == MotionStyle::Off {
            self.toast_anim.snap(1.0);
        } else {
            self.toast_anim.set_target(1.0);
        }
        if !self.flyout_hwnd.0.is_null() {
            unsafe {
                let _ = SetTimer(
                    Some(self.flyout_hwnd),
                    TIMER_TOAST_HIDE,
                    timeout as u32,
                    None,
                );
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
            }
        }
    }

    fn dismiss_toast(&mut self) {
        self.toast_visible = false;
        self.toast_deadline = None;
        if self.effective_motion() == MotionStyle::Off {
            self.toast_anim.snap(0.0);
        } else {
            self.toast_anim.set_target(0.0);
        }
        if !self.flyout_hwnd.0.is_null() {
            unsafe {
                let _ = KillTimer(Some(self.flyout_hwnd), TIMER_TOAST_HIDE);
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
            }
        }
    }

    fn spawn_contact_glow(&mut self, key: u64, x: f32, y: f32) {
        if self.effective_motion() != MotionStyle::Fluid {
            return;
        }
        if self.glows.len() >= 12 {
            self.glows.remove(0);
        }
        self.glows.push(ContactGlow::new(key, x, y));
    }

    fn select_tab(&mut self, next: usize) {
        let next = next.min(2);
        let prev = self.active_tab;
        self.active_tab = next;
        self.hover_index = None;
        self.card_hover_anim.clear();
        self.slider_hover_anim.clear();
        self.scroll_y = 0.0;
        self.scroll_target = 0.0;
        self.focus_index = None;
        if self.effective_motion() == MotionStyle::Off {
            self.tab_pill.snap(next as f32);
            self.tab_slide_x.snap(0.0);
            self.tab_fade.snap(1.0);
        } else {
            self.tab_pill.set_target(next as f32);
            if next != prev {
                let dir = if next > prev { 1.0 } else { -1.0 };
                // Keep position and velocity on rapid retargets.
                if !self.tab_slide_x.is_active() && self.effective_motion() == MotionStyle::Fluid {
                    self.tab_slide_x.snap(dir * 22.0);
                    self.tab_slide_x.set_target(0.0);
                }
                if !self.tab_fade.is_active() {
                    self.tab_fade.snap(0.32);
                }
                self.tab_fade.set_target(1.0);
            }
        }
    }

    fn has_active_animations(&self) -> bool {
        let motion = self.effective_motion();
        // A transition to Off still needs one final native move/hide.
        popup_active(
            self.flyout_visible,
            self.flyout_closing,
            &self.flyout_open,
            false,
        ) || popup_active(
            self.osd_visible,
            self.osd_closing,
            &self.osd_open,
            self.osd_progress_anim.is_active(),
        ) || (self.flyout_visible && motion != MotionStyle::Off && self.content_active())
    }

    fn content_active(&self) -> bool {
        if self.pal_blend.is_active()
            || self.tab_pill.is_active()
            || self.tab_slide_x.is_active()
            || self.tab_fade.is_active()
            || self.display_pill.is_active()
            || self.refresh_spin.is_active()
            || self.logo_hop.is_active()
            || self.toast_anim.is_active()
            || self.scrollbar_alpha.is_active()
            || self.scrollbar_width.is_active()
            || self.scroll_y != self.scroll_target
            || !self.glows.is_empty()
        {
            return true;
        }
        if self.toast_visible
            && self.toast_is_warning
            && self.effective_motion() == MotionStyle::Fluid
        {
            return true;
        }
        self.hover_anim.values().any(Smooth::is_active)
            || self.press_anim.values().any(Spring::is_active)
            || self.toggle_anim.values().any(Spring::is_active)
            || self.slider_val_anim.values().any(Smooth::is_active)
            || self.slider_hover_anim.values().any(Smooth::is_active)
            || self.slider_drag_anim.values().any(Smooth::is_active)
            || self.card_hover_anim.values().any(Smooth::is_active)
    }

    fn step_animations(&mut self, dt: f32) -> FrameUpdates {
        if self.toast_deadline.is_some_and(|t| Instant::now() >= t) {
            self.dismiss_toast();
        }
        let mut out = FrameUpdates::default();
        let motion = self.effective_motion();

        // 1. Flyout open / close slide (crisp ~110 ms Fluent 2 Exit, never fading text ahead of Acrylic)
        if self.flyout_visible || self.flyout_closing {
            let was_active = self.flyout_open.is_active() || self.flyout_closing;
            let still = if self.flyout_closing {
                if motion == MotionStyle::Off {
                    self.flyout_open.snap(0.0);
                    false
                } else {
                    let next = (self.flyout_open.value - dt.clamp(0.0, MAX_DT) / 0.110).max(0.0);
                    self.flyout_open.snap(next);
                    if next > 0.001 {
                        self.flyout_open.set_target(0.0);
                        true
                    } else {
                        self.flyout_open.snap(0.0);
                        false
                    }
                }
            } else {
                self.flyout_open.step(dt, motion)
            };
            if was_active {
                let t = self.flyout_open.value.clamp(0.0, 1.0);
                let slide_px = popup_offset(t, self.dpi_scale, false, motion);
                let hide = self.flyout_closing && !still;
                if hide {
                    self.flyout_visible = false;
                    self.flyout_closing = false;
                    self.flyout_open.snap(0.0);
                }
                out.flyout = Some(WindowAnimUpdate {
                    x: self.flyout_anchor_x,
                    y: self.flyout_anchor_y.saturating_add(slide_px),
                    alpha: if hide { 0 } else { 255 },
                    hide,
                });
                if !hide {
                    out.repaint_flyout = true;
                }
            }
        }

        // 2. OSD open / close + smooth progress bar (crisp ~150 ms layered alpha exit)
        if self.osd_visible || self.osd_closing {
            let was_open_active = self.osd_open.is_active() || self.osd_closing;
            let still_open = if self.osd_closing {
                if motion == MotionStyle::Off {
                    self.osd_open.snap(0.0);
                    false
                } else {
                    let next = (self.osd_open.value - dt.clamp(0.0, MAX_DT) / 0.150).max(0.0);
                    self.osd_open.snap(next);
                    if next > 0.001 {
                        self.osd_open.set_target(0.0);
                        true
                    } else {
                        self.osd_open.snap(0.0);
                        false
                    }
                }
            } else {
                self.osd_open.step(dt, motion)
            };
            let prog_moved = self.osd_progress_anim.is_active();
            self.osd_progress_anim.step(dt, motion);
            if was_open_active {
                let t = self.osd_open.value.clamp(0.0, 1.0);
                let slide_px = popup_offset(t, self.osd_scale, true, motion);
                let hide = self.osd_closing && !still_open;
                if hide {
                    self.osd_visible = false;
                    self.osd_hide_at = None;
                    self.osd_closing = false;
                    self.osd_open.snap(0.0);
                }
                out.osd = Some(WindowAnimUpdate {
                    x: self.osd_anchor_x,
                    y: self.osd_anchor_y.saturating_add(slide_px),
                    alpha: if hide {
                        0
                    } else {
                        (t * 255.0).round().clamp(1.0, 255.0) as u8
                    },
                    hide,
                });
                if !hide {
                    out.repaint_osd = true;
                }
            }
            if prog_moved && self.osd_visible {
                out.repaint_osd = true;
            }
        }

        if !(self.flyout_visible || self.flyout_closing) {
            return out;
        }

        // Include the settling frame. step() returns false on that very frame.
        let mut dirty = self.content_active();

        // 3. Smooth palette crossfade
        if self.pal_blend.is_active() {
            self.pal_blend.step(dt, motion);
            self.pal = lerp_palette(&self.pal_from, &self.pal_target, self.pal_blend.value);
            dirty = true;
            if self.osd_visible {
                out.repaint_osd = true;
            }
        }

        // 4. Inertial scroll + adaptive overlay scrollbar
        let clamped_target = self.scroll_target.clamp(0.0, self.max_scroll);
        self.scroll_target = clamped_target;
        if self.scroll_y != self.scroll_target {
            if motion == MotionStyle::Off {
                self.scroll_y = self.scroll_target;
            } else {
                let rate = if motion == MotionStyle::Calm {
                    24.0
                } else {
                    19.0
                };
                let a = 1.0 - (-rate * dt.clamp(0.0, 0.05)).exp();
                self.scroll_y += (self.scroll_target - self.scroll_y) * a;
                if (self.scroll_y - self.scroll_target).abs() <= 0.2 {
                    self.scroll_y = self.scroll_target;
                }
            }
            dirty = true;
        }

        // Advance every property. Short-circuiting here serializes unrelated springs.
        self.scrollbar_alpha.step(dt, motion);
        self.scrollbar_width.step(dt, motion);
        self.tab_pill.step(dt, motion);
        self.tab_slide_x.step(dt, motion);
        self.tab_fade.step(dt, motion);
        self.display_pill.step(dt, motion);
        self.refresh_spin.step(dt, motion);
        self.logo_hop.step(dt, motion);
        self.toast_anim.step(dt, motion);
        if !self.refresh_spin.is_active() && self.refresh_spin.value >= 359.5 {
            self.refresh_spin.snap(0.0);
        }

        // 6. Per-control hovers, presses, toggles, sliders, cards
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
        for s in self.slider_val_anim.values_mut() {
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        for s in self.slider_hover_anim.values_mut() {
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        for s in self.slider_drag_anim.values_mut() {
            if s.step(dt, motion) {
                dirty = true;
            }
        }
        for s in self.card_hover_anim.values_mut() {
            if s.step(dt, motion) {
                dirty = true;
            }
        }

        // 7. Point-of-Contact Glow ripples
        if !self.glows.is_empty() {
            self.glows.retain_mut(|g| g.step(dt, motion));
            dirty = true;
        }

        // 8. Ambient Attention Pulse on warning toast
        if self.toast_visible && self.toast_is_warning && motion == MotionStyle::Fluid {
            dirty = true;
        }

        if dirty {
            out.repaint_flyout = true;
        }
        out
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
        if let Some(dw) = &self.dwrite_factory
            && self.tf.body.is_none()
        {
            let make = |family: PCWSTR,
                        weight: DWRITE_FONT_WEIGHT,
                        size: f32,
                        align: DWRITE_TEXT_ALIGNMENT|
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
                    let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                    if let Ok(ellipsis) = dw.CreateEllipsisTrimmingSign(&fmt) {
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
            self.tf.title = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                17.0,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            );
            self.tf.strong = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                14.0,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            );
            self.tf.body = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                14.0,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            );
            self.tf.caption = make(
                font,
                DWRITE_FONT_WEIGHT_REGULAR,
                12.0,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            );
            self.tf.caption_bold = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                12.0,
                DWRITE_TEXT_ALIGNMENT_LEADING,
            );
            self.tf.center_body = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                13.0,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            self.tf.center_caption = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                12.0,
                DWRITE_TEXT_ALIGNMENT_CENTER,
            );
            self.tf.right_body = make(
                font,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                13.0,
                DWRITE_TEXT_ALIGNMENT_TRAILING,
            );
        }
    }

    fn create_rt(&self, hwnd: HWND) -> Option<Rc<Surface>> {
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
        let compose = hwnd == self.flyout_hwnd && !self.composition_failed;
        let Ok(rt) = Surface::new(factory, hwnd, sz, compose) else {
            unsafe { OutputDebugStringW(w!("LumaWin: Direct2D render target creation failed\n")) };
            return None;
        };
        let render_dpi = if hwnd == self.flyout_hwnd {
            self.dpi_scale * 96.0
        } else {
            self.osd_scale * 96.0
        };
        unsafe {
            rt.SetDpi(render_dpi, render_dpi);
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }
        Some(Rc::new(rt))
    }

    fn refresh_snapshot_and_theme(&mut self) {
        let old_page = self.selected_display / 3;
        let selected = self
            .snap
            .displays
            .get(self.selected_display)
            .map(|d| d.physical.id.clone());
        self.snap = self.engine.snapshot();
        if let Some(id) = selected {
            let next = self.snap.displays.iter().position(|d| d.physical.id == id);
            if next != Some(self.selected_display) {
                self.focus_index = None;
                self.hover_index = None;
                self.active_slider = None;
                self.dragging_slider = false;
                self.selected_display = next.unwrap_or(0);
            }
        }
        if let Some(err) = self.engine.last_error.take() {
            self.show_toast(err, true);
        }
        if self.snap.displays.is_empty() || self.selected_display >= self.snap.displays.len() {
            self.selected_display = 0;
        }
        self.system_animations = is_system_animations_enabled();
        let mut next_pal = build_palette(self.snap.theme, !self.composition_failed);
        let flyout_glass = apply_dwm_airy_backdrop(self.flyout_hwnd, &next_pal);
        self.solid_pal = build_palette(self.snap.theme, false);
        // Layered OSD uses constant window opacity for cross-process click-through.
        // Never stack it over a system backdrop or clear it to transparent black.
        apply_dwm_airy_backdrop(self.osd_hwnd, &self.solid_pal);
        if !flyout_glass && next_pal.transparent {
            next_pal = self.solid_pal;
            apply_dwm_airy_backdrop(self.flyout_hwnd, &next_pal);
        }
        let theme_changed = self.pal_target.dark != next_pal.dark
            || self.pal_target.transparent != next_pal.transparent
            || self.pal_target.high_contrast != next_pal.high_contrast
            || self.pal_target.dwm_border != next_pal.dwm_border
            || (self.pal_target.bg_grad_top.a - next_pal.bg_grad_top.a).abs() > 0.01
            || (self.pal_target.accent.r - next_pal.accent.r).abs() > 0.01
            || (self.pal_target.accent.g - next_pal.accent.g).abs() > 0.01
            || (self.pal_target.accent.b - next_pal.accent.b).abs() > 0.01;
        let can_blend = self.flyout_visible
            && self.effective_motion() != MotionStyle::Off
            && !next_pal.high_contrast
            && !self.pal_target.high_contrast
            && self.pal_target.transparent == next_pal.transparent;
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
        let motion = self.effective_motion();
        let chip = (self.selected_display % 3) as f32;
        if old_page != self.selected_display / 3 || motion == MotionStyle::Off {
            self.display_pill.snap(chip);
        } else {
            self.display_pill.set_target(chip);
        }
        if motion != MotionStyle::Fluid {
            self.logo_hop.snap(0.0);
            self.refresh_spin.snap(0.0);
            self.glows.clear();
        }
        if motion == MotionStyle::Off {
            self.tab_pill.snap(self.active_tab as f32);
            self.tab_slide_x.snap(0.0);
            self.tab_fade.snap(1.0);
            self.toast_anim
                .snap(if self.toast_visible { 1.0 } else { 0.0 });
            self.scroll_y = self.scroll_target.clamp(0.0, self.max_scroll);
            self.osd_progress_anim.snap(self.osd_progress_anim.target);
            self.hover_anim.clear();
            self.press_anim.clear();
            self.toggle_anim.clear();
            self.slider_val_anim.clear();
            self.slider_hover_anim.clear();
            self.slider_drag_anim.clear();
            self.card_hover_anim.clear();
        }
        self.update_poll_timer();
        if self.osd_visible {
            unsafe {
                let _ = InvalidateRect(Some(self.osd_hwnd), None, false);
            }
        }
    }

    fn update_tray_icon_for_taskbar(&mut self) {
        let next = create_tray_icon(is_system_taskbar_light());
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
        when_free(move || show_popup(hwnd, true, None));
    }

    fn position_and_show_flyout(&mut self, anchor: Option<POINT>) {
        self.refresh_snapshot_and_theme();
        let hwnd = self.flyout_hwnd;
        when_free(move || show_popup(hwnd, false, anchor));
    }

    fn hide_flyout(&mut self) {
        if !self.flyout_visible || self.flyout_closing {
            return;
        }
        let hwnd = self.flyout_hwnd;
        self.focus_index = None;
        self.dragging_slider = false;
        self.active_slider = None;
        self.hover_index = None;
        self.pressed_key = None;
        self.mouse_inside = false;
        self.tracking_mouse = false;
        self.scroll_recent = false;
        self.set_scrollbar_targets();
        self.glows.clear();
        self.card_hover_anim.clear();
        self.hover_anim.clear();
        self.press_anim.clear();
        self.slider_drag_anim.clear();
        self.slider_hover_anim.clear();
        when_free(move || unsafe {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
        });
        if self.effective_motion() == MotionStyle::Off {
            self.flyout_visible = false;
            self.flyout_closing = false;
            self.flyout_open.snap(0.0);
            when_free(move || unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            });
        } else {
            self.flyout_closing = true;
            self.flyout_open.set_target(0.0);
            // WM_ACTIVATE may be sent while GetMessageW is blocking.
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn hide_osd(&mut self) {
        if !self.osd_visible || self.osd_closing {
            return;
        }
        if self.effective_motion() == MotionStyle::Off {
            self.osd_visible = false;
            self.osd_closing = false;
            self.osd_open.snap(0.0);
            let hwnd = self.osd_hwnd;
            when_free(move || unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            });
        } else {
            self.osd_closing = true;
            self.osd_open.set_target(0.0);
        }
    }

    fn scroll_to(&mut self, pos: f32) {
        let clamped = pos.clamp(0.0, self.max_scroll);
        self.scroll_target = clamped;
        self.scroll_recent =
            unsafe { SetTimer(Some(self.flyout_hwnd), TIMER_SCROLL, 1200, None) } != 0;
        self.set_scrollbar_targets();
        if self.effective_motion() == MotionStyle::Off {
            self.scroll_y = clamped;
        }
        self.hover_index = None;
        unsafe {
            let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn register_hit(
        &mut self,
        r: D2D_RECT_F,
        kind: ControlKind,
        action: ActionId,
        param: i32,
        min_v: f32,
        max_v: f32,
        cur_v: f32,
    ) -> usize {
        let mut r = r;
        if self.hit_clip_active {
            let dx = self.tab_offset();
            r.left += dx;
            r.right += dx;
        }
        let mut eff = r;
        if self.hit_clip_active {
            eff.left = eff.left.max(self.hit_clip_rect.left);
            eff.top = eff.top.max(self.hit_clip_rect.top);
            eff.right = eff.right.min(self.hit_clip_rect.right);
            eff.bottom = eff.bottom.min(self.hit_clip_rect.bottom);
        }
        let idx = self.hits.len();
        if self.mouse_inside
            && !self.dragging_slider
            && self.mouse_x >= eff.left
            && self.mouse_x <= eff.right
            && self.mouse_y >= eff.top
            && self.mouse_y <= eff.bottom
        {
            self.hover_index = Some(idx);
        }
        self.hits.push(HitRegion {
            rect: eff,
            kind,
            action,
            param,
            min_v,
            max_v,
            cur_v,
            full: r,
            scrollable: self.hit_clip_active,
        });
        idx
    }

    fn apply_slider_value(&mut self, hr: HitRegion, x_dip: f32) {
        let Some(disp) = self.snap.displays.get(self.selected_display).cloned() else {
            return;
        };
        let id = disp.physical.id.as_str();
        let prof = &disp.profile;
        let t = ((x_dip - hr.full.left) / (hr.full.right - hr.full.left).max(1.0)).clamp(0.0, 1.0);
        let val = hr.min_v + t * (hr.max_v - hr.min_v);

        match hr.action {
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
        unsafe {
            let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
        }
    }

    fn trigger_action(&mut self, hr: HitRegion) {
        let disp = self.snap.displays.get(self.selected_display).cloned();

        match hr.action {
            ActionId::RefreshDisplays => {
                self.engine.refresh_displays();
                self.engine.apply_all_saved();
                let motion = self.effective_motion();
                if motion == MotionStyle::Fluid {
                    self.refresh_spin.set_target(360.0);
                    self.logo_hop.impulse(-30.0, motion);
                }
                self.show_toast(tr("Список дисплеев обновлён", "Displays refreshed"), false);
            }
            ActionId::NextDisplays | ActionId::SelectDisplay => {
                let idx = hr.param as usize;
                if idx < self.snap.displays.len() {
                    let prev_page = self.selected_display / 3;
                    let next_page = idx / 3;
                    self.selected_display = idx;
                    self.scroll_y = 0.0;
                    self.scroll_target = 0.0;
                    if prev_page != next_page || self.effective_motion() == MotionStyle::Off {
                        self.display_pill.snap((idx % 3) as f32);
                    } else {
                        self.display_pill.set_target((idx % 3) as f32);
                    }
                }
                self.refresh_snapshot_and_theme();
                unsafe {
                    let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
                }
                return;
            }
            ActionId::SelectTab => {
                self.select_tab(hr.param as usize);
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
                let motion = self.effective_motion();
                self.logo_hop.impulse(-28.0, motion);
                self.poll_and_show_osd();
                self.show_toast(tr("Пресет применён", "Preset applied"), false);
            }
            ActionId::ToggleHdr => {
                if let Some(d) = &disp
                    && d.physical.hdr_supported
                {
                    let ok = self.engine.set_hdr(&d.physical.id, !d.physical.hdr_enabled);
                    // Some drivers report a successful request before the mode changes.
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
                } else {
                    self.show_toast(
                        tr("Переключение HDR недоступно", "HDR toggle unavailable"),
                        true,
                    );
                }
            }
            ActionId::SetRefreshRate => {
                if let Some(d) = &disp {
                    let mut mode = d.physical.current_mode;
                    mode.refresh_hz = hr.param as u32;
                    if self.engine.set_mode(&d.physical.id, mode) {
                        self.show_toast(
                            tr("Частота обновления изменена", "Refresh rate updated"),
                            false,
                        );
                    } else {
                        self.show_toast(
                            tr(
                                "Не удалось сменить частоту",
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
                if let Some(d) = &disp {
                    if self.engine.make_primary(&d.physical.id) {
                        self.show_toast(
                            tr("Назначен основным монитором", "Set as main display"),
                            false,
                        );
                    } else {
                        self.show_toast(
                            tr(
                                "Не удалось назначить основным",
                                "Failed to set main display",
                            ),
                            true,
                        );
                    }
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
                    self.show_toast(
                        tr(
                            "Команда переключения входа отправлена",
                            "Input switch command sent",
                        ),
                        false,
                    );
                }
            }
            ActionId::StandbyDisplay => {
                if let Some(d) = &disp {
                    if self.engine.standby_display(&d.physical.id) {
                        self.show_toast(
                            tr("Монитор переведён в Standby", "Display sent to standby"),
                            false,
                        );
                    } else {
                        self.show_toast(
                            tr("Монитор отклонил Standby", "Display rejected standby"),
                            true,
                        );
                    }
                }
            }
            ActionId::ResetLut => {
                if let Some(d) = &disp {
                    self.engine.reset_lut(&d.physical.id);
                    self.show_toast(tr("Color LUT сброшен", "Color LUT reset"), false);
                }
            }
            ActionId::ResetRgb => {
                if let Some(d) = &disp {
                    self.engine
                        .set_ddc_rgb_gain(&d.physical.id, [100, 100, 100]);
                    self.show_toast(tr("RGB Gain сброшен", "RGB Gain reset"), false);
                }
            }
            ActionId::OpenConfig => {
                when_free(|| {
                    if let Some(dir) = AppConfig::config_path().parent() {
                        open_config_folder(dir);
                    }
                });
            }
            ActionId::ChooseWallpaper => {
                if let Some(d) = disp {
                    let hwnd = self.flyout_hwnd;
                    self.modal_dialog_open = true;
                    when_free(move || choose_wallpaper(hwnd, d.physical.id));
                }
                return;
            }
            ActionId::ClearWallpaper => {
                if let Some(d) = &disp {
                    self.engine.set_wallpaper(&d.physical.id, None);
                    self.show_toast(tr("Живые обои отключены", "Live wallpaper cleared"), false);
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
                    self.osd_visible = false;
                    self.osd_hide_at = None;
                    self.osd_closing = false;
                    self.osd_open.snap(0.0);
                    let hwnd = self.osd_hwnd;
                    when_free(move || unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_OSD_HIDE);
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    });
                }
                self.engine.persist();
            }
            ActionId::CycleTheme => {
                self.engine.set_theme(self.snap.theme.next());
            }
            ActionId::CycleMotionStyle => {
                let next = self.snap.motion_style.next();
                self.engine.set_motion_style(next);
                let label = match next {
                    MotionStyle::Fluid => tr("Анимация: Плавная", "Motion: Fluid"),
                    MotionStyle::Calm => tr("Анимация: Спокойная", "Motion: Calm"),
                    MotionStyle::Off => tr("Анимация: Выкл", "Motion: Off"),
                };
                self.show_toast(label, false);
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
            ActionId::DismissToast => {
                self.dismiss_toast();
            }
            ActionId::QuitApp => {
                unsafe { PostQuitMessage(0) };
                return;
            }
            _ => {}
        }

        self.refresh_snapshot_and_theme();
        unsafe {
            let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
        }
    }

    fn show_tray_context_menu(&mut self, anchor: Option<POINT>) {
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

        add(MF_STRING, MENU_SHOW, tr("Открыть LumaWin", "Open LumaWin"));
        unsafe {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        }
        add(
            chk(self.snap.active_preset == Some(PresetKind::Day)),
            MENU_DAY,
            tr("Пресет: День", "Preset: Day"),
        );
        add(
            chk(self.snap.active_preset == Some(PresetKind::Evening)),
            MENU_EVENING,
            tr("Пресет: Вечер", "Preset: Evening"),
        );
        add(
            chk(self.snap.active_preset == Some(PresetKind::Gaming)),
            MENU_GAMING,
            tr("Пресет: Игры", "Preset: Gaming"),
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
            tr("Анимация: Плавная", "Motion: Fluid"),
        );
        add(
            chk(self.snap.motion_style == MotionStyle::Calm),
            MENU_MOTION_CALM,
            tr("Анимация: Спокойная", "Motion: Calm"),
        );
        add(
            chk(self.snap.motion_style == MotionStyle::Off),
            MENU_MOTION_OFF,
            tr("Анимация: Выкл", "Motion: Off"),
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
        add(MF_STRING, MENU_QUIT, tr("Выйти", "Quit LumaWin"));

        let hwnd = self.flyout_hwnd;
        self.modal_dialog_open = true;
        when_free(move || {
            let mut pt = anchor.unwrap_or_default();
            let command = unsafe {
                if anchor.is_none() {
                    let _ = GetCursorPos(&mut pt);
                }
                let _ = SetForegroundWindow(hwnd);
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
                    hwnd,
                    None,
                )
                .0;
                let _ = DestroyMenu(menu);
                let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
                id
            };
            let lost_focus = unsafe { GetForegroundWindow() } != hwnd;
            with_app(|app| {
                app.modal_dialog_open = false;
                app.pressed_key = None;
                if lost_focus {
                    app.hide_flyout();
                }
            });
            if command > 0 {
                unsafe {
                    let _ =
                        PostMessageW(Some(hwnd), WM_COMMAND, WPARAM(command as usize), LPARAM(0));
                }
            }
        });
    }

    // --- Direct2D Airy Glass Islands & Tactile Motion Drawing Helpers ---

    #[inline]
    fn mat_mul(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
        Matrix3x2 {
            M11: a.M11 * b.M11 + a.M12 * b.M21,
            M12: a.M11 * b.M12 + a.M12 * b.M22,
            M21: a.M21 * b.M11 + a.M22 * b.M21,
            M22: a.M21 * b.M12 + a.M22 * b.M22,
            M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
            M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
        }
    }

    #[inline]
    fn mat_translate(dx: f32, dy: f32) -> Matrix3x2 {
        Matrix3x2 {
            M11: 1.0,
            M12: 0.0,
            M21: 0.0,
            M22: 1.0,
            M31: dx,
            M32: dy,
        }
    }

    #[inline]
    fn mat_scale_about(s: f32, cx: f32, cy: f32) -> Matrix3x2 {
        Matrix3x2 {
            M11: s,
            M12: 0.0,
            M21: 0.0,
            M22: s,
            M31: cx * (1.0 - s),
            M32: cy * (1.0 - s),
        }
    }

    #[inline]
    fn mat_rotate_about(deg: f32, cx: f32, cy: f32) -> Matrix3x2 {
        let rad = deg.to_radians();
        let (sin, cos) = rad.sin_cos();
        Matrix3x2 {
            M11: cos,
            M12: sin,
            M21: -sin,
            M22: cos,
            M31: cx - cx * cos + cy * sin,
            M32: cy - cx * sin - cy * cos,
        }
    }

    fn draw_round_fill(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        rad: f32,
        c: D2D1_COLOR_F,
    ) {
        unsafe {
            br.SetColor(&c);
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

    fn draw_linear_gradient_round_fill(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        rad: f32,
        top_c: D2D1_COLOR_F,
        bottom_c: D2D1_COLOR_F,
    ) {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: top_c,
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: bottom_c,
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
            Self::draw_round_fill(rt, br, r, rad, top_c);
        }
    }

    fn draw_radial_glow(
        rt: &Surface,
        r: D2D_RECT_F,
        cx: f32,
        cy: f32,
        radius: f32,
        center_c: D2D1_COLOR_F,
    ) {
        if center_c.a <= 0.002 || radius <= 1.0 {
            return;
        }
        let peak = center_c.a;
        let center_c = rgba(center_c.r, center_c.g, center_c.b, 1.0);
        let edge_c = rgba(center_c.r, center_c.g, center_c.b, 0.0);
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: center_c,
            },
            D2D1_GRADIENT_STOP {
                position: 0.55,
                color: rgba(center_c.r, center_c.g, center_c.b, center_c.a * 0.35),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: edge_c,
            },
        ];
        let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: pt_f(cx, cy),
            gradientOriginOffset: pt_f(0.0, 0.0),
            radiusX: radius,
            radiusY: radius,
        };
        if let Ok(grad) = rt.radial(&props, &stops) {
            unsafe {
                grad.SetOpacity(peak.clamp(0.0, 1.0));
                rt.FillRectangle(&r, &grad);
            }
        }
    }

    fn with_rounded_clip(
        factory: Option<&ID2D1Factory>,
        rt: &Surface,
        r: D2D_RECT_F,
        rad: f32,
        f: impl FnOnce(),
    ) {
        // A missing mask must suppress decorative effects, not draw outside the card.
        let Some(factory) = factory else { return };
        let rr = D2D1_ROUNDED_RECT {
            rect: r,
            radiusX: rad,
            radiusY: rad,
        };
        let Ok(geom) = (unsafe { factory.CreateRoundedRectangleGeometry(&rr) }) else {
            return;
        };
        if let Some(_guard) = Layer::push(rt, r, 1.0, Some(geom.into())) {
            f();
        }
    }

    fn draw_round_stroke(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        rad: f32,
        c: D2D1_COLOR_F,
        w: f32,
    ) {
        let inset = rect_f(r.left + 0.5, r.top + 0.5, r.right - 0.5, r.bottom - 0.5);
        unsafe {
            br.SetColor(&c);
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

    /// Airy Glass Island with soft depth shadow, vertical translucent gradient,
    /// `Rise to Meet Pointer` hover lift, luminous 1px top specular highlight,
    /// and subtle pointer-following specular glass sheen.
    fn draw_glass_island(
        &mut self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        pal: &Palette,
        rad: f32,
        card_id: u32,
    ) {
        let mx = content_x(self.mouse_x, self.tab_offset(), self.hit_clip_active);
        let hovered = self.mouse_inside
            && mx >= r.left
            && mx <= r.right
            && self.mouse_y >= r.top
            && self.mouse_y <= r.bottom
            && (!self.hit_clip_active
                || (self.mouse_y >= self.hit_clip_rect.top
                    && self.mouse_y <= self.hit_clip_rect.bottom));
        let motion = self.effective_motion();
        let entry = self
            .card_hover_anim
            .entry(card_id)
            .or_insert_with(|| Smooth::new(0.0, 14.0, 0.002));
        entry.set_target(if hovered { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            entry.snap(entry.target);
        }
        let lift_t = entry.value;

        let dy = if motion == MotionStyle::Fluid {
            -1.5 * lift_t
        } else {
            0.0
        };
        let cr = rect_f(r.left, r.top + dy, r.right, r.bottom + dy);

        // Soft ambient drop shadow beneath the floating island
        if !pal.high_contrast && pal.card_shadow.a > 0.001 {
            let shadow_off = 1.5 + 1.0 * lift_t;
            let shadow_c = rgba(
                pal.card_shadow.r,
                pal.card_shadow.g,
                pal.card_shadow.b,
                pal.card_shadow.a * (1.0 + 0.25 * lift_t),
            );
            Self::draw_round_fill(
                rt,
                br,
                rect_f(
                    cr.left + 0.5,
                    cr.top + shadow_off,
                    cr.right - 0.5,
                    cr.bottom + shadow_off,
                ),
                rad,
                shadow_c,
            );
        }

        // Layered vertical glass gradient fill (more luminous at top edge, airier below)
        let top_c = if !pal.high_contrast && lift_t > 0.005 {
            lerp_color(
                pal.card_bg,
                rgba(1.0, 1.0, 1.0, if pal.dark { 0.115 } else { 0.72 }),
                lift_t,
            )
        } else {
            pal.card_bg
        };
        Self::draw_linear_gradient_round_fill(rt, br, cr, rad, top_c, pal.card_bottom_bg);

        // Subtle pointer-following specular glass sheen clipped cleanly inside the island
        if !pal.high_contrast && lift_t > 0.01 && motion == MotionStyle::Fluid {
            let sheen_alpha = (if pal.dark { 0.075 } else { 0.24 }) * lift_t;
            let sheen_c = rgba(1.0, 1.0, 1.0, sheen_alpha);
            let my = self.mouse_y;
            Self::with_rounded_clip(self.d2d_factory.as_ref(), rt, cr, rad, || {
                Self::draw_radial_glow(rt, cr, mx, my, 135.0, sheen_c);
            });
        }

        Self::draw_round_stroke(rt, br, cr, rad, pal.card_border, 1.0);
        if !pal.high_contrast {
            let top_edge = lerp_color(pal.card_top_edge, pal.card_hover_top_edge, lift_t);
            unsafe {
                br.SetColor(&top_edge);
                rt.DrawLine(
                    pt_f(cr.left + rad, cr.top + 0.75),
                    pt_f(cr.right - rad, cr.top + 0.75),
                    br,
                    1.0,
                    None,
                );
            }
        }
    }

    fn draw_airy_card_static(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        pal: &Palette,
        rad: f32,
    ) {
        Self::draw_linear_gradient_round_fill(rt, br, r, rad, pal.card_bg, pal.card_bottom_bg);
        Self::draw_round_stroke(rt, br, r, rad, pal.card_border, 1.0);
        if !pal.high_contrast {
            unsafe {
                br.SetColor(&pal.card_top_edge);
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

    fn draw_text(
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        fmt: Option<&IDWriteTextFormat>,
        text: &str,
        r: D2D_RECT_F,
        c: D2D1_COLOR_F,
    ) {
        let Some(fmt) = fmt else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            br.SetColor(&c);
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

    fn draw_contact_glows_for(
        &self,
        rt: &Surface,
        r: D2D_RECT_F,
        rad: f32,
        key: u64,
        pal: &Palette,
        accent_primary: bool,
    ) {
        if pal.high_contrast || self.glows.is_empty() {
            return;
        }
        let mut matching = self.glows.iter().filter(|g| g.key == key).peekable();
        if matching.peek().is_none() {
            return;
        }
        let max_rad = (r.right - r.left).hypot(r.bottom - r.top).max(36.0);
        let peak = if accent_primary {
            0.30
        } else if pal.dark {
            0.22
        } else {
            0.42
        };
        Self::with_rounded_clip(self.d2d_factory.as_ref(), rt, r, rad, || {
            for g in matching {
                let a = g.alpha(peak);
                let col = if accent_primary || pal.dark {
                    rgba(1.0, 1.0, 1.0, a)
                } else {
                    rgba(pal.accent.r, pal.accent.g, pal.accent.b, a * 0.55)
                };
                Self::draw_radial_glow(rt, r, r.left + g.x, r.top + g.y, g.radius(max_rad), col);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_button(
        &mut self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &Palette,
        r: D2D_RECT_F,
        label: &str,
        accent_primary: bool,
        active_pill: bool,
        action: ActionId,
        param: i32,
    ) {
        let idx = self.register_hit(r, ControlKind::Button, action, param, 0.0, 1.0, 0.0);
        let key = control_key(action, param);
        let hovered = self.hover_index == Some(idx);
        let pressed = self.pressed_key == Some(key);
        let motion = self.effective_motion();

        let h_entry = self
            .hover_anim
            .entry(key)
            .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
        h_entry.set_target(if hovered { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            h_entry.snap(h_entry.target);
        }
        let ht = h_entry.value;

        let p_entry = self
            .press_anim
            .entry(key)
            .or_insert_with(|| Spring::snappy_control(0.0));
        p_entry.set_target(if pressed { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            p_entry.snap(p_entry.target);
        }
        let pt = p_entry.value.clamp(0.0, 1.2);

        let (bg, fg, border) = if pal.high_contrast && (accent_primary || active_pill || hovered) {
            (pal.accent, pal.accent_text, pal.ctrl_border)
        } else if accent_primary {
            let mut b = lerp_color(pal.accent, pal.accent_hover, ht);
            if pt > 0.01 {
                b = lerp_color(b, pal.accent_press, pt.min(1.0));
            }
            (b, contrast_text_for(b), rgba(1.0, 1.0, 1.0, 0.26))
        } else if active_pill {
            let base_bg = rgba(
                pal.accent.r,
                pal.accent.g,
                pal.accent.b,
                if pal.dark { 0.25 } else { 0.16 },
            );
            let hover_bg = rgba(
                pal.accent.r,
                pal.accent.g,
                pal.accent.b,
                if pal.dark { 0.34 } else { 0.23 },
            );
            (
                lerp_color(base_bg, hover_bg, ht),
                pal.text_primary,
                rgba(
                    pal.accent.r,
                    pal.accent.g,
                    pal.accent.b,
                    if pal.dark { 0.58 } else { 0.44 },
                ),
            )
        } else {
            let bg_h = lerp_color(pal.ctrl_bg, pal.ctrl_hover, ht);
            let bg_p = lerp_color(bg_h, pal.ctrl_press, pt.min(1.0));
            let bdr = lerp_color(pal.ctrl_border, pal.card_hover_top_edge, ht * 0.55);
            (bg_p, pal.text_primary, bdr)
        };

        let mut prev_xf = Matrix3x2::identity();
        let use_scale = motion != MotionStyle::Off && pt.abs() > 0.004;
        if use_scale {
            unsafe {
                rt.GetTransform(&mut prev_xf);
            }
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            let s = 1.0 - 0.026 * pt;
            let next_xf = Self::mat_mul(Self::mat_scale_about(s, cx, cy), prev_xf);
            unsafe {
                rt.SetTransform(&next_xf);
            }
        }

        let rad = 7.0;
        Self::draw_round_fill(rt, br, r, rad, bg);
        self.draw_contact_glows_for(rt, r, rad, key, pal, accent_primary);
        Self::draw_round_stroke(rt, br, r, rad, border, 1.0);
        if !pal.high_contrast && (accent_primary || ht > 0.02 || !active_pill) {
            let spec_a = if accent_primary {
                0.35
            } else if pal.dark {
                0.12 + 0.14 * ht
            } else {
                0.70 + 0.25 * ht
            };
            unsafe {
                br.SetColor(&rgba(1.0, 1.0, 1.0, spec_a));
                rt.DrawLine(
                    pt_f(r.left + rad, r.top + 0.75),
                    pt_f(r.right - rad, r.top + 0.75),
                    br,
                    1.0,
                    None,
                );
            }
        }

        // Smooth 360-degree spin on the Refresh Displays icon
        if action == ActionId::RefreshDisplays && self.refresh_spin.value.abs() > 0.1 {
            let mut cur_xf = Matrix3x2::identity();
            unsafe {
                rt.GetTransform(&mut cur_xf);
            }
            let cx = (r.left + r.right) * 0.5;
            let cy = (r.top + r.bottom) * 0.5;
            let rot_xf = Self::mat_mul(
                Self::mat_rotate_about(self.refresh_spin.value, cx, cy),
                cur_xf,
            );
            unsafe {
                rt.SetTransform(&rot_xf);
            }
            Self::draw_text(rt, br, self.tf.center_caption.as_ref(), label, r, fg);
            unsafe {
                rt.SetTransform(&cur_xf);
            }
        } else {
            Self::draw_text(rt, br, self.tf.center_caption.as_ref(), label, r, fg);
        }

        if use_scale {
            unsafe {
                rt.SetTransform(&prev_xf);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row(
        &mut self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &Palette,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        checked: bool,
        action: ActionId,
    ) {
        let row_r = rect_f(x, y, x + w, y + 30.0);
        let idx = self.register_hit(
            row_r,
            ControlKind::Toggle,
            action,
            0,
            0.0,
            1.0,
            if checked { 1.0 } else { 0.0 },
        );
        let key = control_key(action, 0);
        let hovered = self.hover_index == Some(idx);
        let pressed = self.pressed_key == Some(key);
        let motion = self.effective_motion();

        let h_entry = self
            .hover_anim
            .entry(key)
            .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
        h_entry.set_target(if hovered { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            h_entry.snap(h_entry.target);
        }
        let ht = h_entry.value;

        let p_entry = self
            .press_anim
            .entry(key)
            .or_insert_with(|| Spring::snappy_control(0.0));
        p_entry.set_target(if pressed { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            p_entry.snap(p_entry.target);
        }
        let pt = p_entry.value.clamp(0.0, 1.0);

        let t_entry = self
            .toggle_anim
            .entry(key)
            .or_insert_with(|| Spring::snappy_control(if checked { 1.0 } else { 0.0 }));
        t_entry.set_target(if checked { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            t_entry.snap(t_entry.target);
        }
        let tt = t_entry.value.clamp(0.0, 1.0);

        let hover_rect = rect_f(x - 6.0, y, x + w + 6.0, y + 30.0);
        if ht > 0.01 {
            let hc = rgba(
                pal.ctrl_hover.r,
                pal.ctrl_hover.g,
                pal.ctrl_hover.b,
                pal.ctrl_hover.a * ht,
            );
            Self::draw_round_fill(rt, br, hover_rect, 7.0, hc);
        }
        self.draw_contact_glows_for(rt, row_r, 7.0, key, pal, false);
        Self::draw_text(
            rt,
            br,
            self.tf.body.as_ref(),
            label,
            rect_f(x, y, x + w - 48.0, y + 30.0),
            pal.text_primary,
        );

        // Signature Windows 11 ToggleSwitch: smooth spring glide + horizontal pointer-down thumb stretch
        let sw = 40.0;
        let sh = 20.0;
        let tr = rect_f(x + w - sw, y + 5.0, x + w, y + 5.0 + sh);
        let cy = (tr.top + tr.bottom) * 0.5;
        let track_c = lerp_color(pal.ctrl_bg, pal.accent, tt);
        Self::draw_round_fill(rt, br, tr, sh * 0.5, track_c);
        if tt < 0.98 {
            let border_c = rgba(
                pal.text_secondary.r,
                pal.text_secondary.g,
                pal.text_secondary.b,
                pal.text_secondary.a * (1.0 - tt),
            );
            Self::draw_round_stroke(rt, br, tr, sh * 0.5, border_c, 1.0);
        }
        let thumb_color = lerp_color(pal.text_secondary, pal.accent_text, tt);
        let thumb_x = lerp(tr.left + 10.0, tr.right - 10.0, tt);
        let base_r = lerp(5.4, 6.0, tt) + 0.5 * ht;
        let stretch_x = base_r * (1.0 + 0.28 * pt);
        unsafe {
            br.SetColor(&thumb_color);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(thumb_x, cy),
                    radiusX: stretch_x,
                    radiusY: base_r,
                },
                br,
            );
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider_row(
        &mut self,
        rt: &Surface,
        br: &ID2D1SolidColorBrush,
        pal: &Palette,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value_str: &str,
        min_v: f32,
        max_v: f32,
        cur_v: f32,
        action: ActionId,
        show_zero_tick: bool,
    ) {
        Self::draw_text(
            rt,
            br,
            self.tf.caption_bold.as_ref(),
            label,
            rect_f(x, y, x + w - 72.0, y + 18.0),
            pal.text_secondary,
        );
        Self::draw_text(
            rt,
            br,
            self.tf.right_body.as_ref(),
            value_str,
            rect_f(x + w - 72.0, y, x + w, y + 18.0),
            pal.text_primary,
        );

        let hit_r = rect_f(x, y + 18.0, x + w, y + 42.0);
        let idx = self.register_hit(hit_r, ControlKind::Slider, action, 0, min_v, max_v, cur_v);
        let key = control_key(action, 0);
        let dragging =
            self.dragging_slider && self.active_slider.is_some_and(|s| s.action == action);
        let hovered = self.hover_index == Some(idx) || dragging;
        let motion = self.effective_motion();

        let cy = y + 30.0;
        let target_t = if max_v > min_v {
            ((cur_v - min_v) / (max_v - min_v)).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // Smooth slider fill (instant when actively dragging for zero input latency, smooth on preset/hotkey/key steps)
        let val_entry = self
            .slider_val_anim
            .entry(key)
            .or_insert_with(|| Smooth::new(target_t, 24.0, 0.001));
        if dragging || motion == MotionStyle::Off {
            val_entry.snap(target_t);
        } else {
            val_entry.set_target(target_t);
        }
        let t = val_entry.value.clamp(0.0, 1.0);

        let sh_entry = self
            .slider_hover_anim
            .entry(key)
            .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
        sh_entry.set_target(if hovered { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            sh_entry.snap(sh_entry.target);
        }
        let ht = sh_entry.value;

        let sd_entry = self
            .slider_drag_anim
            .entry(key)
            .or_insert_with(|| Smooth::new(0.0, 22.0, 0.002));
        sd_entry.set_target(if dragging { 1.0 } else { 0.0 });
        if motion == MotionStyle::Off {
            sd_entry.snap(sd_entry.target);
        }
        let dt_val = sd_entry.value;

        let fill_x = x + t * w;

        Self::draw_round_fill(
            rt,
            br,
            rect_f(x, cy - 2.0, x + w, cy + 2.0),
            2.0,
            pal.track_bg,
        );
        if show_zero_tick && min_v < 0.0 && max_v > 0.0 {
            let zx = x + ((0.0 - min_v) / (max_v - min_v)) * w;
            unsafe {
                br.SetColor(&pal.text_muted);
                rt.DrawLine(pt_f(zx, cy - 6.0), pt_f(zx, cy + 6.0), br, 1.0, None);
            }
        }
        if fill_x > x + 2.0 {
            Self::draw_round_fill(
                rt,
                br,
                rect_f(x, cy - 2.0, fill_x, cy + 2.0),
                2.0,
                pal.accent,
            );
        }

        // Signature Win11 concentric thumb: inner dot expands on hover (4.2 -> 5.6) and contracts on press (3.5)
        let outer_r = 8.0 + 1.4 * ht;
        let inner_r = (4.2 + 1.4 * ht - 2.1 * dt_val).max(3.2);
        let thumb_bg = if pal.high_contrast {
            pal.ctrl_bg
        } else if pal.dark {
            rgba(0.24, 0.26, 0.30, 1.0)
        } else {
            rgba(1.0, 1.0, 1.0, 0.98)
        };
        unsafe {
            if !pal.high_contrast && (ht > 0.02 || dt_val > 0.02) {
                let halo_a = 0.14 * ht + 0.16 * dt_val;
                br.SetColor(&rgba(pal.accent.r, pal.accent.g, pal.accent.b, halo_a));
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt_f(fill_x, cy),
                        radiusX: outer_r + 3.5 + 1.5 * dt_val,
                        radiusY: outer_r + 3.5 + 1.5 * dt_val,
                    },
                    br,
                );
            }
            br.SetColor(&thumb_bg);
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(fill_x, cy),
                    radiusX: outer_r,
                    radiusY: outer_r,
                },
                br,
            );
            br.SetColor(&pal.card_border);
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
            br.SetColor(&pal.accent);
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

    fn paint_flyout(&mut self) {
        self.ensure_d2d_factories();
        if self.flyout_rt.is_none() {
            self.flyout_rt = self.create_rt(self.flyout_hwnd);
            if self.flyout_rt.as_ref().is_some_and(|rt| !rt.composed()) && !self.composition_failed
            {
                self.composition_failed = true;
                apply_dwm_airy_backdrop(self.flyout_hwnd, &self.solid_pal);
                unsafe {
                    OutputDebugStringW(w!("LumaWin: using opaque Direct2D fallback\n"));
                }
            }
        }
        let Some(rt) = self.flyout_rt.clone() else {
            return;
        };
        let Ok(br) = (unsafe { rt.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None) }) else {
            return;
        };

        let focused = self.focus_index.and_then(|i| self.hits.get(i).copied());
        self.hits.clear();
        if !self.dragging_slider {
            self.hover_index = None;
        }
        let pal = if rt.composed() {
            self.pal
        } else {
            self.solid_pal
        };
        let snap = self.snap.clone();
        let rt_h = unsafe { rt.GetSize() }.height;
        let motion = self.effective_motion();
        let open_t = if motion == MotionStyle::Off {
            1.0
        } else {
            self.flyout_open.value.clamp(0.0, 1.0)
        };
        let base_xf = if motion != MotionStyle::Off && (1.0 - open_t).abs() > 0.002 {
            let s = 0.986 + 0.014 * fluent_decelerate(open_t);
            Self::mat_scale_about(s, FLYOUT_W * 0.5, rt_h * 0.5)
        } else {
            Matrix3x2::identity()
        };

        self.hit_transform = base_xf;
        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&pal.backdrop_tint));
        }

        // Keep atmospheric wash and 1px outer rim locked flush to the DWM Acrylic window bounds.
        if !pal.high_contrast {
            Self::draw_linear_gradient_round_fill(
                &rt,
                &br,
                rect_f(0.0, 0.0, FLYOUT_W, rt_h),
                8.0,
                pal.bg_grad_top,
                pal.bg_grad_bottom,
            );
            Self::draw_round_stroke(
                &rt,
                &br,
                rect_f(0.0, 0.0, FLYOUT_W, rt_h),
                8.0,
                pal.window_rim,
                1.0,
            );
        }
        unsafe {
            rt.SetTransform(&base_xf);
        }

        let pad = 14.0;
        let w = FLYOUT_W - pad * 2.0;

        // --- 1. Fixed Airy Header ---
        let mut y = 12.0;
        let hop = self.logo_hop.value.clamp(-4.0, 2.0);
        let well = rect_f(pad, y + hop, pad + 32.0, y + 32.0 + hop);
        Self::draw_linear_gradient_round_fill(
            &rt,
            &br,
            well,
            9.0,
            pal.glass_well_bg,
            pal.card_bottom_bg,
        );
        Self::draw_round_stroke(&rt, &br, well, 9.0, pal.card_top_edge, 1.0);
        unsafe {
            br.SetColor(&pal.accent);
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(pad + 16.0, y + 16.0 + hop),
                    radiusX: 8.5,
                    radiusY: 8.5,
                },
                &br,
                2.0,
                None,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(pad + 16.0, y + 16.0 + hop),
                    radiusX: 3.5,
                    radiusY: 3.5,
                },
                &br,
            );
        }
        Self::draw_text(
            &rt,
            &br,
            self.tf.title.as_ref(),
            "LumaWin",
            rect_f(pad + 42.0, y - 1.0, pad + 180.0, y + 20.0),
            pal.text_primary,
        );
        let sub = format!(
            "v{}{}",
            env!("CARGO_PKG_VERSION"),
            if snap.is_on_battery {
                tr(" • Батарея", " • Battery")
            } else {
                tr(" • Сеть", " • AC")
            }
        );
        Self::draw_text(
            &rt,
            &br,
            self.tf.caption.as_ref(),
            &sub,
            rect_f(pad + 42.0, y + 18.0, pad + 224.0, y + 34.0),
            pal.text_secondary,
        );
        let motion_lbl = match snap.motion_style {
            MotionStyle::Fluid => tr("✦ Плавн.", "✦ Fluid"),
            MotionStyle::Calm => tr("◦ Спок.", "◦ Calm"),
            MotionStyle::Off => tr("— Выкл.", "— Off"),
        };
        self.draw_button(
            &rt,
            &br,
            &pal,
            rect_f(
                FLYOUT_W - pad - 110.0,
                y + 2.0,
                FLYOUT_W - pad - 36.0,
                y + 30.0,
            ),
            motion_lbl,
            false,
            snap.motion_style == MotionStyle::Fluid,
            ActionId::CycleMotionStyle,
            0,
        );
        self.draw_button(
            &rt,
            &br,
            &pal,
            rect_f(FLYOUT_W - pad - 30.0, y + 2.0, FLYOUT_W - pad, y + 30.0),
            "↻",
            false,
            false,
            ActionId::RefreshDisplays,
            0,
        );
        y += 42.0;

        // --- 2. Monitor Selector Glass Island (paginated when > 3) ---
        if !snap.displays.is_empty() {
            let gap = 6.0;
            let total = snap.displays.len();
            let pages = total > 3;
            let first = (self.selected_display / 3) * 3;
            let shown = (total - first).min(3);
            let track_w = w - if pages { 42.0 } else { 0.0 };
            let track_r = rect_f(pad, y, pad + track_w, y + 30.0);
            Self::draw_airy_card_static(&rt, &br, track_r, &pal, 9.0);

            let chip_w = (track_w - 6.0 - gap * (shown - 1) as f32) / shown as f32;
            // Flowing active monitor glass pill
            if !pal.high_contrast {
                let dp = self.display_pill.value.clamp(0.0, (shown - 1) as f32);
                let px = pad + 3.0 + dp * (chip_w + gap);
                let pr = rect_f(px, y + 3.0, px + chip_w, y + 27.0);
                Self::draw_round_fill(&rt, &br, pr, 6.5, pal.pill_glass_bg);
                Self::draw_round_stroke(&rt, &br, pr, 6.5, pal.pill_glass_border, 1.0);
            }
            for i in 0..shown {
                let idx = first + i;
                let d = &snap.displays[idx];
                let cr = rect_f(
                    pad + 3.0 + i as f32 * (chip_w + gap),
                    y + 3.0,
                    pad + 3.0 + i as f32 * (chip_w + gap) + chip_w,
                    y + 27.0,
                );
                let label = if d.physical.is_primary {
                    format!("★ {}", d.physical.friendly_name)
                } else {
                    d.physical.friendly_name.clone()
                };
                let hit_i = self.register_hit(
                    cr,
                    ControlKind::Button,
                    ActionId::SelectDisplay,
                    idx as i32,
                    0.0,
                    1.0,
                    0.0,
                );
                let key = control_key(ActionId::SelectDisplay, idx as i32);
                let hovered = self.hover_index == Some(hit_i);
                let h_entry = self
                    .hover_anim
                    .entry(key)
                    .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
                h_entry.set_target(if hovered { 1.0 } else { 0.0 });
                if motion == MotionStyle::Off {
                    h_entry.snap(h_entry.target);
                }
                let ht = h_entry.value;
                if pal.high_contrast && (self.selected_display == idx || hovered) {
                    Self::draw_round_fill(&rt, &br, cr, 6.5, pal.accent);
                } else if ht > 0.01 && self.selected_display != idx {
                    Self::draw_round_fill(
                        &rt,
                        &br,
                        cr,
                        6.5,
                        rgba(
                            pal.ctrl_hover.r,
                            pal.ctrl_hover.g,
                            pal.ctrl_hover.b,
                            pal.ctrl_hover.a * ht * 0.7,
                        ),
                    );
                }
                self.draw_contact_glows_for(&rt, cr, 6.5, key, &pal, false);
                let fg = if pal.high_contrast && (self.selected_display == idx || hovered) {
                    pal.accent_text
                } else if self.selected_display == idx {
                    pal.text_primary
                } else {
                    lerp_color(pal.text_secondary, pal.text_primary, ht)
                };
                Self::draw_text(&rt, &br, self.tf.center_caption.as_ref(), &label, cr, fg);
            }
            if pages {
                let next_page = if first + 3 < total { first + 3 } else { 0 };
                self.draw_button(
                    &rt,
                    &br,
                    &pal,
                    rect_f(pad + w - 36.0, y, pad + w, y + 30.0),
                    "…",
                    false,
                    false,
                    ActionId::NextDisplays,
                    next_page as i32,
                );
            }
            y += 38.0;
        }

        // --- 3. Flowing Airy Glass 3-Tab Segmented Bar (Win11 SelectorBar) ---
        let tab_track = rect_f(pad, y, pad + w, y + 34.0);
        Self::draw_airy_card_static(&rt, &br, tab_track, &pal, 10.0);
        let tabs = [
            tr("Дисплей", "Display"),
            tr("Цвет и LUT", "Color & LUT"),
            tr("Живые обои", "Wallpapers"),
        ];
        let tw = (w - 6.0) / 3.0;
        if !pal.high_contrast {
            let tp = self.tab_pill.value.clamp(0.0, 2.0);
            let stretch = (self.tab_pill.velocity.abs() * 3.5).min(18.0);
            let pill_l = (pad + 3.0 + tp * tw - stretch * 0.25).max(pad + 3.0);
            let pill_r = (pad + 3.0 + (tp + 1.0) * tw + stretch * 0.25).min(pad + w - 3.0);
            let pill_r_rect = rect_f(pill_l, y + 3.0, pill_r, y + 31.0);
            Self::draw_round_fill(&rt, &br, pill_r_rect, 7.0, pal.pill_glass_bg);
            Self::draw_round_stroke(&rt, &br, pill_r_rect, 7.0, pal.pill_glass_border, 1.0);
            // Signature Win11 3px flowing accent indicator pill (stretches along motion velocity)
            let ind_w = (22.0 + stretch * 1.4).min(tw - 14.0);
            let ind_cx = (pill_l + pill_r) * 0.5;
            let ind_r = rect_f(
                ind_cx - ind_w * 0.5,
                y + 28.0,
                ind_cx + ind_w * 0.5,
                y + 31.0,
            );
            Self::draw_round_fill(&rt, &br, ind_r, 1.5, pal.accent);
        }
        for (i, label) in tabs.iter().enumerate() {
            let tr_rect = rect_f(
                pad + 3.0 + i as f32 * tw,
                y + 3.0,
                pad + 3.0 + (i + 1) as f32 * tw,
                y + 31.0,
            );
            let hit_i = self.register_hit(
                tr_rect,
                ControlKind::Button,
                ActionId::SelectTab,
                i as i32,
                0.0,
                1.0,
                0.0,
            );
            let key = control_key(ActionId::SelectTab, i as i32);
            let hovered = self.hover_index == Some(hit_i);
            let h_entry = self
                .hover_anim
                .entry(key)
                .or_insert_with(|| Smooth::new(0.0, 18.0, 0.002));
            h_entry.set_target(if hovered { 1.0 } else { 0.0 });
            if motion == MotionStyle::Off {
                h_entry.snap(h_entry.target);
            }
            let ht = h_entry.value;
            if pal.high_contrast && (self.active_tab == i || hovered) {
                Self::draw_round_fill(&rt, &br, tr_rect, 7.0, pal.accent);
            } else if ht > 0.01 && self.active_tab != i {
                Self::draw_round_fill(
                    &rt,
                    &br,
                    tr_rect,
                    7.0,
                    rgba(
                        pal.ctrl_hover.r,
                        pal.ctrl_hover.g,
                        pal.ctrl_hover.b,
                        pal.ctrl_hover.a * ht * 0.65,
                    ),
                );
            }
            self.draw_contact_glows_for(&rt, tr_rect, 7.0, key, &pal, false);
            let active_proximity = (1.0 - (self.tab_pill.value - i as f32).abs()).clamp(0.0, 1.0);
            let fg = if pal.high_contrast && (self.active_tab == i || hovered) {
                pal.accent_text
            } else {
                lerp_color(
                    pal.text_secondary,
                    pal.text_primary,
                    active_proximity.max(ht),
                )
            };
            Self::draw_text(
                &rt,
                &br,
                self.tf.center_caption.as_ref(),
                label,
                rect_f(
                    tr_rect.left,
                    tr_rect.top,
                    tr_rect.right,
                    tr_rect.bottom - 2.0,
                ),
                fg,
            );
        }
        y += 42.0;

        // --- 4. Scrollable Content Area (with Smooth Directional Tab Slide & Fade) ---
        let footer_h = 46.0;
        let toast_t = self.toast_anim.value.clamp(0.0, 1.0);
        let toast_h = 36.0 * toast_t;
        let content_top = y;
        let content_bottom = (rt_h - footer_h - toast_h - 6.0).max(content_top + 20.0);
        let clip_r = rect_f(0.0, content_top, FLYOUT_W, content_bottom);

        unsafe {
            rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        }
        let tab_dx = self.tab_offset();
        let tab_alpha = if motion == MotionStyle::Off {
            1.0
        } else {
            self.tab_fade.value.clamp(0.0, 1.0)
        };
        let tab_layer = if tab_alpha < 0.995 {
            Layer::push(&rt, clip_r, tab_alpha, None)
        } else {
            None
        };
        if tab_dx.abs() > 0.05 {
            let slide_xf = Self::mat_mul(Self::mat_translate(tab_dx, 0.0), base_xf);
            unsafe {
                rt.SetTransform(&slide_xf);
            }
        }
        self.hit_clip_active = true;
        self.hit_clip_rect = clip_r;

        let mut cy = content_top - self.scroll_y;
        let disp: Option<&DisplaySnapshot> = snap.displays.get(self.selected_display);

        if let Some(d) = disp {
            let phys = &d.physical;
            let prof = &d.profile;
            match self.active_tab {
                0 => {
                    // === TAB 1: DISPLAY ===
                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 104.0),
                        &pal,
                        12.0,
                        101,
                    );
                    let bpct = (prof.brightness * 100.0).round() as i32;
                    let mut blabel = tr("Яркость", "Brightness").to_string();
                    if bpct < 0 {
                        blabel.push_str(tr(" (ночное LUT)", " (Night LUT)"));
                    } else if phys.ddc_available {
                        blabel.push_str(" (DDC/CI)");
                    } else if phys.is_builtin {
                        blabel.push_str(" (LCD)");
                    }
                    self.draw_slider_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        cy + 12.0,
                        w - 28.0,
                        &blabel,
                        &format!("{bpct}%"),
                        -0.5,
                        1.0,
                        prof.brightness,
                        ActionId::SliderBrightness,
                        true,
                    );
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        cy + 62.0,
                        w - 28.0,
                        tr("Синхронизировать все экраны", "Sync all displays"),
                        snap.sync_brightness,
                        ActionId::ToggleSyncBrightness,
                    );
                    cy += 114.0;

                    // Presets Card
                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 68.0),
                        &pal,
                        12.0,
                        102,
                    );
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        tr("Пресеты", "Quick Presets"),
                        rect_f(pad + 14.0, cy + 8.0, pad + w - 14.0, cy + 24.0),
                        pal.text_secondary,
                    );
                    let presets = [
                        (PresetKind::Day, tr("☀ День", "☀ Day")),
                        (PresetKind::Evening, tr("☾ Вечер", "☾ Evening")),
                        (PresetKind::Gaming, tr("⚡ Игры", "⚡ Gaming")),
                    ];
                    let pw = (w - 28.0 - 12.0) / 3.0;
                    for (i, (kind, name)) in presets.iter().enumerate() {
                        let pr = rect_f(
                            pad + 14.0 + i as f32 * (pw + 6.0),
                            cy + 30.0,
                            pad + 14.0 + i as f32 * (pw + 6.0) + pw,
                            cy + 58.0,
                        );
                        self.draw_button(
                            &rt,
                            &br,
                            &pal,
                            pr,
                            name,
                            snap.active_preset == Some(*kind),
                            false,
                            ActionId::ApplyPreset,
                            i as i32,
                        );
                    }
                    cy += 78.0;

                    // HDR, Refresh Rates (up to 12), Rotation, Dim on Lock, Make Main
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
                    let rcount = rates.len();
                    let rows = rcount.div_ceil(5).max(1);
                    let c3_h =
                        190.0 + if phys.is_primary { 0.0 } else { 32.0 } + (rows - 1) as f32 * 34.0;
                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + c3_h),
                        &pal,
                        12.0,
                        103,
                    );
                    let mut iy = cy + 10.0;
                    let hdr_lbl = if phys.hdr_supported {
                        tr("Windows HDR", "Windows HDR")
                    } else {
                        tr("HDR (переключение недоступно)", "HDR (Toggle unavailable)")
                    };
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        iy,
                        w - 28.0,
                        hdr_lbl,
                        phys.hdr_enabled,
                        ActionId::ToggleHdr,
                    );
                    iy += 34.0;

                    let mode_hdr = format!(
                        "{}{}",
                        tr("Частота обновления • ", "Refresh Rate • "),
                        phys.current_mode.label()
                    );
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        &mode_hdr,
                        rect_f(pad + 14.0, iy, pad + w - 14.0, iy + 18.0),
                        pal.text_secondary,
                    );
                    iy += 22.0;
                    if rcount > 0 {
                        let cols = rcount.min(5);
                        let rw = (w - 28.0 - 6.0 * (cols - 1) as f32) / cols as f32;
                        for (i, &hz) in rates.iter().enumerate() {
                            let rx = pad + 14.0 + (i % cols) as f32 * (rw + 6.0);
                            let ry = iy + (i / cols) as f32 * 34.0;
                            self.draw_button(
                                &rt,
                                &br,
                                &pal,
                                rect_f(rx, ry, rx + rw, ry + 26.0),
                                &format!("{hz} Hz"),
                                false,
                                hz == phys.current_mode.refresh_hz,
                                ActionId::SetRefreshRate,
                                hz as i32,
                            );
                        }
                    }
                    iy += 34.0 * rows as f32;

                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        tr("Поворот экрана", "Orientation"),
                        rect_f(pad + 14.0, iy, pad + w - 14.0, iy + 18.0),
                        pal.text_secondary,
                    );
                    iy += 20.0;
                    let otw = (w - 28.0 - 18.0) / 4.0;
                    for (i, deg) in [0u32, 90, 180, 270].iter().enumerate() {
                        let rr = rect_f(
                            pad + 14.0 + i as f32 * (otw + 6.0),
                            iy,
                            pad + 14.0 + i as f32 * (otw + 6.0) + otw,
                            iy + 24.0,
                        );
                        self.draw_button(
                            &rt,
                            &br,
                            &pal,
                            rr,
                            &format!("{deg}°"),
                            false,
                            phys.current_mode.orientation == *deg,
                            ActionId::SetRotation,
                            *deg as i32,
                        );
                    }
                    iy += 30.0;
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        iy,
                        w - 28.0,
                        tr("Затемнять при блокировке", "Dim on lock"),
                        prof.dim_on_lock,
                        ActionId::ToggleDimOnLock,
                    );
                    iy += 32.0;
                    if !phys.is_primary {
                        self.draw_button(
                            &rt,
                            &br,
                            &pal,
                            rect_f(pad + 14.0, iy, pad + w - 14.0, iy + 28.0),
                            tr("Сделать основным монитором", "Make Main Display"),
                            false,
                            false,
                            ActionId::MakePrimary,
                            0,
                        );
                    }
                    cy += c3_h + 10.0;

                    // Hardware DDC/CI Card
                    if phys.ddc_available && prof.ddc_enabled && !phys.is_builtin {
                        self.draw_glass_island(
                            &rt,
                            &br,
                            rect_f(pad, cy, pad + w, cy + 190.0),
                            &pal,
                            12.0,
                            104,
                        );
                        let mut dy = cy + 10.0;
                        self.draw_slider_row(
                            &rt,
                            &br,
                            &pal,
                            pad + 14.0,
                            dy,
                            w - 28.0,
                            tr("Контраст DDC/CI", "DDC Contrast"),
                            &format!("{}%", prof.ddc_contrast),
                            0.0,
                            100.0,
                            prof.ddc_contrast as f32,
                            ActionId::SliderDdcContrast,
                            false,
                        );
                        dy += 46.0;
                        self.draw_slider_row(
                            &rt,
                            &br,
                            &pal,
                            pad + 14.0,
                            dy,
                            w - 28.0,
                            tr("Громкость монитора", "Monitor Volume"),
                            &format!("{}%", prof.ddc_volume),
                            0.0,
                            100.0,
                            prof.ddc_volume as f32,
                            ActionId::SliderDdcVolume,
                            false,
                        );
                        dy += 48.0;
                        Self::draw_text(
                            &rt,
                            &br,
                            self.tf.caption_bold.as_ref(),
                            tr("Видеовход (DDC/CI)", "Input Source (DDC/CI)"),
                            rect_f(pad + 14.0, dy, pad + w - 14.0, dy + 18.0),
                            pal.text_secondary,
                        );
                        dy += 20.0;
                        let inputs = [
                            ("DP1", 0x0F),
                            ("DP2", 0x10),
                            ("HDMI1", 0x11),
                            ("HDMI2", 0x12),
                            ("USB-C", 0x1B),
                        ];
                        let iw = (w - 28.0 - 24.0) / 5.0;
                        for (i, (name, code)) in inputs.iter().enumerate() {
                            let ir = rect_f(
                                pad + 14.0 + i as f32 * (iw + 6.0),
                                dy,
                                pad + 14.0 + i as f32 * (iw + 6.0) + iw,
                                dy + 24.0,
                            );
                            self.draw_button(
                                &rt,
                                &br,
                                &pal,
                                ir,
                                name,
                                false,
                                prof.ddc_input == *code as u8,
                                ActionId::SetDdcInput,
                                *code,
                            );
                        }
                        dy += 30.0;
                        self.draw_button(
                            &rt,
                            &br,
                            &pal,
                            rect_f(pad + 14.0, dy, pad + w - 14.0, dy + 26.0),
                            tr("Перевести монитор в Standby", "Put Display in Standby"),
                            false,
                            false,
                            ActionId::StandbyDisplay,
                            0,
                        );
                        cy += 200.0;
                    }
                }
                1 => {
                    // === TAB 2: COLOR & LUT ===
                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 236.0),
                        &pal,
                        12.0,
                        201,
                    );
                    let mut ly = cy + 12.0;
                    self.draw_slider_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        ly,
                        w - 28.0,
                        tr("LUT Контраст", "LUT Contrast"),
                        &format!("{:+}%", (prof.lut_contrast * 100.0).round() as i32),
                        -0.5,
                        0.5,
                        prof.lut_contrast,
                        ActionId::SliderLutContrast,
                        true,
                    );
                    ly += 46.0;
                    self.draw_slider_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        ly,
                        w - 28.0,
                        tr("LUT Усиление (Gain)", "LUT Gain"),
                        &format!("{:+}%", (prof.lut_gain * 100.0).round() as i32),
                        -0.5,
                        0.5,
                        prof.lut_gain,
                        ActionId::SliderLutGain,
                        true,
                    );
                    ly += 46.0;
                    self.draw_slider_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        ly,
                        w - 28.0,
                        tr("LUT Гамма", "LUT Gamma"),
                        &format!("{:+}%", (prof.lut_gamma * 100.0).round() as i32),
                        -0.5,
                        0.5,
                        prof.lut_gamma,
                        ActionId::SliderLutGamma,
                        true,
                    );
                    ly += 46.0;
                    self.draw_slider_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        ly,
                        w - 28.0,
                        tr("Теплота (Ночной свет)", "Warmth (Night Light)"),
                        &format!("{}%", (prof.lut_warmth * 100.0).round() as i32),
                        0.0,
                        1.0,
                        prof.lut_warmth,
                        ActionId::SliderLutWarmth,
                        false,
                    );
                    ly += 46.0;
                    self.draw_button(
                        &rt,
                        &br,
                        &pal,
                        rect_f(pad + 14.0, ly, pad + w - 14.0, ly + 28.0),
                        tr("Сбросить Color LUT", "Reset Color LUT"),
                        false,
                        false,
                        ActionId::ResetLut,
                        0,
                    );
                    cy += 246.0;

                    if phys.ddc_available && prof.ddc_enabled && !phys.is_builtin {
                        self.draw_glass_island(
                            &rt,
                            &br,
                            rect_f(pad, cy, pad + w, cy + 190.0),
                            &pal,
                            12.0,
                            202,
                        );
                        let mut ry = cy + 12.0;
                        self.draw_slider_row(
                            &rt,
                            &br,
                            &pal,
                            pad + 14.0,
                            ry,
                            w - 28.0,
                            "DDC Red Gain",
                            &format!("{}%", prof.ddc_rgb_gain[0]),
                            0.0,
                            100.0,
                            prof.ddc_rgb_gain[0] as f32,
                            ActionId::SliderRgbR,
                            false,
                        );
                        ry += 46.0;
                        self.draw_slider_row(
                            &rt,
                            &br,
                            &pal,
                            pad + 14.0,
                            ry,
                            w - 28.0,
                            "DDC Green Gain",
                            &format!("{}%", prof.ddc_rgb_gain[1]),
                            0.0,
                            100.0,
                            prof.ddc_rgb_gain[1] as f32,
                            ActionId::SliderRgbG,
                            false,
                        );
                        ry += 46.0;
                        self.draw_slider_row(
                            &rt,
                            &br,
                            &pal,
                            pad + 14.0,
                            ry,
                            w - 28.0,
                            "DDC Blue Gain",
                            &format!("{}%", prof.ddc_rgb_gain[2]),
                            0.0,
                            100.0,
                            prof.ddc_rgb_gain[2] as f32,
                            ActionId::SliderRgbB,
                            false,
                        );
                        ry += 46.0;
                        self.draw_button(
                            &rt,
                            &br,
                            &pal,
                            rect_f(pad + 14.0, ry, pad + w - 14.0, ry + 28.0),
                            tr("Сбросить RGB Gain", "Reset RGB Gain"),
                            false,
                            false,
                            ActionId::ResetRgb,
                            0,
                        );
                        cy += 200.0;
                    }

                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 52.0),
                        &pal,
                        12.0,
                        203,
                    );
                    self.draw_button(
                        &rt,
                        &br,
                        &pal,
                        rect_f(pad + 14.0, cy + 12.0, pad + w - 14.0, cy + 40.0),
                        tr("Открыть папку конфигурации", "Open Config Folder"),
                        false,
                        false,
                        ActionId::OpenConfig,
                        0,
                    );
                    cy += 62.0;
                }
                _ => {
                    // === TAB 3: LIVE WALLPAPERS ===
                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 94.0),
                        &pal,
                        12.0,
                        301,
                    );
                    let wp_name = prof
                        .wallpaper_path
                        .as_deref()
                        .and_then(|p| p.rsplit(['\\', '/']).next())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| {
                            tr("Видеообои не выбраны", "No live wallpaper selected")
                        });
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        tr(
                            "Видеофайл (MP4 / MOV / MKV / WMV)",
                            "Video Loop (MP4 / MOV / MKV / WMV)",
                        ),
                        rect_f(pad + 14.0, cy + 10.0, pad + w - 14.0, cy + 26.0),
                        pal.text_secondary,
                    );
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.strong.as_ref(),
                        wp_name,
                        rect_f(pad + 14.0, cy + 28.0, pad + w - 14.0, cy + 48.0),
                        pal.text_primary,
                    );
                    self.draw_button(
                        &rt,
                        &br,
                        &pal,
                        rect_f(pad + 14.0, cy + 54.0, pad + w - 104.0, cy + 82.0),
                        tr("Выбрать видео…", "Choose Video…"),
                        true,
                        false,
                        ActionId::ChooseWallpaper,
                        0,
                    );
                    self.draw_button(
                        &rt,
                        &br,
                        &pal,
                        rect_f(pad + w - 96.0, cy + 54.0, pad + w - 14.0, cy + 82.0),
                        tr("Убрать", "Clear"),
                        false,
                        false,
                        ActionId::ClearWallpaper,
                        0,
                    );
                    cy += 104.0;

                    let c2_h = if prof.wallpaper_mute { 158.0 } else { 206.0 };
                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + c2_h),
                        &pal,
                        12.0,
                        302,
                    );
                    let mut wy = cy + 10.0;
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        tr("Масштабирование", "Scaling Mode"),
                        rect_f(pad + 14.0, wy, pad + w - 14.0, wy + 18.0),
                        pal.text_secondary,
                    );
                    wy += 20.0;
                    let fw = (w - 28.0 - 6.0) * 0.5;
                    self.draw_button(
                        &rt,
                        &br,
                        &pal,
                        rect_f(pad + 14.0, wy, pad + 14.0 + fw, wy + 26.0),
                        tr("Заполнить (Fill)", "Fill"),
                        false,
                        prof.wallpaper_fit == WallpaperFit::Fill,
                        ActionId::SetWallpaperFit,
                        0,
                    );
                    self.draw_button(
                        &rt,
                        &br,
                        &pal,
                        rect_f(pad + 20.0 + fw, wy, pad + w - 14.0, wy + 26.0),
                        tr("Вписать (Fit)", "Fit"),
                        false,
                        prof.wallpaper_fit == WallpaperFit::Fit,
                        ActionId::SetWallpaperFit,
                        1,
                    );
                    wy += 34.0;

                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        tr("Скорость воспроизведения", "Playback Speed"),
                        rect_f(pad + 14.0, wy, pad + w - 14.0, wy + 18.0),
                        pal.text_secondary,
                    );
                    wy += 20.0;
                    let speeds = [50, 75, 100, 125, 150];
                    let sw = (w - 28.0 - 24.0) / 5.0;
                    for (i, &sp) in speeds.iter().enumerate() {
                        let label = match sp {
                            50 => "0.5x",
                            75 => "0.75x",
                            100 => "1x",
                            125 => "1.25x",
                            _ => "1.5x",
                        };
                        let sel = (prof.wallpaper_speed - sp as f32 / 100.0).abs() < 0.05;
                        let sr = rect_f(
                            pad + 14.0 + i as f32 * (sw + 6.0),
                            wy,
                            pad + 14.0 + i as f32 * (sw + 6.0) + sw,
                            wy + 24.0,
                        );
                        self.draw_button(
                            &rt,
                            &br,
                            &pal,
                            sr,
                            label,
                            false,
                            sel,
                            ActionId::SetWallpaperSpeed,
                            sp,
                        );
                    }
                    wy += 32.0;
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        wy,
                        w - 28.0,
                        tr("Без звука (Mute)", "Mute audio"),
                        prof.wallpaper_mute,
                        ActionId::ToggleWallpaperMute,
                    );
                    wy += 34.0;
                    if !prof.wallpaper_mute {
                        self.draw_slider_row(
                            &rt,
                            &br,
                            &pal,
                            pad + 14.0,
                            wy,
                            w - 28.0,
                            tr("Громкость видео", "Video Volume"),
                            &format!("{}%", (prof.wallpaper_volume * 100.0).round() as i32),
                            0.0,
                            1.0,
                            prof.wallpaper_volume,
                            ActionId::SliderWallpaperVol,
                            false,
                        );
                    }
                    cy += c2_h + 10.0;

                    self.draw_glass_island(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 124.0),
                        &pal,
                        12.0,
                        303,
                    );
                    Self::draw_text(
                        &rt,
                        &br,
                        self.tf.caption_bold.as_ref(),
                        tr("Умная автопауза", "Smart Auto-Pause"),
                        rect_f(pad + 14.0, cy + 8.0, pad + w - 14.0, cy + 24.0),
                        pal.text_secondary,
                    );
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        cy + 28.0,
                        w - 28.0,
                        tr(
                            "Пауза в полноэкранных играх/окнах",
                            "Pause on fullscreen apps/games",
                        ),
                        snap.pause_on_fullscreen,
                        ActionId::TogglePauseFs,
                    );
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        cy + 60.0,
                        w - 28.0,
                        tr("Пауза при работе от батареи", "Pause on battery power"),
                        snap.pause_on_battery,
                        ActionId::TogglePauseBat,
                    );
                    self.draw_toggle_row(
                        &rt,
                        &br,
                        &pal,
                        pad + 14.0,
                        cy + 92.0,
                        w - 28.0,
                        tr("Пауза при блокировке экрана", "Pause on lock screen"),
                        snap.pause_on_lock,
                        ActionId::TogglePauseLock,
                    );
                    cy += 134.0;
                }
            }
        } else {
            let card = rect_f(pad, cy, pad + w, cy + 72.0);
            self.draw_glass_island(&rt, &br, card, &pal, 12.0, 999);
            Self::draw_text(
                &rt,
                &br,
                self.tf.center_body.as_ref(),
                tr("Дисплеи не обнаружены", "No displays detected"),
                card,
                pal.text_secondary,
            );
            cy += 82.0;
        }

        self.content_height = (cy + self.scroll_y) - content_top;
        self.max_scroll = (self.content_height - (content_bottom - content_top)).max(0.0);
        self.scroll_target = self.scroll_target.clamp(0.0, self.max_scroll);
        self.set_scrollbar_targets();
        if self.scroll_y > self.max_scroll {
            self.scroll_y = self.max_scroll;
            unsafe {
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
            }
        }

        if tab_dx.abs() > 0.05 {
            unsafe {
                rt.SetTransform(&base_xf);
            }
        }
        drop(tab_layer);

        // Soft top & bottom scroll edge-fades + adaptive Win11 overlay scrollbar
        if !pal.high_contrast && self.max_scroll > 1.0 {
            let fade_h = 14.0;
            if self.scroll_y > 1.0 {
                let a = (self.scroll_y / 24.0).clamp(0.0, 1.0);
                let top_c = rgba(
                    pal.bg_grad_top.r,
                    pal.bg_grad_top.g,
                    pal.bg_grad_top.b,
                    (if pal.dark { 0.42 } else { 0.48 }) * a,
                );
                Self::draw_linear_gradient_round_fill(
                    &rt,
                    &br,
                    rect_f(0.0, content_top, FLYOUT_W, content_top + fade_h),
                    0.0,
                    top_c,
                    rgba(top_c.r, top_c.g, top_c.b, 0.0),
                );
            }
            if self.scroll_y < self.max_scroll - 1.0 {
                let a = ((self.max_scroll - self.scroll_y) / 24.0).clamp(0.0, 1.0);
                let bot_c = rgba(
                    pal.bg_grad_bottom.r,
                    pal.bg_grad_bottom.g,
                    pal.bg_grad_bottom.b,
                    (if pal.dark { 0.42 } else { 0.48 }) * a,
                );
                Self::draw_linear_gradient_round_fill(
                    &rt,
                    &br,
                    rect_f(0.0, content_bottom - fade_h, FLYOUT_W, content_bottom),
                    0.0,
                    rgba(bot_c.r, bot_c.g, bot_c.b, 0.0),
                    bot_c,
                );
            }

            let sb_a = self.scrollbar_alpha.value.clamp(0.0, 1.0);
            if sb_a > 0.01 {
                let view_h = (content_bottom - content_top).max(1.0);
                let thumb_h = scrollbar_thumb(view_h, self.content_height);
                let ratio = (self.scroll_y / self.max_scroll.max(1.0)).clamp(0.0, 1.0);
                let thumb_y = content_top + 4.0 + ratio * (view_h - thumb_h - 8.0);
                let sb_w = self.scrollbar_width.value.clamp(2.5, 6.0);
                let sb_r = rect_f(
                    FLYOUT_W - 4.0 - sb_w,
                    thumb_y,
                    FLYOUT_W - 4.0,
                    thumb_y + thumb_h,
                );
                let col = rgba(
                    pal.scrollbar_thumb.r,
                    pal.scrollbar_thumb.g,
                    pal.scrollbar_thumb.b,
                    pal.scrollbar_thumb.a * sb_a,
                );
                Self::draw_round_fill(&rt, &br, sb_r, sb_w * 0.5, col);
            }
        }

        self.hit_clip_active = false;
        unsafe {
            rt.PopAxisAlignedClip();
        }

        // --- 5. Smooth Inline Airy Glass InfoBar Toast (with Ambient Attention Pulse) ---
        if toast_t > 0.02 {
            let slide_y = (1.0 - toast_t) * 8.0;
            let tr_rect = rect_f(
                pad,
                content_bottom + 4.0 + slide_y,
                pad + w,
                content_bottom + 34.0 + slide_y,
            );
            let _toast_layer = if toast_t < 0.995 {
                Layer::push(
                    &rt,
                    rect_f(
                        pad - 2.0,
                        tr_rect.top - 2.0,
                        pad + w + 2.0,
                        tr_rect.bottom + 2.0,
                    ),
                    toast_t,
                    None,
                )
            } else {
                None
            };
            Self::draw_airy_card_static(&rt, &br, tr_rect, &pal, 9.0);
            let dot = if self.toast_is_warning {
                pal.warning
            } else {
                pal.success
            };
            let dot_pt = pt_f(tr_rect.left + 14.0, (tr_rect.top + tr_rect.bottom) * 0.5);
            unsafe {
                if self.toast_is_warning && !pal.high_contrast && motion == MotionStyle::Fluid {
                    let pulse = attention_pulse(self.anim_epoch.elapsed().as_secs_f32());
                    br.SetColor(&rgba(dot.r, dot.g, dot.b, 0.18 + 0.24 * pulse));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: dot_pt,
                            radiusX: 5.5 + 3.0 * pulse,
                            radiusY: 5.5 + 3.0 * pulse,
                        },
                        &br,
                    );
                }
                br.SetColor(&dot);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: dot_pt,
                        radiusX: 4.0,
                        radiusY: 4.0,
                    },
                    &br,
                );
            }
            let ttext = self.toast_text.clone();
            Self::draw_text(
                &rt,
                &br,
                self.tf.caption.as_ref(),
                &ttext,
                rect_f(
                    tr_rect.left + 26.0,
                    tr_rect.top,
                    tr_rect.right - 28.0,
                    tr_rect.bottom,
                ),
                pal.text_primary,
            );
            self.draw_button(
                &rt,
                &br,
                &pal,
                rect_f(
                    tr_rect.right - 26.0,
                    tr_rect.top + 3.0,
                    tr_rect.right - 4.0,
                    tr_rect.bottom - 3.0,
                ),
                "×",
                false,
                false,
                ActionId::DismissToast,
                0,
            );
        }

        // --- 6. Footer Bar ---
        let fy = rt_h - footer_h;
        unsafe {
            br.SetColor(&pal.divider);
            rt.DrawLine(pt_f(pad, fy), pt_f(FLYOUT_W - pad, fy), &br, 1.0, None);
        }
        let by = fy + 9.0;
        let bh = 28.0;
        let theme_lbl = match snap.theme {
            ThemeMode::Light => tr("Светлая", "Light"),
            ThemeMode::Dark => tr("Тёмная", "Dark"),
            ThemeMode::System => tr("Система", "System"),
        };
        self.draw_button(
            &rt,
            &br,
            &pal,
            rect_f(pad, by, pad + 62.0, by + bh),
            "OSD",
            false,
            snap.show_osd,
            ActionId::ToggleOsd,
            0,
        );
        self.draw_button(
            &rt,
            &br,
            &pal,
            rect_f(pad + 68.0, by, pad + 156.0, by + bh),
            theme_lbl,
            false,
            false,
            ActionId::CycleTheme,
            0,
        );
        self.draw_button(
            &rt,
            &br,
            &pal,
            rect_f(pad + 162.0, by, pad + 292.0, by + bh),
            tr("Автозапуск", "Autostart"),
            false,
            snap.launch_at_login,
            ActionId::ToggleAutostart,
            0,
        );
        self.draw_button(
            &rt,
            &br,
            &pal,
            rect_f(FLYOUT_W - pad - 68.0, by, FLYOUT_W - pad, by + bh),
            tr("Выход", "Quit"),
            false,
            false,
            ActionId::QuitApp,
            0,
        );

        // Keyboard Focus Visual
        // A dismissed toast or changed monitor list can shift every footer index.
        self.focus_index = focused.and_then(|old| {
            self.hits
                .iter()
                .position(|hit| hit.action == old.action && hit.param == old.param)
        });
        if let Some(fi) = self.focus_index
            && let Some(hit) = self.hits.get(fi).copied()
            && hit.rect.right > hit.rect.left
            && hit.rect.bottom > hit.rect.top
        {
            if hit.scrollable {
                unsafe {
                    rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_ALIASED);
                }
            }
            Self::draw_round_stroke(
                &rt,
                &br,
                rect_f(
                    hit.rect.left - 2.0,
                    hit.rect.top - 2.0,
                    hit.rect.right + 2.0,
                    hit.rect.bottom + 2.0,
                ),
                7.0,
                pal.text_primary,
                2.0,
            );
            if hit.scrollable {
                unsafe {
                    rt.PopAxisAlignedClip();
                }
            }
        }

        // Keep DirectComposition foreground opacity unified (1.0) with the DWM Acrylic backdrop
        // so text never vanishes ahead of the glass pane during open/close transitions.
        if rt.finish(1.0).is_err() {
            unsafe {
                OutputDebugStringW(w!("LumaWin: presentation failed\n"));
            }
            self.flyout_rt = None;
            if rt.composed() {
                self.composition_failed = true;
                apply_dwm_airy_backdrop(self.flyout_hwnd, &self.solid_pal);
                unsafe {
                    let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
                }
            }
        }
    }

    fn paint_osd(&mut self) {
        self.ensure_d2d_factories();
        if self.osd_rt.is_none() {
            self.osd_rt = self.create_rt(self.osd_hwnd);
        }
        let Some(rt) = self.osd_rt.clone() else {
            return;
        };
        let Ok(br) = (unsafe { rt.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None) }) else {
            return;
        };
        let pal = if rt.composed() {
            self.pal
        } else {
            self.solid_pal
        };

        let motion = self.effective_motion();
        let open_t = if motion == MotionStyle::Off {
            1.0
        } else {
            self.osd_open.value.clamp(0.0, 1.0)
        };
        let osd_xf = if motion != MotionStyle::Off && (1.0 - open_t).abs() > 0.002 {
            let s = 0.96 + 0.04 * fluent_decelerate(open_t);
            Self::mat_scale_about(s, OSD_W * 0.5, OSD_H * 0.5)
        } else {
            Matrix3x2::identity()
        };

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&osd_xf);
            rt.Clear(Some(&pal.backdrop_tint));
        }

        if !pal.high_contrast {
            Self::draw_linear_gradient_round_fill(
                &rt,
                &br,
                rect_f(0.0, 0.0, OSD_W, OSD_H),
                12.0,
                pal.bg_grad_top,
                pal.bg_grad_bottom,
            );
        }
        Self::draw_airy_card_static(
            &rt,
            &br,
            rect_f(0.5, 0.5, OSD_W - 0.5, OSD_H - 0.5),
            &pal,
            12.0,
        );

        if let Some(osd) = &self.osd {
            let dot = match osd.accent_kind {
                OsdKind::Preset => pal.success,
                OsdKind::Warning => pal.warning,
                _ => pal.accent,
            };
            unsafe {
                if !pal.high_contrast {
                    br.SetColor(&rgba(dot.r, dot.g, dot.b, 0.24));
                    rt.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: pt_f(18.0, 21.0),
                            radiusX: 7.5,
                            radiusY: 7.5,
                        },
                        &br,
                    );
                }
                br.SetColor(&dot);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt_f(18.0, 21.0),
                        radiusX: 4.5,
                        radiusY: 4.5,
                    },
                    &br,
                );
            }
            Self::draw_text(
                &rt,
                &br,
                self.tf.strong.as_ref(),
                &osd.title,
                rect_f(31.0, 10.0, OSD_W - 76.0, 31.0),
                pal.text_primary,
            );
            Self::draw_text(
                &rt,
                &br,
                self.tf.right_body.as_ref(),
                &osd.value_text,
                rect_f(OSD_W - 76.0, 10.0, OSD_W - 14.0, 31.0),
                pal.text_primary,
            );
            if osd.progress.is_some() {
                let px = 14.0;
                let pw = OSD_W - 28.0;
                let py = 40.0;
                Self::draw_round_fill(
                    &rt,
                    &br,
                    rect_f(px, py, px + pw, py + 5.0),
                    2.5,
                    pal.track_bg,
                );
                let fill = self.osd_progress_anim.value.clamp(0.0, 1.0) * pw;
                if fill > 2.0 {
                    Self::draw_round_fill(
                        &rt,
                        &br,
                        rect_f(px, py, px + fill, py + 5.0),
                        2.5,
                        pal.accent,
                    );
                }
            }
        }

        if rt.finish(1.0).is_err() {
            unsafe {
                OutputDebugStringW(w!("LumaWin: presentation failed\n"));
            }
            self.osd_rt = None;
        }
    }
}

// Never hold UiCell across window operations. An earlier update (even for
// the other window) can synchronously reopen, hide or move this HWND.
fn apply_popup_frame(hwnd: HWND, osd: bool, frame: WindowAnimUpdate) {
    let current = || with_app(|app| app.frame_matches(&frame, osd)) == Some(true);
    if !current() {
        return;
    }
    if frame.hide {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        return;
    }
    if osd {
        let alpha =
            unsafe { SetLayeredWindowAttributes(hwnd, COLORREF(0), frame.alpha, LWA_ALPHA) };
        if !current() {
            return;
        }
        if alpha.is_err() {
            with_app(|app| {
                app.osd_visible = false;
                app.osd_closing = false;
                app.osd_open.snap(0.0);
                app.osd_hide_at = None;
            });
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_OSD_HIDE);
                let _ = ShowWindow(hwnd, SW_HIDE);
                OutputDebugStringW(w!("LumaWin: OSD opacity failed\n"));
            }
            return;
        }
    }
    let mut pos = RECT::default();
    unsafe {
        if (GetWindowRect(hwnd, &mut pos).is_err() || pos.left != frame.x || pos.top != frame.y)
            && SetWindowPos(
                hwnd,
                None,
                frame.x,
                frame.y,
                0,
                0,
                SWP_NOZORDER | SWP_NOSIZE | SWP_NOACTIVATE,
            )
            .is_err()
        {
            OutputDebugStringW(w!("LumaWin: popup move failed\n"));
        }
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let x = (lp.0 & 0xFFFF) as i16 as i32;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

fn paint_window(hwnd: HWND, osd: bool) {
    let mut ps = PAINTSTRUCT::default();
    unsafe {
        let _ = BeginPaint(hwnd, &mut ps);
    }
    let busy = APP.with(UiCell::busy);
    if !busy {
        with_app(|app| {
            if osd {
                app.paint_osd()
            } else {
                app.paint_flyout()
            }
        });
    }
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
    // BeginPaint validated the dirty region. If a driver or COM call re-entered
    // while drawing, request a new paint once the outer update is complete.
    if busy {
        when_free(move || unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        });
    }
}

unsafe extern "system" fn osd_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint_window(hwnd, true);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if lp.0 != 0 {
                let suggested = unsafe { *(lp.0 as *const RECT) };
                dpi_changed(hwnd, true, (wp.0 & 0xFFFF) as u32, suggested);
            }
            LRESULT(0)
        }
        WM_TIMER if wp.0 == TIMER_OSD_HIDE => {
            when_free(move || {
                with_app(|app| {
                    // A queued timer from the previous opening may survive KillTimer.
                    if app.osd_hide_at.is_some_and(|t| Instant::now() < t) {
                        return;
                    }
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_OSD_HIDE);
                    }
                    app.osd_hide_at = None;
                    app.hide_osd();
                });
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

unsafe extern "system" fn flyout_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Only messages whose handlers use scalar data may be replayed. In
    // particular WM_DPICHANGED owns no RECT past the original WndProc call.
    if APP.with(UiCell::busy)
        && matches!(
            msg,
            WM_ACTIVATE
                | WM_WTSSESSION_CHANGE
                | WM_MOUSELEAVE
                | WM_CAPTURECHANGED
                | WM_CANCELMODE
                | WM_LBUTTONUP
                | WM_CLOSE
                | WM_HOTKEY
                | WM_COMMAND
                | WM_TRAYICON
                | WM_KEYDOWN
                | WM_LBUTTONDOWN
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
        WM_PAINT => {
            paint_window(hwnd, false);
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            // The redirected HWND surface sits underneath DirectComposition.
            // Black GDI pixels expose the extended DWM frame (alpha zero).
            if with_app(|app| app.pal_target.transparent && !app.composition_failed) == Some(true) {
                let mut rc = RECT::default();
                unsafe {
                    if GetClientRect(hwnd, &mut rc).is_ok() {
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
                        app.hide_flyout();
                    }
                });
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if lp.0 != 0 {
                let suggested = unsafe { *(lp.0 as *const RECT) };
                dpi_changed(hwnd, false, (wp.0 & 0xFFFF) as u32, suggested);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (raw_x, raw_y) = lparam_xy(lp);
            with_app(|app| {
                if !app.tracking_mouse {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if unsafe { TrackMouseEvent(&mut tme) }.is_ok() {
                        app.tracking_mouse = true;
                    }
                }
                let (mx, my) = app.pointer_dips(raw_x, raw_y);
                app.mouse_x = mx;
                app.mouse_y = my;
                app.mouse_inside = true;
                if app.dragging_slider
                    && let Some(sl) = app.active_slider
                {
                    app.apply_slider_value(sl, mx);
                    return;
                }
                let found = app.hits.iter().rposition(|h| {
                    mx >= h.rect.left
                        && mx <= h.rect.right
                        && my >= h.rect.top
                        && my <= h.rect.bottom
                });
                app.hover_index = found;
                app.set_scrollbar_targets();
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                app.tracking_mouse = false;
                app.mouse_inside = false;
                app.pressed_key = None;
                app.hover_index = None;
                for indicator in app
                    .card_hover_anim
                    .values_mut()
                    .chain(app.hover_anim.values_mut())
                    .chain(app.slider_hover_anim.values_mut())
                {
                    indicator.set_target(0.0);
                }
                app.set_scrollbar_targets();
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            let (raw_x, raw_y) = lparam_xy(lp);
            with_app(|app| {
                app.focus_index = None;
                let (mx, my) = app.pointer_dips(raw_x, raw_y);
                app.mouse_x = mx;
                app.mouse_y = my;
                app.mouse_inside = true;
                let hit = app
                    .hits
                    .iter()
                    .rev()
                    .find(|h| {
                        mx >= h.rect.left
                            && mx <= h.rect.right
                            && my >= h.rect.top
                            && my <= h.rect.bottom
                    })
                    .copied();
                if let Some(hr) = hit {
                    let key = control_key(hr.action, hr.param);
                    app.pressed_key = Some(key);
                    if hr.kind == ControlKind::Slider {
                        app.dragging_slider = true;
                        app.active_slider = Some(hr);

                        when_free(move || {
                            unsafe {
                                let _ = SetCapture(hwnd);
                            }
                            with_app(|app| {
                                if app.dragging_slider {
                                    app.apply_slider_value(hr, mx);
                                }
                            });
                        });
                    } else {
                        let local_x =
                            (mx - hr.full.left).clamp(0.0, (hr.full.right - hr.full.left).max(1.0));
                        let local_y =
                            (my - hr.full.top).clamp(0.0, (hr.full.bottom - hr.full.top).max(1.0));
                        app.spawn_contact_glow(key, local_x, local_y);
                        app.press_anim
                            .entry(key)
                            .or_insert_with(|| Spring::snappy_control(0.0))
                            .set_target(1.0);

                        app.trigger_action(hr);
                    }
                }
            });
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            with_app(|app| {
                app.dragging_slider = false;
                app.active_slider = None;
                app.pressed_key = None;
                for s in app.slider_drag_anim.values_mut() {
                    s.set_target(0.0);
                }

                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            });
            LRESULT(0)
        }
        WM_CANCELMODE | WM_LBUTTONUP => {
            with_app(|app| {
                let pressed = app.pressed_key.take();
                if let Some(key) = pressed
                    && let Some(s) = app.press_anim.get_mut(&key)
                {
                    s.set_target(0.0);
                }
                if pressed.is_some() || app.dragging_slider {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                if app.dragging_slider {
                    app.dragging_slider = false;
                    app.active_slider = None;

                    when_free(move || unsafe {
                        if GetCapture() == hwnd {
                            let _ = ReleaseCapture();
                        }
                    });
                }
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16 as f32;
            with_app(|app| {
                if app.dragging_slider {
                    return;
                }
                app.focus_index = None;
                let next = app.scroll_target - delta * (42.0 / WHEEL_DELTA as f32);
                app.scroll_to(next);
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            unsafe {
                let _ = UpdateWindow(hwnd);
            }
            let vk = wp.0 as u16;
            with_app(|app| {
                if vk == VK_TAB.0 && !app.hits.is_empty() {
                    let count = app.hits.len();
                    let reverse = (unsafe { GetKeyState(VK_SHIFT.0 as i32) } as u16 & 0x8000) != 0;
                    let Some(next) = next_focus(app.focus_index, count, reverse) else {
                        return;
                    };
                    app.focus_index = Some(next);
                    let hit = app.hits[next];
                    if hit.scrollable {
                        let clip = app.hit_clip_rect;
                        if hit.full.top < clip.top + 3.0 {
                            app.scroll_to(app.scroll_y + hit.full.top - clip.top - 3.0);
                        } else if hit.full.bottom > clip.bottom - 3.0 {
                            app.scroll_to(app.scroll_y + hit.full.bottom - clip.bottom + 3.0);
                        }
                    }
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    return;
                }
                if matches!(vk, x if x == VK_PRIOR.0 || x == VK_NEXT.0 || x == VK_HOME.0 || x == VK_END.0)
                {
                    app.focus_index = None;
                    let page = (app.hit_clip_rect.bottom - app.hit_clip_rect.top - 32.0).max(32.0);
                    let pos = if vk == VK_HOME.0 {
                        0.0
                    } else if vk == VK_END.0 {
                        app.max_scroll
                    } else if vk == VK_NEXT.0 {
                        app.scroll_y + page
                    } else {
                        app.scroll_y - page
                    };
                    app.scroll_to(pos);
                    return;
                }
                if let Some(fi) = app.focus_index
                    && let Some(hit) = app.hits.get(fi).copied()
                {
                    if hit.kind != ControlKind::Slider && (vk == VK_RETURN.0 || vk == VK_SPACE.0) {
                        app.trigger_action(hit);
                        return;
                    }
                    if hit.kind == ControlKind::Slider && (vk == VK_LEFT.0 || vk == VK_RIGHT.0) {
                        let step = if hit.max_v > 1.0 { 1.0 } else { 0.01 };
                        let dir = if vk == VK_LEFT.0 { -step } else { step };
                        let t = (hit.cur_v + dir - hit.min_v) / (hit.max_v - hit.min_v);
                        app.apply_slider_value(
                            hit,
                            hit.full.left + t * (hit.full.right - hit.full.left),
                        );
                        return;
                    }
                }
                if vk == VK_ESCAPE.0 {
                    if app.toast_visible {
                        app.dismiss_toast();
                    } else {
                        app.hide_flyout();
                    }
                } else if vk == VK_F5.0 {
                    app.engine.refresh_displays();
                    app.engine.apply_all_saved();
                    if app.effective_motion() == MotionStyle::Fluid {
                        app.refresh_spin.set_target(360.0);
                    }
                    app.refresh_snapshot_and_theme();
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                } else if vk == b'1' as u16 || vk == b'2' as u16 || vk == b'3' as u16 {
                    app.select_tab((vk - b'1' as u16) as usize);
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_TRAYICON => {
            let ev = (lp.0 & 0xFFFF) as u32;
            // v4 packs the icon ID into HIWORD(lParam) and supplies an
            // activation point. Do not toggle twice on button-up + NIN_SELECT.
            let v4 = (lp.0 as u32 >> 16) == 1;
            let anchor = v4.then(|| {
                let (x, y) = lparam_xy(LPARAM(wp.0 as isize));
                POINT { x, y }
            });
            if (v4 && matches!(ev, NIN_SELECT | NIN_KEYSELECT)) || (!v4 && ev == WM_LBUTTONUP) {
                with_app(|app| {
                    if app.flyout_visible && !app.flyout_closing {
                        app.hide_flyout();
                    } else {
                        app.position_and_show_flyout(anchor);
                    }
                });
            } else if (!v4 && ev == WM_RBUTTONUP) || ev == WM_CONTEXTMENU {
                with_app(|app| app.show_tray_context_menu(anchor));
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = wp.0 & 0xFFFF;
            with_app(|app| {
                match id {
                    MENU_SHOW => app.position_and_show_flyout(None),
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
                        unsafe { PostQuitMessage(0) };
                        return;
                    }
                    _ => {}
                }
                app.refresh_snapshot_and_theme();
                if app.flyout_visible {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_HOTKEY => {
            let dev = get_monitor_under_cursor().unwrap_or_default();
            with_app(|app| {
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
                        if app.flyout_visible && !app.flyout_closing {
                            app.hide_flyout();
                        } else {
                            app.position_and_show_flyout(None);
                        }
                    }
                    _ => {}
                }
                app.refresh_snapshot_and_theme();
                if app.flyout_visible {
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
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
                        app.dragging_slider = false;
                        app.active_slider = None;
                        when_free(move || unsafe {
                            if GetCapture() == hwnd {
                                let _ = ReleaseCapture();
                            }
                        });
                        app.focus_index = None;
                        app.engine.refresh_displays();
                        app.engine.apply_all_saved();
                    } else {
                        app.update_tray_icon_for_taskbar();
                    }
                    app.refresh_snapshot_and_theme();
                    if app.flyout_visible {
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
                TIMER_AUTOPAUSE => {
                    if !app.tray_added {
                        app.update_tray_icon_for_taskbar();
                    }
                    app.engine.tick_auto_pause();
                }
                TIMER_SCROLL => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_SCROLL);
                    }
                    app.scroll_recent = false;
                    app.set_scrollbar_targets();
                    if app.flyout_visible {
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
                }
                TIMER_TOAST_HIDE if app.toast_deadline.is_none_or(|t| Instant::now() >= t) => {
                    app.dismiss_toast();
                }
                _ => {}
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_DISPLAY, 200, None);
            }
            LRESULT(0)
        }
        WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => {
            unsafe {
                let _ = SetTimer(Some(hwnd), TIMER_SETTINGS, 100, None);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            with_app(|app| app.hide_flyout());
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
    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        unsafe {
            let _ = CloseHandle(mutex);
        }
        return 1;
    }

    let hinst = unsafe { GetModuleHandleW(None) }.unwrap_or_default();
    let wc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(flyout_wnd_proc),
        hInstance: hinst.into(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: w!("LumaWinFlyout"),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassExW(&wc);
    }

    let owc = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(osd_wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: w!("LumaWinOsd"),
        ..Default::default()
    };
    unsafe {
        let _ = RegisterClassExW(&owc);
    }

    let flyout_hwnd = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("LumaWinFlyout"),
            w!("LumaWin"),
            WS_POPUP,
            0,
            0,
            FLYOUT_W as i32,
            FLYOUT_H as i32,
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
            OSD_W as i32,
            OSD_H as i32,
            None,
            None,
            Some(hinst.into()),
            None,
        )
    }
    .unwrap_or_default();

    if flyout_hwnd.0.is_null() || osd_hwnd.0.is_null() {
        if !osd_hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(osd_hwnd);
            }
        }
        if !flyout_hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(flyout_hwnd);
            }
        }
        unsafe {
            CoUninitialize();
            let _ = CloseHandle(mutex);
        }
        return 1;
    }

    let mut engine = LumaEngine::new(WinDisplayBackend::default());
    engine.apply_all_saved();
    let snap = engine.snapshot();
    let pal = build_palette(snap.theme, true);
    let tray_icon = create_tray_icon(is_system_taskbar_light());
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

    let now = Instant::now();
    let system_animations = is_system_animations_enabled();
    let state = AppState {
        engine,
        snap,
        pal,
        solid_pal: pal,
        composition_failed: false,
        pal_from: pal,
        pal_target: pal,
        pal_blend: Smooth::new(1.0, 14.0, 0.002),
        system_animations,
        flyout_hwnd,
        osd_hwnd,
        tray_icon,
        nid,
        tray_added,
        flyout_visible: false,
        flyout_closing: false,
        flyout_open: Spring::smooth_layout(0.0),
        flyout_anchor_x: 0,
        flyout_anchor_y: 0,
        d2d_factory: None,
        dwrite_factory: None,
        flyout_rt: None,
        osd_rt: None,
        tf: TextFormats {
            title: None,
            strong: None,
            body: None,
            caption: None,
            caption_bold: None,
            center_body: None,
            center_caption: None,
            right_body: None,
        },
        selected_display: 0,
        active_tab: 0,
        scroll_y: 0.0,
        scroll_target: 0.0,
        content_height: 0.0,
        max_scroll: 0.0,
        dpi_scale: 1.0,
        osd_scale: 1.0,
        hits: Vec::new(),
        hit_clip_active: false,
        hit_clip_rect: D2D_RECT_F::default(),
        hover_index: None,
        focus_index: None,
        pressed_key: None,
        hit_transform: Matrix3x2::identity(),
        mouse_x: -1000.0,
        mouse_y: -1000.0,
        mouse_inside: false,
        tracking_mouse: false,
        modal_dialog_open: false,
        dragging_slider: false,
        active_slider: None,
        anim_epoch: now,
        poll_timer: false,
        hover_anim: HashMap::new(),
        press_anim: HashMap::new(),
        toggle_anim: HashMap::new(),
        slider_val_anim: HashMap::new(),
        slider_hover_anim: HashMap::new(),
        slider_drag_anim: HashMap::new(),
        card_hover_anim: HashMap::new(),
        glows: Vec::new(),
        tab_pill: Spring::smooth_layout(0.0),
        tab_slide_x: Spring::smooth_layout(0.0),
        tab_fade: Smooth::new(1.0, 18.0, 0.002),
        display_pill: Spring::smooth_layout(0.0),
        refresh_spin: Spring::smooth_layout(0.0),
        logo_hop: Spring::gentle_accent(0.0),
        scrollbar_alpha: Smooth::new(0.0, 12.0, 0.005),
        scrollbar_width: Smooth::new(2.5, 16.0, 0.02),
        scroll_recent: false,
        toast_visible: false,
        toast_is_warning: false,
        toast_deadline: None,
        toast_text: String::new(),
        toast_anim: Spring::smooth_layout(0.0),
        osd: None,
        osd_visible: false,
        osd_closing: false,
        osd_hide_at: None,
        osd_open: Spring::smooth_layout(0.0),
        osd_anchor_x: 0,
        osd_anchor_y: 0,
        osd_progress_anim: Smooth::new(0.0, 18.0, 0.001),
    };

    APP.with(|cell| cell.replace(Some(state)));

    with_app(|app| {
        app.refresh_snapshot_and_theme();
        if unsafe { WTSRegisterSessionNotification(flyout_hwnd, NOTIFY_FOR_THIS_SESSION) }.is_err()
        {
            app.show_toast(
                tr(
                    "Уведомления о блокировке недоступны",
                    "Session notifications unavailable",
                ),
                true,
            );
        }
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
                if unsafe { RegisterHotKey(Some(flyout_hwnd), id, MOD_CONTROL | MOD_ALT, key) }
                    .is_err()
                {
                    app.show_toast(
                        tr(
                            "Некоторые сочетания клавиш заняты",
                            "Some hotkeys are unavailable",
                        ),
                        true,
                    );
                }
            }
        }
        app.position_and_show_flyout(None);
    });

    let mut msg: MSG = unsafe { zeroed() };
    let mut loop_err = false;
    let mut clock = FrameClock::default();
    'main: loop {
        let animating = with_app(|app| app.has_active_animations()).unwrap_or(false);
        if animating {
            // Bound input work so a stream of mouse/driver events cannot starve the frame.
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
                        if app.flyout_visible {
                            app.paint_flyout();
                        }
                    });
                }
                if upd.repaint_osd {
                    with_app(|app| {
                        if app.osd_visible {
                            app.paint_osd();
                        }
                    });
                }
            }
            // DwmFlush can succeed immediately with no queued presents (e.g. RDP).
            // Pace that case too. Normal compositor waits need no extra sleep.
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

    // Clean teardown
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
    unsafe {
        let _ = WTSUnRegisterSessionNotification(flyout_hwnd);
    }

    if let Some(mut app) = APP.with(|cell| cell.replace(None)) {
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
        // Drop Direct2D/DirectWrite COM objects before destroying HWNDs & CoUninitialize
        drop(app);
    }

    unsafe {
        let _ = DestroyWindow(osd_hwnd);
        let _ = DestroyWindow(flyout_hwnd);
        CoUninitialize();
        let _ = CloseHandle(mutex);
    }
    i32::from(loop_err)
}
