// Native Windows 11 Fluent 2 & Airy Glass System Tray UI + Floating Acrylic OSD HUD
//
// Zero external dependencies: Direct2D + DirectWrite + DWM (Acrylic / Rounded Corners / Dark Mode)
// + Shell_NotifyIconW + WTS Session Lock + Global Hotkeys.
// Strictly implements `/Users/whyso/.config/design-system/windows-fluent2.md`.

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <windowsx.h>
#include <dwmapi.h>
#include <d2d1.h>
#include <dwrite.h>
#include <shellapi.h>
#include <commdlg.h>
#include <wtsapi32.h>
#include <shellscalingapi.h>
#include <cwchar>
#include <objbase.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "win_native.h"

#ifndef DWMWA_USE_IMMERSIVE_DARK_MODE
#define DWMWA_USE_IMMERSIVE_DARK_MODE 20
#endif
#ifndef DWMWA_WINDOW_CORNER_PREFERENCE
#define DWMWA_WINDOW_CORNER_PREFERENCE 33
#endif
#ifndef DWMWA_SYSTEMBACKDROP_TYPE
#define DWMWA_SYSTEMBACKDROP_TYPE 38
#endif
#ifndef DWMWCP_ROUND
#define DWMWCP_ROUND 2
#endif
#ifndef DWMSBT_NONE
#define DWMSBT_NONE 1
#define DWMSBT_MAINWINDOW 2
#define DWMSBT_TRANSIENTWINDOW 3
#define DWMSBT_TABBEDWINDOW 4
#endif
#ifndef LUMAWIN_VERSION
#define LUMAWIN_VERSION "0.1.0"
#endif

namespace {

constexpr UINT WM_TRAYICON = WM_APP + 1;
constexpr UINT_PTR TIMER_DISPLAY = 4;
constexpr UINT_PTR TIMER_SETTINGS = 5;
constexpr UINT_PTR TIMER_AUTOPAUSE = 1;
constexpr UINT_PTR TIMER_OSD_HIDE = 2;
constexpr UINT_PTR TIMER_TOAST_HIDE = 3;

constexpr int HK_BRIGHT_UP = 101;
constexpr int HK_BRIGHT_DN = 102;
constexpr int HK_PRESET_DAY = 103;
constexpr int HK_PRESET_EVE = 104;
constexpr int HK_PRESET_GAME = 105;
constexpr int HK_TOGGLE_UI = 106;

constexpr UINT MENU_SHOW = 2001;
constexpr UINT MENU_DAY = 2002;
constexpr UINT MENU_EVENING = 2003;
constexpr UINT MENU_GAMING = 2004;
constexpr UINT MENU_THEME_SYS = 2005;
constexpr UINT MENU_THEME_LIGHT = 2006;
constexpr UINT MENU_THEME_DARK = 2007;
constexpr UINT MENU_AUTOSTART = 2008;
constexpr UINT MENU_QUIT = 2009;

constexpr float FLYOUT_W = 396.0f;
constexpr float FLYOUT_H = 592.0f;
constexpr float OSD_W = 264.0f;
constexpr float OSD_H = 56.0f;

template <typename T>
void safe_release(T*& p) {
    if (p) {
        p->Release();
        p = nullptr;
    }
}

std::wstring utf8_to_wide(const char* s) {
    if (!s || !*s) return L"";
    int n = MultiByteToWideChar(CP_UTF8, 0, s, -1, nullptr, 0);
    if (n <= 1) return L"";
    std::wstring out(static_cast<size_t>(n - 1), L'\0');
    MultiByteToWideChar(CP_UTF8, 0, s, -1, out.data(), n);
    return out;
}

std::string wide_to_utf8(const wchar_t* ws) {
    if (!ws || !*ws) return "";
    int n = WideCharToMultiByte(CP_UTF8, 0, ws, -1, nullptr, 0, nullptr, nullptr);
    if (n <= 1) return "";
    std::string out(static_cast<size_t>(n - 1), '\0');
    WideCharToMultiByte(CP_UTF8, 0, ws, -1, out.data(), n, nullptr, nullptr);
    return out;
}

bool read_reg_dword(HKEY root, const wchar_t* subkey, const wchar_t* name, DWORD& out) {
    HKEY key = nullptr;
    if (RegOpenKeyExW(root, subkey, 0, KEY_QUERY_VALUE, &key) != ERROR_SUCCESS) return false;
    DWORD type = 0, sz = sizeof(DWORD), val = 0;
    LONG rc = RegQueryValueExW(key, name, nullptr, &type, reinterpret_cast<LPBYTE>(&val), &sz);
    RegCloseKey(key);
    if (rc == ERROR_SUCCESS && type == REG_DWORD) {
        out = val;
        return true;
    }
    return false;
}

bool is_apps_light_theme() {
    DWORD v = 1;
    if (read_reg_dword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", L"AppsUseLightTheme", v)) {
        return v != 0;
    }
    return true;
}

bool is_system_taskbar_light() {
    DWORD v = 0;
    if (read_reg_dword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", L"SystemUsesLightTheme", v)) {
        return v != 0;
    }
    return false;
}

bool is_transparency_enabled() {
    DWORD v = 1;
    if (read_reg_dword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", L"EnableTransparency", v)) {
        return v != 0;
    }
    return true;
}

bool is_high_contrast() {
    HIGHCONTRASTW hc{};
    hc.cbSize = sizeof(hc);
    if (SystemParametersInfoW(SPI_GETHIGHCONTRAST, sizeof(hc), &hc, 0)) {
        return (hc.dwFlags & HCF_HIGHCONTRASTON) != 0;
    }
    return false;
}

D2D1_COLOR_F get_system_accent(bool dark) {
    DWORD abgr = 0;
    if (read_reg_dword(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\DWM", L"AccentColor", abgr)) {
        float r = static_cast<float>(abgr & 0xFFu) / 255.0f;
        float g = static_cast<float>((abgr >> 8) & 0xFFu) / 255.0f;
        float b = static_cast<float>((abgr >> 16) & 0xFFu) / 255.0f;
        if (dark) {
            // Gently lift dark-mode accent luminance for WCAG AA legibility
            r = std::min(1.0f, r * 0.72f + 0.28f);
            g = std::min(1.0f, g * 0.72f + 0.28f);
            b = std::min(1.0f, b * 0.72f + 0.28f);
        }
        return D2D1::ColorF(r, g, b, 1.0f);
    }
    return dark ? D2D1::ColorF(0.376f, 0.804f, 1.0f, 1.0f)   // #60CDFF
                : D2D1::ColorF(0.0f, 0.471f, 0.831f, 1.0f);  // #0078D4
}

D2D1_COLOR_F contrast_text_for(const D2D1_COLOR_F& bg) {
    float lum = 0.2126f * bg.r + 0.7152f * bg.g + 0.0722f * bg.b;
    return lum > 0.56f ? D2D1::ColorF(0.08f, 0.09f, 0.11f, 1.0f) : D2D1::ColorF(1.0f, 1.0f, 1.0f, 1.0f);
}

struct Palette {
    bool dark = false;
    bool transparent = true;
    bool high_contrast = false;
    D2D1_COLOR_F backdrop_tint{};
    D2D1_COLOR_F card_bg{};
    D2D1_COLOR_F card_border{};
    D2D1_COLOR_F card_top_edge{};
    D2D1_COLOR_F ctrl_bg{};
    D2D1_COLOR_F ctrl_hover{};
    D2D1_COLOR_F ctrl_border{};
    D2D1_COLOR_F text_primary{};
    D2D1_COLOR_F text_secondary{};
    D2D1_COLOR_F text_muted{};
    D2D1_COLOR_F accent{};
    D2D1_COLOR_F accent_text{};
    D2D1_COLOR_F track_bg{};
    D2D1_COLOR_F success{};
    D2D1_COLOR_F warning{};
    D2D1_COLOR_F danger{};
    D2D1_COLOR_F glass_well_bg{};
    D2D1_COLOR_F divider{};
};

Palette build_palette(uint8_t theme_mode, bool allow_glass = true) {
    Palette p{};
    p.high_contrast = is_high_contrast();
    p.transparent = allow_glass && !p.high_contrast && is_transparency_enabled();
    if (theme_mode == 1) {
        p.dark = false;
    } else if (theme_mode == 2) {
        p.dark = true;
    } else {
        p.dark = !is_apps_light_theme();
    }

    p.accent = get_system_accent(p.dark);
    p.accent_text = contrast_text_for(p.accent);
    p.success = p.dark ? D2D1::ColorF(0.42f, 0.87f, 0.56f, 1.0f) : D2D1::ColorF(0.06f, 0.49f, 0.06f, 1.0f);
    p.warning = p.dark ? D2D1::ColorF(0.99f, 0.82f, 0.36f, 1.0f) : D2D1::ColorF(0.62f, 0.36f, 0.0f, 1.0f);
    p.danger  = p.dark ? D2D1::ColorF(1.0f, 0.52f, 0.54f, 1.0f)  : D2D1::ColorF(0.77f, 0.17f, 0.11f, 1.0f);

    if (p.high_contrast) {
        COLORREF win_bg = GetSysColor(COLOR_WINDOW);
        COLORREF win_fg = GetSysColor(COLOR_WINDOWTEXT);
        COLORREF hi_bg  = GetSysColor(COLOR_HIGHLIGHT);
        COLORREF hi_fg  = GetSysColor(COLOR_HIGHLIGHTTEXT);
        p.backdrop_tint = D2D1::ColorF(GetRValue(win_bg) / 255.0f, GetGValue(win_bg) / 255.0f, GetBValue(win_bg) / 255.0f, 1.0f);
        p.card_bg       = p.backdrop_tint;
        p.card_border   = D2D1::ColorF(GetRValue(win_fg) / 255.0f, GetGValue(win_fg) / 255.0f, GetBValue(win_fg) / 255.0f, 1.0f);
        p.card_top_edge = p.card_border;
        p.ctrl_bg       = p.backdrop_tint;
        p.ctrl_hover    = D2D1::ColorF(GetRValue(hi_bg) / 255.0f, GetGValue(hi_bg) / 255.0f, GetBValue(hi_bg) / 255.0f, 0.35f);
        p.ctrl_border   = p.card_border;
        p.text_primary  = p.card_border;
        p.text_secondary= p.card_border;
        p.text_muted    = p.card_border;
        p.accent        = D2D1::ColorF(GetRValue(hi_bg) / 255.0f, GetGValue(hi_bg) / 255.0f, GetBValue(hi_bg) / 255.0f, 1.0f);
        p.accent_text   = D2D1::ColorF(GetRValue(hi_fg) / 255.0f, GetGValue(hi_fg) / 255.0f, GetBValue(hi_fg) / 255.0f, 1.0f);
        p.track_bg      = D2D1::ColorF(p.card_border.r, p.card_border.g, p.card_border.b, 0.35f);
        p.glass_well_bg = p.backdrop_tint;
        p.divider       = p.card_border;
        p.dark = GetRValue(win_bg) + GetGValue(win_bg) + GetBValue(win_bg) < 384;
        p.success = p.warning = p.danger = p.card_border;
        p.ctrl_hover = p.ctrl_bg;
        return p;
    }

    if (p.dark) {
        // Airy Glass Dark Mode: luminous frosted surfaces + crisp top-edge specular light
        p.backdrop_tint = p.transparent ? D2D1::ColorF(0.08f, 0.10f, 0.14f, 0.56f)
                                        : D2D1::ColorF(0.125f, 0.133f, 0.153f, 1.0f);
        p.card_bg       = p.transparent ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.075f)
                                        : D2D1::ColorF(0.173f, 0.180f, 0.204f, 1.0f);
        p.card_border   = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.085f);
        p.card_top_edge = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.17f);
        p.ctrl_bg       = p.transparent ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.08f)
                                        : D2D1::ColorF(0.22f, 0.23f, 0.26f, 1.0f);
        p.ctrl_hover    = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.14f);
        p.ctrl_border   = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.11f);
        p.text_primary  = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f);
        p.text_secondary= D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.72f);
        p.text_muted    = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.50f);
        p.track_bg      = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.18f);
        p.glass_well_bg = D2D1::ColorF(1.0f, 1.0f, 1.0f, p.transparent ? 0.13f : 0.10f);
        p.divider       = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.08f);
    } else {
        // Airy Glass Light Mode: bright luminous glass with delicate white top rim
        p.backdrop_tint = p.transparent ? D2D1::ColorF(0.96f, 0.98f, 1.0f, 0.60f)
                                        : D2D1::ColorF(0.953f, 0.957f, 0.969f, 1.0f);
        p.card_bg       = p.transparent ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.58f)
                                        : D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.96f);
        p.card_border   = D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.065f);
        p.card_top_edge = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.88f);
        p.ctrl_bg       = p.transparent ? D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.65f)
                                        : D2D1::ColorF(0.98f, 0.985f, 0.99f, 1.0f);
        p.ctrl_hover    = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.88f);
        p.ctrl_border   = D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.09f);
        p.text_primary  = D2D1::ColorF(0.08f, 0.09f, 0.11f, 0.95f);
        p.text_secondary= D2D1::ColorF(0.08f, 0.09f, 0.11f, 0.66f);
        p.text_muted    = D2D1::ColorF(0.08f, 0.09f, 0.11f, 0.45f);
        p.track_bg      = D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.14f);
        p.glass_well_bg = D2D1::ColorF(1.0f, 1.0f, 1.0f, p.transparent ? 0.55f : 0.85f);
        p.divider       = D2D1::ColorF(0.0f, 0.0f, 0.0f, 0.07f);
    }
    return p;
}

bool apply_dwm_airy_backdrop(HWND hwnd, const Palette& pal) {
    if (!hwnd) return false;
    DWORD corner = DWMWCP_ROUND;
    DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &corner, sizeof(corner));

    BOOL dark_mode = pal.dark ? TRUE : FALSE;
    DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_mode, sizeof(dark_mode));

    DWORD backdrop = pal.transparent ? DWMSBT_TRANSIENTWINDOW : DWMSBT_NONE;
    HRESULT res = DwmSetWindowAttribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, &backdrop, sizeof(backdrop));
    MARGINS m = pal.transparent && SUCCEEDED(res) ? MARGINS{-1,-1,-1,-1} : MARGINS{};
    return SUCCEEDED(DwmExtendFrameIntoClientArea(hwnd, &m)) && SUCCEEDED(res);
}

// Dynamically build a crisp monochrome Airy Sun-Ring tray HICON matching SystemUsesLightTheme
HICON create_tray_icon(bool taskbar_is_light) {
    const int sz = GetSystemMetrics(SM_CXSMICON) > 0 ? GetSystemMetrics(SM_CXSMICON) : 16;
    BITMAPV5HEADER bi{};
    bi.bV5Size = sizeof(bi);
    bi.bV5Width = sz;
    bi.bV5Height = -sz; // top-down
    bi.bV5Planes = 1;
    bi.bV5BitCount = 32;
    bi.bV5Compression = BI_BITFIELDS;
    bi.bV5RedMask   = 0x00FF0000;
    bi.bV5GreenMask = 0x0000FF00;
    bi.bV5BlueMask  = 0x000000FF;
    bi.bV5AlphaMask = 0xFF000000;

    void* bits = nullptr;
    HDC hdc = GetDC(nullptr);
    HBITMAP color_bmp = CreateDIBSection(hdc, reinterpret_cast<BITMAPINFO*>(&bi), DIB_RGB_COLORS, &bits, nullptr, 0);
    ReleaseDC(nullptr, hdc);
    if (!color_bmp || !bits) {
        if (color_bmp) DeleteObject(color_bmp);
        return CopyIcon(LoadIconW(nullptr, IDI_APPLICATION));
    }

    auto* px = static_cast<uint32_t*>(bits);
    const bool hc = is_high_contrast();
    const COLORREF text = GetSysColor(COLOR_WINDOWTEXT);
    const uint8_t cr = hc ? GetRValue(text) : taskbar_is_light ? 28 : 250;
    const uint8_t cg = hc ? GetGValue(text) : taskbar_is_light ? 32 : 252;
    const uint8_t cb = hc ? GetBValue(text) : taskbar_is_light ? 40 : 255;

    for (int y = 0; y < sz; ++y) {
        for (int x = 0; x < sz; ++x) {
            float u = ((x + 0.5f) / sz) * 2.0f - 1.0f;
            float v = ((y + 0.5f) / sz) * 2.0f - 1.0f;
            float dist = std::hypot(u, v);
            float step = 2.0f / sz;

            // Outer crystalline ring (r = 0.72, half-width = 0.13)
            float d_ring = std::abs(dist - 0.72f) - 0.13f;
            float a_ring = 1.0f - std::clamp((d_ring + step * 0.6f) / (step * 1.2f), 0.0f, 1.0f);
            // Inner luminous core (r = 0.34)
            float d_core = dist - 0.34f;
            float a_core = 1.0f - std::clamp((d_core + step * 0.6f) / (step * 1.2f), 0.0f, 1.0f);

            float a = std::clamp(std::max(a_ring * 0.88f, a_core), 0.0f, 1.0f);
            uint8_t aa = static_cast<uint8_t>(std::round(a * 255.0f));
            // Premultiplied BGRA
            uint8_t pr = static_cast<uint8_t>((cr * aa + 127) / 255);
            uint8_t pg = static_cast<uint8_t>((cg * aa + 127) / 255);
            uint8_t pb = static_cast<uint8_t>((cb * aa + 127) / 255);
            px[y * sz + x] = (static_cast<uint32_t>(aa) << 24) |
                             (static_cast<uint32_t>(pr) << 16) |
                             (static_cast<uint32_t>(pg) << 8) |
                             static_cast<uint32_t>(pb);
        }
    }

    HBITMAP mask_bmp = CreateBitmap(sz, sz, 1, 1, nullptr);
    ICONINFO ii{};
    ii.fIcon = TRUE;
    ii.hbmMask = mask_bmp;
    ii.hbmColor = color_bmp;
    HICON hicon = CreateIconIndirect(&ii);
    DeleteObject(color_bmp);
    DeleteObject(mask_bmp);
    return hicon ? hicon : CopyIcon(LoadIconW(nullptr, IDI_APPLICATION));
}

enum class ControlKind {
    Button,
    Toggle,
    Slider,
};

enum class ActionId {
    None,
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
};

struct HitRegion {
    D2D1_RECT_F rect{};
    ControlKind kind = ControlKind::Button;
    ActionId action = ActionId::None;
    int param = 0;
    float min_v = 0.0f;
    float max_v = 1.0f;
    float cur_v = 0.0f;
    D2D1_RECT_F full{};
    bool scrollable = false;
};

struct AppState {
    HINSTANCE hinst = nullptr;
    HWND flyout_hwnd = nullptr;
    HWND osd_hwnd = nullptr;
    HICON tray_icon = nullptr;
    NOTIFYICONDATAW nid{};
    bool tray_added = false;
    bool flyout_visible = false;

    ID2D1Factory* d2d_factory = nullptr;
    IDWriteFactory* dwrite_factory = nullptr;
    ID2D1HwndRenderTarget* flyout_rt = nullptr;
    ID2D1HwndRenderTarget* osd_rt = nullptr;

    IDWriteTextFormat* tf_title = nullptr;
    IDWriteTextFormat* tf_strong = nullptr;
    IDWriteTextFormat* tf_body = nullptr;
    IDWriteTextFormat* tf_caption = nullptr;
    IDWriteTextFormat* tf_caption_bold = nullptr;
    IDWriteTextFormat* tf_center_body = nullptr;
    IDWriteTextFormat* tf_center_caption = nullptr;
    IDWriteTextFormat* tf_right_body = nullptr;
    IDWriteTextFormat* tf_icon = nullptr;

    LumaUiSnapshotC snap{};
    Palette pal{};
    int selected_display = 0;
    int active_tab = 0; // 0=Display, 1=Color&Tools, 2=Wallpapers
    float scroll_y = 0.0f;
    float content_height = 0.0f;
    float dpi_scale = 1.0f;

    std::vector<HitRegion> hits;
    bool hit_clip_active = false;
    D2D1_RECT_F hit_clip_rect{};
    int hover_index = -1;
    int focus_index = -1;
    float max_scroll = 0;
    UINT taskbar_created = 0;
    bool tracking_mouse = false;
    bool modal_dialog_open = false;
    bool dragging_slider = false;
    HitRegion active_slider{};

    // Inline Airy Glass InfoBar Toast
    bool toast_visible = false;
    bool toast_is_warning = false;
    std::wstring toast_text;

    // Floating Acrylic OSD HUD
    LumaOsdC osd{};
    bool osd_visible = false;
};

AppState g_app{};

const wchar_t* trw(const wchar_t* ru, const wchar_t* en) {
    return g_app.snap.is_russian ? ru : en;
}

void show_toast(const std::wstring& msg, bool warning = false) {
    g_app.toast_text = msg;
    g_app.toast_is_warning = warning;
    g_app.toast_visible = true;
    if (g_app.flyout_hwnd) {
        SetTimer(g_app.flyout_hwnd, TIMER_TOAST_HIDE, warning ? 7000 : 4500, nullptr);
        InvalidateRect(g_app.flyout_hwnd, nullptr, FALSE);
    }
}

void ensure_d2d_factories() {
    if (!g_app.d2d_factory) {
        D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, &g_app.d2d_factory);
    }
    if (!g_app.dwrite_factory) {
        DWriteCreateFactory(
            DWRITE_FACTORY_TYPE_SHARED,
            __uuidof(IDWriteFactory),
            reinterpret_cast<IUnknown**>(&g_app.dwrite_factory)
        );
    }
    if (g_app.dwrite_factory && !g_app.tf_body) {
        auto make_fmt = [](const wchar_t* family, DWRITE_FONT_WEIGHT weight, float size, DWRITE_TEXT_ALIGNMENT align, IDWriteTextFormat** out) {
            if (*out) return;
            if (SUCCEEDED(g_app.dwrite_factory->CreateTextFormat(
                    family, nullptr, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, L"", out))) {
                (*out)->SetTextAlignment(align);
                (*out)->SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                (*out)->SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                DWRITE_TRIMMING trim{DWRITE_TRIMMING_GRANULARITY_CHARACTER, 0, 0};
                IDWriteInlineObject* ellipsis = nullptr;
                if (SUCCEEDED(g_app.dwrite_factory->CreateEllipsisTrimmingSign(*out, &ellipsis))) {
                    (*out)->SetTrimming(&trim, ellipsis);
                    ellipsis->Release();
                }
            }
        };
        const wchar_t* font = L"Segoe UI Variable";
        make_fmt(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 17.0f, DWRITE_TEXT_ALIGNMENT_LEADING, &g_app.tf_title);
        make_fmt(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 14.0f, DWRITE_TEXT_ALIGNMENT_LEADING, &g_app.tf_strong);
        make_fmt(font, DWRITE_FONT_WEIGHT_REGULAR,   14.0f, DWRITE_TEXT_ALIGNMENT_LEADING, &g_app.tf_body);
        make_fmt(font, DWRITE_FONT_WEIGHT_REGULAR,   12.0f, DWRITE_TEXT_ALIGNMENT_LEADING, &g_app.tf_caption);
        make_fmt(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.0f, DWRITE_TEXT_ALIGNMENT_LEADING, &g_app.tf_caption_bold);
        make_fmt(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0f, DWRITE_TEXT_ALIGNMENT_CENTER,  &g_app.tf_center_body);
        make_fmt(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.0f, DWRITE_TEXT_ALIGNMENT_CENTER,  &g_app.tf_center_caption);
        make_fmt(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 13.0f, DWRITE_TEXT_ALIGNMENT_TRAILING,&g_app.tf_right_body);
        make_fmt(L"Segoe Fluent Icons", DWRITE_FONT_WEIGHT_REGULAR, 14.0f, DWRITE_TEXT_ALIGNMENT_CENTER, &g_app.tf_icon);
    }
}

void ensure_rt(HWND hwnd, ID2D1HwndRenderTarget*& rt) {
    if (rt || !hwnd || !g_app.d2d_factory) return;
    RECT rc{};
    GetClientRect(hwnd, &rc);
    D2D1_SIZE_U sz = D2D1::SizeU(
        static_cast<UINT32>(std::max<LONG>(1, rc.right - rc.left)),
        static_cast<UINT32>(std::max<LONG>(1, rc.bottom - rc.top))
    );
    D2D1_RENDER_TARGET_PROPERTIES props = D2D1::RenderTargetProperties(
        D2D1_RENDER_TARGET_TYPE_DEFAULT,
        D2D1::PixelFormat(DXGI_FORMAT_B8G8R8A8_UNORM, D2D1_ALPHA_MODE_PREMULTIPLIED)
    );
    D2D1_HWND_RENDER_TARGET_PROPERTIES hprops = D2D1::HwndRenderTargetProperties(hwnd, sz);
    if (FAILED(g_app.d2d_factory->CreateHwndRenderTarget(props, hprops, &rt))) {
        // A software HWND target may only accept opaque BGRA.
        props.type = D2D1_RENDER_TARGET_TYPE_SOFTWARE;
        props.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
        if (FAILED(g_app.d2d_factory->CreateHwndRenderTarget(props, hprops, &rt))) {
            OutputDebugStringW(L"LumaWin: Direct2D render target creation failed");
            return;
        }
    }
    if (rt) {
        UINT dpi = GetDpiForWindow(hwnd);
        if (dpi == 0) dpi = 96;
        float render_dpi = hwnd == g_app.flyout_hwnd ? g_app.dpi_scale * 96.0f : static_cast<float>(dpi);
        rt->SetDpi(render_dpi, render_dpi);
        rt->SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    }
}

void refresh_snapshot_and_theme() {
    lumawin_rust_get_snapshot(&g_app.snap);
    char error[256]{};
    lumawin_rust_take_error(error, sizeof(error));
    if (*error) show_toast(utf8_to_wide(error), true);
    if (g_app.snap.display_count == 0) {
        g_app.selected_display = 0;
    } else if (g_app.selected_display >= static_cast<int>(g_app.snap.display_count)) {
        g_app.selected_display = 0;
    }
    g_app.pal = build_palette(g_app.snap.theme_mode);
    bool glass = apply_dwm_airy_backdrop(g_app.flyout_hwnd, g_app.pal);
    glass = apply_dwm_airy_backdrop(g_app.osd_hwnd, g_app.pal) && glass;
    if (!glass && g_app.pal.transparent) {
        g_app.pal = build_palette(g_app.snap.theme_mode, false);
        apply_dwm_airy_backdrop(g_app.flyout_hwnd, g_app.pal);
        apply_dwm_airy_backdrop(g_app.osd_hwnd, g_app.pal);
    }
    if (g_app.osd_visible) InvalidateRect(g_app.osd_hwnd, nullptr, FALSE);
}

void update_tray_icon_for_taskbar() {
    HICON next = create_tray_icon(is_system_taskbar_light());
    g_app.nid.hIcon = next;
    if (!g_app.tray_added || !Shell_NotifyIconW(NIM_MODIFY, &g_app.nid)) {
        g_app.tray_added = Shell_NotifyIconW(NIM_ADD, &g_app.nid) != FALSE;
    }
    if (g_app.tray_icon) DestroyIcon(g_app.tray_icon);
    g_app.tray_icon = next;
}

UINT monitor_dpi(HMONITOR monitor, HWND fallback) {
    UINT x = 0, y = 0;
    if (SUCCEEDED(GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &x, &y)) && x) return x;
    x = GetDpiForWindow(fallback);
    return x ? x : 96;
}

void poll_and_show_osd() {
    LumaOsdC msg{};
    lumawin_rust_take_osd(&msg);
    if (!msg.visible || !g_app.osd_hwnd) return;
    g_app.osd = msg;
    g_app.osd_visible = true;

    POINT pt{};
    GetCursorPos(&pt);
    HMONITOR mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    MONITORINFO mi{};
    mi.cbSize = sizeof(mi);
    if (!GetMonitorInfoW(mon, &mi)) return;

    UINT dpi = monitor_dpi(mon, g_app.osd_hwnd);
    float s = static_cast<float>(dpi) / 96.0f;
    int pw = static_cast<int>(std::round(OSD_W * s));
    int ph = static_cast<int>(std::round(OSD_H * s));
    int x = mi.rcWork.left + (mi.rcWork.right - mi.rcWork.left - pw) / 2;
    int y = mi.rcWork.bottom - ph - static_cast<int>(std::round(44.0f * s));

    apply_dwm_airy_backdrop(g_app.osd_hwnd, g_app.pal);
    SetWindowPos(g_app.osd_hwnd, HWND_TOPMOST, x, y, pw, ph, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    if (g_app.osd_rt) {
        g_app.osd_rt->Resize(D2D1::SizeU(static_cast<UINT32>(pw), static_cast<UINT32>(ph)));
        g_app.osd_rt->SetDpi(static_cast<float>(dpi), static_cast<float>(dpi));
    }
    InvalidateRect(g_app.osd_hwnd, nullptr, FALSE);
    SetTimer(g_app.osd_hwnd, TIMER_OSD_HIDE, 1600, nullptr);
}

// --- Direct2D Airy Glass Drawing Primitives ---

void draw_round_rect_fill(ID2D1RenderTarget* rt, ID2D1SolidColorBrush* br, D2D1_RECT_F r, float rad, D2D1_COLOR_F c) {
    br->SetColor(c);
    rt->FillRoundedRectangle(D2D1::RoundedRect(r, rad, rad), br);
}

void draw_round_rect_stroke(ID2D1RenderTarget* rt, ID2D1SolidColorBrush* br, D2D1_RECT_F r, float rad, D2D1_COLOR_F c, float w = 1.0f) {
    br->SetColor(c);
    D2D1_RECT_F inset = D2D1::RectF(r.left + 0.5f, r.top + 0.5f, r.right - 0.5f, r.bottom - 0.5f);
    rt->DrawRoundedRectangle(D2D1::RoundedRect(inset, rad, rad), br, w);
}

void draw_airy_card(ID2D1RenderTarget* rt, ID2D1SolidColorBrush* br, D2D1_RECT_F r, const Palette& pal, float rad = 10.0f) {
    draw_round_rect_fill(rt, br, r, rad, pal.card_bg);
    draw_round_rect_stroke(rt, br, r, rad, pal.card_border, 1.0f);
    // Signature Windows 11 Airy Glass luminous top specular bevel
    if (!pal.high_contrast) {
        br->SetColor(pal.card_top_edge);
        rt->DrawLine(
            D2D1::Point2F(r.left + rad, r.top + 0.75f),
            D2D1::Point2F(r.right - rad, r.top + 0.75f),
            br,
            1.0f
        );
    }
}

void draw_text(ID2D1RenderTarget* rt, ID2D1SolidColorBrush* br, IDWriteTextFormat* fmt, const std::wstring& s, D2D1_RECT_F r, D2D1_COLOR_F c) {
    if (!fmt || s.empty()) return;
    br->SetColor(c);
    rt->DrawText(s.c_str(), static_cast<UINT32>(s.size()), fmt, r, br, D2D1_DRAW_TEXT_OPTIONS_CLIP);
}

int register_hit(D2D1_RECT_F r, ControlKind kind, ActionId action, int param = 0, float min_v = 0.0f, float max_v = 1.0f, float cur_v = 0.0f) {
    D2D1_RECT_F eff = r;
    if (g_app.hit_clip_active) {
        eff.left = std::max(eff.left, g_app.hit_clip_rect.left);
        eff.top = std::max(eff.top, g_app.hit_clip_rect.top);
        eff.right = std::min(eff.right, g_app.hit_clip_rect.right);
        eff.bottom = std::min(eff.bottom, g_app.hit_clip_rect.bottom);
        // Retain full geometry for keyboard navigation to offscreen controls.
    }
    int idx = static_cast<int>(g_app.hits.size());
    g_app.hits.push_back(HitRegion{eff, kind, action, param, min_v, max_v, cur_v, r, g_app.hit_clip_active});
    return idx;
}

void draw_button(
    ID2D1RenderTarget* rt,
    ID2D1SolidColorBrush* br,
    D2D1_RECT_F r,
    const std::wstring& label,
    bool accent_primary,
    bool active_pill,
    ActionId action,
    int param = 0
) {
    int idx = register_hit(r, ControlKind::Button, action, param);
    bool hovered = (idx >= 0 && g_app.hover_index == idx);

    const auto& pal = g_app.pal;
    D2D1_COLOR_F bg = pal.ctrl_bg;
    D2D1_COLOR_F fg = pal.text_primary;
    D2D1_COLOR_F border = pal.ctrl_border;

    if (pal.high_contrast && (accent_primary || active_pill || hovered)) {
        bg = pal.accent;
        fg = pal.accent_text;
        border = pal.ctrl_border;
    } else if (accent_primary) {
        bg = pal.accent;
        if (hovered) {
            bg.r = std::min(1.0f, bg.r * 1.08f);
            bg.g = std::min(1.0f, bg.g * 1.08f);
            bg.b = std::min(1.0f, bg.b * 1.08f);
        }
        fg = pal.accent_text;
        border = D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.20f);
    } else if (active_pill) {
        bg = D2D1::ColorF(pal.accent.r, pal.accent.g, pal.accent.b, pal.dark ? 0.26f : 0.16f);
        border = D2D1::ColorF(pal.accent.r, pal.accent.g, pal.accent.b, pal.dark ? 0.55f : 0.42f);
        fg = pal.text_primary;
    } else if (hovered) {
        bg = pal.ctrl_hover;
    }

    draw_round_rect_fill(rt, br, r, 6.0f, bg);
    draw_round_rect_stroke(rt, br, r, 6.0f, border, 1.0f);
    draw_text(rt, br, g_app.tf_center_caption, label, r, fg);
}

void draw_toggle_row(
    ID2D1RenderTarget* rt,
    ID2D1SolidColorBrush* br,
    float x,
    float y,
    float w,
    const std::wstring& label,
    bool checked,
    ActionId action,
    int param = 0
) {
    D2D1_RECT_F row_r = D2D1::RectF(x, y, x + w, y + 30.0f);
    int idx = register_hit(row_r, ControlKind::Toggle, action, param, 0.0f, 1.0f, checked ? 1.0f : 0.0f);
    bool hovered = (idx >= 0 && g_app.hover_index == idx);

    const auto& pal = g_app.pal;
    if (hovered) {
        draw_round_rect_fill(rt, br, D2D1::RectF(x - 6.0f, y, x + w + 6.0f, y + 30.0f), 6.0f, pal.ctrl_hover);
    }
    draw_text(rt, br, g_app.tf_body, label, D2D1::RectF(x, y, x + w - 48.0f, y + 30.0f), pal.text_primary);

    // Fluent 2 Airy Pill Toggle (38x20)
    float sw = 38.0f, sh = 20.0f;
    D2D1_RECT_F tr = D2D1::RectF(x + w - sw, y + 5.0f, x + w, y + 5.0f + sh);
    if (checked) {
        draw_round_rect_fill(rt, br, tr, sh * 0.5f, pal.accent);
        br->SetColor(pal.accent_text);
        rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(tr.right - 10.0f, (tr.top + tr.bottom) * 0.5f), 6.0f, 6.0f), br);
    } else {
        draw_round_rect_fill(rt, br, tr, sh * 0.5f, pal.ctrl_bg);
        draw_round_rect_stroke(rt, br, tr, sh * 0.5f, pal.text_secondary, 1.0f);
        br->SetColor(pal.text_secondary);
        rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(tr.left + 10.0f, (tr.top + tr.bottom) * 0.5f), 5.5f, 5.5f), br);
    }
}

void draw_slider_row(
    ID2D1RenderTarget* rt,
    ID2D1SolidColorBrush* br,
    float x,
    float y,
    float w,
    const std::wstring& label,
    const std::wstring& value_str,
    float min_v,
    float max_v,
    float cur_v,
    ActionId action,
    bool show_zero_tick = false
) {
    const auto& pal = g_app.pal;
    draw_text(rt, br, g_app.tf_caption_bold, label, D2D1::RectF(x, y, x + w - 72.0f, y + 18.0f), pal.text_secondary);
    draw_text(rt, br, g_app.tf_right_body, value_str, D2D1::RectF(x + w - 72.0f, y, x + w, y + 18.0f), pal.text_primary);

    D2D1_RECT_F hit_r = D2D1::RectF(x, y + 18.0f, x + w, y + 42.0f);
    int idx = register_hit(hit_r, ControlKind::Slider, action, 0, min_v, max_v, cur_v);
    bool hovered = (idx >= 0 && g_app.hover_index == idx) || (g_app.dragging_slider && g_app.active_slider.action == action);

    float cy = y + 30.0f;
    float track_h = 4.0f;
    float t = (max_v > min_v) ? std::clamp((cur_v - min_v) / (max_v - min_v), 0.0f, 1.0f) : 0.0f;
    float fill_x = x + t * w;

    // Background track
    draw_round_rect_fill(rt, br, D2D1::RectF(x, cy - track_h * 0.5f, x + w, cy + track_h * 0.5f), 2.0f, pal.track_bg);

    // Optional 0% tick mark for sub-zero dimming slider
    if (show_zero_tick && min_v < 0.0f && max_v > 0.0f) {
        float tz = (0.0f - min_v) / (max_v - min_v);
        float zx = x + tz * w;
        br->SetColor(pal.text_muted);
        rt->DrawLine(D2D1::Point2F(zx, cy - 6.0f), D2D1::Point2F(zx, cy + 6.0f), br, 1.0f);
    }

    // Active accent fill
    if (fill_x > x + 2.0f) {
        draw_round_rect_fill(rt, br, D2D1::RectF(x, cy - track_h * 0.5f, fill_x, cy + track_h * 0.5f), 2.0f, pal.accent);
    }

    // Fluent 2 Airy Thumb (outer white glass ring + inner accent dot)
    float outer_r = hovered ? 9.0f : 8.0f;
    float inner_r = hovered ? 5.2f : 4.2f;
    br->SetColor(pal.high_contrast ? pal.ctrl_bg : pal.dark ? D2D1::ColorF(0.24f, 0.26f, 0.30f, 1.0f) : D2D1::ColorF(1.0f, 1.0f, 1.0f, 0.98f));
    rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(fill_x, cy), outer_r, outer_r), br);
    br->SetColor(pal.card_border);
    rt->DrawEllipse(D2D1::Ellipse(D2D1::Point2F(fill_x, cy), outer_r, outer_r), br, 1.0f);
    br->SetColor(pal.accent);
    rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(fill_x, cy), inner_r, inner_r), br);
}

void paint_flyout() {
    ensure_d2d_factories();
    ensure_rt(g_app.flyout_hwnd, g_app.flyout_rt);
    if (!g_app.flyout_rt) return;

    ID2D1HwndRenderTarget* rt = g_app.flyout_rt;
    ID2D1SolidColorBrush* br = nullptr;
    if (FAILED(rt->CreateSolidColorBrush(D2D1::ColorF(1, 1, 1, 1), &br))) return;

    g_app.hits.clear();
    const auto pal = rt->GetPixelFormat().alphaMode == D2D1_ALPHA_MODE_IGNORE
                         ? build_palette(g_app.snap.theme_mode, false) : g_app.pal;
    const auto& snap = g_app.snap;

    rt->BeginDraw();
    rt->SetTransform(D2D1::Matrix3x2F::Identity());
    rt->Clear(pal.backdrop_tint);

    const float pad = 14.0f;
    const float w = FLYOUT_W - pad * 2.0f;

    // --- 1. Fixed Airy Header ---
    float y = 12.0f;
    // Airy Glass Well App Icon (32x32)
    D2D1_RECT_F well = D2D1::RectF(pad, y, pad + 32.0f, y + 32.0f);
    draw_round_rect_fill(rt, br, well, 8.0f, pal.glass_well_bg);
    draw_round_rect_stroke(rt, br, well, 8.0f, pal.card_top_edge, 1.0f);
    // Mini luminous sun-ring inside icon well
    br->SetColor(pal.accent);
    rt->DrawEllipse(D2D1::Ellipse(D2D1::Point2F(pad + 16.0f, y + 16.0f), 8.5f, 8.5f), br, 2.0f);
    rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(pad + 16.0f, y + 16.0f), 3.5f, 3.5f), br);

    draw_text(rt, br, g_app.tf_title, L"LumaWin", D2D1::RectF(pad + 42.0f, y - 1.0f, pad + 160.0f, y + 20.0f), pal.text_primary);
    std::wstring sub = std::wstring(L"v") + utf8_to_wide(LUMAWIN_VERSION) +
                       (snap.is_on_battery ? trw(L" • Батарея", L" • Battery") : trw(L" • Сеть", L" • AC"));
    draw_text(rt, br, g_app.tf_caption, sub, D2D1::RectF(pad + 42.0f, y + 18.0f, pad + 240.0f, y + 34.0f), pal.text_secondary);

    // Refresh button (top-right)
    draw_button(rt, br, D2D1::RectF(FLYOUT_W - pad - 30.0f, y + 2.0f, FLYOUT_W - pad, y + 30.0f),
                L"\x21BB", false, false, ActionId::RefreshDisplays);

    y += 42.0f;

    // --- 2. Monitor Selector Pills ---
    if (snap.display_count > 0) {
        float gap = 6.0f;
        uint32_t shown = std::min<uint32_t>(snap.display_count, 3);
        const bool pages = snap.display_count > 3;
        uint32_t first = static_cast<uint32_t>(g_app.selected_display / 3) * 3;
        shown = std::min(shown, snap.display_count - first);
        float chip_w = (w - (pages ? 42.0f : 0.0f) - gap * (shown - 1)) / static_cast<float>(shown);
        for (uint32_t i = 0; i < shown; ++i) {
            D2D1_RECT_F cr = D2D1::RectF(pad + i * (chip_w + gap), y, pad + i * (chip_w + gap) + chip_w, y + 28.0f);
            int index = static_cast<int>(first + i);
            std::wstring label = utf8_to_wide(snap.displays[index].friendly_name);
            if (snap.displays[index].is_primary) label = L"\x2605 " + label;
            draw_button(rt, br, cr, label, false, g_app.selected_display == index, ActionId::SelectDisplay, index);
        }
        if (pages) draw_button(rt, br, D2D1::RectF(pad+w-36, y, pad+w, y+28), L"…",
                               false, false, ActionId::NextDisplays, first+3 < snap.display_count ? first+3 : 0);
        y += 36.0f;
    }

    // --- 3. Segmented Airy Glass 3-Tab Bar ---
    D2D1_RECT_F tab_track = D2D1::RectF(pad, y, pad + w, y + 32.0f);
    draw_round_rect_fill(rt, br, tab_track, 8.0f, pal.card_bg);
    draw_round_rect_stroke(rt, br, tab_track, 8.0f, pal.card_border, 1.0f);

    const wchar_t* tabs[3] = {
        trw(L"Дисплей", L"Display"),
        trw(L"Цвет и LUT", L"Color & LUT"),
        trw(L"Живые обои", L"Wallpapers"),
    };
    float tw = (w - 6.0f) / 3.0f;
    for (int i = 0; i < 3; ++i) {
        D2D1_RECT_F tr = D2D1::RectF(pad + 3.0f + i * tw, y + 3.0f, pad + 3.0f + (i + 1) * tw, y + 29.0f);
        draw_button(rt, br, tr, tabs[i], false, g_app.active_tab == i, ActionId::SelectTab, i);
    }
    y += 40.0f;

    // --- 4. Scrollable Content Area ---
    const float footer_h = 46.0f;
    const float toast_h = g_app.toast_visible ? 36.0f : 0.0f;
    const float content_top = y;
    const float content_bottom = rt->GetSize().height - footer_h - toast_h - 6.0f;

    D2D1_RECT_F clip_r = D2D1::RectF(0.0f, content_top, FLYOUT_W, content_bottom);
    rt->PushAxisAlignedClip(clip_r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    g_app.hit_clip_active = true;
    g_app.hit_clip_rect = clip_r;

    float cy = content_top - g_app.scroll_y;
    const LumaUiDisplayC* disp = (snap.display_count > 0 && g_app.selected_display < static_cast<int>(snap.display_count))
                                     ? &snap.displays[g_app.selected_display]
                                     : nullptr;

    if (!disp) {
        D2D1_RECT_F card = D2D1::RectF(pad, cy, pad + w, cy + 72.0f);
        draw_airy_card(rt, br, card, pal);
        draw_text(rt, br, g_app.tf_center_body, trw(L"Дисплеи не обнаружены", L"No displays detected"), card, pal.text_secondary);
        cy += 82.0f;
    } else if (g_app.active_tab == 0) {
        // === TAB 1: DISPLAY ===
        // Card A: Brightness (-50% .. 100%) + Sync
        D2D1_RECT_F c1 = D2D1::RectF(pad, cy, pad + w, cy + 104.0f);
        draw_airy_card(rt, br, c1, pal);
        int bpct = static_cast<int>(std::round(disp->brightness * 100.0f));
        wchar_t bbuf[32];
        std::swprintf(bbuf, 32, L"%d%%", bpct);
        std::wstring blabel = trw(L"Яркость", L"Brightness");
        if (bpct < 0) blabel += trw(L" (ночное LUT)", L" (Night LUT)");
        else if (disp->ddc_available) blabel += L" (DDC/CI)";
        else if (disp->is_builtin) blabel += L" (LCD)";
        draw_slider_row(rt, br, pad + 14.0f, cy + 12.0f, w - 28.0f, blabel, bbuf, -0.5f, 1.0f, disp->brightness, ActionId::SliderBrightness, true);
        draw_toggle_row(rt, br, pad + 14.0f, cy + 62.0f, w - 28.0f, trw(L"Синхронизировать все экраны", L"Sync all displays"), snap.sync_brightness != 0, ActionId::ToggleSyncBrightness);
        cy += 114.0f;

        // Card B: Presets (Day / Evening / Gaming)
        D2D1_RECT_F c2 = D2D1::RectF(pad, cy, pad + w, cy + 68.0f);
        draw_airy_card(rt, br, c2, pal);
        draw_text(rt, br, g_app.tf_caption_bold, trw(L"Пресеты", L"Quick Presets"), D2D1::RectF(pad + 14.0f, cy + 8.0f, pad + w - 14.0f, cy + 24.0f), pal.text_secondary);
        const wchar_t* pnames[3] = {
            trw(L"\x2600 День", L"\x2600 Day"),
            trw(L"\x263E Вечер", L"\x263E Evening"),
            trw(L"\x26A1 Игры", L"\x26A1 Gaming"),
        };
        float pw = (w - 28.0f - 12.0f) / 3.0f;
        for (int i = 0; i < 3; ++i) {
            D2D1_RECT_F pr = D2D1::RectF(pad + 14.0f + i * (pw + 6.0f), cy + 30.0f, pad + 14.0f + i * (pw + 6.0f) + pw, cy + 58.0f);
            draw_button(rt, br, pr, pnames[i], snap.active_preset == i, false, ActionId::ApplyPreset, i);
        }
        cy += 78.0f;

        // Card C: HDR, Refresh Rate, Rotation, Primary, Dim on Lock
        const uint32_t rcount = std::min<uint32_t>(disp->refresh_count, 12);
        const uint32_t rows = std::max(1u, (rcount + 4) / 5);
        float c3_h = 190.0f + (disp->is_primary ? 0.0f : 32.0f) + (rows - 1) * 34.0f;
        D2D1_RECT_F c3 = D2D1::RectF(pad, cy, pad + w, cy + c3_h);
        draw_airy_card(rt, br, c3, pal);
        float iy = cy + 10.0f;
        std::wstring hdr_lbl = disp->hdr_supported
            ? std::wstring(trw(L"Windows HDR", L"Windows HDR"))
            : std::wstring(trw(L"HDR (не поддерживается)", L"HDR (Not supported)"));
        draw_toggle_row(rt, br, pad + 14.0f, iy, w - 28.0f, hdr_lbl, disp->hdr_enabled != 0, ActionId::ToggleHdr);
        iy += 34.0f;

        // Refresh Rate Chips
        std::wstring mode_hdr = std::wstring(trw(L"Частота обновления • ", L"Refresh Rate • ")) + utf8_to_wide(disp->mode_label);
        draw_text(rt, br, g_app.tf_caption_bold, mode_hdr, D2D1::RectF(pad + 14.0f, iy, pad + w - 14.0f, iy + 18.0f), pal.text_secondary);
        iy += 22.0f;
        if (rcount > 0) {
            auto cols = std::min(rcount, 5u);
            float rw = (w - 28.0f - 6.0f * (cols - 1)) / static_cast<float>(cols);
            for (uint32_t i = 0; i < rcount; ++i) {
                uint32_t hz = disp->refresh_rates[i];
                wchar_t hbuf[24];
                std::swprintf(hbuf, 24, L"%u Hz", hz);
                float rx = pad + 14.0f + (i % cols) * (rw + 6);
                float ry = iy + (i / cols) * 34.0f;
                D2D1_RECT_F rr = D2D1::RectF(rx, ry, rx + rw, ry + 26);
                draw_button(rt, br, rr, hbuf, false, hz == disp->current_hz, ActionId::SetRefreshRate, static_cast<int>(hz));
            }
        }
        iy += 34.0f * rows;

        // Rotation chips (0 / 90 / 180 / 270)
        draw_text(rt, br, g_app.tf_caption_bold, trw(L"Поворот экрана", L"Orientation"), D2D1::RectF(pad + 14.0f, iy, pad + w - 14.0f, iy + 18.0f), pal.text_secondary);
        iy += 20.0f;
        const uint32_t rots[4] = {0, 90, 180, 270};
        float otw = (w - 28.0f - 18.0f) / 4.0f;
        for (int i = 0; i < 4; ++i) {
            wchar_t rbuf[16];
            std::swprintf(rbuf, 16, L"%u\x00B0", rots[i]);
            D2D1_RECT_F rr = D2D1::RectF(pad + 14.0f + i * (otw + 6.0f), iy, pad + 14.0f + i * (otw + 6.0f) + otw, iy + 24.0f);
            draw_button(rt, br, rr, rbuf, false, disp->current_orientation == rots[i], ActionId::SetRotation, static_cast<int>(rots[i]));
        }
        iy += 30.0f;

        draw_toggle_row(rt, br, pad + 14.0f, iy, w - 28.0f, trw(L"Затемнять при блокировке", L"Dim on lock"), disp->dim_on_lock != 0, ActionId::ToggleDimOnLock);
        iy += 32.0f;

        if (!disp->is_primary) {
            draw_button(rt, br, D2D1::RectF(pad + 14.0f, iy, pad + w - 14.0f, iy + 28.0f),
                        trw(L"Сделать основным монитором", L"Make Main Display"), false, false, ActionId::MakePrimary);
        }
        cy += c3_h + 10.0f;

        // Card D: Hardware DDC/CI controls (external displays)
        if (disp->ddc_available && disp->ddc_enabled && !disp->is_builtin) {
            D2D1_RECT_F c4 = D2D1::RectF(pad, cy, pad + w, cy + 190.0f);
            draw_airy_card(rt, br, c4, pal);
            float dy = cy + 10.0f;
            wchar_t cbuf[16], vbuf[16];
            std::swprintf(cbuf, 16, L"%u%%", disp->ddc_contrast);
            std::swprintf(vbuf, 16, L"%u%%", disp->ddc_volume);
            draw_slider_row(rt, br, pad + 14.0f, dy, w - 28.0f, trw(L"Контраст DDC/CI", L"DDC Contrast"), cbuf, 0.0f, 100.0f, static_cast<float>(disp->ddc_contrast), ActionId::SliderDdcContrast);
            dy += 46.0f;
            draw_slider_row(rt, br, pad + 14.0f, dy, w - 28.0f, trw(L"Громкость монитора", L"Monitor Volume"), vbuf, 0.0f, 100.0f, static_cast<float>(disp->ddc_volume), ActionId::SliderDdcVolume);
            dy += 48.0f;

            draw_text(rt, br, g_app.tf_caption_bold, trw(L"Видеовход (DDC/CI)", L"Input Source (DDC/CI)"), D2D1::RectF(pad + 14.0f, dy, pad + w - 14.0f, dy + 18.0f), pal.text_secondary);
            dy += 20.0f;
            struct InpItem { const wchar_t* name; int code; };
            const InpItem inputs[5] = {{L"DP1", 0x0F}, {L"DP2", 0x10}, {L"HDMI1", 0x11}, {L"HDMI2", 0x12}, {L"USB-C", 0x1B}};
            float iw = (w - 28.0f - 24.0f) / 5.0f;
            for (int i = 0; i < 5; ++i) {
                D2D1_RECT_F ir = D2D1::RectF(pad + 14.0f + i * (iw + 6.0f), dy, pad + 14.0f + i * (iw + 6.0f) + iw, dy + 24.0f);
                draw_button(rt, br, ir, inputs[i].name, false, disp->ddc_input == inputs[i].code, ActionId::SetDdcInput, inputs[i].code);
            }
            dy += 30.0f;
            draw_button(rt, br, D2D1::RectF(pad + 14.0f, dy, pad + w - 14.0f, dy + 26.0f),
                        trw(L"Перевести монитор в Standby", L"Put Display in Standby"), false, false, ActionId::StandbyDisplay);
            cy += 200.0f;
        }
    } else if (g_app.active_tab == 1) {
        // === TAB 2: COLOR & LUT ===
        D2D1_RECT_F c1 = D2D1::RectF(pad, cy, pad + w, cy + 236.0f);
        draw_airy_card(rt, br, c1, pal);
        float ly = cy + 12.0f;
        wchar_t b1[24], b2[24], b3[24], b4[24];
        std::swprintf(b1, 24, L"%+d%%", static_cast<int>(std::round(disp->lut_contrast * 100.0f)));
        std::swprintf(b2, 24, L"%+d%%", static_cast<int>(std::round(disp->lut_gain * 100.0f)));
        std::swprintf(b3, 24, L"%+d%%", static_cast<int>(std::round(disp->lut_gamma * 100.0f)));
        std::swprintf(b4, 24, L"%d%%", static_cast<int>(std::round(disp->lut_warmth * 100.0f)));
        draw_slider_row(rt, br, pad + 14.0f, ly, w - 28.0f, trw(L"LUT Контраст", L"LUT Contrast"), b1, -0.5f, 0.5f, disp->lut_contrast, ActionId::SliderLutContrast, true);
        ly += 46.0f;
        draw_slider_row(rt, br, pad + 14.0f, ly, w - 28.0f, trw(L"LUT Усиление (Gain)", L"LUT Gain"), b2, -0.5f, 0.5f, disp->lut_gain, ActionId::SliderLutGain, true);
        ly += 46.0f;
        draw_slider_row(rt, br, pad + 14.0f, ly, w - 28.0f, trw(L"LUT Гамма", L"LUT Gamma"), b3, -0.5f, 0.5f, disp->lut_gamma, ActionId::SliderLutGamma, true);
        ly += 46.0f;
        draw_slider_row(rt, br, pad + 14.0f, ly, w - 28.0f, trw(L"Теплота (Ночной свет)", L"Warmth (Night Light)"), b4, 0.0f, 1.0f, disp->lut_warmth, ActionId::SliderLutWarmth);
        ly += 46.0f;
        draw_button(rt, br, D2D1::RectF(pad + 14.0f, ly, pad + w - 14.0f, ly + 28.0f),
                    trw(L"Сбросить Color LUT", L"Reset Color LUT"), false, false, ActionId::ResetLut);
        cy += 246.0f;

        if (disp->ddc_available && disp->ddc_enabled && !disp->is_builtin) {
            D2D1_RECT_F c2 = D2D1::RectF(pad, cy, pad + w, cy + 190.0f);
            draw_airy_card(rt, br, c2, pal);
            float ry = cy + 12.0f;
            wchar_t rr[16], rg[16], rb[16];
            std::swprintf(rr, 16, L"%u%%", disp->ddc_rgb_r);
            std::swprintf(rg, 16, L"%u%%", disp->ddc_rgb_g);
            std::swprintf(rb, 16, L"%u%%", disp->ddc_rgb_b);
            draw_slider_row(rt, br, pad + 14.0f, ry, w - 28.0f, L"DDC Red Gain", rr, 0.0f, 100.0f, static_cast<float>(disp->ddc_rgb_r), ActionId::SliderRgbR);
            ry += 46.0f;
            draw_slider_row(rt, br, pad + 14.0f, ry, w - 28.0f, L"DDC Green Gain", rg, 0.0f, 100.0f, static_cast<float>(disp->ddc_rgb_g), ActionId::SliderRgbG);
            ry += 46.0f;
            draw_slider_row(rt, br, pad + 14.0f, ry, w - 28.0f, L"DDC Blue Gain", rb, 0.0f, 100.0f, static_cast<float>(disp->ddc_rgb_b), ActionId::SliderRgbB);
            ry += 46.0f;
            draw_button(rt, br, D2D1::RectF(pad + 14.0f, ry, pad + w - 14.0f, ry + 28.0f),
                        trw(L"Сбросить RGB Gain", L"Reset RGB Gain"), false, false, ActionId::ResetRgb);
            cy += 200.0f;
        }

        D2D1_RECT_F c3 = D2D1::RectF(pad, cy, pad + w, cy + 52.0f);
        draw_airy_card(rt, br, c3, pal);
        draw_button(rt, br, D2D1::RectF(pad + 14.0f, cy + 12.0f, pad + w - 14.0f, cy + 40.0f),
                    trw(L"Открыть папку конфигурации", L"Open Config Folder"), false, false, ActionId::OpenConfig);
        cy += 62.0f;
    } else {
        // === TAB 3: LIVE WALLPAPERS ===
        D2D1_RECT_F c1 = D2D1::RectF(pad, cy, pad + w, cy + 94.0f);
        draw_airy_card(rt, br, c1, pal);
        std::wstring wp_name = trw(L"Видеообои не выбраны", L"No live wallpaper selected");
        if (disp->wallpaper_path[0] != '\0') {
            std::wstring full = utf8_to_wide(disp->wallpaper_path);
            size_t slash = full.find_last_of(L"\\/");
            wp_name = (slash != std::wstring::npos) ? full.substr(slash + 1) : full;
        }
        draw_text(rt, br, g_app.tf_caption_bold, trw(L"Видеофайл (MP4 / MOV / MKV / WMV)", L"Video Loop (MP4 / MOV / MKV / WMV)"), D2D1::RectF(pad + 14.0f, cy + 10.0f, pad + w - 14.0f, cy + 26.0f), pal.text_secondary);
        draw_text(rt, br, g_app.tf_strong, wp_name, D2D1::RectF(pad + 14.0f, cy + 28.0f, pad + w - 14.0f, cy + 48.0f), pal.text_primary);

        // Single Primary Accent CTA: Choose Video...
        draw_button(rt, br, D2D1::RectF(pad + 14.0f, cy + 54.0f, pad + w - 104.0f, cy + 82.0f),
                    trw(L"Выбрать видео…", L"Choose Video…"), true, false, ActionId::ChooseWallpaper);
        draw_button(rt, br, D2D1::RectF(pad + w - 96.0f, cy + 54.0f, pad + w - 14.0f, cy + 82.0f),
                    trw(L"Убрать", L"Clear"), false, false, ActionId::ClearWallpaper);
        cy += 104.0f;

        // Card B: Fit, Speed, Audio
        float c2_h = disp->wallpaper_mute ? 158.0f : 206.0f;
        D2D1_RECT_F c2 = D2D1::RectF(pad, cy, pad + w, cy + c2_h);
        draw_airy_card(rt, br, c2, pal);
        float wy = cy + 10.0f;
        draw_text(rt, br, g_app.tf_caption_bold, trw(L"Масштабирование", L"Scaling Mode"), D2D1::RectF(pad + 14.0f, wy, pad + w - 14.0f, wy + 18.0f), pal.text_secondary);
        wy += 20.0f;
        float fw = (w - 28.0f - 6.0f) * 0.5f;
        draw_button(rt, br, D2D1::RectF(pad + 14.0f, wy, pad + 14.0f + fw, wy + 26.0f), trw(L"Заполнить (Fill)", L"Fill"), false, disp->wallpaper_fit == 0, ActionId::SetWallpaperFit, 0);
        draw_button(rt, br, D2D1::RectF(pad + 20.0f + fw, wy, pad + w - 14.0f, wy + 26.0f), trw(L"Вписать (Fit)", L"Fit"), false, disp->wallpaper_fit == 1, ActionId::SetWallpaperFit, 1);
        wy += 34.0f;

        draw_text(rt, br, g_app.tf_caption_bold, trw(L"Скорость воспроизведения", L"Playback Speed"), D2D1::RectF(pad + 14.0f, wy, pad + w - 14.0f, wy + 18.0f), pal.text_secondary);
        wy += 20.0f;
        const int speeds[5] = {50, 75, 100, 125, 150};
        float sw = (w - 28.0f - 24.0f) / 5.0f;
        for (int i = 0; i < 5; ++i) {
            wchar_t sbuf[16];
            std::swprintf(sbuf, 16, L"%.3gx", speeds[i] / 100.0f);
            bool sel = std::abs(disp->wallpaper_speed - speeds[i] / 100.0f) < 0.05f;
            D2D1_RECT_F sr = D2D1::RectF(pad + 14.0f + i * (sw + 6.0f), wy, pad + 14.0f + i * (sw + 6.0f) + sw, wy + 24.0f);
            draw_button(rt, br, sr, sbuf, false, sel, ActionId::SetWallpaperSpeed, speeds[i]);
        }
        wy += 32.0f;
        draw_toggle_row(rt, br, pad + 14.0f, wy, w - 28.0f, trw(L"Без звука (Mute)", L"Mute audio"), disp->wallpaper_mute != 0, ActionId::ToggleWallpaperMute);
        wy += 34.0f;
        if (!disp->wallpaper_mute) {
            wchar_t vbuf[16];
            std::swprintf(vbuf, 16, L"%d%%", static_cast<int>(std::round(disp->wallpaper_volume * 100.0f)));
            draw_slider_row(rt, br, pad + 14.0f, wy, w - 28.0f, trw(L"Громкость видео", L"Video Volume"), vbuf, 0.0f, 1.0f, disp->wallpaper_volume, ActionId::SliderWallpaperVol);
        }
        cy += c2_h + 10.0f;

        // Card C: Smart Auto-Pause
        D2D1_RECT_F c3 = D2D1::RectF(pad, cy, pad + w, cy + 124.0f);
        draw_airy_card(rt, br, c3, pal);
        draw_text(rt, br, g_app.tf_caption_bold, trw(L"Умная автопауза", L"Smart Auto-Pause"), D2D1::RectF(pad + 14.0f, cy + 8.0f, pad + w - 14.0f, cy + 24.0f), pal.text_secondary);
        draw_toggle_row(rt, br, pad + 14.0f, cy + 28.0f, w - 28.0f, trw(L"Пауза в полноэкранных играх/окнах", L"Pause on fullscreen apps/games"), snap.pause_on_fullscreen != 0, ActionId::TogglePauseFs);
        draw_toggle_row(rt, br, pad + 14.0f, cy + 60.0f, w - 28.0f, trw(L"Пауза при работе от батареи", L"Pause on battery power"), snap.pause_on_battery != 0, ActionId::TogglePauseBat);
        draw_toggle_row(rt, br, pad + 14.0f, cy + 92.0f, w - 28.0f, trw(L"Пауза при блокировке экрана", L"Pause on lock screen"), snap.pause_on_lock != 0, ActionId::TogglePauseLock);
        cy += 134.0f;
    }

    g_app.content_height = (cy + g_app.scroll_y) - content_top;
    float max_scroll = std::max(0.0f, g_app.content_height - (content_bottom - content_top));
    g_app.max_scroll = max_scroll;
    if (g_app.scroll_y > max_scroll) {
        g_app.scroll_y = max_scroll;
        InvalidateRect(g_app.flyout_hwnd, nullptr, FALSE);
    }

    g_app.hit_clip_active = false;
    rt->PopAxisAlignedClip();

    // --- 5. Inline Airy Glass InfoBar Toast (strictly TextFillColorPrimary + colored icon) ---
    if (g_app.toast_visible) {
        D2D1_RECT_F tr = D2D1::RectF(pad, content_bottom + 4.0f, pad + w, content_bottom + 34.0f);
        draw_airy_card(rt, br, tr, pal, 8.0f);
        D2D1_COLOR_F ic = g_app.toast_is_warning ? pal.warning : pal.success;
        br->SetColor(ic);
        rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(tr.left + 14.0f, (tr.top + tr.bottom) * 0.5f), 4.0f, 4.0f), br);
        draw_text(rt, br, g_app.tf_caption, g_app.toast_text, D2D1::RectF(tr.left + 26.0f, tr.top, tr.right - 28.0f, tr.bottom), pal.text_primary);
        draw_button(rt, br, D2D1::RectF(tr.right - 26.0f, tr.top + 3.0f, tr.right - 4.0f, tr.bottom - 3.0f), L"\x00D7", false, false, ActionId::DismissToast);
    }

    // --- 6. Footer Bar (OSD, Theme, Autostart, Quit) ---
    float fy = rt->GetSize().height - footer_h;
    br->SetColor(pal.divider);
    rt->DrawLine(D2D1::Point2F(pad, fy), D2D1::Point2F(FLYOUT_W - pad, fy), br, 1.0f);

    float by = fy + 9.0f;
    float bh = 28.0f;
    const wchar_t* theme_lbl = (snap.theme_mode == 1)
        ? trw(L"Светлая", L"Light")
        : (snap.theme_mode == 2 ? trw(L"Тёмная", L"Dark") : trw(L"Система", L"System"));
    draw_button(rt, br, D2D1::RectF(pad, by, pad + 62.0f, by + bh), L"OSD", false, snap.show_osd != 0, ActionId::ToggleOsd);
    draw_button(rt, br, D2D1::RectF(pad + 68.0f, by, pad + 156.0f, by + bh), theme_lbl, false, false, ActionId::CycleTheme);
    draw_button(rt, br, D2D1::RectF(pad + 162.0f, by, pad + 292.0f, by + bh), trw(L"Автозапуск", L"Autostart"), false, snap.launch_at_login != 0, ActionId::ToggleAutostart);
    draw_button(rt, br, D2D1::RectF(FLYOUT_W - pad - 68.0f, by, FLYOUT_W - pad, by + bh), trw(L"Выход", L"Quit"), false, false, ActionId::QuitApp);

    if (g_app.focus_index >= 0 && g_app.focus_index < static_cast<int>(g_app.hits.size())) {
        const auto& hit = g_app.hits[g_app.focus_index];
        auto r = hit.rect;
        if (r.right > r.left && r.bottom > r.top) {
            if (hit.scrollable) rt->PushAxisAlignedClip(clip_r, D2D1_ANTIALIAS_MODE_ALIASED);
            draw_round_rect_stroke(rt, br, D2D1::RectF(r.left-2,r.top-2,r.right+2,r.bottom+2),
                                   7.0f, pal.text_primary, 2.0f);
            if (hit.scrollable) rt->PopAxisAlignedClip();
        }
    }
    HRESULT hr = rt->EndDraw();
    br->Release();
    if (hr == D2DERR_RECREATE_TARGET) {
        safe_release(g_app.flyout_rt);
        InvalidateRect(g_app.flyout_hwnd, nullptr, FALSE);
    }
}

void paint_osd() {
    ensure_d2d_factories();
    ensure_rt(g_app.osd_hwnd, g_app.osd_rt);
    if (!g_app.osd_rt) return;

    ID2D1HwndRenderTarget* rt = g_app.osd_rt;
    ID2D1SolidColorBrush* br = nullptr;
    if (FAILED(rt->CreateSolidColorBrush(D2D1::ColorF(1, 1, 1, 1), &br))) return;

    const auto pal = rt->GetPixelFormat().alphaMode == D2D1_ALPHA_MODE_IGNORE
                         ? build_palette(g_app.snap.theme_mode, false) : g_app.pal;
    rt->BeginDraw();
    rt->SetTransform(D2D1::Matrix3x2F::Identity());
    rt->Clear(pal.backdrop_tint);

    D2D1_RECT_F card = D2D1::RectF(1.0f, 1.0f, OSD_W - 1.0f, OSD_H - 1.0f);
    draw_airy_card(rt, br, card, pal, 10.0f);

    // Status accent dot
    D2D1_COLOR_F dot = pal.accent;
    if (g_app.osd.kind == 2) dot = pal.success;
    else if (g_app.osd.kind == 4) dot = pal.warning;
    br->SetColor(dot);
    rt->FillEllipse(D2D1::Ellipse(D2D1::Point2F(18.0f, 20.0f), 4.5f, 4.5f), br);

    draw_text(rt, br, g_app.tf_strong, utf8_to_wide(g_app.osd.title), D2D1::RectF(30.0f, 9.0f, OSD_W - 76.0f, 30.0f), pal.text_primary);
    draw_text(rt, br, g_app.tf_right_body, utf8_to_wide(g_app.osd.value_text), D2D1::RectF(OSD_W - 76.0f, 9.0f, OSD_W - 14.0f, 30.0f), pal.text_primary);

    if (g_app.osd.has_progress) {
        float px = 14.0f, pw = OSD_W - 28.0f, py = 39.0f;
        draw_round_rect_fill(rt, br, D2D1::RectF(px, py, px + pw, py + 5.0f), 2.5f, pal.track_bg);
        float fill = std::clamp(g_app.osd.progress, 0.0f, 1.0f) * pw;
        if (fill > 2.0f) {
            draw_round_rect_fill(rt, br, D2D1::RectF(px, py, px + fill, py + 5.0f), 2.5f, pal.accent);
        }
    }

    HRESULT hr = rt->EndDraw();
    br->Release();
    if (hr == D2DERR_RECREATE_TARGET) {
        safe_release(g_app.osd_rt);
        InvalidateRect(g_app.osd_hwnd, nullptr, FALSE);
    }
}

void apply_slider_value(const HitRegion& hr, float x_dip) {
    if (g_app.snap.display_count == 0 || static_cast<uint32_t>(g_app.selected_display) >= g_app.snap.display_count) return;
    const auto& d = g_app.snap.displays[g_app.selected_display];
    float t = std::clamp((x_dip - hr.rect.left) / std::max(1.0f, hr.rect.right - hr.rect.left), 0.0f, 1.0f);
    float val = hr.min_v + t * (hr.max_v - hr.min_v);

    switch (hr.action) {
        case ActionId::SliderBrightness:
            lumawin_rust_set_brightness(d.id, val, 0);
            break;
        case ActionId::SliderDdcContrast:
            lumawin_rust_set_ddc_contrast(d.id, static_cast<uint8_t>(std::round(val)));
            break;
        case ActionId::SliderDdcVolume:
            lumawin_rust_set_ddc_volume(d.id, static_cast<uint8_t>(std::round(val)), 0);
            break;
        case ActionId::SliderLutContrast:
            lumawin_rust_set_lut(d.id, val, d.lut_gain, d.lut_gamma, d.lut_warmth);
            break;
        case ActionId::SliderLutGain:
            lumawin_rust_set_lut(d.id, d.lut_contrast, val, d.lut_gamma, d.lut_warmth);
            break;
        case ActionId::SliderLutGamma:
            lumawin_rust_set_lut(d.id, d.lut_contrast, d.lut_gain, val, d.lut_warmth);
            break;
        case ActionId::SliderLutWarmth:
            lumawin_rust_set_lut(d.id, d.lut_contrast, d.lut_gain, d.lut_gamma, val);
            break;
        case ActionId::SliderRgbR:
            lumawin_rust_set_ddc_rgb(d.id, static_cast<uint8_t>(std::round(val)), d.ddc_rgb_g, d.ddc_rgb_b);
            break;
        case ActionId::SliderRgbG:
            lumawin_rust_set_ddc_rgb(d.id, d.ddc_rgb_r, static_cast<uint8_t>(std::round(val)), d.ddc_rgb_b);
            break;
        case ActionId::SliderRgbB:
            lumawin_rust_set_ddc_rgb(d.id, d.ddc_rgb_r, d.ddc_rgb_g, static_cast<uint8_t>(std::round(val)));
            break;
        case ActionId::SliderWallpaperVol:
            lumawin_rust_set_wallpaper_opts(d.id, d.wallpaper_fit, d.wallpaper_speed, d.wallpaper_mute, val);
            break;
        default:
            break;
    }
    refresh_snapshot_and_theme();
    InvalidateRect(g_app.flyout_hwnd, nullptr, FALSE);
}

void trigger_action(const HitRegion& hr) {
    const LumaUiDisplayC* disp = (g_app.snap.display_count > 0 && g_app.selected_display < static_cast<int>(g_app.snap.display_count))
                                     ? &g_app.snap.displays[g_app.selected_display]
                                     : nullptr;

    switch (hr.action) {
        case ActionId::RefreshDisplays:
            lumawin_rust_refresh_displays();
            show_toast(trw(L"Список дисплеев обновлён", L"Displays refreshed"));
            break;
        case ActionId::NextDisplays:
        case ActionId::SelectDisplay:
            if (hr.param < 0 || static_cast<uint32_t>(hr.param) >= g_app.snap.display_count) return;
            g_app.selected_display = hr.param;
            g_app.scroll_y = 0.0f;
            break;
        case ActionId::SelectTab:
            g_app.active_tab = hr.param;
            g_app.scroll_y = 0.0f;
            break;
        case ActionId::ToggleSyncBrightness:
            lumawin_rust_set_sync_brightness(g_app.snap.sync_brightness ? 0 : 1);
            break;
        case ActionId::ApplyPreset:
            lumawin_rust_apply_preset(static_cast<uint8_t>(hr.param));
            poll_and_show_osd();
            show_toast(trw(L"Пресет применён", L"Preset applied"));
            break;
        case ActionId::ToggleHdr:
            if (disp && disp->hdr_supported) {
                lumawin_rust_set_hdr(disp->id, disp->hdr_enabled ? 0 : 1);
                poll_and_show_osd();
            } else {
                show_toast(trw(L"Монитор не поддерживает HDR", L"Display does not support HDR"), true);
            }
            break;
        case ActionId::SetRefreshRate:
            if (disp) {
                lumawin_rust_set_refresh_rate(disp->id, static_cast<uint32_t>(hr.param));
                show_toast(trw(L"Частота обновления изменена", L"Refresh rate updated"));
            }
            break;
        case ActionId::SetRotation:
            if (disp) {
                lumawin_rust_set_rotation(disp->id, static_cast<uint32_t>(hr.param));
            }
            break;
        case ActionId::MakePrimary:
            if (disp) {
                lumawin_rust_make_primary(disp->id);
                show_toast(trw(L"Назначен основным монитором", L"Set as main display"));
            }
            break;
        case ActionId::ToggleDimOnLock:
            if (disp) lumawin_rust_set_dim_on_lock(disp->id, disp->dim_on_lock ? 0 : 1);
            break;
        case ActionId::SetDdcInput:
            if (disp) {
                lumawin_rust_set_ddc_input(disp->id, static_cast<uint8_t>(hr.param));
                show_toast(trw(L"Команда переключения входа отправлена", L"Input switch command sent"));
            }
            break;
        case ActionId::StandbyDisplay:
            if (disp) {
                lumawin_rust_standby(disp->id);
                show_toast(trw(L"Монитор переведён в Standby", L"Display sent to standby"));
            }
            break;
        case ActionId::ResetLut:
            if (disp) {
                lumawin_rust_reset_lut(disp->id);
                show_toast(trw(L"Color LUT сброшен", L"Color LUT reset"));
            }
            break;
        case ActionId::ResetRgb:
            if (disp) {
                lumawin_rust_set_ddc_rgb(disp->id, 100, 100, 100);
                show_toast(trw(L"RGB Gain сброшен", L"RGB Gain reset"));
            }
            break;
        case ActionId::OpenConfig:
            lumawin_rust_open_config();
            break;
        case ActionId::ChooseWallpaper:
            if (disp) {
                std::string target_id(disp->id);
                wchar_t file_buf[32768]{};
                OPENFILENAMEW ofn{};
                ofn.lStructSize = sizeof(ofn);
                ofn.hwndOwner = g_app.flyout_hwnd;
                ofn.lpstrFilter = L"Video Files (*.mp4;*.mov;*.m4v;*.wmv;*.mkv)\0*.mp4;*.mov;*.m4v;*.wmv;*.mkv\0All Files (*.*)\0*.*\0";
                ofn.lpstrFile = file_buf;
                ofn.nMaxFile = 32768;
                ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
                g_app.modal_dialog_open = true;
                BOOL picked = GetOpenFileNameW(&ofn);
                g_app.modal_dialog_open = false;
                if (picked) {
                    std::string utf8 = wide_to_utf8(file_buf);
                    if (!utf8.empty()) {
                        lumawin_rust_set_wallpaper(target_id.c_str(), utf8.c_str());
                        show_toast(trw(L"Видео выбрано", L"Video selected"));
                    }
                } else if (CommDlgExtendedError()) {
                    show_toast(trw(L"Не удалось выбрать видео", L"File dialog failed"), true);
                }
            }
            break;
        case ActionId::ClearWallpaper:
            if (disp) {
                lumawin_rust_set_wallpaper(disp->id, "");
                show_toast(trw(L"Живые обои отключены", L"Live wallpaper cleared"));
            }
            break;
        case ActionId::SetWallpaperFit:
            if (disp) lumawin_rust_set_wallpaper_opts(disp->id, static_cast<uint8_t>(hr.param), disp->wallpaper_speed, disp->wallpaper_mute, disp->wallpaper_volume);
            break;
        case ActionId::SetWallpaperSpeed:
            if (disp) lumawin_rust_set_wallpaper_opts(disp->id, disp->wallpaper_fit, static_cast<float>(hr.param) / 100.0f, disp->wallpaper_mute, disp->wallpaper_volume);
            break;
        case ActionId::ToggleWallpaperMute:
            if (disp) lumawin_rust_set_wallpaper_opts(disp->id, disp->wallpaper_fit, disp->wallpaper_speed, disp->wallpaper_mute ? 0 : 1, disp->wallpaper_volume);
            break;
        case ActionId::TogglePauseFs:
            lumawin_rust_set_auto_pause(g_app.snap.pause_on_fullscreen ? 0 : 1, g_app.snap.pause_on_battery, g_app.snap.pause_on_lock);
            break;
        case ActionId::TogglePauseBat:
            lumawin_rust_set_auto_pause(g_app.snap.pause_on_fullscreen, g_app.snap.pause_on_battery ? 0 : 1, g_app.snap.pause_on_lock);
            break;
        case ActionId::TogglePauseLock:
            lumawin_rust_set_auto_pause(g_app.snap.pause_on_fullscreen, g_app.snap.pause_on_battery, g_app.snap.pause_on_lock ? 0 : 1);
            break;
        case ActionId::ToggleOsd:
            lumawin_rust_set_show_osd(g_app.snap.show_osd ? 0 : 1);
            break;
        case ActionId::CycleTheme:
            lumawin_rust_set_theme((g_app.snap.theme_mode + 1) % 3);
            break;
        case ActionId::ToggleAutostart:
            lumawin_rust_set_launch_at_login(g_app.snap.launch_at_login ? 0 : 1);
            break;
        case ActionId::DismissToast:
            g_app.toast_visible = false;
            break;
        case ActionId::QuitApp:
            PostQuitMessage(0);
            return;
        default:
            break;
    }

    refresh_snapshot_and_theme();
    InvalidateRect(g_app.flyout_hwnd, nullptr, FALSE);
}

void position_and_show_flyout() {
    refresh_snapshot_and_theme();

    POINT pt{};
    GetCursorPos(&pt);
    HMONITOR mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    MONITORINFO mi{};
    mi.cbSize = sizeof(mi);
    if (!GetMonitorInfoW(mon, &mi)) return;

    UINT dpi = monitor_dpi(mon, g_app.flyout_hwnd);
    g_app.dpi_scale = static_cast<float>(dpi) / 96.0f;

    int margin = static_cast<int>(std::round(12.0f * g_app.dpi_scale));

    const int max_w = std::max<int>(1, mi.rcWork.right - mi.rcWork.left - 2 * margin);
    const int max_h = std::max<int>(1, mi.rcWork.bottom - mi.rcWork.top - 2 * margin);
    g_app.dpi_scale = std::min({g_app.dpi_scale, max_w / FLYOUT_W, max_h / 300.0f});
    int pw = std::min(max_w, static_cast<int>(std::round(FLYOUT_W * g_app.dpi_scale)));
    int ph = std::min(max_h, static_cast<int>(std::round(FLYOUT_H * g_app.dpi_scale)));
    int x = pt.x - pw / 2;
    int min_x = mi.rcWork.left + margin;
    x = std::clamp(x, min_x, min_x + max_w - pw);
    int y = mi.rcWork.bottom - ph - margin;
    if (y < mi.rcWork.top + margin) y = mi.rcWork.top + margin;

    float scale = g_app.dpi_scale;
    SetWindowPos(g_app.flyout_hwnd, HWND_TOPMOST, x, y, pw, ph, SWP_SHOWWINDOW);
    g_app.dpi_scale = scale;
    if (g_app.flyout_rt) {
        g_app.flyout_rt->Resize(D2D1::SizeU(static_cast<UINT32>(pw), static_cast<UINT32>(ph)));
        g_app.flyout_rt->SetDpi(g_app.dpi_scale * 96, g_app.dpi_scale * 96);
    }
    SetForegroundWindow(g_app.flyout_hwnd);
    g_app.flyout_visible = true;
    InvalidateRect(g_app.flyout_hwnd, nullptr, FALSE);
}

void hide_flyout() {
    if (!g_app.flyout_visible) return;
    g_app.flyout_visible = false;
    if (GetCapture() == g_app.flyout_hwnd) ReleaseCapture();
    ShowWindow(g_app.flyout_hwnd, SW_HIDE);
    g_app.focus_index = -1;
    g_app.dragging_slider = false;
    g_app.hover_index = -1;
}

void show_tray_context_menu(HWND hwnd) {
    refresh_snapshot_and_theme();
    HMENU menu = CreatePopupMenu();
    if (!menu) return;

    AppendMenuW(menu, MF_STRING, MENU_SHOW, trw(L"Открыть LumaWin", L"Open LumaWin"));
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING | (g_app.snap.active_preset == 0 ? MF_CHECKED : 0), MENU_DAY, trw(L"Пресет: День", L"Preset: Day"));
    AppendMenuW(menu, MF_STRING | (g_app.snap.active_preset == 1 ? MF_CHECKED : 0), MENU_EVENING, trw(L"Пресет: Вечер", L"Preset: Evening"));
    AppendMenuW(menu, MF_STRING | (g_app.snap.active_preset == 2 ? MF_CHECKED : 0), MENU_GAMING, trw(L"Пресет: Игры", L"Preset: Gaming"));
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING | (g_app.snap.theme_mode == 0 ? MF_CHECKED : 0), MENU_THEME_SYS, trw(L"Тема: Системная", L"Theme: System"));
    AppendMenuW(menu, MF_STRING | (g_app.snap.theme_mode == 1 ? MF_CHECKED : 0), MENU_THEME_LIGHT, trw(L"Тема: Светлая", L"Theme: Light"));
    AppendMenuW(menu, MF_STRING | (g_app.snap.theme_mode == 2 ? MF_CHECKED : 0), MENU_THEME_DARK, trw(L"Тема: Тёмная", L"Theme: Dark"));
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING | (g_app.snap.launch_at_login ? MF_CHECKED : 0), MENU_AUTOSTART, trw(L"Запускать с Windows", L"Launch at Login"));
    AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
    AppendMenuW(menu, MF_STRING, MENU_QUIT, trw(L"Выйти", L"Quit LumaWin"));

    POINT pt{};
    GetCursorPos(&pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN, pt.x, pt.y, 0, hwnd, nullptr);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(menu);
}

LRESULT CALLBACK osd_wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
        case WM_PAINT: {
            PAINTSTRUCT ps{};
            BeginPaint(hwnd, &ps);
            paint_osd();
            EndPaint(hwnd, &ps);
            return 0;
        }
        case WM_DPICHANGED: {
            auto* rc = reinterpret_cast<const RECT*>(lp);
            SetWindowPos(hwnd, nullptr, rc->left, rc->top, rc->right-rc->left, rc->bottom-rc->top,
                         SWP_NOZORDER | SWP_NOACTIVATE);
            safe_release(g_app.osd_rt);
            InvalidateRect(hwnd, nullptr, FALSE);
            return 0;
        }
        case WM_TIMER:
            if (wp == TIMER_OSD_HIDE) {
                KillTimer(hwnd, TIMER_OSD_HIDE);
                ShowWindow(hwnd, SW_HIDE);
                g_app.osd_visible = false;
            }
            return 0;
        default:
            return DefWindowProcW(hwnd, msg, wp, lp);
    }
}

void scroll_to(HWND hwnd, float pos) {
    g_app.scroll_y = std::clamp(pos, 0.0f, g_app.max_scroll);
    g_app.hover_index = -1;
    InvalidateRect(hwnd, nullptr, FALSE);
}

LRESULT CALLBACK flyout_wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (g_app.taskbar_created && msg == g_app.taskbar_created) {
        g_app.tray_added = false;
        update_tray_icon_for_taskbar();
        return 0;
    }
    if (g_app.modal_dialog_open && (msg == WM_TRAYICON || msg == WM_HOTKEY || msg == WM_CLOSE)) return 0;
    switch (msg) {
        case WM_PAINT: {
            PAINTSTRUCT ps{};
            BeginPaint(hwnd, &ps);
            paint_flyout();
            EndPaint(hwnd, &ps);
            return 0;
        }
        case WM_ERASEBKGND:
            return 1;
        case WM_ACTIVATE:
            if (LOWORD(wp) == WA_INACTIVE && !g_app.dragging_slider && !g_app.modal_dialog_open) {
                hide_flyout();
            }
            return 0;
        case WM_DPICHANGED: {
            UINT dpi = HIWORD(wp);
            if (dpi > 0) {
                g_app.dpi_scale = static_cast<float>(dpi) / 96.0f;
                const RECT* suggested = reinterpret_cast<const RECT*>(lp);
                SetWindowPos(hwnd, nullptr, suggested->left, suggested->top,
                             suggested->right - suggested->left, suggested->bottom - suggested->top,
                             SWP_NOZORDER | SWP_NOACTIVATE);
                if (g_app.flyout_rt) {
                    g_app.flyout_rt->SetDpi(g_app.dpi_scale * 96, g_app.dpi_scale * 96);
                    g_app.flyout_rt->Resize(D2D1::SizeU(
                        static_cast<UINT32>(suggested->right - suggested->left),
                        static_cast<UINT32>(suggested->bottom - suggested->top)
                    ));
                }
                InvalidateRect(hwnd, nullptr, FALSE);
            }
            return 0;
        }
        case WM_MOUSEMOVE: {
            if (!g_app.tracking_mouse) {
                TRACKMOUSEEVENT tme{};
                tme.cbSize = sizeof(tme);
                tme.dwFlags = TME_LEAVE;
                tme.hwndTrack = hwnd;
                if (TrackMouseEvent(&tme)) g_app.tracking_mouse = true;
            }
            float mx = static_cast<float>(GET_X_LPARAM(lp)) / g_app.dpi_scale;
            float my = static_cast<float>(GET_Y_LPARAM(lp)) / g_app.dpi_scale;
            if (g_app.dragging_slider) {
                apply_slider_value(g_app.active_slider, mx);
                return 0;
            }
            int found = -1;
            for (int i = static_cast<int>(g_app.hits.size()) - 1; i >= 0; --i) {
                const auto& r = g_app.hits[i].rect;
                if (mx >= r.left && mx <= r.right && my >= r.top && my <= r.bottom) {
                    found = i;
                    break;
                }
            }
            if (found != g_app.hover_index) {
                g_app.hover_index = found;
                InvalidateRect(hwnd, nullptr, FALSE);
            }
            return 0;
        }
        case WM_MOUSELEAVE:
            g_app.tracking_mouse = false;
            if (g_app.hover_index != -1) {
                g_app.hover_index = -1;
                InvalidateRect(hwnd, nullptr, FALSE);
            }
            return 0;
        case WM_LBUTTONDOWN: {
            UpdateWindow(hwnd);
            g_app.focus_index = -1;
            float mx = static_cast<float>(GET_X_LPARAM(lp)) / g_app.dpi_scale;
            float my = static_cast<float>(GET_Y_LPARAM(lp)) / g_app.dpi_scale;
            for (int i = static_cast<int>(g_app.hits.size()) - 1; i >= 0; --i) {
                const auto hr = g_app.hits[i];
                if (mx >= hr.rect.left && mx <= hr.rect.right && my >= hr.rect.top && my <= hr.rect.bottom) {
                    if (hr.kind == ControlKind::Slider) {
                        g_app.dragging_slider = true;
                        g_app.active_slider = hr;
                        SetCapture(hwnd);
                        apply_slider_value(hr, mx);
                    } else {
                        trigger_action(hr);
                    }
                    return 0;
                }
            }
            return 0;
        }
        case WM_CAPTURECHANGED:
            g_app.dragging_slider = false;
            InvalidateRect(hwnd, nullptr, FALSE);
            return 0;
        case WM_CANCELMODE:
        case WM_LBUTTONUP:
            if (g_app.dragging_slider) {
                g_app.dragging_slider = false;
                ReleaseCapture();
            }
            return 0;
        case WM_MOUSEWHEEL: {
            if (g_app.dragging_slider) return 0;
            g_app.focus_index = -1;
            scroll_to(hwnd, g_app.scroll_y - GET_WHEEL_DELTA_WPARAM(wp) * (32.0f / WHEEL_DELTA));
            return 0;
        }
        case WM_KEYDOWN:
            UpdateWindow(hwnd);
            if (wp == VK_TAB && !g_app.hits.empty()) {
                const int count = static_cast<int>(g_app.hits.size());
                const bool reverse = (GetKeyState(VK_SHIFT) & 0x8000) != 0;
                int index = g_app.focus_index;
                if (index < 0 || index >= count) index = reverse ? 0 : -1;
                g_app.focus_index = (index + (reverse ? count-1 : 1)) % count;
                const auto& hit = g_app.hits[g_app.focus_index];
                if (hit.scrollable) {
                    const auto& clip = g_app.hit_clip_rect;
                    if (hit.full.top < clip.top + 3) scroll_to(hwnd, g_app.scroll_y + hit.full.top - clip.top - 3);
                    else if (hit.full.bottom > clip.bottom - 3) scroll_to(hwnd, g_app.scroll_y + hit.full.bottom - clip.bottom + 3);
                }
                InvalidateRect(hwnd, nullptr, FALSE);
                return 0;
            }
            if (wp == VK_PRIOR || wp == VK_NEXT || wp == VK_HOME || wp == VK_END) {
                g_app.focus_index = -1;
                const float page = std::max(32.0f, g_app.hit_clip_rect.bottom - g_app.hit_clip_rect.top - 32);
                scroll_to(hwnd, wp == VK_HOME ? 0 : wp == VK_END ? g_app.max_scroll :
                          g_app.scroll_y + (wp == VK_NEXT ? page : -page));
                return 0;
            }
            if (g_app.focus_index >= 0 && g_app.focus_index < static_cast<int>(g_app.hits.size())) {
                const auto hit = g_app.hits[g_app.focus_index];
                if (hit.kind != ControlKind::Slider && (wp == VK_RETURN || wp == VK_SPACE)) {
                    trigger_action(hit);
                    return 0;
                }
                if (hit.kind == ControlKind::Slider && (wp == VK_LEFT || wp == VK_RIGHT)) {
                    float step = hit.max_v > 1 ? 1.0f : 0.01f;
                    float t = (hit.cur_v + (wp == VK_LEFT ? -step : step) - hit.min_v) / (hit.max_v - hit.min_v);
                    apply_slider_value(hit, hit.rect.left + t * (hit.rect.right-hit.rect.left));
                    return 0;
                }
            }
            if (wp == VK_ESCAPE) {
                if (g_app.toast_visible) {
                    g_app.toast_visible = false;
                    InvalidateRect(hwnd, nullptr, FALSE);
                } else {
                    hide_flyout();
                }
                return 0;
            }
            if (wp == VK_F5) {
                lumawin_rust_refresh_displays();
                refresh_snapshot_and_theme();
                InvalidateRect(hwnd, nullptr, FALSE);
                return 0;
            }
            if (wp == '1' || wp == '2' || wp == '3') {
                g_app.focus_index = -1;
                g_app.active_tab = static_cast<int>(wp - '1');
                g_app.scroll_y = 0.0f;
                InvalidateRect(hwnd, nullptr, FALSE);
                return 0;
            }
            return 0;
        case WM_TRAYICON:
            if (lp == WM_LBUTTONUP) {
                if (g_app.flyout_visible) hide_flyout();
                else position_and_show_flyout();
            } else if (lp == WM_RBUTTONUP || lp == WM_CONTEXTMENU) {
                show_tray_context_menu(hwnd);
            }
            return 0;
        case WM_COMMAND: {
            switch (LOWORD(wp)) {
                case MENU_SHOW: position_and_show_flyout(); break;
                case MENU_DAY: lumawin_rust_apply_preset(0); poll_and_show_osd(); break;
                case MENU_EVENING: lumawin_rust_apply_preset(1); poll_and_show_osd(); break;
                case MENU_GAMING: lumawin_rust_apply_preset(2); poll_and_show_osd(); break;
                case MENU_THEME_SYS: lumawin_rust_set_theme(0); refresh_snapshot_and_theme(); break;
                case MENU_THEME_LIGHT: lumawin_rust_set_theme(1); refresh_snapshot_and_theme(); break;
                case MENU_THEME_DARK: lumawin_rust_set_theme(2); refresh_snapshot_and_theme(); break;
                case MENU_AUTOSTART: lumawin_rust_set_launch_at_login(g_app.snap.launch_at_login ? 0 : 1); break;
                case MENU_QUIT: PostQuitMessage(0); break;
                default: break;
            }
            refresh_snapshot_and_theme();
            if (g_app.flyout_visible) InvalidateRect(hwnd, nullptr, FALSE);
            return 0;
        }
        case WM_HOTKEY: {
            char dev[128]{};
            lumawin_get_monitor_under_cursor(dev, sizeof(dev));
            switch (static_cast<int>(wp)) {
                case HK_BRIGHT_UP:
                    lumawin_rust_step_brightness(dev, 0.05f);
                    poll_and_show_osd();
                    break;
                case HK_BRIGHT_DN:
                    lumawin_rust_step_brightness(dev, -0.05f);
                    poll_and_show_osd();
                    break;
                case HK_PRESET_DAY:
                    lumawin_rust_apply_preset(0);
                    poll_and_show_osd();
                    break;
                case HK_PRESET_EVE:
                    lumawin_rust_apply_preset(1);
                    poll_and_show_osd();
                    break;
                case HK_PRESET_GAME:
                    lumawin_rust_apply_preset(2);
                    poll_and_show_osd();
                    break;
                case HK_TOGGLE_UI:
                    if (g_app.flyout_visible) hide_flyout();
                    else position_and_show_flyout();
                    break;
                default:
                    break;
            }
            refresh_snapshot_and_theme();
            if (g_app.flyout_visible) {
                InvalidateRect(hwnd, nullptr, FALSE);
            }
            return 0;
        }
        case WM_TIMER:
            if (wp == TIMER_DISPLAY || wp == TIMER_SETTINGS) {
                KillTimer(hwnd, wp);
                if (wp == TIMER_DISPLAY) {
                    if (GetCapture() == hwnd) ReleaseCapture();
                    g_app.focus_index = -1;
                    lumawin_rust_refresh_displays();
                } else {
                    update_tray_icon_for_taskbar();
                }
                refresh_snapshot_and_theme();
                if (g_app.flyout_visible) InvalidateRect(hwnd, nullptr, FALSE);
            } else if (wp == TIMER_AUTOPAUSE) {
                if (!g_app.tray_added) update_tray_icon_for_taskbar();
                lumawin_rust_tick();
            } else if (wp == TIMER_TOAST_HIDE) {
                KillTimer(hwnd, TIMER_TOAST_HIDE);
                g_app.toast_visible = false;
                if (g_app.flyout_visible) InvalidateRect(hwnd, nullptr, FALSE);
            }
            return 0;
        case WM_DISPLAYCHANGE:
            // CCD/CDS can synchronously broadcast while Rust holds the engine.
            SetTimer(hwnd, TIMER_DISPLAY, 200, nullptr);
            return 0;
        case WM_THEMECHANGED:
        case WM_SYSCOLORCHANGE:
        case WM_SETTINGCHANGE:
            SetTimer(hwnd, TIMER_SETTINGS, 100, nullptr);
            return 0;
        case WM_CLOSE:
            hide_flyout();
            return 0;
        case WM_WTSSESSION_CHANGE:
            if (wp == WTS_SESSION_LOCK) lumawin_rust_on_lock(1);
            else if (wp == WTS_SESSION_UNLOCK) lumawin_rust_on_lock(0);
            return 0;
        case WM_DESTROY:
            PostQuitMessage(0);
            return 0;
        default:
            return DefWindowProcW(hwnd, msg, wp, lp);
    }
}

} // namespace

extern "C" int lumawin_run_ui(void) {
    // Prevent duplicate instances in System Tray
    HANDLE mutex = CreateMutexW(nullptr, TRUE, L"Local\\LumaWin_SingleInstance_v1");
    if (!mutex) return 1;
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        CloseHandle(mutex);
        return 0;
    }

    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    if (FAILED(CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED))) {
        if (mutex) CloseHandle(mutex);
        return 1;
    }

    g_app.hinst = GetModuleHandleW(nullptr);
    // Register Flyout & OSD window classes
    WNDCLASSEXW wc{};
    wc.cbSize = sizeof(wc);
    wc.style = CS_HREDRAW | CS_VREDRAW;
    wc.lpfnWndProc = flyout_wnd_proc;
    wc.hInstance = g_app.hinst;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = L"LumaWinFlyout";
    RegisterClassExW(&wc);

    WNDCLASSEXW owc{};
    owc.cbSize = sizeof(owc);
    owc.style = CS_HREDRAW | CS_VREDRAW;
    owc.lpfnWndProc = osd_wnd_proc;
    owc.hInstance = g_app.hinst;
    owc.lpszClassName = L"LumaWinOsd";
    RegisterClassExW(&owc);

    g_app.flyout_hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        L"LumaWinFlyout",
        L"LumaWin",
        WS_POPUP,
        0, 0,
        static_cast<int>(FLYOUT_W),
        static_cast<int>(FLYOUT_H),
        nullptr, nullptr, g_app.hinst, nullptr
    );

    g_app.osd_hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
        L"LumaWinOsd",
        L"LumaWin OSD",
        WS_POPUP,
        0, 0,
        static_cast<int>(OSD_W),
        static_cast<int>(OSD_H),
        nullptr, nullptr, g_app.hinst, nullptr
    );

    if (!g_app.flyout_hwnd || !g_app.osd_hwnd) {
        if (g_app.osd_hwnd) DestroyWindow(g_app.osd_hwnd);
        if (g_app.flyout_hwnd) DestroyWindow(g_app.flyout_hwnd);
        CoUninitialize();
        if (mutex) CloseHandle(mutex);
        return 1;
    }
    lumawin_rust_refresh_displays();
    refresh_snapshot_and_theme();

    // Register System Tray icon adapting automatically to SystemUsesLightTheme
    g_app.taskbar_created = RegisterWindowMessageW(L"TaskbarCreated");
    g_app.tray_icon = create_tray_icon(is_system_taskbar_light());
    g_app.nid.cbSize = sizeof(g_app.nid);
    g_app.nid.hWnd = g_app.flyout_hwnd;
    g_app.nid.uID = 1;
    g_app.nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    g_app.nid.uCallbackMessage = WM_TRAYICON;
    g_app.nid.hIcon = g_app.tray_icon;
    wcsncpy(g_app.nid.szTip, L"LumaWin — Display & Live Wallpapers", 127);
    g_app.nid.szTip[127] = L'\0';
    g_app.tray_added = Shell_NotifyIconW(NIM_ADD, &g_app.nid) != FALSE;

    // Session lock & periodic auto-pause tick (1.2s)
    if (!WTSRegisterSessionNotification(g_app.flyout_hwnd, NOTIFY_FOR_THIS_SESSION)) {
        show_toast(trw(L"Уведомления о блокировке недоступны", L"Session notifications unavailable"), true);
    }
    SetTimer(g_app.flyout_hwnd, TIMER_AUTOPAUSE, 1200, nullptr);

    if (g_app.snap.hotkeys_enabled) {
        struct Binding { int id; UINT key; };
        const Binding bindings[] = {{HK_BRIGHT_UP, VK_UP}, {HK_BRIGHT_DN, VK_DOWN}, {HK_PRESET_DAY, '1'},
                                    {HK_PRESET_EVE, '2'}, {HK_PRESET_GAME, '3'}, {HK_TOGGLE_UI, 'L'}};
        for (const auto& binding : bindings) {
            if (!RegisterHotKey(g_app.flyout_hwnd, binding.id, MOD_CONTROL | MOD_ALT, binding.key)) {
                show_toast(trw(L"Некоторые сочетания клавиш заняты", L"Some hotkeys are unavailable"), true);
            }
        }
    }

    // Open flyout on first launch so user sees LumaWin immediately
    position_and_show_flyout();

    MSG msg{};
    BOOL result;
    while ((result = GetMessageW(&msg, nullptr, 0, 0)) > 0) {
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    // Clean teardown
    for (int id : {HK_BRIGHT_UP, HK_BRIGHT_DN, HK_PRESET_DAY, HK_PRESET_EVE, HK_PRESET_GAME, HK_TOGGLE_UI}) {
        UnregisterHotKey(g_app.flyout_hwnd, id);
    }
    WTSUnRegisterSessionNotification(g_app.flyout_hwnd);
    if (g_app.tray_added) {
        Shell_NotifyIconW(NIM_DELETE, &g_app.nid);
        g_app.tray_added = false;
    }
    if (g_app.tray_icon) {
        DestroyIcon(g_app.tray_icon);
        g_app.tray_icon = nullptr;
    }

    lumawin_rust_shutdown();

    safe_release(g_app.flyout_rt);
    safe_release(g_app.osd_rt);
    safe_release(g_app.tf_title);
    safe_release(g_app.tf_strong);
    safe_release(g_app.tf_body);
    safe_release(g_app.tf_caption);
    safe_release(g_app.tf_caption_bold);
    safe_release(g_app.tf_center_body);
    safe_release(g_app.tf_center_caption);
    safe_release(g_app.tf_right_body);
    safe_release(g_app.tf_icon);
    safe_release(g_app.dwrite_factory);
    safe_release(g_app.d2d_factory);

    if (g_app.osd_hwnd) DestroyWindow(g_app.osd_hwnd);
    if (g_app.flyout_hwnd) DestroyWindow(g_app.flyout_hwnd);
    CoUninitialize();
    if (mutex) CloseHandle(mutex);
    return result == -1 ? 1 : 0;
}
