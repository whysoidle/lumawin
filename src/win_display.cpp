// Win32 Display Enumeration, DDC/CI (DXVA2), Windows HDR (CCD), Gamma LUT,
// Modes/Refresh/Rotation, Power/Fullscreen Detection, and Startup Registry.

#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <physicalmonitorenumerationapi.h>
#include <lowlevelmonitorconfigurationapi.h>
#include <shellapi.h>
#include <winioctl.h>
#include <ntddvdeo.h>
#include <map>
#include <cwchar>
#include <cstdlib>

#include <algorithm>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

#include "win_native.h"

namespace {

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

void copy_str(char* dst, size_t cap, const std::string& src) {
    if (cap == 0) return;
    size_t n = std::min(cap - 1, src.size());
    while (n && n < src.size() && (static_cast<unsigned char>(src[n]) & 0xC0) == 0x80) --n;
    std::memcpy(dst, src.data(), n);
    dst[n] = '\0';
}

uint32_t dm_orientation_to_deg(DWORD o) {
    switch (o) {
        case DMDO_90: return 90;
        case DMDO_180: return 180;
        case DMDO_270: return 270;
        default: return 0;
    }
}

DWORD deg_to_dm_orientation(uint32_t deg) {
    switch (deg % 360) {
        case 90: return DMDO_90;
        case 180: return DMDO_180;
        case 270: return DMDO_270;
        default: return DMDO_DEFAULT;
    }
}

struct CcdMonitorMeta {
    std::wstring gdi_device;
    std::string friendly_name;
    LUID adapter_id{};
    UINT32 target_id = 0;
    bool is_builtin = false;
    bool hdr_supported = false;
    bool hdr_enabled = false;
    bool hdr_v2 = false;
};

std::vector<CcdMonitorMeta> query_ccd_metadata() {
    std::vector<CcdMonitorMeta> result;
    std::vector<DISPLAYCONFIG_PATH_INFO> paths;
    for (int attempt = 0; attempt < 3; ++attempt) {
        UINT32 path_count = 0, mode_count = 0;
        if (GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &path_count, &mode_count) != ERROR_SUCCESS ||
            path_count == 0) return result;
        paths.resize(path_count);
        std::vector<DISPLAYCONFIG_MODE_INFO> modes(mode_count);
        LONG rc = QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &path_count, paths.data(),
                                     &mode_count, modes.data(), nullptr);
        if (rc == ERROR_INSUFFICIENT_BUFFER && attempt < 2) continue;
        if (rc != ERROR_SUCCESS) return result;
        paths.resize(path_count);
        break;
    }

    for (const auto& path : paths) {
        DISPLAYCONFIG_SOURCE_DEVICE_NAME src_name{};
        src_name.header.type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        src_name.header.size = sizeof(src_name);
        src_name.header.adapterId = path.sourceInfo.adapterId;
        src_name.header.id = path.sourceInfo.id;
        if (DisplayConfigGetDeviceInfo(&src_name.header) != ERROR_SUCCESS) {
            continue;
        }

        CcdMonitorMeta meta{};
        meta.gdi_device = src_name.viewGdiDeviceName;
        meta.adapter_id = path.targetInfo.adapterId;
        meta.target_id = path.targetInfo.id;
        meta.is_builtin = (path.targetInfo.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL ||
                           path.targetInfo.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS ||
                           path.targetInfo.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED ||
                           path.targetInfo.outputTechnology == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED);


        DISPLAYCONFIG_TARGET_DEVICE_NAME tgt_name{};
        tgt_name.header.type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        tgt_name.header.size = sizeof(tgt_name);
        tgt_name.header.adapterId = path.targetInfo.adapterId;
        tgt_name.header.id = path.targetInfo.id;
        if (DisplayConfigGetDeviceInfo(&tgt_name.header) == ERROR_SUCCESS) {
            meta.friendly_name = wide_to_utf8(tgt_name.monitorFriendlyDeviceName);
        }

        // Win11 24H2 separates WCG from HDR. Use the SDK wire layout also
        // with older MinGW headers that do not declare the newer request IDs.
        struct ColorInfo2 {
            DISPLAYCONFIG_DEVICE_INFO_HEADER header;
            UINT32 flags, encoding, bits, active_mode;
        } info{};
        static_assert(sizeof(ColorInfo2) == 36);
        info.header = {static_cast<DISPLAYCONFIG_DEVICE_INFO_TYPE>(15), sizeof(info),
                       meta.adapter_id, meta.target_id};
        if (DisplayConfigGetDeviceInfo(&info.header) == ERROR_SUCCESS) {
            meta.hdr_v2 = true;
            meta.hdr_supported = (info.flags & (1u << 4)) != 0;
            meta.hdr_enabled = info.active_mode == 2;
        } else {
            struct ColorInfo {
                DISPLAYCONFIG_DEVICE_INFO_HEADER header;
                UINT32 flags, encoding, bits;
            } adv{};
            adv.header = {static_cast<DISPLAYCONFIG_DEVICE_INFO_TYPE>(9), sizeof(adv),
                          meta.adapter_id, meta.target_id};
            if (DisplayConfigGetDeviceInfo(&adv.header) == ERROR_SUCCESS) {
                meta.hdr_supported = (adv.flags & 1u) && !(adv.flags & 0xcu);
                meta.hdr_enabled = (adv.flags & 2u) && !(adv.flags & 4u);
            }
        }

        result.push_back(std::move(meta));
    }
    return result;
}

HMONITOR find_hmonitor_by_device(const std::wstring& dev_name) {
    struct Ctx {
        const std::wstring* target;
        HMONITOR found;
    } ctx{&dev_name, nullptr};

    EnumDisplayMonitors(nullptr, nullptr, [](HMONITOR hmon, HDC, LPRECT, LPARAM lparam) -> BOOL {
        auto* c = reinterpret_cast<Ctx*>(lparam);
        MONITORINFOEXW mi{};
        mi.cbSize = sizeof(mi);
        if (GetMonitorInfoW(hmon, &mi)) {
            if (_wcsicmp(mi.szDevice, c->target->c_str()) == 0) {
                c->found = hmon;
                return FALSE;
            }
        }
        return TRUE;
    }, reinterpret_cast<LPARAM>(&ctx));

    return ctx.found;
}

// Laptop internal LCD brightness via standard Windows IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS
static_assert(sizeof(DISPLAY_BRIGHTNESS) == 3);

bool set_lcd_backlight_percent(uint8_t percent) {
    HANDLE h = CreateFileW(
        L"\\\\.\\LCD",
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        nullptr,
        OPEN_EXISTING,
        0,
        nullptr
    );
    if (h == INVALID_HANDLE_VALUE) return false;

    DISPLAY_BRIGHTNESS b{};
    b.ucDisplayPolicy = DISPLAYPOLICY_BOTH;
    int level = std::min<int>(percent, 100);
    UCHAR levels[256]{};
    DWORD returned = 0;
    if (DeviceIoControl(h, IOCTL_VIDEO_QUERY_SUPPORTED_BRIGHTNESS, nullptr, 0,
                        levels, sizeof(levels), &returned, nullptr) && returned && returned <= sizeof(levels)) {
        const auto best = std::min_element(levels, levels + returned, [level](int a, int b) {
            return std::abs(a - level) < std::abs(b - level);
        });
        if (*best <= 100) level = *best;
    }
    b.ucACBrightness = b.ucDCBrightness = static_cast<UCHAR>(level);
    BOOL ok = DeviceIoControl(h, IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS, &b, sizeof(b), nullptr, 0, &returned, nullptr);
    CloseHandle(h);
    return ok != FALSE;
}

int16_t get_lcd_backlight_percent() {
    HANDLE h = CreateFileW(
        L"\\\\.\\LCD",
        GENERIC_READ,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        nullptr,
        OPEN_EXISTING,
        0,
        nullptr
    );
    if (h == INVALID_HANDLE_VALUE) return -1;

    DISPLAY_BRIGHTNESS b{};
    DWORD returned = 0;
    BOOL ok = DeviceIoControl(h, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS, nullptr, 0, &b, sizeof(b), &returned, nullptr);
    CloseHandle(h);
    if (!ok || returned < sizeof(b) || b.ucACBrightness > 100 || b.ucDCBrightness > 100) return -1;
    SYSTEM_POWER_STATUS sps{};
    bool on_ac = !GetSystemPowerStatus(&sps) || sps.ACLineStatus != 0;
    return static_cast<int16_t>(on_ac ? b.ucACBrightness : b.ucDCBrightness);
}

// Single-threaded backend. Re-probe the raw VCP range after topology changes.
std::map<std::pair<std::wstring, BYTE>, DWORD> vcp_maxima;
constexpr DWORD scale_vcp(DWORD value, DWORD from, DWORD to) {
    return static_cast<DWORD>((static_cast<uint64_t>(value) * to + from / 2) / from);
}
static_assert(scale_vcp(50, 100, 255) == 128 && scale_vcp(128, 255, 100) == 50);

bool read_vcp_percent(HANDLE hphys, const wchar_t* device, BYTE vcp, int16_t& out_val) {
    DWORD cur = 0, max_v = 0;
    if (!GetVCPFeatureAndVCPFeatureReply(hphys, vcp, nullptr, &cur, &max_v)) {
        return false;
    }
    if (vcp == 0x60) {
        out_val = static_cast<int16_t>(cur & 0xFFu);
    } else {
        if (!max_v) max_v = 100;
        if (cur > max_v || max_v > 65535) return false;
        vcp_maxima[{device, vcp}] = max_v;
        out_val = static_cast<int16_t>(scale_vcp(cur, max_v, 100));
    }
    return true;
}

} // namespace

extern "C" {

uint32_t lumawin_enumerate_displays(LumaPhysicalDisplayC* out_buf, uint32_t max_count) {
    if (!out_buf || max_count == 0) return 0;

    vcp_maxima.clear();
    auto ccd_list = query_ccd_metadata();

    struct EnumCtx {
        LumaPhysicalDisplayC* buf;
        uint32_t max_count;
        uint32_t count;
        const std::vector<CcdMonitorMeta>* ccd;
    } ctx{out_buf, max_count, 0, &ccd_list};

    EnumDisplayMonitors(nullptr, nullptr, [](HMONITOR hmon, HDC, LPRECT, LPARAM lparam) -> BOOL {
        auto* c = reinterpret_cast<EnumCtx*>(lparam);
        if (c->count >= c->max_count) return FALSE;

        MONITORINFOEXW mi{};
        mi.cbSize = sizeof(mi);
        if (!GetMonitorInfoW(hmon, &mi)) return TRUE;

        LumaPhysicalDisplayC& d = c->buf[c->count];
        std::memset(&d, 0, sizeof(d));
        d.hw_brightness = -1;
        d.hw_contrast = -1;
        d.hw_volume = -1;
        d.hw_input = -1;
        d.hw_rgb_r = -1;
        d.hw_rgb_g = -1;
        d.hw_rgb_b = -1;

        std::string dev_utf8 = wide_to_utf8(mi.szDevice);
        copy_str(d.id, sizeof(d.id), dev_utf8);
        copy_str(d.device_name, sizeof(d.device_name), dev_utf8);
        d.is_primary = (mi.dwFlags & MONITORINFOF_PRIMARY) ? 1 : 0;
        d.left = mi.rcMonitor.left;
        d.top = mi.rcMonitor.top;
        d.width = mi.rcMonitor.right - mi.rcMonitor.left;
        d.height = mi.rcMonitor.bottom - mi.rcMonitor.top;

        // Match CCD metadata for friendly name, built-in status, HDR
        std::string friendly;
        for (const auto& m : *c->ccd) {
            if (_wcsicmp(m.gdi_device.c_str(), mi.szDevice) == 0) {
                friendly = m.friendly_name;
                d.is_builtin = m.is_builtin ? 1 : 0;
                d.hdr_supported = m.hdr_supported ? 1 : 0;
                d.hdr_enabled = m.hdr_enabled ? 1 : 0;
                break;
            }
        }
        if (friendly.empty()) {
            DISPLAY_DEVICEW dd{};
            dd.cb = sizeof(dd);
            if (EnumDisplayDevicesW(mi.szDevice, 0, &dd, 0) && dd.DeviceString[0]) {
                friendly = wide_to_utf8(dd.DeviceString);
            } else {
                friendly = dev_utf8;
            }
        }
        copy_str(d.friendly_name, sizeof(d.friendly_name), friendly);

        // Current mode
        DEVMODEW cur_dm{};
        cur_dm.dmSize = sizeof(cur_dm);
        if (EnumDisplaySettingsExW(mi.szDevice, ENUM_CURRENT_SETTINGS, &cur_dm, 0)) {
            d.current_mode.width = cur_dm.dmPelsWidth;
            d.current_mode.height = cur_dm.dmPelsHeight;
            d.current_mode.refresh_hz = cur_dm.dmDisplayFrequency;
            d.current_mode.orientation = dm_orientation_to_deg(cur_dm.dmDisplayOrientation);
        }

        // Enumerate unique supported modes
        std::vector<LumaModeC> unique_modes;
        DEVMODEW dm{};
        dm.dmSize = sizeof(dm);
        for (DWORD idx = 0; EnumDisplaySettingsExW(mi.szDevice, idx, &dm, 0); ++idx) {
            if (dm.dmBitsPerPel < 32 || dm.dmPelsWidth < 800 || dm.dmPelsHeight < 600) continue;
            LumaModeC m{dm.dmPelsWidth, dm.dmPelsHeight, dm.dmDisplayFrequency, dm_orientation_to_deg(dm.dmDisplayOrientation)};
            bool exists = false;
            for (const auto& ex : unique_modes) {
                if (ex.width == m.width && ex.height == m.height && ex.refresh_hz == m.refresh_hz && ex.orientation == m.orientation) {
                    exists = true;
                    break;
                }
            }
            if (!exists) unique_modes.push_back(m);
        }
        std::sort(unique_modes.begin(), unique_modes.end(), [](const LumaModeC& a, const LumaModeC& b) {
            if (a.width != b.width) return a.width > b.width;
            if (a.height != b.height) return a.height > b.height;
            return a.refresh_hz > b.refresh_hz;
        });
        // Keep current-resolution rates even with more than 64 EDID modes.
        std::stable_partition(unique_modes.begin(), unique_modes.end(), [&d](const LumaModeC& m) {
            return m.width == d.current_mode.width && m.height == d.current_mode.height &&
                   m.orientation == d.current_mode.orientation;
        });
        d.mode_count = static_cast<uint32_t>(std::min<size_t>(unique_modes.size(), LUMAWIN_MAX_MODES));
        for (uint32_t i = 0; i < d.mode_count; ++i) {
            d.modes[i] = unique_modes[i];
        }

        // Hardware brightness / DDC/CI probe
        if (d.is_builtin) {
            d.hw_brightness = get_lcd_backlight_percent();
        } else {
            DWORD phys_count = 0;
            if (GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &phys_count) && phys_count > 0) {
                std::vector<PHYSICAL_MONITOR> pms(phys_count);
                if (GetPhysicalMonitorsFromHMONITOR(hmon, phys_count, pms.data())) {
                    HANDLE hp = pms[0].hPhysicalMonitor;
                    int16_t val = -1;
                    if (read_vcp_percent(hp, mi.szDevice, 0x10, val)) {
                        d.ddc_available = 1;
                        d.hw_brightness = val;
                        if (read_vcp_percent(hp, mi.szDevice, 0x12, val)) d.hw_contrast = val;
                        if (read_vcp_percent(hp, mi.szDevice, 0x62, val)) d.hw_volume = val;
                        if (read_vcp_percent(hp, mi.szDevice, 0x60, val)) d.hw_input = val;
                        if (read_vcp_percent(hp, mi.szDevice, 0x16, val)) d.hw_rgb_r = val;
                        if (read_vcp_percent(hp, mi.szDevice, 0x18, val)) d.hw_rgb_g = val;
                        if (read_vcp_percent(hp, mi.szDevice, 0x1A, val)) d.hw_rgb_b = val;
                    }
                    DestroyPhysicalMonitors(phys_count, pms.data());
                }
            }
        }

        c->count++;
        return TRUE;
    }, reinterpret_cast<LPARAM>(&ctx));

    return ctx.count;
}

uint8_t lumawin_is_on_battery(void) {
    SYSTEM_POWER_STATUS sps{};
    if (!GetSystemPowerStatus(&sps)) return 0;
    return (sps.ACLineStatus == 0) ? 1 : 0;
}

uint8_t lumawin_is_fullscreen_on_monitor(const char* device_name) {
    if (!device_name || !*device_name) return 0;
    HWND fg = GetForegroundWindow();
    if (!fg || !IsWindowVisible(fg)) return 0;

    // Ignore desktop / shell windows (Progman, WorkerW, Shell_TrayWnd)
    wchar_t cls[64]{};
    GetClassNameW(fg, cls, 64);
    if (_wcsicmp(cls, L"Progman") == 0 ||
        _wcsicmp(cls, L"WorkerW") == 0 ||
        _wcsicmp(cls, L"Shell_TrayWnd") == 0 ||
        _wcsicmp(cls, L"LumaWinFlyout") == 0) {
        return 0;
    }

    HMONITOR mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONULL);
    if (!mon) return 0;

    MONITORINFOEXW mi{};
    mi.cbSize = sizeof(mi);
    if (!GetMonitorInfoW(mon, &mi)) return 0;

    std::wstring target = utf8_to_wide(device_name);
    if (_wcsicmp(mi.szDevice, target.c_str()) != 0) return 0;

    RECT wr{};
    if (!GetWindowRect(fg, &wr)) return 0;

    // Covers entire monitor rectangle (fullscreen game, borderless window, or fullscreen video)
    if (wr.left <= mi.rcMonitor.left &&
        wr.top <= mi.rcMonitor.top &&
        wr.right >= mi.rcMonitor.right &&
        wr.bottom >= mi.rcMonitor.bottom) {
        return 1;
    }

    // Also check shell Direct3D fullscreen notification state
    QUERY_USER_NOTIFICATION_STATE quns = QUNS_ACCEPTS_NOTIFICATIONS;
    if (SUCCEEDED(SHQueryUserNotificationState(&quns))) {
        if (quns == QUNS_RUNNING_D3D_FULL_SCREEN) {
            return 1;
        }
    }
    return 0;
}

uint8_t lumawin_set_ddc_vcp(const char* device_name, uint8_t vcp_code, uint16_t value) {
    if (!device_name || !*device_name) return 0;
    HMONITOR hmon = find_hmonitor_by_device(utf8_to_wide(device_name));
    if (!hmon) return 0;

    DWORD phys_count = 0;
    if (!GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &phys_count) || phys_count == 0) {
        return 0;
    }
    std::vector<PHYSICAL_MONITOR> pms(phys_count);
    if (!GetPhysicalMonitorsFromHMONITOR(hmon, phys_count, pms.data())) {
        return 0;
    }
    DWORD raw = value;
    if (vcp_code != 0x60 && vcp_code != 0xD6) {
        const auto it = vcp_maxima.find({utf8_to_wide(device_name), vcp_code});
        if (it == vcp_maxima.end() || value > 100) {
            DestroyPhysicalMonitors(phys_count, pms.data());
            return 0;
        }
        raw = scale_vcp(value, 100, it->second);
    }
    BOOL ok = SetVCPFeature(pms[0].hPhysicalMonitor, vcp_code, raw);
    DestroyPhysicalMonitors(phys_count, pms.data());
    return ok ? 1 : 0;
}

uint8_t lumawin_set_hw_brightness(const char* device_name, uint8_t is_builtin, uint8_t percent) {
    if (!device_name || !*device_name) return 0;
    if (is_builtin) {
        return set_lcd_backlight_percent(percent) ? 1 : 0;
    }
    return lumawin_set_ddc_vcp(device_name, 0x10, percent > 100 ? 100 : percent);
}

uint8_t lumawin_set_gamma_ramp(const char* device_name, const uint16_t* red256, const uint16_t* green256, const uint16_t* blue256) {
    if (!device_name || !*device_name || !red256 || !green256 || !blue256) return 0;
    std::wstring dev = utf8_to_wide(device_name);
    HDC hdc = CreateDCW(L"DISPLAY", dev.c_str(), nullptr, nullptr);
    if (!hdc) return 0;

    WORD ramp[3][256];
    std::memcpy(ramp[0], red256, 256 * sizeof(WORD));
    std::memcpy(ramp[1], green256, 256 * sizeof(WORD));
    std::memcpy(ramp[2], blue256, 256 * sizeof(WORD));

    BOOL ok = SetDeviceGammaRamp(hdc, ramp);
    DeleteDC(hdc);
    return ok ? 1 : 0;
}

uint8_t lumawin_set_hdr(const char* device_name, uint8_t enabled) {
    if (!device_name || !*device_name) return 0;
    std::wstring dev = utf8_to_wide(device_name);
    auto ccd_list = query_ccd_metadata();
    for (const auto& m : ccd_list) {
        if (_wcsicmp(m.gdi_device.c_str(), dev.c_str()) == 0) {
            if (!m.hdr_supported) return 0;
            // SET_HDR_STATE and legacy SET_ADVANCED_COLOR_STATE share this layout.
            struct SetColor { DISPLAYCONFIG_DEVICE_INFO_HEADER header; UINT32 value; } req{};
            req.header.type = static_cast<DISPLAYCONFIG_DEVICE_INFO_TYPE>(m.hdr_v2 ? 16 : 10);
            req.header.size = sizeof(req);
            req.header.adapterId = m.adapter_id;
            req.header.id = m.target_id;
            req.value = enabled ? 1u : 0u;
            return DisplayConfigSetDeviceInfo(&req.header) == ERROR_SUCCESS ? 1 : 0;
        }
    }
    return 0;
}

uint8_t lumawin_set_display_mode(const char* device_name, uint32_t width, uint32_t height, uint32_t refresh_hz, uint32_t orientation) {
    if (!device_name || !*device_name) return 0;
    std::wstring dev = utf8_to_wide(device_name);
    DEVMODEW dm{};
    dm.dmSize = sizeof(dm);
    if (!EnumDisplaySettingsExW(dev.c_str(), ENUM_CURRENT_SETTINGS, &dm, 0)) {
        return 0;
    }
    if (!width || !height || orientation > 270 || orientation % 90) return 0;
    dm.dmPelsWidth = width;
    dm.dmPelsHeight = height;
    dm.dmDisplayFrequency = refresh_hz;
    dm.dmDisplayOrientation = deg_to_dm_orientation(orientation);
    dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY | DM_DISPLAYORIENTATION;

    if (ChangeDisplaySettingsExW(dev.c_str(), &dm, nullptr, CDS_TEST, nullptr) != DISP_CHANGE_SUCCESSFUL) return 0;
    LONG rc = ChangeDisplaySettingsExW(dev.c_str(), &dm, nullptr, CDS_UPDATEREGISTRY, nullptr);
    return (rc == DISP_CHANGE_SUCCESSFUL) ? 1 : 0;
}

uint8_t lumawin_set_primary_display(const char* device_name) {
    if (!device_name || !*device_name) return 0;
    std::wstring target = utf8_to_wide(device_name);

    DEVMODEW target_dm{};
    target_dm.dmSize = sizeof(target_dm);
    if (!EnumDisplaySettingsExW(target.c_str(), ENUM_CURRENT_SETTINGS, &target_dm, 0)) {
        return 0;
    }
    LONG off_x = target_dm.dmPosition.x;
    LONG off_y = target_dm.dmPosition.y;
    if (off_x == 0 && off_y == 0) return 1; // Already primary

    // Capture the complete layout before staging any registry changes.
    struct Move { std::wstring name; DEVMODEW before, after; bool primary, target; };
    std::vector<Move> moves;
    DISPLAY_DEVICEW dd{};
    dd.cb = sizeof(dd);
    for (DWORD i = 0; EnumDisplayDevicesW(nullptr, i, &dd, 0); ++i) {
        if (!(dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP)) continue;
        Move m{};
        m.name = dd.DeviceName;
        m.primary = (dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE) != 0;
        m.target = _wcsicmp(dd.DeviceName, target.c_str()) == 0;
        m.before.dmSize = sizeof(DEVMODEW);
        if (!EnumDisplaySettingsExW(dd.DeviceName, ENUM_CURRENT_SETTINGS, &m.before, 0)) return 0;
        m.before.dmFields = DM_POSITION;
        m.after = m.before;
        m.after.dmPosition.x -= off_x;
        m.after.dmPosition.y -= off_y;
        moves.push_back(m);
    }
    if (std::none_of(moves.begin(), moves.end(), [](const Move& m) { return m.target; })) return 0;
    auto stage = [](const std::wstring& name, DEVMODEW& dm, bool primary) {
        DWORD flags = CDS_UPDATEREGISTRY | CDS_NORESET | (primary ? CDS_SET_PRIMARY : 0);
        return ChangeDisplaySettingsExW(name.c_str(), &dm, nullptr, flags, nullptr) == DISP_CHANGE_SUCCESSFUL;
    };
    bool staged = true;
    for (auto& m : moves) {
        if (!stage(m.name, m.after, m.target)) { staged = false; break; }
    }
    if (staged && ChangeDisplaySettingsExW(nullptr, nullptr, nullptr, 0, nullptr) == DISP_CHANGE_SUCCESSFUL)
        return 1;
    for (auto& m : moves) {
        if (!stage(m.name, m.before, m.primary)) OutputDebugStringW(L"LumaWin: layout rollback failed");
    }
    ChangeDisplaySettingsExW(nullptr, nullptr, nullptr, 0, nullptr);
    return 0;
}

uint8_t lumawin_get_launch_at_login(void) {
    HKEY key = nullptr;
    if (RegOpenKeyExW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Run", 0, KEY_QUERY_VALUE, &key) != ERROR_SUCCESS) {
        return 0;
    }
    wchar_t value[MAX_PATH + 1]{};
    DWORD type = 0, sz = sizeof(value);
    LONG rc = RegQueryValueExW(key, L"LumaWin", nullptr, &type, reinterpret_cast<BYTE*>(value), &sz);
    RegCloseKey(key);
    if (rc != ERROR_SUCCESS || type != REG_SZ || sz < sizeof(wchar_t) ||
        sz % sizeof(wchar_t) || value[sz / sizeof(wchar_t) - 1] != 0) return 0;
    wchar_t exe[MAX_PATH]{};
    DWORD length = GetModuleFileNameW(nullptr, exe, MAX_PATH);
    if (!length || length >= MAX_PATH) return 0;
    const std::wstring expected = std::wstring(L"\"") + exe + L"\"";
    return _wcsicmp(value, expected.c_str()) == 0 || _wcsicmp(value, exe) == 0;
}

uint8_t lumawin_set_launch_at_login(uint8_t enabled) {
    HKEY key = nullptr;
    if (RegCreateKeyExW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Run", 0, nullptr, 0, KEY_SET_VALUE, nullptr, &key, nullptr) != ERROR_SUCCESS) {
        return 0;
    }
    LONG rc = ERROR_SUCCESS;
    if (enabled) {
        wchar_t exe_path[MAX_PATH]{};
        DWORD len = GetModuleFileNameW(nullptr, exe_path, MAX_PATH);
        if (len == 0 || len + 2 >= MAX_PATH) {
            RegCloseKey(key);
            return 0;
        }
        std::wstring quoted = L"\"";
        quoted += exe_path;
        quoted += L"\"";
        rc = RegSetValueExW(
            key,
            L"LumaWin",
            0,
            REG_SZ,
            reinterpret_cast<const BYTE*>(quoted.c_str()),
            static_cast<DWORD>((quoted.size() + 1) * sizeof(wchar_t))
        );
    } else {
        rc = RegDeleteValueW(key, L"LumaWin");
        if (rc == ERROR_FILE_NOT_FOUND) rc = ERROR_SUCCESS;
    }
    RegCloseKey(key);
    return (rc == ERROR_SUCCESS) ? 1 : 0;
}

uint8_t lumawin_get_monitor_under_cursor(char* out_device, uint32_t cap) {
    if (!out_device || cap == 0) return 0;
    POINT pt{};
    if (!GetCursorPos(&pt)) return 0;
    HMONITOR mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    if (!mon) return 0;
    MONITORINFOEXW mi{};
    mi.cbSize = sizeof(mi);
    if (!GetMonitorInfoW(mon, &mi)) return 0;
    copy_str(out_device, cap, wide_to_utf8(mi.szDevice));
    return 1;
}

void lumawin_open_config_folder(const char* folder_utf8) {
    if (!folder_utf8 || !*folder_utf8) return;
    std::wstring w = utf8_to_wide(folder_utf8);
    ShellExecuteW(nullptr, L"open", w.c_str(), nullptr, nullptr, SW_SHOWNORMAL);
}

} // extern "C"
