//! FFI bridge between Rust core (`LumaEngine`) and the native Windows C++ layer.

#[cfg(any(test, target_os = "windows"))]
mod abi {
    use std::ffi::c_char;

    pub const MAX_MODES: usize = 64;
    pub const MAX_DISPLAYS: usize = 16;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct LumaModeC {
        pub width: u32,
        pub height: u32,
        pub refresh_hz: u32,
        pub orientation: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct LumaPhysicalDisplayC {
        pub id: [c_char; 128],
        pub device_name: [c_char; 128],
        pub friendly_name: [c_char; 128],
        pub is_primary: u8,
        pub is_builtin: u8,
        pub ddc_available: u8,
        pub hdr_supported: u8,
        pub hdr_enabled: u8,
        pub left: i32,
        pub top: i32,
        pub width: i32,
        pub height: i32,
        pub current_mode: LumaModeC,
        pub mode_count: u32,
        pub modes: [LumaModeC; MAX_MODES],
        pub hw_brightness: i16,
        pub hw_contrast: i16,
        pub hw_volume: i16,
        pub hw_input: i16,
        pub hw_rgb_r: i16,
        pub hw_rgb_g: i16,
        pub hw_rgb_b: i16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct LumaUiDisplayC {
        pub id: [c_char; 128],
        pub friendly_name: [c_char; 128],
        pub mode_label: [c_char; 64],
        pub wallpaper_path: [c_char; 512],
        pub is_primary: u8,
        pub is_builtin: u8,
        pub ddc_available: u8,
        pub ddc_enabled: u8,
        pub hdr_supported: u8,
        pub hdr_enabled: u8,
        pub dim_on_lock: u8,
        pub wallpaper_fit: u8,
        pub wallpaper_mute: u8,
        pub brightness: f32,
        pub ddc_contrast: u8,
        pub ddc_volume: u8,
        pub ddc_input: u8,
        pub ddc_rgb_r: u8,
        pub ddc_rgb_g: u8,
        pub ddc_rgb_b: u8,
        pub lut_contrast: f32,
        pub lut_gain: f32,
        pub lut_gamma: f32,
        pub lut_warmth: f32,
        pub wallpaper_speed: f32,
        pub wallpaper_volume: f32,
        pub current_width: u32,
        pub current_height: u32,
        pub current_hz: u32,
        pub current_orientation: u32,
        pub refresh_count: u32,
        pub refresh_rates: [u32; 12],
    }

    #[repr(C)]
    pub struct LumaUiSnapshotC {
        pub display_count: u32,
        pub displays: [LumaUiDisplayC; MAX_DISPLAYS],
        pub is_on_battery: u8,
        pub is_locked: u8,
        pub is_fullscreen: u8,
        pub theme_mode: u8,
        pub sync_brightness: u8,
        pub pause_on_fullscreen: u8,
        pub pause_on_battery: u8,
        pub pause_on_lock: u8,
        pub show_osd: u8,
        pub hotkeys_enabled: u8,
        pub launch_at_login: u8,
        pub active_preset: i8,
        pub is_russian: u8,
    }

    #[repr(C)]
    pub struct LumaOsdC {
        pub visible: u8,
        pub kind: u8,
        pub has_progress: u8,
        pub progress: f32,
        pub title: [c_char; 128],
        pub value_text: [c_char; 64],
    }

    const _: () = {
        use std::mem::{align_of, offset_of, size_of};
        assert!(size_of::<LumaModeC>() == 16 && align_of::<LumaModeC>() == 4);
        assert!(
            size_of::<LumaPhysicalDisplayC>() == 1468 && align_of::<LumaPhysicalDisplayC>() == 4
        );
        assert!(offset_of!(LumaPhysicalDisplayC, modes) == 428);
        assert!(offset_of!(LumaPhysicalDisplayC, hw_brightness) == 1452);
        assert!(size_of::<LumaUiDisplayC>() == 948 && align_of::<LumaUiDisplayC>() == 4);
        assert!(offset_of!(LumaUiDisplayC, brightness) == 844);
        assert!(offset_of!(LumaUiDisplayC, refresh_rates) == 900);
        assert!(size_of::<LumaUiSnapshotC>() == 15188 && align_of::<LumaUiSnapshotC>() == 4);
        assert!(offset_of!(LumaUiSnapshotC, is_on_battery) == 15172);
        assert!(size_of::<LumaOsdC>() == 200 && align_of::<LumaOsdC>() == 4);
        assert!(offset_of!(LumaOsdC, progress) == 4);
    };

    pub fn c_buf_to_string(buf: &[c_char]) -> String {
        let bytes: Vec<_> = buf
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .map(|b| b as u8)
            .collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    pub fn write_c_buf(dst: &mut [c_char], src: &str) {
        if dst.is_empty() {
            return;
        }
        let bytes = src.as_bytes();
        let mut n = bytes.len().min(dst.len() - 1);
        while !src.is_char_boundary(n) {
            n -= 1;
        }
        for i in 0..n {
            dst[i] = bytes[i] as c_char;
        }
        dst[n] = 0;
    }

    #[test]
    fn bounded_ffi_strings() {
        let mut buf = [1; 6];
        write_c_buf(&mut buf, "Я💡");
        assert_eq!(c_buf_to_string(&buf), "Я");
        assert_eq!(c_buf_to_string(&[65, 66]), "AB");
        write_c_buf(&mut [], "abc");
        write_c_buf(&mut buf, "a\0b");
        assert_eq!(c_buf_to_string(&buf), "a");
    }
}

#[cfg(target_os = "windows")]
mod win {
    use std::ffi::{CStr, CString, c_char};
    use std::sync::{Mutex, OnceLock};

    use crate::config::{AppConfig, DisplayMode, PresetKind, ThemeMode, WallpaperFit};
    use crate::engine::{DisplayBackend, LumaEngine, OsdKind, PhysicalDisplay, WallpaperSpec};
    use crate::i18n::is_russian;
    use crate::lut::GammaRamp;

    use super::abi::*;

    unsafe extern "C" {
        fn lumawin_enumerate_displays(out_buf: *mut LumaPhysicalDisplayC, max_count: u32) -> u32;
        fn lumawin_is_on_battery() -> u8;
        fn lumawin_is_fullscreen_on_monitor(device_name: *const c_char) -> u8;
        fn lumawin_set_hw_brightness(device_name: *const c_char, is_builtin: u8, percent: u8)
        -> u8;
        fn lumawin_set_ddc_vcp(device_name: *const c_char, vcp_code: u8, value: u16) -> u8;
        fn lumawin_set_gamma_ramp(
            device_name: *const c_char,
            red256: *const u16,
            green256: *const u16,
            blue256: *const u16,
        ) -> u8;
        fn lumawin_set_hdr(device_name: *const c_char, enabled: u8) -> u8;
        fn lumawin_set_display_mode(
            device_name: *const c_char,
            width: u32,
            height: u32,
            refresh_hz: u32,
            orientation: u32,
        ) -> u8;
        fn lumawin_set_primary_display(device_name: *const c_char) -> u8;
        fn lumawin_get_launch_at_login() -> u8;
        fn lumawin_set_launch_at_login(enabled: u8) -> u8;
        fn lumawin_open_config_folder(folder_utf8: *const c_char);
        fn lumawin_wallpaper_apply(
            display_id: *const c_char,
            left: i32,
            top: i32,
            width: i32,
            height: i32,
            video_path_utf8: *const c_char,
            fit_mode: u8,
            speed: f32,
            mute: u8,
            volume: f32,
            paused: u8,
        );
        fn lumawin_wallpaper_shutdown_all();
        pub fn lumawin_run_ui() -> i32;
    }

    // Copy before calling Win32: a nested message loop may replace the UI snapshot.
    fn read_utf8(ptr: *const c_char) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        // The FFI caller supplies a readable NUL-terminated string.
        unsafe { CStr::from_ptr(ptr) }
            .to_str()
            .ok()
            .map(str::to_owned)
    }

    pub struct WinDisplayBackend;

    impl DisplayBackend for WinDisplayBackend {
        fn enumerate_displays(&self) -> Vec<PhysicalDisplay> {
            let mut raw = vec![unsafe { std::mem::zeroed::<LumaPhysicalDisplayC>() }; MAX_DISPLAYS];
            let count = unsafe { lumawin_enumerate_displays(raw.as_mut_ptr(), MAX_DISPLAYS as u32) }
                as usize;
            let mut out = Vec::with_capacity(count.min(MAX_DISPLAYS));
            for item in raw.iter().take(count.min(MAX_DISPLAYS)) {
                let mut modes = Vec::with_capacity((item.mode_count as usize).min(MAX_MODES));
                for m in item
                    .modes
                    .iter()
                    .take((item.mode_count as usize).min(MAX_MODES))
                {
                    modes.push(DisplayMode {
                        width: m.width,
                        height: m.height,
                        refresh_hz: m.refresh_hz,
                        orientation: m.orientation,
                    });
                }
                let rgb = if item.hw_rgb_r >= 0 && item.hw_rgb_g >= 0 && item.hw_rgb_b >= 0 {
                    Some([
                        item.hw_rgb_r.clamp(0, 100) as u8,
                        item.hw_rgb_g.clamp(0, 100) as u8,
                        item.hw_rgb_b.clamp(0, 100) as u8,
                    ])
                } else {
                    None
                };
                out.push(PhysicalDisplay {
                    id: c_buf_to_string(&item.id),
                    device_name: c_buf_to_string(&item.device_name),
                    friendly_name: c_buf_to_string(&item.friendly_name),
                    is_primary: item.is_primary != 0,
                    is_builtin: item.is_builtin != 0,
                    ddc_available: item.ddc_available != 0,
                    hdr_supported: item.hdr_supported != 0,
                    hdr_enabled: item.hdr_enabled != 0,
                    left: item.left,
                    top: item.top,
                    width: item.width,
                    height: item.height,
                    current_mode: DisplayMode {
                        width: item.current_mode.width,
                        height: item.current_mode.height,
                        refresh_hz: item.current_mode.refresh_hz,
                        orientation: item.current_mode.orientation,
                    },
                    available_modes: modes,
                    hardware_brightness: (item.hw_brightness >= 0)
                        .then_some(item.hw_brightness.clamp(0, 100) as u8),
                    hardware_contrast: (item.hw_contrast >= 0)
                        .then_some(item.hw_contrast.clamp(0, 100) as u8),
                    hardware_volume: (item.hw_volume >= 0)
                        .then_some(item.hw_volume.clamp(0, 100) as u8),
                    hardware_input: (item.hw_input >= 0).then_some((item.hw_input & 0xFF) as u8),
                    hardware_rgb_gain: rgb,
                });
            }
            out
        }

        fn is_on_battery(&self) -> bool {
            unsafe { lumawin_is_on_battery() != 0 }
        }

        fn is_fullscreen_on_monitor(&self, display_id: &str) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_is_fullscreen_on_monitor(c.as_ptr()) != 0 }
        }

        fn set_hardware_brightness(&self, display_id: &str, is_builtin: bool, percent: u8) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe {
                lumawin_set_hw_brightness(c.as_ptr(), if is_builtin { 1 } else { 0 }, percent) != 0
            }
        }

        fn set_ddc_contrast(&self, display_id: &str, percent: u8) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_set_ddc_vcp(c.as_ptr(), 0x12, percent as u16) != 0 }
        }

        fn set_ddc_volume(&self, display_id: &str, percent: u8) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_set_ddc_vcp(c.as_ptr(), 0x62, percent as u16) != 0 }
        }

        fn set_ddc_input(&self, display_id: &str, vcp_code: u8) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_set_ddc_vcp(c.as_ptr(), 0x60, vcp_code as u16) != 0 }
        }

        fn set_ddc_rgb_gain(&self, display_id: &str, rgb: [u8; 3]) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe {
                let r = lumawin_set_ddc_vcp(c.as_ptr(), 0x16, rgb[0] as u16) != 0;
                let g = lumawin_set_ddc_vcp(c.as_ptr(), 0x18, rgb[1] as u16) != 0;
                let b = lumawin_set_ddc_vcp(c.as_ptr(), 0x1A, rgb[2] as u16) != 0;
                r && g && b
            }
        }

        fn set_ddc_standby(&self, display_id: &str) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_set_ddc_vcp(c.as_ptr(), 0xD6, 0x04) != 0 }
        }

        fn set_gamma_ramp(&self, display_id: &str, ramp: &GammaRamp) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe {
                lumawin_set_gamma_ramp(
                    c.as_ptr(),
                    ramp.red.as_ptr(),
                    ramp.green.as_ptr(),
                    ramp.blue.as_ptr(),
                ) != 0
            }
        }

        fn set_hdr(&self, display_id: &str, enabled: bool) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_set_hdr(c.as_ptr(), if enabled { 1 } else { 0 }) != 0 }
        }

        fn set_display_mode(&self, display_id: &str, mode: DisplayMode) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe {
                lumawin_set_display_mode(
                    c.as_ptr(),
                    mode.width,
                    mode.height,
                    mode.refresh_hz,
                    mode.orientation,
                ) != 0
            }
        }

        fn set_primary_display(&self, display_id: &str) -> bool {
            let Ok(c) = CString::new(display_id) else {
                return false;
            };
            unsafe { lumawin_set_primary_display(c.as_ptr()) != 0 }
        }

        fn set_launch_at_login(&self, enabled: bool) -> bool {
            unsafe { lumawin_set_launch_at_login(if enabled { 1 } else { 0 }) != 0 }
        }

        fn get_launch_at_login(&self) -> bool {
            unsafe { lumawin_get_launch_at_login() != 0 }
        }

        fn apply_wallpaper(&mut self, display: &PhysicalDisplay, spec: WallpaperSpec<'_>) {
            let Ok(cid) = CString::new(display.id.as_str()) else {
                return;
            };
            let cpath = spec.path.and_then(|p| CString::new(p).ok());
            let ptr = cpath.as_ref().map_or(std::ptr::null(), |s| s.as_ptr());
            unsafe {
                lumawin_wallpaper_apply(
                    cid.as_ptr(),
                    display.left,
                    display.top,
                    display.width,
                    display.height,
                    ptr,
                    if spec.fit == WallpaperFit::Fit { 1 } else { 0 },
                    spec.speed,
                    if spec.mute { 1 } else { 0 },
                    spec.volume,
                    if spec.paused { 1 } else { 0 },
                );
            }
        }

        fn shutdown_wallpapers(&mut self) {
            unsafe { lumawin_wallpaper_shutdown_all() };
        }
    }

    static ENGINE: OnceLock<Mutex<LumaEngine<WinDisplayBackend>>> = OnceLock::new();

    fn engine() -> &'static Mutex<LumaEngine<WinDisplayBackend>> {
        ENGINE.get_or_init(|| Mutex::new(LumaEngine::new(WinDisplayBackend)))
    }

    pub fn run_native_app() -> i32 {
        // The UI initializes COM and checks the instance mutex before the first snapshot.
        unsafe { lumawin_run_ui() }
    }

    pub fn new_engine_for_cli() -> LumaEngine<WinDisplayBackend> {
        LumaEngine::new(WinDisplayBackend)
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_take_error(out_error: *mut c_char, cap: u32) {
        if out_error.is_null() || cap == 0 {
            return;
        }
        let buf = unsafe { std::slice::from_raw_parts_mut(out_error, cap as usize) };
        let err = engine()
            .try_lock()
            .ok()
            .and_then(|mut eng| eng.last_error.take());
        write_c_buf(buf, err.as_deref().unwrap_or_default());
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_get_snapshot(out_snap: *mut LumaUiSnapshotC) {
        if out_snap.is_null() {
            return;
        }
        let Ok(mut eng) = engine().try_lock() else {
            unsafe { out_snap.write_bytes(0, 1) };
            return;
        };
        let snap = eng.snapshot();
        unsafe { out_snap.write_bytes(0, 1) };
        let out = unsafe { &mut *out_snap };

        out.is_on_battery = snap.is_on_battery as u8;
        out.is_locked = snap.is_locked as u8;
        out.is_fullscreen = snap.is_fullscreen_active as u8;
        out.theme_mode = match snap.theme {
            ThemeMode::System => 0,
            ThemeMode::Light => 1,
            ThemeMode::Dark => 2,
        };
        out.sync_brightness = snap.sync_brightness as u8;
        out.pause_on_fullscreen = snap.pause_on_fullscreen as u8;
        out.pause_on_battery = snap.pause_on_battery as u8;
        out.pause_on_lock = snap.pause_on_lock as u8;
        out.show_osd = snap.show_osd as u8;
        out.hotkeys_enabled = snap.hotkeys_enabled as u8;
        out.launch_at_login = snap.launch_at_login as u8;
        out.active_preset = match snap.active_preset {
            None => -1,
            Some(PresetKind::Day) => 0,
            Some(PresetKind::Evening) => 1,
            Some(PresetKind::Gaming) => 2,
        };
        out.is_russian = is_russian() as u8;

        let count = snap.displays.len().min(MAX_DISPLAYS);
        out.display_count = count as u32;
        for (i, d) in snap.displays.iter().take(count).enumerate() {
            let dst = &mut out.displays[i];
            write_c_buf(&mut dst.id, &d.physical.id);
            write_c_buf(&mut dst.friendly_name, &d.physical.friendly_name);
            write_c_buf(&mut dst.mode_label, &d.physical.current_mode.label());
            if let Some(wp) = &d.profile.wallpaper_path {
                write_c_buf(&mut dst.wallpaper_path, wp);
            }
            dst.is_primary = d.physical.is_primary as u8;
            dst.is_builtin = d.physical.is_builtin as u8;
            dst.ddc_available = d.physical.ddc_available as u8;
            dst.ddc_enabled = d.profile.ddc_enabled as u8;
            dst.hdr_supported = d.physical.hdr_supported as u8;
            dst.hdr_enabled = d.physical.hdr_enabled as u8;
            dst.dim_on_lock = d.profile.dim_on_lock as u8;
            dst.wallpaper_fit = if d.profile.wallpaper_fit == WallpaperFit::Fit {
                1
            } else {
                0
            };
            dst.wallpaper_mute = d.profile.wallpaper_mute as u8;
            dst.brightness = d.profile.brightness;
            dst.ddc_contrast = d.profile.ddc_contrast;
            dst.ddc_volume = d.profile.ddc_volume;
            dst.ddc_input = d.profile.ddc_input;
            dst.ddc_rgb_r = d.profile.ddc_rgb_gain[0];
            dst.ddc_rgb_g = d.profile.ddc_rgb_gain[1];
            dst.ddc_rgb_b = d.profile.ddc_rgb_gain[2];
            dst.lut_contrast = d.profile.lut_contrast;
            dst.lut_gain = d.profile.lut_gain;
            dst.lut_gamma = d.profile.lut_gamma;
            dst.lut_warmth = d.profile.lut_warmth;
            dst.wallpaper_speed = d.profile.wallpaper_speed;
            dst.wallpaper_volume = d.profile.wallpaper_volume;
            dst.current_width = d.physical.current_mode.width;
            dst.current_height = d.physical.current_mode.height;
            dst.current_hz = d.physical.current_mode.refresh_hz;
            dst.current_orientation = d.physical.current_mode.orientation;

            // Collect unique refresh rates for current resolution
            let mut rates: Vec<u32> = d
                .physical
                .available_modes
                .iter()
                .filter(|m| {
                    m.width == d.physical.current_mode.width
                        && m.height == d.physical.current_mode.height
                        && m.orientation == d.physical.current_mode.orientation
                })
                .map(|m| m.refresh_hz)
                .collect();
            rates.retain(|&hz| hz > 1);
            let current = d.physical.current_mode.refresh_hz;
            rates.sort_unstable_by_key(|&hz| (hz != current, std::cmp::Reverse(hz)));
            rates.dedup();
            rates.truncate(dst.refresh_rates.len());
            rates.sort_unstable();
            let rc = rates.len().min(12);
            dst.refresh_count = rc as u32;
            for (ri, &hz) in rates.iter().take(rc).enumerate() {
                dst.refresh_rates[ri] = hz;
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_take_osd(out_osd: *mut LumaOsdC) {
        if out_osd.is_null() {
            return;
        }
        unsafe { out_osd.write_bytes(0, 1) };
        let out = unsafe { &mut *out_osd };
        let Ok(mut eng) = engine().try_lock() else {
            return;
        };
        if let Some(msg) = eng.last_osd.take() {
            out.visible = 1;
            out.kind = match msg.accent_kind {
                OsdKind::Brightness => 0,
                OsdKind::Volume => 1,
                OsdKind::Preset => 2,
                OsdKind::Info => 3,
                OsdKind::Warning => 4,
            };
            if let Some(p) = msg.progress {
                out.has_progress = 1;
                out.progress = p;
            }
            write_c_buf(&mut out.title, &msg.title);
            write_c_buf(&mut out.value_text, &msg.value_text);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_brightness(id: *const c_char, value: f32, emit_osd: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_brightness(&id, value, emit_osd != 0);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_step_brightness(id: *const c_char, delta: f32) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.adjust_brightness_step(&id, delta);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_sync_brightness(enabled: u8) {
        if let Ok(mut eng) = engine().try_lock() {
            eng.config.sync_brightness = enabled != 0;
            eng.persist();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_hdr(id: *const c_char, enabled: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            let ok = eng.set_hdr(&id, enabled != 0);
            eng.check_command(ok);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_apply_preset(preset_idx: u8) {
        let preset = match preset_idx {
            0 => PresetKind::Day,
            1 => PresetKind::Evening,
            2 => PresetKind::Gaming,
            _ => return,
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.apply_preset(preset);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_ddc_contrast(id: *const c_char, value: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_ddc_contrast(&id, value);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_ddc_volume(id: *const c_char, value: u8, emit_osd: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_ddc_volume(&id, value, emit_osd != 0);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_ddc_input(id: *const c_char, vcp_input: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_ddc_input(&id, vcp_input);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_ddc_rgb(id: *const c_char, r: u8, g: u8, b: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_ddc_rgb_gain(&id, [r, g, b]);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_standby(id: *const c_char) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            let ok = eng.standby_display(&id);
            eng.check_command(ok);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_lut(
        id: *const c_char,
        contrast: f32,
        gain: f32,
        gamma: f32,
        warmth: f32,
    ) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_lut(&id, contrast, gain, gamma, warmth);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_reset_lut(id: *const c_char) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.reset_lut(&id);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_refresh_rate(id: *const c_char, hz: u32) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        let did = id.as_str();
        if let Ok(mut eng) = engine().try_lock()
            && let Some(cur) = eng
                .displays
                .iter()
                .find(|d| d.id == did)
                .map(|d| d.current_mode)
        {
            let mut m = cur;
            m.refresh_hz = hz;
            let ok = eng.set_mode(did, m);
            eng.check_command(ok);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_rotation(id: *const c_char, deg: u32) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            let ok = eng.set_rotation(&id, deg);
            eng.check_command(ok);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_make_primary(id: *const c_char) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        if let Ok(mut eng) = engine().try_lock() {
            let ok = eng.make_primary(&id);
            eng.check_command(ok);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_dim_on_lock(id: *const c_char, enabled: u8) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        let did = id.as_str();
        if let Ok(mut eng) = engine().try_lock() {
            if let Some(p) = eng.config.displays.get_mut(did) {
                p.dim_on_lock = enabled != 0;
            }
            eng.persist();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_wallpaper(id: *const c_char, path_utf8: *const c_char) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        let did = id.as_str();
        let opt = if path_utf8.is_null() {
            None
        } else {
            let Some(path) = read_utf8(path_utf8) else {
                return;
            };
            (!path.is_empty()).then_some(path)
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_wallpaper(did, opt);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_wallpaper_opts(
        id: *const c_char,
        fit: u8,
        speed: f32,
        mute: u8,
        volume: f32,
    ) {
        let Some(id) = read_utf8(id).filter(|id| !id.is_empty()) else {
            return;
        };
        let did = id.as_str();
        let f = if fit == 1 {
            WallpaperFit::Fit
        } else {
            WallpaperFit::Fill
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_wallpaper_options(did, f, speed, mute != 0, volume);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_auto_pause(on_fs: u8, on_bat: u8, on_lock: u8) {
        if let Ok(mut eng) = engine().try_lock() {
            eng.config.pause_on_fullscreen = on_fs != 0;
            eng.config.pause_on_battery = on_bat != 0;
            eng.config.pause_on_lock = on_lock != 0;
            eng.persist();
            eng.tick_auto_pause();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_show_osd(enabled: u8) {
        if let Ok(mut eng) = engine().try_lock() {
            eng.config.show_osd = enabled != 0;
            if enabled == 0 {
                eng.last_osd = None;
            }
            eng.persist();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_theme(mode: u8) {
        let theme = match mode {
            1 => ThemeMode::Light,
            2 => ThemeMode::Dark,
            _ => ThemeMode::System,
        };
        if let Ok(mut eng) = engine().try_lock() {
            eng.set_theme(theme);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_set_launch_at_login(enabled: u8) {
        if let Ok(mut eng) = engine().try_lock() {
            let ok = eng.set_launch_at_login(enabled != 0);
            eng.check_command(ok);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_refresh_displays() {
        let initialized = ENGINE.get().is_some();
        if let Ok(mut eng) = engine().try_lock() {
            if initialized {
                eng.refresh_displays();
            }
            eng.apply_all_saved();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_tick() {
        if let Ok(mut eng) = engine().try_lock() {
            eng.tick_auto_pause();
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_on_lock(locked: u8) {
        if let Ok(mut eng) = engine().try_lock() {
            eng.on_session_lock_changed(locked != 0);
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_open_config() {
        let path = AppConfig::config_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
            if let Ok(c) = CString::new(dir.to_string_lossy().as_ref()) {
                unsafe { lumawin_open_config_folder(c.as_ptr()) };
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn lumawin_rust_shutdown() {
        if let Ok(mut eng) = engine().try_lock() {
            eng.shutdown();
        }
    }
}

#[cfg(target_os = "windows")]
pub use win::{new_engine_for_cli, run_native_app};

#[cfg(not(target_os = "windows"))]
pub fn new_engine_for_cli() -> crate::engine::LumaEngine<crate::engine::MockBackend> {
    crate::engine::LumaEngine::new(crate::engine::MockBackend::default())
}

#[cfg(not(target_os = "windows"))]
pub fn run_native_app() -> i32 {
    eprintln!(
        "LumaWin native UI requires Windows 10/11. Use `--status`, `--version`, or build on Windows."
    );
    1
}
