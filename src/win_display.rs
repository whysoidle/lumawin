//! 100% pure Rust Windows 11 display backend using the official Microsoft `windows` crate.
//!
//! Handles monitor enumeration, CCD friendly names & Win11 24H2 HDR v2/v1,
//! DDC/CI (DXVA2) with per-VCP range scaling, internal LCD IOCTL backlight,
//! 16-bit GDI Gamma LUT, display modes/refresh/rotation with `CDS_TEST`,
//! primary display switching with layout rollback, fullscreen/battery detection,
//! and `HKCU\...\Run` startup registration.

#![cfg(target_os = "windows")]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;

use windows::Win32::Devices::Display::{
    DISPLAY_BRIGHTNESS, DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_DEVICE_INFO_TYPE, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
    DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME, DISPLAYPOLICY_AC,
    DISPLAYPOLICY_DC, DestroyPhysicalMonitors, DisplayConfigGetDeviceInfo,
    DisplayConfigSetDeviceInfo, GetDisplayConfigBufferSizes,
    GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR,
    GetVCPFeatureAndVCPFeatureReply, IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
    IOCTL_VIDEO_QUERY_SUPPORTED_BRIGHTNESS, IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS, PHYSICAL_MONITOR,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig, SetVCPFeature,
};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HANDLE, HWND, LPARAM, LUID, POINT, RECT,
};
use windows::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};
use windows::Win32::Graphics::Gdi::{
    CDS_NORESET, CDS_SET_PRIMARY, CDS_TEST, CDS_UPDATEREGISTRY, ChangeDisplaySettingsExW,
    CreateDCW, DEVMODEW, DISP_CHANGE_SUCCESSFUL, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
    DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, DM_DISPLAYFREQUENCY, DM_DISPLAYORIENTATION,
    DM_PELSHEIGHT, DM_PELSWIDTH, DM_POSITION, DMDO_90, DMDO_180, DMDO_270, DMDO_DEFAULT, DeleteDC,
    ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE, EnumDisplayDevicesW, EnumDisplayMonitors,
    EnumDisplaySettingsExW, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTONULL, MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{
    QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowRect, IsWindowVisible,
    MONITORINFOF_PRIMARY, SW_SHOWNORMAL,
};
use windows_core::{BOOL, PCWSTR, w};

use crate::config::DisplayMode;
use crate::engine::{DisplayBackend, PhysicalDisplay, WallpaperSpec};
use crate::lut::GammaRamp;
use crate::win_wallpaper::WallpaperManager;

const RUN_COMMAND_LIMIT: usize = 260;
const GENERIC_READ_FLAG: u32 = 0x8000_0000;
const GENERIC_WRITE_FLAG: u32 = 0x4000_0000;
const ERROR_FILE_NOT_FOUND_CODE: u32 = 2;

#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetDeviceGammaRamp(hdc: HDC, lp_ramp: *const c_void) -> BOOL;
}

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn wide_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

fn dm_orientation_to_deg(o: u32) -> u32 {
    if o == DMDO_90.0 {
        90
    } else if o == DMDO_180.0 {
        180
    } else if o == DMDO_270.0 {
        270
    } else {
        0
    }
}

fn deg_to_dm_orientation(deg: u32) -> u32 {
    match deg % 360 {
        90 => DMDO_90.0,
        180 => DMDO_180.0,
        270 => DMDO_270.0,
        _ => DMDO_DEFAULT.0,
    }
}

const fn scale_vcp(value: u32, from: u32, to: u32) -> u32 {
    ((value as u64 * to as u64 + (from as u64) / 2) / from as u64) as u32
}

const _: () = assert!(scale_vcp(50, 100, 255) == 128 && scale_vcp(128, 255, 100) == 50);

#[repr(C)]
struct ColorInfoV2 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits: u32,
    active_mode: u32,
}
// windows 0.61 lacks the 24H2 packet types. Check the common layouts against
// the SDK bindings and use the newer packet only when the query succeeds.
const GET_ADVANCED_COLOR_INFO_2: DISPLAYCONFIG_DEVICE_INFO_TYPE =
    DISPLAYCONFIG_DEVICE_INFO_TYPE(15);
const SET_HDR_STATE: DISPLAYCONFIG_DEVICE_INFO_TYPE = DISPLAYCONFIG_DEVICE_INFO_TYPE(16);
const _: () = {
    assert!(size_of::<ColorInfoV2>() == 36);
    assert!(size_of::<ColorInfoV1>() == size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>());
    assert!(size_of::<SetColorState>() == size_of::<DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE>());
};

fn hdr_state(flags: u32, active_mode: Option<u32>) -> (bool, bool) {
    const POLICY_LIMIT: u32 = 1 << 3;
    if let Some(mode) = active_mode {
        // User preference may be enabled even when HDR is currently inactive.
        const HDR_SUPPORTED: u32 = 1 << 4;
        const MODE_HDR: u32 = 2;
        (
            flags & HDR_SUPPORTED != 0 && flags & POLICY_LIMIT == 0,
            mode == MODE_HDR,
        )
    } else {
        const WIDE_COLOR_ENFORCED: u32 = 1 << 2;
        (
            flags & 1 != 0 && flags & (WIDE_COLOR_ENFORCED | POLICY_LIMIT) == 0,
            flags & 2 != 0 && flags & WIDE_COLOR_ENFORCED == 0,
        )
    }
}

#[repr(C)]
struct ColorInfoV1 {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    flags: u32,
    encoding: u32,
    bits: u32,
}

#[repr(C)]
struct SetColorState {
    header: DISPLAYCONFIG_DEVICE_INFO_HEADER,
    value: u32,
}

struct CcdMonitorMeta {
    gdi_device: String,
    friendly_name: String,
    adapter_id: LUID,
    target_id: u32,
    is_builtin: bool,
    hdr_supported: bool,
    hdr_enabled: bool,
    hdr_v2: bool,
}

fn query_ccd_metadata() -> Vec<CcdMonitorMeta> {
    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();
    for attempt in 0..3 {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        let sz_rc = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if sz_rc != ERROR_SUCCESS || path_count == 0 {
            return Vec::new();
        }
        paths.resize(path_count as usize, unsafe { zeroed() });
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> =
            vec![unsafe { zeroed() }; mode_count as usize];
        let q_rc = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if q_rc == ERROR_INSUFFICIENT_BUFFER && attempt < 2 {
            continue;
        }
        if q_rc != ERROR_SUCCESS {
            return Vec::new();
        }
        paths.truncate(path_count as usize);
        break;
    }

    let mut result = Vec::with_capacity(paths.len());
    for path in &paths {
        let mut src_name: DISPLAYCONFIG_SOURCE_DEVICE_NAME = unsafe { zeroed() };
        src_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        src_name.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
        src_name.header.adapterId = path.sourceInfo.adapterId;
        src_name.header.id = path.sourceInfo.id;
        if unsafe { DisplayConfigGetDeviceInfo(&raw mut src_name.header) } != ERROR_SUCCESS.0 as i32
        {
            continue;
        }

        let tech = path.targetInfo.outputTechnology;
        let is_builtin = tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
            || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
            || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
            || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED;

        let mut friendly_name = String::new();
        let mut tgt_name: DISPLAYCONFIG_TARGET_DEVICE_NAME = unsafe { zeroed() };
        tgt_name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
        tgt_name.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
        tgt_name.header.adapterId = path.targetInfo.adapterId;
        tgt_name.header.id = path.targetInfo.id;
        if unsafe { DisplayConfigGetDeviceInfo(&raw mut tgt_name.header) } == ERROR_SUCCESS.0 as i32
        {
            friendly_name = wide_slice_to_string(&tgt_name.monitorFriendlyDeviceName);
        }

        // Win11 24H2 separates WCG from HDR (type 15/16); fallback to legacy (type 9/10).
        let mut hdr_v2 = false;
        let mut hdr_supported = false;
        let mut hdr_enabled = false;

        let mut info2 = ColorInfoV2 {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: GET_ADVANCED_COLOR_INFO_2,
                size: size_of::<ColorInfoV2>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            flags: 0,
            encoding: 0,
            bits: 0,
            active_mode: 0,
        };
        if unsafe { DisplayConfigGetDeviceInfo(&raw mut info2.header) } == ERROR_SUCCESS.0 as i32 {
            hdr_v2 = true;
            (hdr_supported, hdr_enabled) = hdr_state(info2.flags, Some(info2.active_mode));
        } else {
            let mut info1 = ColorInfoV1 {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
                    size: size_of::<ColorInfoV1>() as u32,
                    adapterId: path.targetInfo.adapterId,
                    id: path.targetInfo.id,
                },
                flags: 0,
                encoding: 0,
                bits: 0,
            };
            if unsafe { DisplayConfigGetDeviceInfo(&raw mut info1.header) }
                == ERROR_SUCCESS.0 as i32
            {
                (hdr_supported, hdr_enabled) = hdr_state(info1.flags, None);
            }
        }

        result.push(CcdMonitorMeta {
            gdi_device: wide_slice_to_string(&src_name.viewGdiDeviceName),
            friendly_name,
            adapter_id: path.targetInfo.adapterId,
            target_id: path.targetInfo.id,
            is_builtin,
            hdr_supported,
            hdr_enabled,
            hdr_v2,
        });
    }
    result
}

fn find_hmonitor_by_device(dev_name: &str) -> Option<HMONITOR> {
    struct Ctx<'a> {
        target: &'a str,
        found: Option<HMONITOR>,
    }

    unsafe extern "system" fn callback(
        hmon: HMONITOR,
        _: HDC,
        _: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx<'_>) };
        let mut mi: MONITORINFOEXW = unsafe { zeroed() };
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { GetMonitorInfoW(hmon, &raw mut mi.monitorInfo) }.as_bool() {
            let name = wide_slice_to_string(&mi.szDevice);
            if name.eq_ignore_ascii_case(ctx.target) {
                ctx.found = Some(hmon);
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut ctx = Ctx {
        target: dev_name,
        found: None,
    };
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(callback),
            LPARAM(&mut ctx as *mut Ctx<'_> as isize),
        );
    }
    ctx.found
}

fn lcd_level(levels: &[u8], percent: u8) -> Option<u8> {
    levels
        .iter()
        .copied()
        .filter(|&level| level <= 100)
        .min_by_key(|level| level.abs_diff(percent.min(100)))
}

fn set_lcd_backlight_percent(percent: u8) -> bool {
    let Ok(h) = (unsafe {
        CreateFileW(
            w!("\\\\.\\LCD"),
            GENERIC_READ_FLAG | GENERIC_WRITE_FLAG,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }) else {
        return false;
    };

    let mut levels = [0u8; 256];
    let mut returned = 0u32;
    let queried = unsafe {
        DeviceIoControl(
            h,
            IOCTL_VIDEO_QUERY_SUPPORTED_BRIGHTNESS,
            None,
            0,
            Some(levels.as_mut_ptr() as *mut c_void),
            levels.len() as u32,
            Some(&mut returned),
            None,
        )
    };
    // IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS requires a previously advertised level.
    let Some(level) = levels
        .get(..returned as usize)
        .filter(|_| queried.is_ok())
        .and_then(|levels| lcd_level(levels, percent))
    else {
        unsafe {
            let _ = CloseHandle(h);
        }
        return false;
    };

    let b = DISPLAY_BRIGHTNESS {
        ucDisplayPolicy: (DISPLAYPOLICY_AC | DISPLAYPOLICY_DC) as u8,
        ucACBrightness: level,
        ucDCBrightness: level,
    };
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_VIDEO_SET_DISPLAY_BRIGHTNESS,
            Some(&b as *const DISPLAY_BRIGHTNESS as *const c_void),
            size_of::<DISPLAY_BRIGHTNESS>() as u32,
            None,
            0,
            Some(&mut returned),
            None,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    ok
}

fn get_lcd_backlight_percent() -> Option<u8> {
    let Ok(h) = (unsafe {
        CreateFileW(
            w!("\\\\.\\LCD"),
            GENERIC_READ_FLAG,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    }) else {
        return None;
    };

    let mut b = DISPLAY_BRIGHTNESS::default();
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_VIDEO_QUERY_DISPLAY_BRIGHTNESS,
            None,
            0,
            Some(&mut b as *mut DISPLAY_BRIGHTNESS as *mut c_void),
            size_of::<DISPLAY_BRIGHTNESS>() as u32,
            Some(&mut returned),
            None,
        )
    }
    .is_ok();
    unsafe {
        let _ = CloseHandle(h);
    }
    if !ok || (returned as usize) < size_of::<DISPLAY_BRIGHTNESS>() {
        return None;
    }

    let mut sps = SYSTEM_POWER_STATUS::default();
    let on_ac = unsafe { GetSystemPowerStatus(&mut sps) }.is_err() || sps.ACLineStatus != 0;
    let level = if on_ac {
        b.ucACBrightness
    } else {
        b.ucDCBrightness
    };
    (level <= 100).then_some(level)
}

pub fn get_monitor_under_cursor() -> Option<String> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok()? };
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if hmon.0.is_null() {
        return None;
    }
    let mut mi: MONITORINFOEXW = unsafe { zeroed() };
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(hmon, &raw mut mi.monitorInfo) }.as_bool() {
        return None;
    }
    Some(wide_slice_to_string(&mi.szDevice))
}

pub fn open_config_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let wide = to_wide_null(&dir.to_string_lossy());
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

// The public ID is a GDI source. A clone group has no unambiguous per-panel target.
struct PhysicalMonitor([PHYSICAL_MONITOR; 1]);

impl PhysicalMonitor {
    fn open(hmon: HMONITOR) -> Option<Self> {
        let mut count = 0;
        unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count) }.ok()?;
        if count != 1 {
            return None;
        }
        let mut monitors = [PHYSICAL_MONITOR::default()];
        unsafe { GetPhysicalMonitorsFromHMONITOR(hmon, &mut monitors) }.ok()?;
        Some(Self(monitors))
    }

    fn handle(&self) -> HANDLE {
        self.0[0].hPhysicalMonitor
    }
}

impl Drop for PhysicalMonitor {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyPhysicalMonitors(&self.0);
        }
    }
}

fn read_vcp(handle: HANDLE, code: u8) -> Option<(u32, u32)> {
    let (mut current, mut max) = (0, 0);
    if unsafe { GetVCPFeatureAndVCPFeatureReply(handle, code, None, &mut current, Some(&mut max)) }
        == 0
    {
        return None;
    }
    if code == 0x60 {
        // Non-continuous input selection has no defined maximum.
        return Some((current & 0xff, 0));
    }
    (max != 0 && max <= u16::MAX as u32 && current <= max).then_some((current, max))
}

#[derive(Debug, PartialEq, Eq)]
enum RgbResult {
    Applied,
    Rejected,
    RollbackFailed,
}

fn apply_rgb(
    rgb: [u8; 3],
    mut read: impl FnMut(u8) -> Option<(u32, u32)>,
    mut write: impl FnMut(u8, u32) -> bool,
) -> RgbResult {
    let codes = [0x16, 0x18, 0x1A];
    // Validate every channel before the first write. Keep the exact raw values
    // for rollback so a failed update cannot introduce rounding drift.
    let mut before = [(0, 0); 3];
    for (i, code) in codes.iter().enumerate() {
        let Some(state) = read(*code) else {
            return RgbResult::Rejected;
        };
        before[i] = state;
    }
    for (i, code) in codes.iter().enumerate() {
        let raw = scale_vcp(rgb[i].min(100) as u32, 100, before[i].1);
        if !write(*code, raw) {
            let mut result = RgbResult::Rejected;
            for j in (0..i).rev() {
                if !write(codes[j], before[j].0) {
                    result = RgbResult::RollbackFailed;
                }
            }
            return result;
        }
    }
    RgbResult::Applied
}

fn quote_run_path(exe: &[u16]) -> Option<Vec<u16>> {
    if exe.is_empty() || exe.len() + 2 > RUN_COMMAND_LIMIT {
        return None;
    }
    let quote = b'"' as u16;
    Some([&[quote][..], exe, &[quote, 0]].concat())
}

fn run_command() -> Option<Vec<u16>> {
    let mut exe = [0u16; RUN_COMMAND_LIMIT + 1];
    let len = unsafe { GetModuleFileNameW(None, &mut exe) } as usize;
    quote_run_path(exe.get(..len)?)
}

pub struct WinDisplayBackend {
    vcp_maxima: RefCell<BTreeMap<(String, u8), u32>>,
    wallpapers: WallpaperManager,
}

impl Default for WinDisplayBackend {
    fn default() -> Self {
        Self {
            vcp_maxima: RefCell::new(BTreeMap::new()),
            wallpapers: WallpaperManager::default(),
        }
    }
}

impl WinDisplayBackend {
    fn read_vcp_percent(&self, hphys: HANDLE, device_key: &str, vcp: u8) -> Option<u8> {
        let (cur, max_v) = read_vcp(hphys, vcp)?;
        if vcp == 0x60 {
            return Some(cur as u8);
        }
        self.vcp_maxima
            .borrow_mut()
            .insert((device_key.to_ascii_lowercase(), vcp), max_v);
        Some(scale_vcp(cur, max_v, 100).min(100) as u8)
    }

    fn set_ddc_vcp(&self, device_name: &str, vcp_code: u8, value: u16) -> bool {
        if device_name.is_empty() {
            return false;
        }
        let Some(hmon) = find_hmonitor_by_device(device_name) else {
            return false;
        };
        let raw = match vcp_code {
            0x60 | 0xD6 => value as u32,
            _ => {
                let Some(&maximum) = self
                    .vcp_maxima
                    .borrow()
                    .get(&(device_name.to_ascii_lowercase(), vcp_code))
                else {
                    return false;
                };
                if value > 100 {
                    return false;
                }
                scale_vcp(value as u32, 100, maximum)
            }
        };
        let Some(monitor) = PhysicalMonitor::open(hmon) else {
            return false;
        };
        unsafe { SetVCPFeature(monitor.handle(), vcp_code, raw) != 0 }
    }
}

impl DisplayBackend for WinDisplayBackend {
    fn enumerate_displays(&self) -> Vec<PhysicalDisplay> {
        self.vcp_maxima.borrow_mut().clear();
        let ccd_list = query_ccd_metadata();

        struct EnumCtx<'a> {
            backend: &'a WinDisplayBackend,
            ccd: &'a [CcdMonitorMeta],
            out: Vec<PhysicalDisplay>,
        }

        unsafe extern "system" fn callback(
            hmon: HMONITOR,
            _: HDC,
            _: *mut RECT,
            lparam: LPARAM,
        ) -> BOOL {
            let ctx = unsafe { &mut *(lparam.0 as *mut EnumCtx<'_>) };
            let mut mi: MONITORINFOEXW = unsafe { zeroed() };
            mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !unsafe { GetMonitorInfoW(hmon, &raw mut mi.monitorInfo) }.as_bool() {
                return BOOL(1);
            }

            let dev_name = wide_slice_to_string(&mi.szDevice);
            let dev_wide = to_wide_null(&dev_name);
            let is_primary = (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
            let rc = mi.monitorInfo.rcMonitor;

            let mut friendly = String::new();
            let mut is_builtin = false;
            let mut hdr_supported = false;
            let mut hdr_enabled = false;
            let mut matching = ctx
                .ccd
                .iter()
                .filter(|m| m.gdi_device.eq_ignore_ascii_case(&dev_name));
            let first = matching.next();
            let cloned = matching.next().is_some();
            if cloned {
                // A GDI ramp is shared by the clone group, so check all targets.
                hdr_enabled = ctx
                    .ccd
                    .iter()
                    .any(|m| m.gdi_device.eq_ignore_ascii_case(&dev_name) && m.hdr_enabled);
                friendly = dev_name.clone();
            } else if let Some(m) = first {
                friendly = m.friendly_name.clone();
                is_builtin = m.is_builtin;
                hdr_supported = m.hdr_supported;
                hdr_enabled = m.hdr_enabled;
            }
            if friendly.is_empty() {
                let mut dd = DISPLAY_DEVICEW {
                    cb: size_of::<DISPLAY_DEVICEW>() as u32,
                    ..Default::default()
                };
                if unsafe { EnumDisplayDevicesW(PCWSTR(dev_wide.as_ptr()), 0, &mut dd, 0) }
                    .as_bool()
                {
                    friendly = wide_slice_to_string(&dd.DeviceString);
                }
                if friendly.is_empty() {
                    friendly = dev_name.clone();
                }
            }

            let mut cur_dm: DEVMODEW = unsafe { zeroed() };
            cur_dm.dmSize = size_of::<DEVMODEW>() as u16;
            let mut current_mode = DisplayMode::default();
            if unsafe {
                EnumDisplaySettingsExW(
                    PCWSTR(dev_wide.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut cur_dm,
                    Default::default(),
                )
            }
            .as_bool()
            {
                let orient = unsafe { cur_dm.Anonymous1.Anonymous2.dmDisplayOrientation.0 };
                current_mode = DisplayMode {
                    width: cur_dm.dmPelsWidth,
                    height: cur_dm.dmPelsHeight,
                    refresh_hz: cur_dm.dmDisplayFrequency,
                    orientation: dm_orientation_to_deg(orient),
                };
            }

            let mut unique_modes: Vec<DisplayMode> = Vec::new();
            let mut idx = 0u32;
            loop {
                let mut dm: DEVMODEW = unsafe { zeroed() };
                dm.dmSize = size_of::<DEVMODEW>() as u16;
                if !unsafe {
                    EnumDisplaySettingsExW(
                        PCWSTR(dev_wide.as_ptr()),
                        ENUM_DISPLAY_SETTINGS_MODE(idx),
                        &mut dm,
                        Default::default(),
                    )
                }
                .as_bool()
                {
                    break;
                }
                idx += 1;
                if dm.dmBitsPerPel < 32 || dm.dmPelsWidth < 800 || dm.dmPelsHeight < 600 {
                    continue;
                }
                let orient = unsafe { dm.Anonymous1.Anonymous2.dmDisplayOrientation.0 };
                let mode = DisplayMode {
                    width: dm.dmPelsWidth,
                    height: dm.dmPelsHeight,
                    refresh_hz: dm.dmDisplayFrequency,
                    orientation: dm_orientation_to_deg(orient),
                };
                if !unique_modes.contains(&mode) {
                    unique_modes.push(mode);
                }
            }
            unique_modes.sort_by(|a, b| {
                let a_cur = a.width == current_mode.width
                    && a.height == current_mode.height
                    && a.orientation == current_mode.orientation;
                let b_cur = b.width == current_mode.width
                    && b.height == current_mode.height
                    && b.orientation == current_mode.orientation;
                b_cur
                    .cmp(&a_cur)
                    .then_with(|| b.width.cmp(&a.width))
                    .then_with(|| b.height.cmp(&a.height))
                    .then_with(|| b.refresh_hz.cmp(&a.refresh_hz))
            });

            let mut ddc_available = false;
            let mut hw_brightness = None;
            let mut hw_contrast = None;
            let mut hw_volume = None;
            let mut hw_input = None;
            let mut hw_rgb_gain = None;

            if is_builtin {
                hw_brightness = get_lcd_backlight_percent();
            } else if !cloned && let Some(monitor) = PhysicalMonitor::open(hmon) {
                let hp = monitor.handle();
                if let Some(b) = ctx.backend.read_vcp_percent(hp, &dev_name, 0x10) {
                    ddc_available = true;
                    hw_brightness = Some(b);
                    hw_contrast = ctx.backend.read_vcp_percent(hp, &dev_name, 0x12);
                    hw_volume = ctx.backend.read_vcp_percent(hp, &dev_name, 0x62);
                    hw_input = ctx.backend.read_vcp_percent(hp, &dev_name, 0x60);
                    if let (Some(r), Some(g), Some(bl)) = (
                        ctx.backend.read_vcp_percent(hp, &dev_name, 0x16),
                        ctx.backend.read_vcp_percent(hp, &dev_name, 0x18),
                        ctx.backend.read_vcp_percent(hp, &dev_name, 0x1A),
                    ) {
                        hw_rgb_gain = Some([r, g, bl]);
                    }
                }
            }

            ctx.out.push(PhysicalDisplay {
                id: dev_name.clone(),
                device_name: dev_name,
                friendly_name: friendly,
                is_primary,
                is_builtin,
                ddc_available,
                hdr_supported,
                hdr_enabled,
                left: rc.left,
                top: rc.top,
                width: rc.right - rc.left,
                height: rc.bottom - rc.top,
                current_mode,
                available_modes: unique_modes,
                hardware_brightness: hw_brightness,
                hardware_contrast: hw_contrast,
                hardware_volume: hw_volume,
                hardware_input: hw_input,
                hardware_rgb_gain: hw_rgb_gain,
            });
            BOOL(1)
        }

        let mut ctx = EnumCtx {
            backend: self,
            ccd: &ccd_list,
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(callback),
                LPARAM(&mut ctx as *mut EnumCtx<'_> as isize),
            );
        }
        ctx.out
    }

    fn is_on_battery(&self) -> bool {
        let mut sps = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut sps) }.is_ok() && sps.ACLineStatus == 0
    }

    fn is_fullscreen_on_monitor(&self, display_id: &str) -> bool {
        if display_id.is_empty() {
            return false;
        }
        let fg: HWND = unsafe { GetForegroundWindow() };
        if fg.0.is_null() || !unsafe { IsWindowVisible(fg) }.as_bool() {
            return false;
        }
        let mut cls = [0u16; 64];
        let n = unsafe { GetClassNameW(fg, &mut cls) } as usize;
        let cls_name = String::from_utf16_lossy(&cls[..n]);
        if cls_name.eq_ignore_ascii_case("Progman")
            || cls_name.eq_ignore_ascii_case("WorkerW")
            || cls_name.eq_ignore_ascii_case("Shell_TrayWnd")
            || cls_name.eq_ignore_ascii_case("LumaWinFlyout")
        {
            return false;
        }

        let hmon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONULL) };
        if hmon.0.is_null() {
            return false;
        }
        let mut mi: MONITORINFOEXW = unsafe { zeroed() };
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if !unsafe { GetMonitorInfoW(hmon, &raw mut mi.monitorInfo) }.as_bool() {
            return false;
        }
        if !wide_slice_to_string(&mi.szDevice).eq_ignore_ascii_case(display_id) {
            return false;
        }

        let mut wr = RECT::default();
        if unsafe { GetWindowRect(fg, &mut wr) }.is_err() {
            return false;
        }
        let mr = mi.monitorInfo.rcMonitor;
        if wr.left <= mr.left && wr.top <= mr.top && wr.right >= mr.right && wr.bottom >= mr.bottom
        {
            return true;
        }

        unsafe { SHQueryUserNotificationState() }
            .map(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
            .unwrap_or(false)
    }

    fn set_hardware_brightness(&self, display_id: &str, is_builtin: bool, percent: u8) -> bool {
        if display_id.is_empty() {
            return false;
        }
        if is_builtin {
            set_lcd_backlight_percent(percent)
        } else {
            self.set_ddc_vcp(display_id, 0x10, percent.min(100) as u16)
        }
    }

    fn set_ddc_contrast(&self, display_id: &str, percent: u8) -> bool {
        self.set_ddc_vcp(display_id, 0x12, percent.min(100) as u16)
    }

    fn set_ddc_volume(&self, display_id: &str, percent: u8) -> bool {
        self.set_ddc_vcp(display_id, 0x62, percent.min(100) as u16)
    }

    fn set_ddc_input(&self, display_id: &str, vcp_code: u8) -> bool {
        self.set_ddc_vcp(display_id, 0x60, vcp_code as u16)
    }

    fn set_ddc_rgb_gain(&self, display_id: &str, rgb: [u8; 3]) -> bool {
        let Some(monitor) = find_hmonitor_by_device(display_id).and_then(PhysicalMonitor::open)
        else {
            return false;
        };
        let handle = monitor.handle();
        let result = apply_rgb(
            rgb,
            |code| read_vcp(handle, code),
            |code, raw| unsafe { SetVCPFeature(handle, code, raw) != 0 },
        );
        if result == RgbResult::RollbackFailed {
            unsafe { OutputDebugStringW(w!("LumaWin: RGB gain rollback failed\n")) };
        }
        result == RgbResult::Applied
    }

    fn set_ddc_standby(&self, display_id: &str) -> bool {
        // MCCS power mode 0x02 selects DPMS standby. 0x04 selects off.
        self.set_ddc_vcp(display_id, 0xD6, 0x02)
    }

    fn set_gamma_ramp(&self, display_id: &str, ramp: &GammaRamp) -> bool {
        if display_id.is_empty() {
            return false;
        }
        let dev_wide = to_wide_null(display_id);
        let hdc = unsafe {
            CreateDCW(
                PCWSTR(dev_wide.as_ptr()),
                PCWSTR(dev_wide.as_ptr()),
                None,
                None,
            )
        };
        if hdc.0.is_null() {
            return false;
        }
        let ok =
            unsafe { SetDeviceGammaRamp(hdc, ramp as *const GammaRamp as *const c_void) }.as_bool();
        unsafe {
            let _ = DeleteDC(hdc);
        }
        ok
    }

    fn set_hdr(&self, display_id: &str, enabled: bool) -> bool {
        if display_id.is_empty() {
            return false;
        }
        let mut targets = query_ccd_metadata()
            .into_iter()
            .filter(|m| m.gdi_device.eq_ignore_ascii_case(display_id));
        let Some(m) = targets.next() else {
            return false;
        };
        if !m.hdr_supported || targets.next().is_some() {
            return false;
        }
        let req = SetColorState {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: if m.hdr_v2 {
                    SET_HDR_STATE
                } else {
                    DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE
                },
                size: size_of::<SetColorState>() as u32,
                adapterId: m.adapter_id,
                id: m.target_id,
            },
            value: u32::from(enabled),
        };
        if unsafe { DisplayConfigSetDeviceInfo(&raw const req.header) } != ERROR_SUCCESS.0 as i32 {
            return false;
        }
        // The user preference and active color mode can differ. The engine
        // may restore a GDI ramp immediately after disabling HDR.
        let mut current = query_ccd_metadata()
            .into_iter()
            .filter(|target| target.gdi_device.eq_ignore_ascii_case(display_id));
        current.next().is_some_and(|target| {
            target.target_id == m.target_id
                && target.adapter_id == m.adapter_id
                && target.hdr_supported
                && target.hdr_enabled == enabled
        }) && current.next().is_none()
    }

    fn set_display_mode(&self, display_id: &str, mode: DisplayMode) -> bool {
        if display_id.is_empty()
            || mode.width == 0
            || mode.height == 0
            || mode.orientation > 270
            || !mode.orientation.is_multiple_of(90)
        {
            return false;
        }
        let dev_wide = to_wide_null(display_id);
        let mut dm: DEVMODEW = unsafe { zeroed() };
        dm.dmSize = size_of::<DEVMODEW>() as u16;
        if !unsafe {
            EnumDisplaySettingsExW(
                PCWSTR(dev_wide.as_ptr()),
                ENUM_CURRENT_SETTINGS,
                &mut dm,
                Default::default(),
            )
        }
        .as_bool()
        {
            return false;
        }
        dm.dmPelsWidth = mode.width;
        dm.dmPelsHeight = mode.height;
        dm.Anonymous1.Anonymous2.dmDisplayOrientation =
            windows::Win32::Graphics::Gdi::DEVMODE_DISPLAY_ORIENTATION(deg_to_dm_orientation(
                mode.orientation,
            ));
        dm.dmFields = DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYORIENTATION;
        if mode.refresh_hz > 1 {
            dm.dmDisplayFrequency = mode.refresh_hz;
            dm.dmFields |= DM_DISPLAYFREQUENCY;
        }

        if unsafe {
            ChangeDisplaySettingsExW(PCWSTR(dev_wide.as_ptr()), Some(&dm), None, CDS_TEST, None)
        } != DISP_CHANGE_SUCCESSFUL
        {
            return false;
        }
        (unsafe {
            ChangeDisplaySettingsExW(
                PCWSTR(dev_wide.as_ptr()),
                Some(&dm),
                None,
                CDS_UPDATEREGISTRY,
                None,
            )
        }) == DISP_CHANGE_SUCCESSFUL
    }

    fn set_primary_display(&self, display_id: &str) -> bool {
        if display_id.is_empty() {
            return false;
        }
        struct Move {
            wide_name: Vec<u16>,
            before: DEVMODEW,
            after: DEVMODEW,
            was_primary: bool,
            is_target: bool,
        }

        let mut moves = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut dd = DISPLAY_DEVICEW {
                cb: size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), idx, &mut dd, 0) }.as_bool() {
                break;
            }
            idx += 1;
            if (dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP).0 == 0 {
                continue;
            }
            let dev_name = wide_slice_to_string(&dd.DeviceName);
            let wide_name = to_wide_null(&dev_name);
            let mut before: DEVMODEW = unsafe { zeroed() };
            before.dmSize = size_of::<DEVMODEW>() as u16;
            if !unsafe {
                EnumDisplaySettingsExW(
                    PCWSTR(wide_name.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut before,
                    Default::default(),
                )
            }
            .as_bool()
            {
                return false;
            }
            before.dmFields = DM_POSITION;
            moves.push(Move {
                wide_name,
                before,
                after: before,
                was_primary: (dd.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE).0 != 0,
                is_target: dev_name.eq_ignore_ascii_case(display_id),
            });
        }

        let Some(target) = moves.iter().find(|m| m.is_target) else {
            return false;
        };
        if target.was_primary {
            return true;
        }
        if moves.iter().filter(|m| m.was_primary).count() != 1 {
            return false;
        }
        // Use the same topology snapshot for the translation and the rollback.
        let off = unsafe { target.before.Anonymous1.Anonymous2.dmPosition };
        for m in &mut moves {
            let pos = unsafe { &mut m.after.Anonymous1.Anonymous2.dmPosition };
            let (Some(x), Some(y)) = (pos.x.checked_sub(off.x), pos.y.checked_sub(off.y)) else {
                return false;
            };
            pos.x = x;
            pos.y = y;
        }

        let change = |name: &[u16], dm: &DEVMODEW, primary: bool, test: bool| -> bool {
            let mut flags = if test {
                CDS_TEST
            } else {
                CDS_UPDATEREGISTRY | CDS_NORESET
            };
            if primary {
                flags |= CDS_SET_PRIMARY;
            }
            (unsafe {
                ChangeDisplaySettingsExW(PCWSTR(name.as_ptr()), Some(dm), None, flags, None)
            }) == DISP_CHANGE_SUCCESSFUL
        };

        if !moves
            .iter()
            .all(|m| change(&m.wide_name, &m.after, m.is_target, true))
        {
            return false;
        }
        let mut staged = true;
        for m in &moves {
            if !change(&m.wide_name, &m.after, m.is_target, false) {
                staged = false;
                break;
            }
        }
        if staged
            && unsafe {
                ChangeDisplaySettingsExW(PCWSTR::null(), None, None, Default::default(), None)
            } == DISP_CHANGE_SUCCESSFUL
        {
            return true;
        }

        let mut restored = true;
        for m in &moves {
            restored &= change(&m.wide_name, &m.before, m.was_primary, false);
        }
        // Never activate a partially restored registry layout.
        if !restored
            || unsafe {
                ChangeDisplaySettingsExW(PCWSTR::null(), None, None, Default::default(), None)
            } != DISP_CHANGE_SUCCESSFUL
        {
            unsafe { OutputDebugStringW(w!("LumaWin: layout rollback failed\n")) };
        }
        false
    }

    fn set_launch_at_login(&self, enabled: bool) -> bool {
        let mut key = HKEY::default();
        if unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                None,
                None,
                Default::default(),
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
        } != ERROR_SUCCESS
        {
            return false;
        }

        let rc = if enabled {
            let Some(quoted) = run_command() else {
                unsafe {
                    let _ = RegCloseKey(key);
                }
                return false;
            };
            let bytes = unsafe {
                std::slice::from_raw_parts(quoted.as_ptr() as *const u8, quoted.len() * 2)
            };
            unsafe { RegSetValueExW(key, w!("LumaWin"), None, REG_SZ, Some(bytes)) }
        } else {
            let del = unsafe { RegDeleteValueW(key, w!("LumaWin")) };
            if del.0 == ERROR_FILE_NOT_FOUND_CODE {
                ERROR_SUCCESS
            } else {
                del
            }
        };
        unsafe {
            let _ = RegCloseKey(key);
        }
        rc == ERROR_SUCCESS
    }

    fn get_launch_at_login(&self) -> bool {
        let mut key = HKEY::default();
        if unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                None,
                KEY_QUERY_VALUE,
                &mut key,
            )
        } != ERROR_SUCCESS
        {
            return false;
        }

        let mut buf = [0u16; RUN_COMMAND_LIMIT + 1];
        let mut kind = REG_VALUE_TYPE(0);
        let mut sz = (buf.len() * 2) as u32;
        let rc = unsafe {
            RegQueryValueExW(
                key,
                w!("LumaWin"),
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut sz),
            )
        };
        unsafe {
            let _ = RegCloseKey(key);
        }
        if rc != ERROR_SUCCESS || kind != REG_SZ || sz < 2 || !sz.is_multiple_of(2) {
            return false;
        }
        let units = (sz / 2) as usize;
        if units > buf.len() || buf[units - 1] != 0 || buf[..units - 1].contains(&0) {
            return false;
        }
        let Some(expected) = run_command() else {
            return false;
        };
        let value = &buf[..units - 1];
        let quoted = &expected[..expected.len() - 1];
        let bare = &quoted[1..quoted.len() - 1];
        unsafe {
            CompareStringOrdinal(value, quoted, true) == CSTR_EQUAL
                || (!bare.contains(&(b' ' as u16))
                    && CompareStringOrdinal(value, bare, true) == CSTR_EQUAL)
        }
    }

    fn apply_wallpaper(&mut self, display: &PhysicalDisplay, spec: WallpaperSpec<'_>) {
        self.wallpapers.apply(display, spec);
    }

    fn shutdown_wallpapers(&mut self) {
        self.wallpapers.shutdown_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_policy_wcg_and_user_preference_are_distinct() {
        assert_eq!(hdr_state(3, None), (true, true));
        assert_eq!(hdr_state(7, None), (false, false));
        assert_eq!(hdr_state(9, None), (false, false));
        assert_eq!(hdr_state(0x43, Some(1)), (false, false));
        assert_eq!(hdr_state(0x31, Some(0)), (true, false));
        assert_eq!(hdr_state(0x39, Some(0)), (false, false));
        assert_eq!(hdr_state(0x33, Some(2)), (true, true));
    }

    #[test]
    fn lcd_only_uses_advertised_percentages() {
        assert_eq!(lcd_level(&[], 55), None);
        assert_eq!(lcd_level(&[255, 101], 100), None);
        assert_eq!(lcd_level(&[101, 80, 20], 100), Some(80));
        assert_eq!(lcd_level(&[10, 30, 55], 43), Some(55));
    }

    #[test]
    fn rgb_checks_each_channel_and_rolls_back_raw_values_in_reverse() {
        let mut writes = Vec::new();
        let mut write = |code, raw| {
            writes.push((code, raw));
            code != 0x1A
        };
        assert_eq!(
            apply_rgb(
                [50; 3],
                |code| (code != 0x18).then_some((20, 100)),
                &mut write
            ),
            RgbResult::Rejected
        );
        assert_eq!(
            apply_rgb(
                [50; 3],
                |code| match code {
                    0x16 => Some((41, 255)),
                    0x18 => Some((23, 100)),
                    _ => Some((1, 200)),
                },
                write
            ),
            RgbResult::Rejected
        );
        assert_eq!(
            writes,
            [(0x16, 128), (0x18, 50), (0x1A, 100), (0x18, 23), (0x16, 41)]
        );
    }

    #[test]
    fn run_command_limits_include_quotes_and_preserve_utf16() {
        assert!(quote_run_path(&[]).is_none());
        let exe = [0xd800; 258];
        let cmd = quote_run_path(&exe).unwrap();
        assert_eq!(&cmd[1..259], &exe);
        assert_eq!(cmd[0], 34);
        assert_eq!(&cmd[259..], &[34, 0]);
        assert!(quote_run_path(&[65; 259]).is_none());
    }
}
