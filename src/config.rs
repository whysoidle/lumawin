//! Persistent JSON configuration for LumaWin (zero external crate dependencies).
//!
//! Stored at `%APPDATA%\LumaWin\config.json` on Windows (or `~/.config/lumawin/config.json` on Unix).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    #[allow(dead_code)]
    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotionStyle {
    Fluid,
    Calm,
    Off,
}

impl MotionStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fluid => "fluid",
            Self::Calm => "calm",
            Self::Off => "off",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "calm" => Self::Calm,
            "off" | "none" | "reduced" => Self::Off,
            _ => Self::Fluid,
        }
    }

    #[allow(dead_code)]
    pub fn next(self) -> Self {
        match self {
            Self::Fluid => Self::Calm,
            Self::Calm => Self::Off,
            Self::Off => Self::Fluid,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WallpaperFit {
    Fill,
    Fit,
}

impl WallpaperFit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fill => "fill",
            Self::Fit => "fit",
        }
    }

    pub fn from_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("fit") {
            Self::Fit
        } else {
            Self::Fill
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresetKind {
    Day,
    Evening,
    Gaming,
}

impl PresetKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Evening => "evening",
            Self::Gaming => "gaming",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "day" => Some(Self::Day),
            "evening" => Some(Self::Evening),
            "gaming" => Some(Self::Gaming),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub refresh_hz: u32,
    /// Rotation degrees: 0, 90, 180, 270.
    pub orientation: u32,
}

impl Default for DisplayMode {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            orientation: 0,
        }
    }
}

impl DisplayMode {
    pub fn label(&self) -> String {
        if self.orientation != 0 {
            format!(
                "{}×{} @ {}Hz ({}°)",
                self.width, self.height, self.refresh_hz, self.orientation
            )
        } else {
            format!("{}×{} @ {}Hz", self.width, self.height, self.refresh_hz)
        }
    }

    #[allow(dead_code)]
    pub fn short_label(&self) -> String {
        format!("{}×{} {}Hz", self.width, self.height, self.refresh_hz)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DisplayProfile {
    pub id: String,
    pub name: String,
    /// `-0.50..=1.0` (`0.0..=1.0` hardware/DDC/LCD, `< 0.0` sub-zero LUT night dimming)
    pub brightness: f32,
    pub ddc_enabled: bool,
    pub ddc_contrast: u8,
    pub ddc_volume: u8,
    pub ddc_input: u8,
    pub ddc_rgb_gain: [u8; 3],
    pub lut_contrast: f32,
    pub lut_gain: f32,
    pub lut_gamma: f32,
    pub lut_warmth: f32,
    pub hdr_enabled: bool,
    pub protect_mode: bool,
    pub favorite_modes: Vec<DisplayMode>,
    pub dim_on_lock: bool,
    pub wallpaper_path: Option<String>,
    pub wallpaper_fit: WallpaperFit,
    pub wallpaper_speed: f32,
    pub wallpaper_mute: bool,
    pub wallpaper_volume: f32,
}

impl DisplayProfile {
    pub fn new(id: String, name: String) -> Self {
        Self {
            id,
            name,
            brightness: 0.75,
            ddc_enabled: true,
            ddc_contrast: 70,
            ddc_volume: 50,
            ddc_input: 0x0F, // DisplayPort 1 default
            ddc_rgb_gain: [100, 100, 100],
            lut_contrast: 0.0,
            lut_gain: 0.0,
            lut_gamma: 0.0,
            lut_warmth: 0.0,
            hdr_enabled: false,
            protect_mode: false,
            favorite_modes: Vec::new(),
            dim_on_lock: false,
            wallpaper_path: None,
            wallpaper_fit: WallpaperFit::Fill,
            wallpaper_speed: 1.0,
            wallpaper_mute: true,
            wallpaper_volume: 0.0,
        }
    }

    pub fn has_lut_adjustments(&self) -> bool {
        self.brightness < -0.001
            || self.lut_contrast.abs() > 0.001
            || self.lut_gain.abs() > 0.001
            || self.lut_gamma.abs() > 0.001
            || self.lut_warmth > 0.001
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppConfig {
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
    pub displays: BTreeMap<String, DisplayProfile>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            motion_style: MotionStyle::Fluid,
            use_transparency: true,
            window_bounds: None,
            sync_brightness: false,
            pause_on_fullscreen: true,
            pause_on_battery: true,
            pause_on_lock: true,
            show_osd: true,
            hotkeys_enabled: true,
            launch_at_login: false,
            active_preset: None,
            displays: BTreeMap::new(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Ok(appdata) = std::env::var("APPDATA") {
                return PathBuf::from(appdata).join("LumaWin").join("config.json");
            }
        }
        if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")) {
            return PathBuf::from(home)
                .join(".config")
                .join("lumawin")
                .join("config.json");
        }
        PathBuf::from("lumawin-config.json")
    }

    pub fn load() -> Result<Self, String> {
        let path = Self::config_path();
        match fs::read_to_string(&path) {
            Ok(text) => Self::from_json(&text),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err.to_string()),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create_dir_all: {e}"))?;
        }
        let json = self.to_json();
        // A failed replace must leave the last valid configuration intact.
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, &json).map_err(|e| format!("write tmp: {e}"))?;
        if let Err(err) = fs::rename(&tmp, &path) {
            let _ = fs::remove_file(&tmp);
            return Err(format!("replace config: {err}"));
        }
        Ok(())
    }

    pub fn to_json(&self) -> String {
        let mut out = String::with_capacity(2048);
        out.push_str("{\n");
        push_kv_str(&mut out, 2, "theme", self.theme.as_str(), true);
        push_kv_str(
            &mut out,
            2,
            "motion_style",
            self.motion_style.as_str(),
            true,
        );
        push_kv_bool(&mut out, 2, "use_transparency", self.use_transparency, true);
        match self.window_bounds {
            Some([x, y, w, h]) => {
                out.push_str(&format!("  \"window_bounds\": [{x}, {y}, {w}, {h}],\n"))
            }
            None => out.push_str("  \"window_bounds\": null,\n"),
        }
        push_kv_bool(&mut out, 2, "sync_brightness", self.sync_brightness, true);
        push_kv_bool(
            &mut out,
            2,
            "pause_on_fullscreen",
            self.pause_on_fullscreen,
            true,
        );
        push_kv_bool(&mut out, 2, "pause_on_battery", self.pause_on_battery, true);
        push_kv_bool(&mut out, 2, "pause_on_lock", self.pause_on_lock, true);
        push_kv_bool(&mut out, 2, "show_osd", self.show_osd, true);
        push_kv_bool(&mut out, 2, "hotkeys_enabled", self.hotkeys_enabled, true);
        push_kv_bool(&mut out, 2, "launch_at_login", self.launch_at_login, true);
        match self.active_preset {
            Some(p) => push_kv_str(&mut out, 2, "active_preset", p.as_str(), true),
            None => out.push_str("  \"active_preset\": null,\n"),
        }
        out.push_str("  \"displays\": {\n");
        let len = self.displays.len();
        for (idx, (key, d)) in self.displays.iter().enumerate() {
            out.push_str("    \"");
            push_escaped(&mut out, key);
            out.push_str("\": {\n");
            push_kv_str(&mut out, 6, "id", &d.id, true);
            push_kv_str(&mut out, 6, "name", &d.name, true);
            push_kv_f32(&mut out, 6, "brightness", d.brightness, true);
            push_kv_bool(&mut out, 6, "ddc_enabled", d.ddc_enabled, true);
            push_kv_u32(&mut out, 6, "ddc_contrast", d.ddc_contrast as u32, true);
            push_kv_u32(&mut out, 6, "ddc_volume", d.ddc_volume as u32, true);
            push_kv_u32(&mut out, 6, "ddc_input", d.ddc_input as u32, true);
            out.push_str(&format!(
                "      \"ddc_rgb_gain\": [{}, {}, {}],\n",
                d.ddc_rgb_gain[0], d.ddc_rgb_gain[1], d.ddc_rgb_gain[2]
            ));
            push_kv_f32(&mut out, 6, "lut_contrast", d.lut_contrast, true);
            push_kv_f32(&mut out, 6, "lut_gain", d.lut_gain, true);
            push_kv_f32(&mut out, 6, "lut_gamma", d.lut_gamma, true);
            push_kv_f32(&mut out, 6, "lut_warmth", d.lut_warmth, true);
            push_kv_bool(&mut out, 6, "hdr_enabled", d.hdr_enabled, true);
            push_kv_bool(&mut out, 6, "protect_mode", d.protect_mode, true);
            push_kv_bool(&mut out, 6, "dim_on_lock", d.dim_on_lock, true);
            match &d.wallpaper_path {
                Some(p) => push_kv_str(&mut out, 6, "wallpaper_path", p, true),
                None => out.push_str("      \"wallpaper_path\": null,\n"),
            }
            push_kv_str(&mut out, 6, "wallpaper_fit", d.wallpaper_fit.as_str(), true);
            push_kv_f32(&mut out, 6, "wallpaper_speed", d.wallpaper_speed, true);
            push_kv_bool(&mut out, 6, "wallpaper_mute", d.wallpaper_mute, true);
            push_kv_f32(&mut out, 6, "wallpaper_volume", d.wallpaper_volume, true);
            out.push_str("      \"favorite_modes\": [");
            for (mi, m) in d.favorite_modes.iter().enumerate() {
                if mi > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format!(
                    "{{\"w\":{},\"h\":{},\"hz\":{},\"rot\":{}}}",
                    m.width, m.height, m.refresh_hz, m.orientation
                ));
            }
            out.push_str("]\n");
            out.push_str("    }");
            if idx + 1 < len {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  }\n");
        out.push_str("}\n");
        out
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        let mut parser = JsonParser::new(text.trim_start_matches('\u{feff}'));
        let val = parser.parse_value(0)?;
        parser.skip_ws();
        if parser.peek().is_some() {
            return Err("trailing data after JSON object".into());
        }
        let obj = val.as_object().ok_or("root must be object")?;
        let mut cfg = AppConfig::default();

        if let Some(s) = obj.get("theme").and_then(JsonVal::as_str) {
            cfg.theme = ThemeMode::from_str(s);
        }
        if let Some(s) = obj.get("motion_style").and_then(JsonVal::as_str) {
            cfg.motion_style = MotionStyle::from_str(s);
        }
        if let Some(b) = obj.get("use_transparency").and_then(JsonVal::as_bool) {
            cfg.use_transparency = b;
        }
        if let Some(arr) = obj.get("window_bounds").and_then(JsonVal::as_array)
            && arr.len() == 4
            && let (Some(x), Some(y), Some(w), Some(h)) = (
                arr[0].as_f64(),
                arr[1].as_f64(),
                arr[2].as_f64(),
                arr[3].as_f64(),
            )
        {
            let wi = w.round() as i32;
            let hi = h.round() as i32;
            if wi >= 320 && hi >= 240 {
                cfg.window_bounds = Some([x.round() as i32, y.round() as i32, wi, hi]);
            }
        }
        if let Some(b) = obj.get("sync_brightness").and_then(JsonVal::as_bool) {
            cfg.sync_brightness = b;
        }
        if let Some(b) = obj.get("pause_on_fullscreen").and_then(JsonVal::as_bool) {
            cfg.pause_on_fullscreen = b;
        }
        if let Some(b) = obj.get("pause_on_battery").and_then(JsonVal::as_bool) {
            cfg.pause_on_battery = b;
        }
        if let Some(b) = obj.get("pause_on_lock").and_then(JsonVal::as_bool) {
            cfg.pause_on_lock = b;
        }
        if let Some(b) = obj.get("show_osd").and_then(JsonVal::as_bool) {
            cfg.show_osd = b;
        }
        if let Some(b) = obj.get("hotkeys_enabled").and_then(JsonVal::as_bool) {
            cfg.hotkeys_enabled = b;
        }
        if let Some(b) = obj.get("launch_at_login").and_then(JsonVal::as_bool) {
            cfg.launch_at_login = b;
        }
        if let Some(s) = obj.get("active_preset").and_then(JsonVal::as_str) {
            cfg.active_preset = PresetKind::from_str(s);
        }

        if let Some(displays) = obj.get("displays").and_then(JsonVal::as_object) {
            for (k, v) in displays {
                let Some(dobj) = v.as_object() else {
                    continue;
                };
                let id = dobj
                    .get("id")
                    .and_then(JsonVal::as_str)
                    .unwrap_or(k)
                    .to_string();
                let name = dobj
                    .get("name")
                    .and_then(JsonVal::as_str)
                    .unwrap_or("Display")
                    .to_string();
                let mut d = DisplayProfile::new(id, name);
                if let Some(n) = dobj.get("brightness").and_then(JsonVal::as_f64) {
                    d.brightness = (n as f32).clamp(-0.5, 1.0);
                }
                if let Some(b) = dobj.get("ddc_enabled").and_then(JsonVal::as_bool) {
                    d.ddc_enabled = b;
                }
                if let Some(n) = dobj.get("ddc_contrast").and_then(JsonVal::as_f64) {
                    d.ddc_contrast = (n.round() as i64).clamp(0, 100) as u8;
                }
                if let Some(n) = dobj.get("ddc_volume").and_then(JsonVal::as_f64) {
                    d.ddc_volume = (n.round() as i64).clamp(0, 100) as u8;
                }
                if let Some(n) = dobj.get("ddc_input").and_then(JsonVal::as_f64) {
                    d.ddc_input = (n.round() as i64).clamp(0, 255) as u8;
                }
                if let Some(arr) = dobj.get("ddc_rgb_gain").and_then(JsonVal::as_array)
                    && arr.len() == 3
                {
                    for idx in 0..3 {
                        if let Some(n) = arr[idx].as_f64() {
                            d.ddc_rgb_gain[idx] = (n.round() as i64).clamp(0, 100) as u8;
                        }
                    }
                }
                if let Some(n) = dobj.get("lut_contrast").and_then(JsonVal::as_f64) {
                    d.lut_contrast = (n as f32).clamp(-0.5, 0.5);
                }
                if let Some(n) = dobj.get("lut_gain").and_then(JsonVal::as_f64) {
                    d.lut_gain = (n as f32).clamp(-0.5, 0.5);
                }
                if let Some(n) = dobj.get("lut_gamma").and_then(JsonVal::as_f64) {
                    d.lut_gamma = (n as f32).clamp(-0.5, 0.5);
                }
                if let Some(n) = dobj.get("lut_warmth").and_then(JsonVal::as_f64) {
                    d.lut_warmth = (n as f32).clamp(0.0, 1.0);
                }
                if let Some(b) = dobj.get("hdr_enabled").and_then(JsonVal::as_bool) {
                    d.hdr_enabled = b;
                }
                if let Some(b) = dobj.get("protect_mode").and_then(JsonVal::as_bool) {
                    d.protect_mode = b;
                }
                if let Some(b) = dobj.get("dim_on_lock").and_then(JsonVal::as_bool) {
                    d.dim_on_lock = b;
                }
                if let Some(s) = dobj.get("wallpaper_path").and_then(JsonVal::as_str)
                    && !s.is_empty()
                    && !s.contains('\0')
                {
                    d.wallpaper_path = Some(s.to_string());
                }
                if let Some(s) = dobj.get("wallpaper_fit").and_then(JsonVal::as_str) {
                    d.wallpaper_fit = WallpaperFit::from_str(s);
                }
                if let Some(n) = dobj.get("wallpaper_speed").and_then(JsonVal::as_f64) {
                    d.wallpaper_speed = (n as f32).clamp(0.5, 1.5);
                }
                if let Some(b) = dobj.get("wallpaper_mute").and_then(JsonVal::as_bool) {
                    d.wallpaper_mute = b;
                }
                if let Some(n) = dobj.get("wallpaper_volume").and_then(JsonVal::as_f64) {
                    d.wallpaper_volume = (n as f32).clamp(0.0, 1.0);
                }
                if let Some(modes) = dobj.get("favorite_modes").and_then(JsonVal::as_array) {
                    for m in modes {
                        if let Some(mo) = m.as_object() {
                            let width = mo.get("w").and_then(JsonVal::as_f64).unwrap_or(0.0) as u32;
                            let height =
                                mo.get("h").and_then(JsonVal::as_f64).unwrap_or(0.0) as u32;
                            let refresh_hz =
                                mo.get("hz").and_then(JsonVal::as_f64).unwrap_or(60.0) as u32;
                            let orientation =
                                mo.get("rot").and_then(JsonVal::as_f64).unwrap_or(0.0) as u32;
                            if width > 0 && height > 0 {
                                d.favorite_modes.push(DisplayMode {
                                    width,
                                    height,
                                    refresh_hz,
                                    orientation,
                                });
                            }
                        }
                    }
                }
                cfg.displays.insert(k.clone(), d);
            }
        }

        Ok(cfg)
    }
}

// --- Minimal JSON Serializer Helpers ---

fn push_indent(out: &mut String, n: usize) {
    for _ in 0..n {
        out.push(' ');
    }
}

fn push_escaped(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
}

fn push_kv_str(out: &mut String, indent: usize, k: &str, v: &str, comma: bool) {
    push_indent(out, indent);
    out.push('"');
    out.push_str(k);
    out.push_str("\": \"");
    push_escaped(out, v);
    out.push('"');
    if comma {
        out.push(',');
    }
    out.push('\n');
}

fn push_kv_bool(out: &mut String, indent: usize, k: &str, v: bool, comma: bool) {
    push_indent(out, indent);
    out.push_str(&format!(
        "\"{k}\": {}{}\n",
        if v { "true" } else { "false" },
        if comma { "," } else { "" }
    ));
}

fn push_kv_u32(out: &mut String, indent: usize, k: &str, v: u32, comma: bool) {
    push_indent(out, indent);
    out.push_str(&format!("\"{k}\": {v}{}\n", if comma { "," } else { "" }));
}

fn push_kv_f32(out: &mut String, indent: usize, k: &str, v: f32, comma: bool) {
    push_indent(out, indent);
    out.push_str(&format!(
        "\"{k}\": {:.4}{}\n",
        v,
        if comma { "," } else { "" }
    ));
}

// --- Minimal Zero-Dependency JSON Parser ---

#[derive(Debug)]
enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    fn as_object(&self) -> Option<&BTreeMap<String, JsonVal>> {
        match self {
            Self::Obj(m) => Some(m),
            _ => None,
        }
    }
    fn as_array(&self) -> Option<&[JsonVal]> {
        match self {
            Self::Arr(a) => Some(a),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(s) => Some(s),
            _ => None,
        }
    }
    fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Num(n) => Some(*n),
            _ => None,
        }
    }
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonVal, String> {
        if depth > 64 {
            return Err("JSON nesting too deep".into());
        }
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(depth),
            Some(b'[') => self.parse_array(depth),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => self.expect_lit(b"true").map(|_| JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit(b"false").map(|_| JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit(b"null").map(|_| JsonVal::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number().map(JsonVal::Num),
            other => Err(format!("unexpected byte {:?} at {}", other, self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("expected literal at {}", self.pos))
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Obj(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_value(depth + 1)?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or '}}' at {}", self.pos)),
            }
        }
        Ok(JsonVal::Obj(map))
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        let mut arr = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Arr(arr));
        }
        loop {
            let val = self.parse_value(depth + 1)?;
            arr.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(format!("expected ',' or ']' at {}", self.pos)),
            }
        }
        Ok(JsonVal::Arr(arr))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("expected '\"' at {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or("unterminated escape")?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'u' => {
                        let first = self.hex_word()?;
                        let second = if (0xd800..=0xdbff).contains(&first) {
                            self.expect_lit(b"\\u")?;
                            Some(self.hex_word()?)
                        } else {
                            None
                        };
                        for ch in char::decode_utf16(std::iter::once(first).chain(second)) {
                            out.push(ch.map_err(|_| "invalid UTF-16 surrogate pair")?);
                        }
                    }
                    _ => return Err("unknown escape".into()),
                }
            } else {
                if b < 0x20 {
                    return Err("unescaped control character".into());
                }
                let start = self.pos;
                while matches!(self.peek(), Some(c) if c >= 0x20 && c != b'"' && c != b'\\') {
                    self.pos += 1;
                }
                out.push_str(
                    std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|_| "invalid utf-8 in json string")?,
                );
            }
        }
        Err("unterminated string".into())
    }

    fn hex_word(&mut self) -> Result<u16, String> {
        let hex = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or("short Unicode escape")?;
        if !hex.iter().all(u8::is_ascii_hexdigit) {
            return Err("bad hex".into());
        }
        self.pos += 4;
        u16::from_str_radix(std::str::from_utf8(hex).map_err(|_| "bad hex")?, 16)
            .map_err(|_| "bad hex".into())
    }

    fn digits(&mut self) -> Result<(), String> {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        if start == self.pos {
            return Err("expected digit".into());
        }
        Ok(())
    }

    fn parse_number(&mut self) -> Result<f64, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        if self.peek() == Some(b'0') {
            self.pos += 1;
        } else {
            self.digits()?;
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            self.digits()?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            self.digits()?;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "bad num")?;
        s.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("invalid num: {s}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_roundtrip_preserves_windows_paths_and_cyrillic() {
        let mut cfg = AppConfig {
            theme: ThemeMode::Dark,
            motion_style: MotionStyle::Calm,
            use_transparency: false,
            window_bounds: Some([-1200, 120, 960, 680]),
            sync_brightness: true,
            active_preset: Some(PresetKind::Gaming),
            ..Default::default()
        };

        let mut d =
            DisplayProfile::new(r"\\.\DISPLAY1".to_string(), "LG ULTRAGEAR 27\"".to_string());
        d.brightness = -0.25;
        d.ddc_contrast = 82;
        d.ddc_rgb_gain = [98, 95, 90];
        d.lut_warmth = 0.35;
        d.hdr_enabled = true;
        d.wallpaper_path = Some(r"C:\Users\Макс\Videos\cyber_loop.mp4".to_string());
        d.favorite_modes.push(DisplayMode {
            width: 2560,
            height: 1440,
            refresh_hz: 165,
            orientation: 0,
        });
        cfg.displays.insert(d.id.clone(), d);

        let json = cfg.to_json();
        let parsed = AppConfig::from_json(&json).expect("parse roundtrip");
        assert_eq!(parsed.theme, ThemeMode::Dark);
        assert_eq!(parsed.motion_style, MotionStyle::Calm);
        assert!(!parsed.use_transparency);
        assert_eq!(parsed.window_bounds, Some([-1200, 120, 960, 680]));
        assert!(parsed.sync_brightness);
        assert_eq!(parsed.active_preset, Some(PresetKind::Gaming));
        let pd = parsed.displays.get(r"\\.\DISPLAY1").expect("display");
        assert_eq!(pd.name, "LG ULTRAGEAR 27\"");
        assert!((pd.brightness - (-0.25)).abs() < 0.001);
        assert_eq!(pd.ddc_rgb_gain, [98, 95, 90]);
        assert!(pd.hdr_enabled);
        assert_eq!(
            pd.wallpaper_path.as_deref(),
            Some(r"C:\Users\Макс\Videos\cyber_loop.mp4")
        );
        assert_eq!(pd.favorite_modes.len(), 1);
        assert_eq!(pd.favorite_modes[0].refresh_hz, 165);
    }

    #[test]
    fn escaped_surrogates_and_speed_bounds() {
        let cfg = AppConfig::from_json(
            r#"{"displays":{"x":{"name":"\ud83d\udca1","wallpaper_speed":9}}}"#,
        )
        .unwrap();
        assert_eq!(cfg.displays["x"].name, "💡");
        assert_eq!(cfg.displays["x"].wallpaper_speed, 1.5);
    }

    #[test]
    fn rejects_invalid_and_deep_json() {
        for bad in [
            r#"{} junk"#,
            r#"{"x":"\ud800"}"#,
            r#"{"x":"\udc00"}"#,
            r#"{"x":01}"#,
            r#"{"x":1.}"#,
            r#"{"x":1e999}"#,
            "{\"x\":\"\n\"}",
        ] {
            assert!(AppConfig::from_json(bad).is_err(), "{bad}");
        }
        let deep = format!("{{\"x\":{}0{}}}", "[".repeat(5000), "]".repeat(5000));
        assert!(AppConfig::from_json(&deep).is_err());
    }

    #[test]
    fn motion_profiles_roundtrip_and_old_configs_default_to_fluid() {
        let mut config = AppConfig::from_json(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(config.motion_style, MotionStyle::Fluid);
        for style in [MotionStyle::Fluid, MotionStyle::Calm, MotionStyle::Off] {
            config.motion_style = style;
            assert_eq!(
                AppConfig::from_json(&config.to_json())
                    .unwrap()
                    .motion_style,
                style
            );
        }
        assert_eq!(MotionStyle::Off.next(), MotionStyle::Fluid);
        assert_eq!(MotionStyle::from_str(" REDUCED "), MotionStyle::Off);
    }
}
