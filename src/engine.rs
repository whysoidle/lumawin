//! Core LumaWin state machine & display orchestration engine.
//!
//! Coordinates physical displays, DDC/CI, HDR, refresh rate / rotation modes,
//! sub-zero dimming + Color LUT gamma ramps, Day/Evening/Gaming presets,
//! auto-pause live wallpapers, OSD HUD notifications, and persistent config.

use crate::config::{
    AppConfig, DisplayMode, DisplayProfile, MotionStyle, PresetKind, ThemeMode, WallpaperFit,
};
use crate::i18n::tr;
use crate::lut::{GammaRamp, LutParams};

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PhysicalDisplay {
    pub id: String,
    pub device_name: String,
    pub friendly_name: String,
    pub is_primary: bool,
    pub is_builtin: bool,
    pub ddc_available: bool,
    pub hdr_supported: bool,
    pub hdr_enabled: bool,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    pub current_mode: DisplayMode,
    pub available_modes: Vec<DisplayMode>,
    pub hardware_brightness: Option<u8>,
    pub hardware_contrast: Option<u8>,
    pub hardware_volume: Option<u8>,
    pub hardware_input: Option<u8>,
    pub hardware_rgb_gain: Option<[u8; 3]>,
}

#[derive(Debug, Clone)]
pub struct DisplaySnapshot {
    pub physical: PhysicalDisplay,
    pub profile: DisplayProfile,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct EngineSnapshot {
    pub displays: Vec<DisplaySnapshot>,
    pub is_on_battery: bool,
    pub is_locked: bool,
    pub is_fullscreen_active: bool,
    pub theme: ThemeMode,
    pub motion_style: MotionStyle,
    pub use_transparency: bool,
    pub window_bounds: Option<[i32; 4]>,
    pub sync_brightness: bool,
    pub pause_on_fullscreen: bool,
    pub pause_on_battery: bool,
    pub pause_on_lock: bool,
    pub show_osd: bool,
    pub hotkeys_enabled: bool,
    pub launch_at_login: bool,
    pub active_preset: Option<PresetKind>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct OsdMessage {
    pub title: String,
    pub value_text: String,
    pub progress: Option<f32>,
    pub accent_kind: OsdKind,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OsdKind {
    Brightness,
    Volume,
    Preset,
    Info,
    Warning,
}

/// Platform operations implemented by Win32 backend on Windows (and stub backend on other OSes for tests).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct WallpaperSpec<'a> {
    pub path: Option<&'a str>,
    pub fit: WallpaperFit,
    pub speed: f32,
    pub mute: bool,
    pub volume: f32,
    pub paused: bool,
}

#[allow(dead_code)]
pub trait DisplayBackend {
    fn enumerate_displays(&self) -> Vec<PhysicalDisplay>;
    fn is_on_battery(&self) -> bool;
    fn is_fullscreen_on_monitor(&self, display_id: &str) -> bool;
    fn set_hardware_brightness(&self, display_id: &str, is_builtin: bool, percent: u8) -> bool;
    fn set_ddc_contrast(&self, display_id: &str, percent: u8) -> bool;
    fn set_ddc_volume(&self, display_id: &str, percent: u8) -> bool;
    fn set_ddc_input(&self, display_id: &str, vcp_code: u8) -> bool;
    fn set_ddc_rgb_gain(&self, display_id: &str, rgb: [u8; 3]) -> bool;
    fn set_ddc_standby(&self, display_id: &str) -> bool;
    fn set_gamma_ramp(&self, display_id: &str, ramp: &GammaRamp) -> bool;
    fn set_hdr(&self, display_id: &str, enabled: bool) -> bool;
    fn set_display_mode(&self, display_id: &str, mode: DisplayMode) -> bool;
    fn set_primary_display(&self, display_id: &str) -> bool;
    fn set_launch_at_login(&self, enabled: bool) -> bool;
    fn get_launch_at_login(&self) -> bool;
    fn apply_wallpaper(&mut self, display: &PhysicalDisplay, spec: WallpaperSpec<'_>);
    fn shutdown_wallpapers(&mut self);
}

pub struct LumaEngine<B: DisplayBackend> {
    pub backend: B,
    pub config: AppConfig,
    pub displays: Vec<PhysicalDisplay>,
    pub is_locked: bool,
    pub is_on_battery: bool,
    pub last_osd: Option<OsdMessage>,
    pub last_error: Option<String>,
    load_error: Option<String>,
}

#[allow(dead_code)]
impl<B: DisplayBackend> LumaEngine<B> {
    pub fn new(backend: B) -> Self {
        let loaded = if cfg!(test) {
            Ok(AppConfig::default())
        } else {
            AppConfig::load()
        };
        let (mut config, load_error) = match loaded {
            Ok(cfg) => (cfg, None),
            Err(e) => (AppConfig::default(), Some(format!("config.json: {e}"))),
        };
        config.launch_at_login = backend.get_launch_at_login();
        let mut eng = Self {
            backend,
            config,
            displays: Vec::new(),
            is_locked: false,
            is_on_battery: false,
            last_osd: None,
            last_error: load_error.clone(),
            load_error,
        };
        eng.refresh_displays();
        eng
    }

    pub fn persist(&mut self) {
        if self.load_error.is_some() {
            // Do not overwrite an unreadable user profile with defaults.
            self.last_error.clone_from(&self.load_error);
            return;
        }
        if !cfg!(test)
            && let Err(err) = self.config.save()
        {
            self.last_error = Some(format!(
                "{}: {err}",
                tr("Ошибка записи настроек", "Cannot save settings")
            ));
        }
    }

    pub fn check_command(&mut self, success: bool) -> bool {
        if !success {
            self.last_error = Some(
                tr(
                    "Устройство или система отклонили команду",
                    "Device or system rejected the command",
                )
                .into(),
            );
        }
        success
    }

    pub fn refresh_displays(&mut self) {
        let next = self.backend.enumerate_displays();
        for old in &self.displays {
            if !next.iter().any(|d| d.id == old.id) {
                self.backend.apply_wallpaper(
                    old,
                    WallpaperSpec {
                        path: None,
                        fit: WallpaperFit::Fill,
                        speed: 1.0,
                        mute: true,
                        volume: 0.0,
                        paused: true,
                    },
                );
            }
        }
        self.displays = next;
        self.is_on_battery = self.backend.is_on_battery();

        for phys in &self.displays {
            let prof = self
                .config
                .displays
                .entry(phys.id.clone())
                .or_insert_with(|| {
                    let mut p = DisplayProfile::new(phys.id.clone(), phys.friendly_name.clone());
                    // An unknown backlight must not dim a new display on first launch.
                    p.brightness =
                        f32::from(phys.hardware_brightness.unwrap_or(100).min(100)) / 100.0;
                    p
                });
            prof.name = phys.friendly_name.clone();
            prof.hdr_enabled = phys.hdr_enabled;
            if let Some(c) = phys.hardware_contrast {
                prof.ddc_contrast = c;
            }
            if let Some(v) = phys.hardware_volume {
                prof.ddc_volume = v;
            }
            if let Some(inp) = phys.hardware_input {
                prof.ddc_input = inp;
            }
            if let Some(rgb) = phys.hardware_rgb_gain {
                prof.ddc_rgb_gain = rgb;
            }
        }
    }

    pub fn apply_all_saved(&mut self) {
        if self.load_error.is_some() {
            return;
        }
        let ids: Vec<String> = self.displays.iter().map(|d| d.id.clone()).collect();
        for id in ids {
            // Leave an existing ICC calibration alone if the display already
            // matches the requested brightness and no LUT effect is configured.
            if let Some(phys) = self.physical_by_id(&id)
                && let Some(profile) = self.config.displays.get(&id)
                && (profile.has_lut_adjustments()
                    || (self.is_locked && profile.dim_on_lock)
                    || (profile.brightness * 100.0).round() as u8
                        != phys.hardware_brightness.unwrap_or(100))
            {
                self.apply_brightness_and_lut(&id);
            }
            self.sync_wallpaper(&id);
        }
    }

    pub fn snapshot(&mut self) -> EngineSnapshot {
        self.is_on_battery = self.backend.is_on_battery();
        let mut any_fs = false;
        let displays = self
            .displays
            .iter()
            .map(|phys| {
                if self.backend.is_fullscreen_on_monitor(&phys.id) {
                    any_fs = true;
                }
                let prof = self
                    .config
                    .displays
                    .get(&phys.id)
                    .cloned()
                    .unwrap_or_else(|| {
                        DisplayProfile::new(phys.id.clone(), phys.friendly_name.clone())
                    });
                DisplaySnapshot {
                    physical: phys.clone(),
                    profile: prof,
                }
            })
            .collect();

        EngineSnapshot {
            displays,
            is_on_battery: self.is_on_battery,
            is_locked: self.is_locked,
            is_fullscreen_active: any_fs,
            theme: self.config.theme,
            motion_style: self.config.motion_style,
            use_transparency: self.config.use_transparency,
            window_bounds: self.config.window_bounds,
            sync_brightness: self.config.sync_brightness,
            pause_on_fullscreen: self.config.pause_on_fullscreen,
            pause_on_battery: self.config.pause_on_battery,
            pause_on_lock: self.config.pause_on_lock,
            show_osd: self.config.show_osd,
            hotkeys_enabled: self.config.hotkeys_enabled,
            launch_at_login: self.config.launch_at_login,
            active_preset: self.config.active_preset,
        }
    }

    fn physical_by_id(&self, id: &str) -> Option<&PhysicalDisplay> {
        self.displays.iter().find(|d| d.id == id)
    }

    pub fn set_brightness(&mut self, display_id: &str, value: f32, emit_osd: bool) {
        if !value.is_finite() || self.physical_by_id(display_id).is_none() {
            return;
        }
        let clamped = value.clamp(-0.5, 1.0);
        let targets: Vec<String> = if self.config.sync_brightness {
            self.displays.iter().map(|d| d.id.clone()).collect()
        } else {
            vec![display_id.to_string()]
        };

        for id in &targets {
            if let Some(p) = self.config.displays.get_mut(id) {
                p.brightness = clamped;
            }
            self.apply_brightness_and_lut(id);
        }
        self.config.active_preset = None;
        self.persist();

        if emit_osd && self.config.show_osd {
            let pct = (clamped * 100.0).round() as i32;
            let label = if self.config.sync_brightness && targets.len() > 1 {
                tr("Яркость (все экраны)", "Brightness (All)").to_string()
            } else {
                self.physical_by_id(display_id)
                    .map(|d| d.friendly_name.clone())
                    .unwrap_or_else(|| tr("Яркость", "Brightness").to_string())
            };
            self.last_osd = Some(OsdMessage {
                title: label,
                value_text: format!("{pct}%"),
                progress: Some(((clamped + 0.5) / 1.5).clamp(0.0, 1.0)),
                accent_kind: OsdKind::Brightness,
            });
        }
    }

    pub fn adjust_brightness_step(&mut self, display_id: &str, delta: f32) {
        let cur = self
            .config
            .displays
            .get(display_id)
            .map(|p| p.brightness)
            .unwrap_or(0.75);
        self.set_brightness(display_id, cur + delta, true);
    }

    pub fn apply_brightness_and_lut(&mut self, display_id: &str) {
        let Some(phys) = self.physical_by_id(display_id) else {
            return;
        };
        let Some(prof) = self.config.displays.get(display_id) else {
            return;
        };

        let brightness = if self.is_locked && prof.dim_on_lock {
            prof.brightness.min(-0.45)
        } else {
            prof.brightness
        };
        let hw_ok = if phys.is_builtin || (phys.ddc_available && prof.ddc_enabled) {
            let hw_pct = if brightness <= 0.0 {
                0u8
            } else {
                (brightness * 100.0).round().clamp(0.0, 100.0) as u8
            };
            self.backend
                .set_hardware_brightness(display_id, phys.is_builtin, hw_pct)
        } else {
            false
        };

        // GDI gamma ramps have undefined behavior in HDR.
        if phys.hdr_enabled {
            if !hw_ok || brightness < 0.0 || prof.has_lut_adjustments() {
                self.last_error = Some(
                    tr(
                        "В HDR недоступно программное затемнение и LUT",
                        "Software dimming and LUT unavailable in HDR",
                    )
                    .into(),
                );
            }
            return;
        }
        let ramp = GammaRamp::from_params(LutParams {
            brightness,
            software_brightness: !hw_ok,
            contrast: prof.lut_contrast,
            gain: prof.lut_gain,
            gamma: prof.lut_gamma,
            warmth: prof.lut_warmth,
        });
        self.check_command(self.backend.set_gamma_ramp(display_id, &ramp));
    }

    fn ddc_enabled(&self, id: &str) -> bool {
        self.physical_by_id(id).is_some_and(|d| d.ddc_available)
            && self.config.displays.get(id).is_some_and(|p| p.ddc_enabled)
    }

    pub fn set_ddc_contrast(&mut self, display_id: &str, value: u8) {
        let v = value.min(100);
        if !self.check_command(
            self.ddc_enabled(display_id) && self.backend.set_ddc_contrast(display_id, v),
        ) {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            p.ddc_contrast = v;
        }
        self.persist();
    }

    pub fn set_ddc_volume(&mut self, display_id: &str, value: u8, emit_osd: bool) {
        let v = value.min(100);
        if !self.check_command(
            self.ddc_enabled(display_id) && self.backend.set_ddc_volume(display_id, v),
        ) {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            p.ddc_volume = v;
        }
        self.persist();
        if emit_osd && self.config.show_osd {
            self.last_osd = Some(OsdMessage {
                title: tr("Громкость монитора", "Monitor Volume").to_string(),
                value_text: format!("{v}%"),
                progress: Some((v as f32) / 100.0),
                accent_kind: OsdKind::Volume,
            });
        }
    }

    pub fn set_ddc_input(&mut self, display_id: &str, vcp_input: u8) {
        if !self.check_command(
            self.ddc_enabled(display_id) && self.backend.set_ddc_input(display_id, vcp_input),
        ) {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            p.ddc_input = vcp_input;
        }
        self.persist();
    }

    pub fn set_ddc_rgb_gain(&mut self, display_id: &str, rgb: [u8; 3]) {
        let clamped = [rgb[0].min(100), rgb[1].min(100), rgb[2].min(100)];
        if !self.check_command(
            self.ddc_enabled(display_id) && self.backend.set_ddc_rgb_gain(display_id, clamped),
        ) {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            p.ddc_rgb_gain = clamped;
        }
        self.persist();
    }

    pub fn standby_display(&mut self, display_id: &str) -> bool {
        self.ddc_enabled(display_id) && self.backend.set_ddc_standby(display_id)
    }

    pub fn set_lut(&mut self, display_id: &str, contrast: f32, gain: f32, gamma: f32, warmth: f32) {
        if self.physical_by_id(display_id).is_none() {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            if ![contrast, gain, gamma, warmth]
                .iter()
                .all(|v| v.is_finite())
            {
                return;
            }
            self.config.active_preset = None;
            p.lut_contrast = contrast.clamp(-0.5, 0.5);
            p.lut_gain = gain.clamp(-0.5, 0.5);
            p.lut_gamma = gamma.clamp(-0.5, 0.5);
            p.lut_warmth = warmth.clamp(0.0, 1.0);
        }
        self.apply_brightness_and_lut(display_id);
        self.persist();
    }

    pub fn reset_lut(&mut self, display_id: &str) {
        self.set_lut(display_id, 0.0, 0.0, 0.0, 0.0);
    }

    pub fn set_hdr(&mut self, display_id: &str, enabled: bool) -> bool {
        if !self
            .physical_by_id(display_id)
            .is_some_and(|p| p.hdr_supported)
        {
            return false;
        }
        let ok = self.backend.set_hdr(display_id, enabled);
        if ok {
            if let Some(d) = self.displays.iter_mut().find(|d| d.id == display_id) {
                d.hdr_enabled = enabled;
            }
            if let Some(p) = self.config.displays.get_mut(display_id) {
                p.hdr_enabled = enabled;
            }
            if !enabled {
                self.apply_brightness_and_lut(display_id);
            }
            self.persist();
            if self.config.show_osd {
                self.last_osd = Some(OsdMessage {
                    title: "HDR".to_string(),
                    value_text: if enabled {
                        tr("Вкл", "On").to_string()
                    } else {
                        tr("Выкл", "Off").to_string()
                    },
                    progress: None,
                    accent_kind: OsdKind::Info,
                });
            }
        }
        ok
    }

    pub fn set_mode(&mut self, display_id: &str, mode: DisplayMode) -> bool {
        if self.physical_by_id(display_id).is_none() {
            return false;
        }
        let ok = self.backend.set_display_mode(display_id, mode);
        if ok {
            self.config.active_preset = None;
            self.refresh_displays();
            self.persist();
        }
        ok
    }

    pub fn set_rotation(&mut self, display_id: &str, orientation: u32) -> bool {
        if !matches!(orientation, 0 | 90 | 180 | 270) {
            return false;
        }
        let Some(cur) = self.physical_by_id(display_id).map(|d| d.current_mode) else {
            return false;
        };
        let mut target = cur;
        // Swap width/height if toggling between landscape (0/180) and portrait (90/270)
        let cur_portrait = cur.orientation == 90 || cur.orientation == 270;
        let new_portrait = orientation == 90 || orientation == 270;
        if cur_portrait != new_portrait {
            std::mem::swap(&mut target.width, &mut target.height);
        }
        target.orientation = orientation;
        self.set_mode(display_id, target)
    }

    pub fn make_primary(&mut self, display_id: &str) -> bool {
        if self.physical_by_id(display_id).is_none() {
            return false;
        }
        let ok = self.backend.set_primary_display(display_id);
        if ok {
            self.refresh_displays();
        }
        ok
    }

    pub fn apply_preset(&mut self, preset: PresetKind) {
        let ids: Vec<String> = self.displays.iter().map(|d| d.id.clone()).collect();
        for id in &ids {
            if let Some(p) = self.config.displays.get_mut(id) {
                match preset {
                    PresetKind::Day => {
                        p.brightness = 0.85;
                        p.lut_contrast = 0.0;
                        p.lut_gain = 0.0;
                        p.lut_gamma = 0.0;
                        p.lut_warmth = 0.0;
                    }
                    PresetKind::Evening => {
                        p.brightness = 0.35;
                        p.lut_contrast = -0.05;
                        p.lut_gain = 0.0;
                        p.lut_gamma = -0.04;
                        p.lut_warmth = 0.55;
                    }
                    PresetKind::Gaming => {
                        p.brightness = 1.0;
                        p.lut_contrast = 0.08;
                        p.lut_gain = 0.04;
                        p.lut_gamma = 0.04;
                        p.lut_warmth = 0.0;
                    }
                }
            }
            self.apply_brightness_and_lut(id);

            // Gaming preset: switch to highest available refresh rate at current resolution
            if preset == PresetKind::Gaming
                && let Some(phys) = self.physical_by_id(id).cloned()
                && let Some(best) = phys
                    .available_modes
                    .iter()
                    .filter(|m| {
                        m.width == phys.current_mode.width
                            && m.height == phys.current_mode.height
                            && m.orientation == phys.current_mode.orientation
                    })
                    .max_by_key(|m| m.refresh_hz)
                    .copied()
                && best.refresh_hz > phys.current_mode.refresh_hz
            {
                self.check_command(self.backend.set_display_mode(id, best));
            }
        }

        if preset == PresetKind::Gaming {
            self.refresh_displays();
        }

        self.config.active_preset = Some(preset);
        self.persist();

        if self.config.show_osd {
            let name = match preset {
                PresetKind::Day => tr("Пресет: День", "Preset: Day"),
                PresetKind::Evening => tr("Пресет: Вечер", "Preset: Evening"),
                PresetKind::Gaming => tr("Пресет: Игры", "Preset: Gaming"),
            };
            self.last_osd = Some(OsdMessage {
                title: name.to_string(),
                value_text: match preset {
                    PresetKind::Day => "85%".into(),
                    PresetKind::Evening => "35% • Warm".into(),
                    PresetKind::Gaming => "100% • Max Hz".into(),
                },
                progress: None,
                accent_kind: OsdKind::Preset,
            });
        }
    }

    pub fn set_wallpaper(&mut self, display_id: &str, path: Option<String>) {
        if self.physical_by_id(display_id).is_none() {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            p.wallpaper_path = path;
        }
        self.sync_wallpaper(display_id);
        self.persist();
    }

    pub fn set_wallpaper_options(
        &mut self,
        display_id: &str,
        fit: WallpaperFit,
        speed: f32,
        mute: bool,
        volume: f32,
    ) {
        if self.physical_by_id(display_id).is_none() {
            return;
        }
        if let Some(p) = self.config.displays.get_mut(display_id) {
            if !speed.is_finite() || !volume.is_finite() {
                return;
            }
            p.wallpaper_fit = fit;
            p.wallpaper_speed = speed.clamp(0.5, 1.5);
            p.wallpaper_mute = mute;
            p.wallpaper_volume = volume.clamp(0.0, 1.0);
        }
        self.sync_wallpaper(display_id);
        self.persist();
    }

    pub fn sync_wallpaper(&mut self, display_id: &str) {
        let Some(phys) = self.physical_by_id(display_id).cloned() else {
            return;
        };
        let Some(prof) = self.config.displays.get(display_id).cloned() else {
            return;
        };

        let should_pause = (self.config.pause_on_lock && self.is_locked)
            || (self.config.pause_on_battery && self.is_on_battery)
            || (self.config.pause_on_fullscreen
                && self.backend.is_fullscreen_on_monitor(display_id));

        self.backend.apply_wallpaper(
            &phys,
            WallpaperSpec {
                path: prof.wallpaper_path.as_deref(),
                fit: prof.wallpaper_fit,
                speed: prof.wallpaper_speed,
                mute: prof.wallpaper_mute,
                volume: prof.wallpaper_volume,
                paused: should_pause,
            },
        );
    }

    pub fn tick_auto_pause(&mut self) {
        self.is_on_battery = self.backend.is_on_battery();
        let ids: Vec<String> = self.displays.iter().map(|d| d.id.clone()).collect();
        for id in ids {
            if self
                .config
                .displays
                .get(&id)
                .and_then(|p| p.wallpaper_path.as_ref())
                .is_some()
            {
                self.sync_wallpaper(&id);
            }
        }
    }

    pub fn on_session_lock_changed(&mut self, locked: bool) {
        if self.is_locked == locked {
            return;
        }
        self.is_locked = locked;
        // Never persist the temporary lock-screen dim level.
        let ids: Vec<_> = self
            .displays
            .iter()
            .filter(|d| {
                self.config
                    .displays
                    .get(&d.id)
                    .is_some_and(|p| p.dim_on_lock)
            })
            .map(|d| d.id.clone())
            .collect();
        for id in ids {
            self.apply_brightness_and_lut(&id);
        }
        self.tick_auto_pause();
    }

    pub fn set_theme(&mut self, theme: ThemeMode) {
        self.config.theme = theme;
        self.persist();
    }

    pub fn set_motion_style(&mut self, motion_style: MotionStyle) {
        self.config.motion_style = motion_style;
        self.persist();
    }

    pub fn set_use_transparency(&mut self, enabled: bool) {
        self.config.use_transparency = enabled;
        self.persist();
    }

    pub fn set_window_bounds(&mut self, bounds: [i32; 4]) {
        if self.config.window_bounds != Some(bounds) {
            self.config.window_bounds = Some(bounds);
            self.persist();
        }
    }

    pub fn set_launch_at_login(&mut self, enabled: bool) -> bool {
        let ok = self.backend.set_launch_at_login(enabled);
        if ok {
            self.config.launch_at_login = enabled;
            self.persist();
        }
        ok
    }

    pub fn shutdown(&mut self) {
        // Restore identity LUT only if user didn't want persistent? Keep saved brightness/LUT,
        // just cleanly tear down live wallpaper windows so desktop restores static wallpaper.
        if self.is_locked {
            self.is_locked = false;
            for d in self.displays.clone() {
                if self
                    .config
                    .displays
                    .get(&d.id)
                    .is_some_and(|p| p.dim_on_lock)
                {
                    self.apply_brightness_and_lut(&d.id);
                }
            }
        }
        self.backend.shutdown_wallpapers();
    }
}

/// Stub backend used on non-Windows hosts for unit tests & CLI inspection.
#[cfg(any(test, not(target_os = "windows")))]
pub struct MockBackend {
    pub displays: Vec<PhysicalDisplay>,
    pub launch_at_login: bool,
    pub last_mode: std::cell::Cell<Option<DisplayMode>>,
    pub last_percent: std::cell::Cell<Option<u8>>,
    pub last_ramp: std::cell::RefCell<Option<GammaRamp>>,
    pub last_wallpaper_paused: std::cell::RefCell<Option<bool>>,
}

#[cfg(any(test, not(target_os = "windows")))]
impl Default for MockBackend {
    fn default() -> Self {
        Self {
            displays: vec![PhysicalDisplay {
                id: r"\\.\DISPLAY1".to_string(),
                device_name: r"\\.\DISPLAY1".to_string(),
                friendly_name: "Preview Monitor 27\" 165Hz".to_string(),
                is_primary: true,
                is_builtin: false,
                ddc_available: true,
                hdr_supported: true,
                hdr_enabled: false,
                left: 0,
                top: 0,
                width: 2560,
                height: 1440,
                current_mode: DisplayMode {
                    width: 2560,
                    height: 1440,
                    refresh_hz: 60,
                    orientation: 0,
                },
                available_modes: vec![
                    DisplayMode {
                        width: 2560,
                        height: 1440,
                        refresh_hz: 60,
                        orientation: 0,
                    },
                    DisplayMode {
                        width: 2560,
                        height: 1440,
                        refresh_hz: 165,
                        orientation: 0,
                    },
                ],
                hardware_brightness: Some(75),
                hardware_contrast: Some(70),
                hardware_volume: Some(50),
                hardware_input: Some(0x0F),
                hardware_rgb_gain: Some([100, 100, 100]),
            }],
            launch_at_login: false,
            last_mode: Default::default(),
            last_percent: Default::default(),
            last_ramp: std::cell::RefCell::new(None),
            last_wallpaper_paused: std::cell::RefCell::new(None),
        }
    }
}

#[cfg(any(test, not(target_os = "windows")))]
impl DisplayBackend for MockBackend {
    fn enumerate_displays(&self) -> Vec<PhysicalDisplay> {
        self.displays.clone()
    }
    fn is_on_battery(&self) -> bool {
        false
    }
    fn is_fullscreen_on_monitor(&self, _display_id: &str) -> bool {
        false
    }
    fn set_hardware_brightness(&self, _display_id: &str, _is_builtin: bool, percent: u8) -> bool {
        self.last_percent.set(Some(percent));
        true
    }
    fn set_ddc_contrast(&self, _display_id: &str, _percent: u8) -> bool {
        true
    }
    fn set_ddc_volume(&self, _display_id: &str, _percent: u8) -> bool {
        true
    }
    fn set_ddc_input(&self, _display_id: &str, _vcp_code: u8) -> bool {
        true
    }
    fn set_ddc_rgb_gain(&self, _display_id: &str, _rgb: [u8; 3]) -> bool {
        true
    }
    fn set_ddc_standby(&self, _display_id: &str) -> bool {
        true
    }
    fn set_gamma_ramp(&self, _display_id: &str, ramp: &GammaRamp) -> bool {
        *self.last_ramp.borrow_mut() = Some(ramp.clone());
        true
    }
    fn set_hdr(&self, _display_id: &str, _enabled: bool) -> bool {
        true
    }
    fn set_display_mode(&self, _display_id: &str, mode: DisplayMode) -> bool {
        self.last_mode.set(Some(mode));
        true
    }
    fn set_primary_display(&self, _display_id: &str) -> bool {
        true
    }
    fn set_launch_at_login(&self, _enabled: bool) -> bool {
        true
    }
    fn get_launch_at_login(&self) -> bool {
        self.launch_at_login
    }
    fn apply_wallpaper(&mut self, _display: &PhysicalDisplay, spec: WallpaperSpec<'_>) {
        *self.last_wallpaper_paused.borrow_mut() = Some(spec.paused);
    }
    fn shutdown_wallpapers(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evening_preset_sets_warmth_and_low_brightness() {
        let mut eng = LumaEngine::new(MockBackend::default());
        eng.apply_preset(PresetKind::Evening);
        let p = eng.config.displays.get(r"\\.\DISPLAY1").unwrap();
        assert!((p.brightness - 0.35).abs() < 0.001);
        assert!(p.lut_warmth > 0.5);
        assert_eq!(eng.config.active_preset, Some(PresetKind::Evening));
        assert!(eng.last_osd.is_some());
    }

    #[test]
    fn lock_dimming_and_unlock_restore() {
        let mut eng = LumaEngine::new(MockBackend::default());
        let id = r"\\.\DISPLAY1";
        eng.config.displays.get_mut(id).unwrap().dim_on_lock = true;
        eng.set_brightness(id, 0.80, false);
        eng.on_session_lock_changed(true);
        eng.on_session_lock_changed(true);
        assert_eq!(eng.backend.last_percent.get(), Some(0));
        assert!(eng.backend.last_ramp.borrow().as_ref().unwrap().red[255] < 30000);
        assert_eq!(eng.config.displays[id].brightness, 0.80);
        eng.on_session_lock_changed(false);
        assert_eq!(eng.backend.last_percent.get(), Some(80));
        assert!((eng.config.displays.get(id).unwrap().brightness - 0.80).abs() < 0.001);
    }

    #[test]
    fn rotation_swaps_dimensions_between_landscape_and_portrait() {
        let mut eng = LumaEngine::new(MockBackend::default());
        let id = r"\\.\DISPLAY1";
        assert!(eng.set_rotation(id, 90));
        let mode = eng.backend.last_mode.get().unwrap();
        assert_eq!(
            (mode.width, mode.height, mode.orientation),
            (1440, 2560, 90)
        );
        assert!(!eng.set_rotation(id, 45));
        assert!(eng.set_hdr(id, true));
        assert!(eng.displays[0].hdr_enabled);
        assert_eq!(eng.last_osd.as_ref().unwrap().accent_kind, OsdKind::Info);
    }

    #[test]
    fn ddc_volume_and_lut_reset_work() {
        let mut eng = LumaEngine::new(MockBackend::default());
        let id = r"\\.\DISPLAY1";
        eng.set_ddc_volume(id, 64, true);
        assert_eq!(eng.config.displays.get(id).unwrap().ddc_volume, 64);
        assert_eq!(eng.last_osd.as_ref().unwrap().accent_kind, OsdKind::Volume);
        eng.set_lut(id, 0.2, 0.1, -0.1, 0.4);
        assert!(eng.config.displays.get(id).unwrap().has_lut_adjustments());
        eng.reset_lut(id);
        assert!(!eng.config.displays.get(id).unwrap().has_lut_adjustments());
    }

    #[test]
    fn hdr_skips_gdi_and_invalid_brightness_does_not_sync() {
        let mut eng = LumaEngine::new(MockBackend::default());
        let id = r"\\.\DISPLAY1";
        eng.config.sync_brightness = true;
        eng.set_brightness("", 0.1, false);
        eng.set_brightness(id, f32::NAN, false);
        assert_eq!(eng.backend.last_percent.get(), None);
        eng.set_hdr(id, true);
        eng.set_brightness(id, 0.6, false);
        assert_eq!(eng.backend.last_percent.get(), Some(60));
        assert!(eng.backend.last_ramp.borrow().is_none());
    }

    #[test]
    fn disabled_ddc_preserves_confirmed_volume() {
        let mut eng = LumaEngine::new(MockBackend::default());
        let id = r"\\.\DISPLAY1";
        eng.config.displays.get_mut(id).unwrap().ddc_enabled = false;
        eng.set_ddc_volume(id, 10, true);
        assert_eq!(eng.config.displays[id].ddc_volume, 50);
        assert!(eng.last_osd.is_none() && eng.last_error.is_some());
    }

    #[test]
    fn drag_target_survives_reorder_and_rejects_writes_after_detach() {
        let mut backend = MockBackend::default();
        let mut other = backend.displays[0].clone();
        let target = other.id.clone();
        let mode = other.current_mode;
        other.id = "other".into();
        other.is_primary = false;
        backend.displays.push(other);
        let mut eng = LumaEngine::new(backend);
        eng.config.sync_brightness = false;
        eng.backend.displays.swap(0, 1);
        eng.refresh_displays();
        let untouched = eng.config.displays["other"].clone();
        eng.set_brightness(&target, 0.27, false);
        assert_eq!(eng.config.displays[&target].brightness, 0.27);
        assert_eq!(eng.config.displays["other"], untouched);
        eng.backend.displays.pop();
        eng.refresh_displays();
        eng.config.sync_brightness = true;
        eng.backend.last_percent.set(None);
        let saved = eng.config.displays.clone();
        eng.set_brightness(&target, 0.87, true);
        eng.set_lut(&target, 0.2, 0.1, 0.4, 0.7);
        eng.set_wallpaper_options(&target, WallpaperFit::Fill, 1.3, false, 0.9);
        eng.set_wallpaper(&target, Some("gone.mp4".into()));
        eng.set_ddc_volume(&target, 31, true);
        assert!(!eng.set_mode(&target, mode));
        assert!(!eng.make_primary(&target));
        assert_eq!(eng.config.displays, saved);
        assert_eq!(eng.backend.last_percent.get(), None);
        assert!(eng.backend.last_mode.get().is_none());
        assert!(eng.last_osd.is_none());
    }

    #[test]
    fn detached_display_stops_playback_but_keeps_profile() {
        let mut eng = LumaEngine::new(MockBackend::default());
        let id = r"\\.\DISPLAY1";
        eng.set_wallpaper(id, Some("loop.mp4".into()));
        assert_eq!(*eng.backend.last_wallpaper_paused.borrow(), Some(false));
        eng.backend.displays.clear();
        eng.refresh_displays();
        assert_eq!(*eng.backend.last_wallpaper_paused.borrow(), Some(true));
        assert_eq!(
            eng.config.displays[id].wallpaper_path.as_deref(),
            Some("loop.mp4")
        );
    }

    #[test]
    fn first_launch_preserves_existing_calibration() {
        let mut backend = MockBackend::default();
        backend.displays[0].hardware_brightness = None;
        backend.displays[0].ddc_available = false;
        let mut eng = LumaEngine::new(backend);
        eng.apply_all_saved();
        assert_eq!(eng.backend.last_percent.get(), None);
        assert!(eng.backend.last_ramp.borrow().is_none());
    }

    #[test]
    fn gaming_selects_highest_matching_rate() {
        let mut backend = MockBackend::default();
        backend.displays[0].available_modes.push(DisplayMode {
            refresh_hz: 240,
            ..Default::default()
        });
        let mut eng = LumaEngine::new(backend);
        eng.apply_preset(PresetKind::Gaming);
        assert_eq!(eng.backend.last_mode.get().unwrap().refresh_hz, 165);
        assert_eq!(eng.config.active_preset, Some(PresetKind::Gaming));
        let mut manual = eng.displays[0].current_mode;
        manual.refresh_hz = 60;
        assert!(eng.set_mode(r"\\.\DISPLAY1", manual));
        assert_eq!(eng.config.active_preset, None);
    }
}
