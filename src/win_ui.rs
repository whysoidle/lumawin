//! 100% pure Rust Windows 11 Fluent 2 & Airy Glass System Tray UI + Floating Acrylic OSD HUD.
//!
//! Powered directly by Microsoft's official `windows` crate (Direct2D + DirectWrite + DWM +
//! Shell_NotifyIconW + WTS Session Lock + Global Hotkeys) with ZERO C++ and ZERO C FFI glue.
//! Implements `/Users/whyso/.config/design-system/windows-fluent2.md`.

#![cfg(target_os = "windows")]

use crate::ui_state::{UiCell, next_focus, refresh_choices};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_SUCCESS, GetLastError, HWND, LPARAM, LRESULT, POINT,
    RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F,
    D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_ELLIPSE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1CreateFactory, ID2D1Factory, ID2D1HwndRenderTarget, ID2D1SolidColorBrush,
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
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_BITFIELDS, BITMAPINFO, BITMAPV5HEADER, BeginPaint, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT,
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
    EndPaint, GetDC, GetMonitorInfoW, GetSysColor, HMONITOR, InvalidateRect,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow, PAINTSTRUCT,
    ReleaseDC, UpdateWindow,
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
    GetClientRect, GetCursorPos, GetForegroundWindow, GetMessageW, GetSystemMetrics, HICON,
    HWND_TOPMOST, ICONINFO, IDC_ARROW, IDI_APPLICATION, KillTimer, LoadCursorW, LoadIconW,
    MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
    RegisterWindowMessageW, SM_CXSMICON, SPI_GETHIGHCONTRAST, SW_HIDE, SWP_NOACTIVATE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    SystemParametersInfoW, TPM_BOTTOMALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN,
    TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WA_INACTIVE, WHEEL_DELTA, WM_ACTIVATE,
    WM_APP, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY,
    WM_DISPLAYCHANGE, WM_DPICHANGED, WM_ERASEBKGND, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NULL, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_SYSCOLORCHANGE, WM_THEMECHANGED, WM_TIMER, WM_WTSSESSION_CHANGE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use windows_core::{BOOL, PCWSTR, PWSTR, w};
use windows_numerics::{Matrix3x2, Vector2};

use crate::config::{AppConfig, PresetKind, ThemeMode, WallpaperFit};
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

const FLYOUT_W: f32 = 396.0;
const FLYOUT_H: f32 = 592.0;
const OSD_W: f32 = 264.0;
const OSD_H: f32 = 56.0;

const D2DERR_RECREATE_TARGET_CODE: i32 = 0x8899_000Cu32 as i32;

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

fn get_system_accent(dark: bool) -> D2D1_COLOR_F {
    if let Some(abgr) = read_reg_dword(w!("Software\\Microsoft\\Windows\\DWM"), w!("AccentColor")) {
        let mut r = (abgr & 0xFF) as f32 / 255.0;
        let mut g = ((abgr >> 8) & 0xFF) as f32 / 255.0;
        let mut b = ((abgr >> 16) & 0xFF) as f32 / 255.0;
        if dark {
            r = (r * 0.72 + 0.28).min(1.0);
            g = (g * 0.72 + 0.28).min(1.0);
            b = (b * 0.72 + 0.28).min(1.0);
        }
        return rgba(r, g, b, 1.0);
    }
    if dark {
        rgba(0.376, 0.804, 1.0, 1.0)
    } else {
        rgba(0.0, 0.471, 0.831, 1.0)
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

#[derive(Clone, Copy)]
struct Palette {
    dark: bool,
    transparent: bool,
    high_contrast: bool,
    backdrop_tint: D2D1_COLOR_F,
    card_bg: D2D1_COLOR_F,
    card_border: D2D1_COLOR_F,
    card_top_edge: D2D1_COLOR_F,
    ctrl_bg: D2D1_COLOR_F,
    ctrl_hover: D2D1_COLOR_F,
    ctrl_border: D2D1_COLOR_F,
    text_primary: D2D1_COLOR_F,
    text_secondary: D2D1_COLOR_F,
    text_muted: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    accent_text: D2D1_COLOR_F,
    track_bg: D2D1_COLOR_F,
    success: D2D1_COLOR_F,
    warning: D2D1_COLOR_F,
    glass_well_bg: D2D1_COLOR_F,
    divider: D2D1_COLOR_F,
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
            card_bg: bg,
            card_border: fg,
            card_top_edge: fg,
            ctrl_bg: bg,
            ctrl_hover: bg,
            ctrl_border: fg,
            text_primary: fg,
            text_secondary: fg,
            text_muted: fg,
            accent: ac,
            accent_text: act,
            track_bg: fg,
            success: fg,
            warning: fg,
            glass_well_bg: bg,
            divider: fg,
        };
    }

    let accent = get_system_accent(dark);
    let accent_text = contrast_text_for(accent);
    if dark {
        Palette {
            dark: true,
            transparent,
            high_contrast: false,
            backdrop_tint: if transparent {
                rgba(0.08, 0.10, 0.14, 0.56)
            } else {
                rgba(0.125, 0.133, 0.153, 1.0)
            },
            card_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.075)
            } else {
                rgba(0.173, 0.180, 0.204, 1.0)
            },
            card_border: rgba(1.0, 1.0, 1.0, 0.085),
            card_top_edge: rgba(1.0, 1.0, 1.0, 0.17),
            ctrl_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.08)
            } else {
                rgba(0.22, 0.23, 0.26, 1.0)
            },
            ctrl_hover: rgba(1.0, 1.0, 1.0, 0.14),
            ctrl_border: rgba(1.0, 1.0, 1.0, 0.11),
            text_primary: rgba(1.0, 1.0, 1.0, 0.96),
            text_secondary: rgba(1.0, 1.0, 1.0, 0.72),
            text_muted: rgba(1.0, 1.0, 1.0, 0.50),
            accent,
            accent_text,
            track_bg: rgba(1.0, 1.0, 1.0, 0.18),
            success: rgba(0.42, 0.87, 0.56, 1.0),
            warning: rgba(0.99, 0.82, 0.36, 1.0),
            glass_well_bg: rgba(1.0, 1.0, 1.0, if transparent { 0.13 } else { 0.10 }),
            divider: rgba(1.0, 1.0, 1.0, 0.08),
        }
    } else {
        Palette {
            dark: false,
            transparent,
            high_contrast: false,
            backdrop_tint: if transparent {
                rgba(0.96, 0.98, 1.0, 0.60)
            } else {
                rgba(0.953, 0.957, 0.969, 1.0)
            },
            card_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.58)
            } else {
                rgba(1.0, 1.0, 1.0, 0.96)
            },
            card_border: rgba(0.0, 0.0, 0.0, 0.065),
            card_top_edge: rgba(1.0, 1.0, 1.0, 0.88),
            ctrl_bg: if transparent {
                rgba(1.0, 1.0, 1.0, 0.65)
            } else {
                rgba(0.98, 0.985, 0.99, 1.0)
            },
            ctrl_hover: rgba(1.0, 1.0, 1.0, 0.88),
            ctrl_border: rgba(0.0, 0.0, 0.0, 0.09),
            text_primary: rgba(0.08, 0.09, 0.11, 0.95),
            text_secondary: rgba(0.08, 0.09, 0.11, 0.66),
            text_muted: rgba(0.08, 0.09, 0.11, 0.45),
            accent,
            accent_text,
            track_bg: rgba(0.0, 0.0, 0.0, 0.14),
            success: rgba(0.06, 0.49, 0.06, 1.0),
            warning: rgba(0.62, 0.36, 0.0, 1.0),
            glass_well_bg: rgba(1.0, 1.0, 1.0, if transparent { 0.55 } else { 0.85 }),
            divider: rgba(0.0, 0.0, 0.0, 0.07),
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
    ToggleAutostart,
    DismissToast,
    QuitApp,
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
    flyout_hwnd: HWND,
    osd_hwnd: HWND,
    tray_icon: HICON,
    nid: NOTIFYICONDATAW,
    tray_added: bool,
    flyout_visible: bool,

    d2d_factory: Option<ID2D1Factory>,
    dwrite_factory: Option<IDWriteFactory>,
    flyout_rt: Option<ID2D1HwndRenderTarget>,
    osd_rt: Option<ID2D1HwndRenderTarget>,
    tf: TextFormats,

    selected_display: usize,
    active_tab: usize,
    scroll_y: f32,
    content_height: f32,
    max_scroll: f32,
    dpi_scale: f32,
    osd_scale: f32,

    hits: Vec<HitRegion>,
    hit_clip_active: bool,
    hit_clip_rect: D2D_RECT_F,
    hover_index: Option<usize>,
    focus_index: Option<usize>,
    tracking_mouse: bool,
    modal_dialog_open: bool,
    dragging_slider: bool,
    active_slider: Option<HitRegion>,

    toast_visible: bool,
    toast_is_warning: bool,
    toast_text: String,

    osd: Option<OsdMessage>,
    osd_visible: bool,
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
    with_app(|app| {
        if osd {
            app.osd_visible = true;
        } else {
            app.flyout_visible = true;
            app.dpi_scale = scale;
        }
    });
    if unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, pw, ph, flags) }.is_err() {
        with_app(|app| {
            if osd {
                app.osd_visible = false;
            } else {
                app.flyout_visible = false;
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
        unsafe {
            let _ = SetTimer(Some(hwnd), TIMER_OSD_HIDE, 1600, None);
        }
    } else if with_app(|app| app.flyout_visible) == Some(true) {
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
                if rt.Resize(&size).is_err() {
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
    });
}

impl AppState {
    fn show_toast(&mut self, msg: impl Into<String>, warning: bool) {
        self.toast_text = msg.into();
        self.toast_is_warning = warning;
        self.toast_visible = true;
        if !self.flyout_hwnd.0.is_null() {
            unsafe {
                let _ = SetTimer(
                    Some(self.flyout_hwnd),
                    TIMER_TOAST_HIDE,
                    if warning { 7000 } else { 4500 },
                    None,
                );
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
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

    fn create_rt(&self, hwnd: HWND) -> Option<ID2D1HwndRenderTarget> {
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
        let mut props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            ..Default::default()
        };
        let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd,
            pixelSize: sz,
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        let rt = unsafe { factory.CreateHwndRenderTarget(&props, &hprops) }.or_else(|_| {
            props.r#type = D2D1_RENDER_TARGET_TYPE_SOFTWARE;
            props.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            unsafe { factory.CreateHwndRenderTarget(&props, &hprops) }
        });
        let Ok(rt) = rt else {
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
        Some(rt)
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
        self.pal = build_palette(self.snap.theme, true);
        let flyout_glass = apply_dwm_airy_backdrop(self.flyout_hwnd, &self.pal);
        let osd_glass = apply_dwm_airy_backdrop(self.osd_hwnd, &self.pal);
        let glass = flyout_glass && osd_glass;
        if !glass && self.pal.transparent {
            self.pal = build_palette(self.snap.theme, false);
            apply_dwm_airy_backdrop(self.flyout_hwnd, &self.pal);
            apply_dwm_airy_backdrop(self.osd_hwnd, &self.pal);
        }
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
        if !self.flyout_visible {
            return;
        }
        self.flyout_visible = false;
        let hwnd = self.flyout_hwnd;
        when_free(move || unsafe {
            if GetCapture() == hwnd {
                let _ = ReleaseCapture();
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
        });
        self.focus_index = None;
        self.dragging_slider = false;
        self.active_slider = None;
        self.hover_index = None;
    }

    fn scroll_to(&mut self, pos: f32) {
        self.scroll_y = pos.clamp(0.0, self.max_scroll);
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
        let mut eff = r;
        if self.hit_clip_active {
            eff.left = eff.left.max(self.hit_clip_rect.left);
            eff.top = eff.top.max(self.hit_clip_rect.top);
            eff.right = eff.right.min(self.hit_clip_rect.right);
            eff.bottom = eff.bottom.min(self.hit_clip_rect.bottom);
        }
        let idx = self.hits.len();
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
        let t = ((x_dip - hr.rect.left) / (hr.rect.right - hr.rect.left).max(1.0)).clamp(0.0, 1.0);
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
                self.show_toast(tr("Список дисплеев обновлён", "Displays refreshed"), false);
            }
            ActionId::NextDisplays | ActionId::SelectDisplay => {
                let idx = hr.param as usize;
                if idx < self.snap.displays.len() {
                    self.selected_display = idx;
                    self.scroll_y = 0.0;
                }
                self.refresh_snapshot_and_theme();
                unsafe {
                    let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
                }
                return;
            }
            ActionId::SelectTab => {
                self.active_tab = (hr.param as usize).min(2);
                self.scroll_y = 0.0;
                self.focus_index = None;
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
                self.toast_visible = false;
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

    // --- Direct2D Airy Glass Drawing Helpers ---

    fn draw_round_fill(
        rt: &ID2D1HwndRenderTarget,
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

    fn draw_round_stroke(
        rt: &ID2D1HwndRenderTarget,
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

    fn draw_airy_card(
        rt: &ID2D1HwndRenderTarget,
        br: &ID2D1SolidColorBrush,
        r: D2D_RECT_F,
        pal: &Palette,
        rad: f32,
    ) {
        Self::draw_round_fill(rt, br, r, rad, pal.card_bg);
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
        rt: &ID2D1HwndRenderTarget,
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

    #[allow(clippy::too_many_arguments)]
    fn draw_button(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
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
        let hovered = self.hover_index == Some(idx);

        let (bg, fg, border) = if pal.high_contrast && (accent_primary || active_pill || hovered) {
            (pal.accent, pal.accent_text, pal.ctrl_border)
        } else if accent_primary {
            let mut b = pal.accent;
            if hovered {
                b.r = (b.r * 1.08).min(1.0);
                b.g = (b.g * 1.08).min(1.0);
                b.b = (b.b * 1.08).min(1.0);
            }
            (b, contrast_text_for(b), rgba(1.0, 1.0, 1.0, 0.20))
        } else if active_pill {
            (
                rgba(
                    pal.accent.r,
                    pal.accent.g,
                    pal.accent.b,
                    if pal.dark { 0.26 } else { 0.16 },
                ),
                pal.text_primary,
                rgba(
                    pal.accent.r,
                    pal.accent.g,
                    pal.accent.b,
                    if pal.dark { 0.55 } else { 0.42 },
                ),
            )
        } else {
            (
                if hovered { pal.ctrl_hover } else { pal.ctrl_bg },
                pal.text_primary,
                pal.ctrl_border,
            )
        };

        Self::draw_round_fill(rt, br, r, 6.0, bg);
        Self::draw_round_stroke(rt, br, r, 6.0, border, 1.0);
        Self::draw_text(rt, br, self.tf.center_caption.as_ref(), label, r, fg);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_toggle_row(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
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
        if self.hover_index == Some(idx) {
            Self::draw_round_fill(
                rt,
                br,
                rect_f(x - 6.0, y, x + w + 6.0, y + 30.0),
                6.0,
                pal.ctrl_hover,
            );
        }
        Self::draw_text(
            rt,
            br,
            self.tf.body.as_ref(),
            label,
            rect_f(x, y, x + w - 48.0, y + 30.0),
            pal.text_primary,
        );

        let sw = 38.0;
        let sh = 20.0;
        let tr = rect_f(x + w - sw, y + 5.0, x + w, y + 5.0 + sh);
        let cy = (tr.top + tr.bottom) * 0.5;
        if checked {
            Self::draw_round_fill(rt, br, tr, sh * 0.5, pal.accent);
            unsafe {
                br.SetColor(&pal.accent_text);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt_f(tr.right - 10.0, cy),
                        radiusX: 6.0,
                        radiusY: 6.0,
                    },
                    br,
                );
            }
        } else {
            Self::draw_round_fill(rt, br, tr, sh * 0.5, pal.ctrl_bg);
            Self::draw_round_stroke(rt, br, tr, sh * 0.5, pal.text_secondary, 1.0);
            unsafe {
                br.SetColor(&pal.text_secondary);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt_f(tr.left + 10.0, cy),
                        radiusX: 5.5,
                        radiusY: 5.5,
                    },
                    br,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_slider_row(
        &mut self,
        rt: &ID2D1HwndRenderTarget,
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
        let hovered = self.hover_index == Some(idx)
            || (self.dragging_slider && self.active_slider.is_some_and(|s| s.action == action));

        let cy = y + 30.0;
        let t = if max_v > min_v {
            ((cur_v - min_v) / (max_v - min_v)).clamp(0.0, 1.0)
        } else {
            0.0
        };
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

        let outer_r = if hovered { 9.0 } else { 8.0 };
        let inner_r = if hovered { 5.2 } else { 4.2 };
        let thumb_bg = if pal.high_contrast {
            pal.ctrl_bg
        } else if pal.dark {
            rgba(0.24, 0.26, 0.30, 1.0)
        } else {
            rgba(1.0, 1.0, 1.0, 0.98)
        };
        unsafe {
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
        }
        let Some(rt) = self.flyout_rt.clone() else {
            return;
        };
        let Ok(br) = (unsafe { rt.CreateSolidColorBrush(&rgba(1.0, 1.0, 1.0, 1.0), None) }) else {
            return;
        };

        let focused = self.focus_index.and_then(|i| self.hits.get(i).copied());
        self.hits.clear();
        let pal = if unsafe { rt.GetPixelFormat() }.alphaMode == D2D1_ALPHA_MODE_IGNORE {
            build_palette(self.snap.theme, false)
        } else {
            self.pal
        };
        let snap = self.snap.clone();
        let rt_h = unsafe { rt.GetSize() }.height;

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&pal.backdrop_tint));
        }

        let pad = 14.0;
        let w = FLYOUT_W - pad * 2.0;

        // --- 1. Fixed Airy Header ---
        let mut y = 12.0;
        let well = rect_f(pad, y, pad + 32.0, y + 32.0);
        Self::draw_round_fill(&rt, &br, well, 8.0, pal.glass_well_bg);
        Self::draw_round_stroke(&rt, &br, well, 8.0, pal.card_top_edge, 1.0);
        unsafe {
            br.SetColor(&pal.accent);
            rt.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(pad + 16.0, y + 16.0),
                    radiusX: 8.5,
                    radiusY: 8.5,
                },
                &br,
                2.0,
                None,
            );
            rt.FillEllipse(
                &D2D1_ELLIPSE {
                    point: pt_f(pad + 16.0, y + 16.0),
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
            rect_f(pad + 42.0, y - 1.0, pad + 160.0, y + 20.0),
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
            rect_f(pad + 42.0, y + 18.0, pad + 240.0, y + 34.0),
            pal.text_secondary,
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

        // --- 2. Monitor Selector Pills (paginated when > 3) ---
        if !snap.displays.is_empty() {
            let gap = 6.0;
            let total = snap.displays.len();
            let pages = total > 3;
            let first = (self.selected_display / 3) * 3;
            let shown = (total - first).min(3);
            let chip_w =
                (w - if pages { 42.0 } else { 0.0 } - gap * (shown - 1) as f32) / shown as f32;
            for i in 0..shown {
                let idx = first + i;
                let d = &snap.displays[idx];
                let cr = rect_f(
                    pad + i as f32 * (chip_w + gap),
                    y,
                    pad + i as f32 * (chip_w + gap) + chip_w,
                    y + 28.0,
                );
                let label = if d.physical.is_primary {
                    format!("★ {}", d.physical.friendly_name)
                } else {
                    d.physical.friendly_name.clone()
                };
                self.draw_button(
                    &rt,
                    &br,
                    &pal,
                    cr,
                    &label,
                    false,
                    self.selected_display == idx,
                    ActionId::SelectDisplay,
                    idx as i32,
                );
            }
            if pages {
                let next_page = if first + 3 < total { first + 3 } else { 0 };
                self.draw_button(
                    &rt,
                    &br,
                    &pal,
                    rect_f(pad + w - 36.0, y, pad + w, y + 28.0),
                    "…",
                    false,
                    false,
                    ActionId::NextDisplays,
                    next_page as i32,
                );
            }
            y += 36.0;
        }

        // --- 3. Segmented Airy Glass 3-Tab Bar ---
        let tab_track = rect_f(pad, y, pad + w, y + 32.0);
        Self::draw_round_fill(&rt, &br, tab_track, 8.0, pal.card_bg);
        Self::draw_round_stroke(&rt, &br, tab_track, 8.0, pal.card_border, 1.0);
        let tabs = [
            tr("Дисплей", "Display"),
            tr("Цвет и LUT", "Color & LUT"),
            tr("Живые обои", "Wallpapers"),
        ];
        let tw = (w - 6.0) / 3.0;
        for (i, label) in tabs.iter().enumerate() {
            let tr_rect = rect_f(
                pad + 3.0 + i as f32 * tw,
                y + 3.0,
                pad + 3.0 + (i + 1) as f32 * tw,
                y + 29.0,
            );
            self.draw_button(
                &rt,
                &br,
                &pal,
                tr_rect,
                label,
                false,
                self.active_tab == i,
                ActionId::SelectTab,
                i as i32,
            );
        }
        y += 40.0;

        // --- 4. Scrollable Content Area ---
        let footer_h = 46.0;
        let toast_h = if self.toast_visible { 36.0 } else { 0.0 };
        let content_top = y;
        let content_bottom = (rt_h - footer_h - toast_h - 6.0).max(content_top + 20.0);
        let clip_r = rect_f(0.0, content_top, FLYOUT_W, content_bottom);

        unsafe {
            rt.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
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
                    Self::draw_airy_card(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 104.0),
                        &pal,
                        10.0,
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
                    Self::draw_airy_card(&rt, &br, rect_f(pad, cy, pad + w, cy + 68.0), &pal, 10.0);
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
                    Self::draw_airy_card(&rt, &br, rect_f(pad, cy, pad + w, cy + c3_h), &pal, 10.0);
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
                        Self::draw_airy_card(
                            &rt,
                            &br,
                            rect_f(pad, cy, pad + w, cy + 190.0),
                            &pal,
                            10.0,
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
                    Self::draw_airy_card(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 236.0),
                        &pal,
                        10.0,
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
                        Self::draw_airy_card(
                            &rt,
                            &br,
                            rect_f(pad, cy, pad + w, cy + 190.0),
                            &pal,
                            10.0,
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

                    Self::draw_airy_card(&rt, &br, rect_f(pad, cy, pad + w, cy + 52.0), &pal, 10.0);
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
                    Self::draw_airy_card(&rt, &br, rect_f(pad, cy, pad + w, cy + 94.0), &pal, 10.0);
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
                    Self::draw_airy_card(&rt, &br, rect_f(pad, cy, pad + w, cy + c2_h), &pal, 10.0);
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

                    Self::draw_airy_card(
                        &rt,
                        &br,
                        rect_f(pad, cy, pad + w, cy + 124.0),
                        &pal,
                        10.0,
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
            Self::draw_airy_card(&rt, &br, card, &pal, 10.0);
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
        if self.scroll_y > self.max_scroll {
            self.scroll_y = self.max_scroll;
            unsafe {
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
            }
        }

        self.hit_clip_active = false;
        unsafe {
            rt.PopAxisAlignedClip();
        }

        // --- 5. Inline Airy Glass InfoBar Toast ---
        if self.toast_visible {
            let tr_rect = rect_f(pad, content_bottom + 4.0, pad + w, content_bottom + 34.0);
            Self::draw_airy_card(&rt, &br, tr_rect, &pal, 8.0);
            let dot = if self.toast_is_warning {
                pal.warning
            } else {
                pal.success
            };
            unsafe {
                br.SetColor(&dot);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt_f(tr_rect.left + 14.0, (tr_rect.top + tr_rect.bottom) * 0.5),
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

        if let Err(err) = unsafe { rt.EndDraw(None, None) }
            && err.code().0 == D2DERR_RECREATE_TARGET_CODE
        {
            self.flyout_rt = None;
            unsafe {
                let _ = InvalidateRect(Some(self.flyout_hwnd), None, false);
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
        let pal = if unsafe { rt.GetPixelFormat() }.alphaMode == D2D1_ALPHA_MODE_IGNORE {
            build_palette(self.snap.theme, false)
        } else {
            self.pal
        };

        unsafe {
            rt.BeginDraw();
            rt.SetTransform(&Matrix3x2::identity());
            rt.Clear(Some(&pal.backdrop_tint));
        }

        Self::draw_airy_card(
            &rt,
            &br,
            rect_f(1.0, 1.0, OSD_W - 1.0, OSD_H - 1.0),
            &pal,
            10.0,
        );

        if let Some(osd) = &self.osd {
            let dot = match osd.accent_kind {
                OsdKind::Preset => pal.success,
                OsdKind::Warning => pal.warning,
                _ => pal.accent,
            };
            unsafe {
                br.SetColor(&dot);
                rt.FillEllipse(
                    &D2D1_ELLIPSE {
                        point: pt_f(18.0, 20.0),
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
                rect_f(30.0, 9.0, OSD_W - 76.0, 30.0),
                pal.text_primary,
            );
            Self::draw_text(
                &rt,
                &br,
                self.tf.right_body.as_ref(),
                &osd.value_text,
                rect_f(OSD_W - 76.0, 9.0, OSD_W - 14.0, 30.0),
                pal.text_primary,
            );
            if let Some(prog) = osd.progress {
                let px = 14.0;
                let pw = OSD_W - 28.0;
                let py = 39.0;
                Self::draw_round_fill(
                    &rt,
                    &br,
                    rect_f(px, py, px + pw, py + 5.0),
                    2.5,
                    pal.track_bg,
                );
                let fill = prog.clamp(0.0, 1.0) * pw;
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

        if let Err(err) = unsafe { rt.EndDraw(None, None) }
            && err.code().0 == D2DERR_RECREATE_TARGET_CODE
        {
            self.osd_rt = None;
            unsafe {
                let _ = InvalidateRect(Some(self.osd_hwnd), None, false);
            }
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
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_OSD_HIDE);
            }
            when_free(move || {
                with_app(|app| app.osd_visible = false);
                unsafe {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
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
        WM_ERASEBKGND => LRESULT(1),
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
                let mx = raw_x as f32 / app.dpi_scale;
                let my = raw_y as f32 / app.dpi_scale;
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
                if found != app.hover_index {
                    app.hover_index = found;
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            with_app(|app| {
                app.tracking_mouse = false;
                if app.hover_index.is_some() {
                    app.hover_index = None;
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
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
                let mx = raw_x as f32 / app.dpi_scale;
                let my = raw_y as f32 / app.dpi_scale;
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
                unsafe {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            });
            LRESULT(0)
        }
        WM_CANCELMODE | WM_LBUTTONUP => {
            with_app(|app| {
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
                let next = app.scroll_y - delta * (32.0 / WHEEL_DELTA as f32);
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
                            hit.rect.left + t * (hit.rect.right - hit.rect.left),
                        );
                        return;
                    }
                }
                if vk == VK_ESCAPE.0 {
                    if app.toast_visible {
                        app.toast_visible = false;
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    } else {
                        app.hide_flyout();
                    }
                } else if vk == VK_F5.0 {
                    app.engine.refresh_displays();
                    app.engine.apply_all_saved();
                    app.refresh_snapshot_and_theme();
                    unsafe {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                } else if vk == b'1' as u16 || vk == b'2' as u16 || vk == b'3' as u16 {
                    app.focus_index = None;
                    app.active_tab = (vk - b'1' as u16) as usize;
                    app.scroll_y = 0.0;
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
                    if app.flyout_visible {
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
                        if app.flyout_visible {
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
                TIMER_TOAST_HIDE => {
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_TOAST_HIDE);
                    }
                    app.toast_visible = false;
                    if app.flyout_visible {
                        unsafe {
                            let _ = InvalidateRect(Some(hwnd), None, false);
                        }
                    }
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
        WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => {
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
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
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

    let state = AppState {
        engine,
        snap,
        pal,
        flyout_hwnd,
        osd_hwnd,
        tray_icon,
        nid,
        tray_added,
        flyout_visible: false,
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
        content_height: 0.0,
        max_scroll: 0.0,
        dpi_scale: 1.0,
        osd_scale: 1.0,
        hits: Vec::new(),
        hit_clip_active: false,
        hit_clip_rect: D2D_RECT_F::default(),
        hover_index: None,
        focus_index: None,
        tracking_mouse: false,
        modal_dialog_open: false,
        dragging_slider: false,
        active_slider: None,
        toast_visible: false,
        toast_is_warning: false,
        toast_text: String::new(),
        osd: None,
        osd_visible: false,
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
        unsafe {
            let _ = SetTimer(Some(flyout_hwnd), TIMER_AUTOPAUSE, 1200, None);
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
    loop {
        let res = unsafe { GetMessageW(&mut msg, None, 0, 0) }.0;
        if res == 0 {
            break;
        }
        if res < 0 {
            loop_err = true;
            break;
        }
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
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
