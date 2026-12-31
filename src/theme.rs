//! Windows 11 Fluent 2 & Airy Glass color roles, Windows accent derivation,
//! High Contrast mapping, and automated WCAG 2.2 contrast enforcement.
//!
//! Implements Sections 4 & 5 of `/Users/whyso/.config/design-system/windows-fluent2.md`.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::anim::lerp;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_hex(rgb: u32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
            g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
            b: (rgb & 0xFF) as f32 / 255.0,
            a: 1.0,
        }
    }

    pub const fn from_rgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self {
            r: r as f32 / 255.0,
            g: g as f32 / 255.0,
            b: b as f32 / 255.0,
            a: 1.0,
        }
    }

    #[inline]
    pub const fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let k = t.clamp(0.0, 1.0);
        Self {
            r: lerp(self.r, other.r, k),
            g: lerp(self.g, other.g, k),
            b: lerp(self.b, other.b, k),
            a: lerp(self.a, other.a, k),
        }
    }

    /// Composite `self` (straight alpha) over an opaque `bg`.
    #[inline]
    pub fn over(self, bg: Self) -> Self {
        let a = self.a.clamp(0.0, 1.0);
        Self {
            r: self.r * a + bg.r * (1.0 - a),
            g: self.g * a + bg.g * (1.0 - a),
            b: self.b * a + bg.b * (1.0 - a),
            a: 1.0,
        }
    }

    #[inline]
    pub fn to_colorref(self) -> u32 {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        r | (g << 8) | (b << 16)
    }

    #[cfg(target_os = "windows")]
    #[inline]
    pub const fn to_d2d(self) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
        windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

fn lin(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light keeps luminance between the endpoints. Mixing two bright
/// accents in encoded sRGB can produce a dark, low-contrast midpoint.
fn mix_light(a: Color, b: Color, t: f32) -> Color {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let mix = |x, y| {
        let v = lerp(lin(x), lin(y), t);
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    };
    Color::rgba(mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), 1.0)
}

/// Relative luminance in linear sRGB per WCAG 2.2.
#[inline]
pub fn relative_luminance(c: Color) -> f32 {
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

/// Exact WCAG 2.2 contrast ratio `(L_light + 0.05) / (L_dark + 0.05)` without rounding.
#[inline]
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Nudge `fg` toward white (`lighten = true`) or black (`lighten = false`) until
/// `contrast_ratio(result, bg) >= min_ratio`.
pub fn ensure_contrast(fg: Color, bg: Color, min_ratio: f32, lighten: bool) -> Color {
    let fg_opaque = fg.with_alpha(1.0);
    let bg_opaque = bg.with_alpha(1.0);
    if contrast_ratio(fg_opaque, bg_opaque) >= min_ratio {
        return fg;
    }
    let pole = if lighten {
        Color::from_hex(0xFFFFFF)
    } else {
        Color::from_hex(0x000000)
    };
    let mut lo = 0.0_f32;
    let mut hi = 1.0_f32;
    for _ in 0..16 {
        let mid = (lo + hi) * 0.5;
        let cand = fg_opaque.lerp(pole, mid);
        if contrast_ratio(cand, bg_opaque) >= min_ratio {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    fg_opaque.lerp(pole, hi).with_alpha(fg.a)
}

/// Windows 11 system accent shades (from `UISettings::GetColorValue`).
#[derive(Debug, Clone, Copy)]
pub struct AccentShades {
    pub base: Color,
    pub light1: Color,
    pub light2: Color,
    pub light3: Color,
    pub dark1: Color,
    pub dark2: Color,
}

impl AccentShades {
    pub fn derive_from_base(base: Color) -> Self {
        let white = Color::from_hex(0xFFFFFF);
        let black = Color::from_hex(0x000000);
        Self {
            base,
            light1: base.lerp(white, 0.22),
            light2: base.lerp(white, 0.42),
            light3: base.lerp(white, 0.62),
            dark1: base.lerp(black, 0.14),
            dark2: base.lerp(black, 0.28),
        }
    }
}

/// System High Contrast colors (`GetSysColor`).
#[derive(Debug, Clone, Copy)]
pub struct HighContrastColors {
    pub window: Color,
    pub window_text: Color,
    pub btn_face: Color,
    pub btn_text: Color,
    pub highlight: Color,
    pub highlight_text: Color,
}

/// Inputs used to synthesize a complete, contrast-verified `ThemePalette`.
#[derive(Debug, Clone, Copy)]
pub struct ThemeInputs {
    pub dark: bool,
    pub transparent: bool,
    pub high_contrast: Option<HighContrastColors>,
    pub accents: Option<AccentShades>,
    pub shell_accent_prevalence: bool,
    pub border_accent_prevalence: bool,
}

/// Complete role-based Windows 11 Fluent 2 & Airy Glass palette (Section 5.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThemePalette {
    pub dark: bool,
    pub transparent: bool,
    pub high_contrast: bool,

    // Core Section 5.1 roles (opaque fallback & semantic tokens)
    pub canvas: Color,
    pub surface: Color,
    pub raised: Color,
    pub hover: Color,
    pub pressed: Color,
    pub selected: Color,
    pub text: Color,
    pub button_text: Color,
    pub muted: Color,
    pub divider: Color,
    pub edge: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_press: Color,
    pub on_accent: Color,
    pub focus: Color,
    pub success: Color,
    pub warning: Color,
    pub critical: Color,

    // Translucent material overlays (used only when `transparent == true` over Mica/Acrylic)
    pub backdrop_clear: Color,
    pub wash_top: Color,
    pub wash_bottom: Color,
    pub surface_glass: Color,
    pub raised_glass: Color,
    pub hover_glass: Color,
    pub pressed_glass: Color,
    pub top_highlight: Color,
    pub dwm_border: Option<u32>,
}

impl ThemePalette {
    pub fn build(inp: ThemeInputs) -> Self {
        if let Some(hc) = inp.high_contrast {
            let dark = relative_luminance(hc.window) < 0.25;
            return Self {
                dark,
                transparent: false,
                high_contrast: true,
                canvas: hc.window,
                surface: hc.window,
                raised: hc.btn_face,
                hover: hc.highlight,
                pressed: hc.highlight,
                selected: hc.highlight,
                text: hc.window_text,
                button_text: hc.btn_text,
                muted: hc.window_text,
                divider: hc.window_text,
                edge: hc.window_text,
                accent: hc.highlight,
                accent_hover: hc.highlight,
                accent_press: hc.highlight,
                on_accent: hc.highlight_text,
                focus: hc.window_text,
                success: hc.window_text,
                warning: hc.window_text,
                critical: hc.window_text,
                backdrop_clear: hc.window,
                wash_top: hc.window,
                wash_bottom: hc.window,
                surface_glass: hc.window,
                raised_glass: hc.btn_face,
                hover_glass: hc.highlight,
                pressed_glass: hc.highlight,
                top_highlight: hc.window_text,
                dwm_border: None,
            };
        }

        let dark = inp.dark;
        let transparent = inp.transparent;

        // Exact Section 5.1 neutral base roles
        let (
            canvas,
            surface,
            raised,
            hover,
            pressed,
            text,
            muted,
            divider,
            edge,
            success,
            warning,
            critical,
        ) = if dark {
            (
                Color::from_hex(0x1D1D23),
                Color::from_hex(0x292930),
                Color::from_hex(0x35353E),
                Color::from_hex(0x393942),
                Color::from_hex(0x313139),
                Color::from_hex(0xF7F7FA),
                Color::from_hex(0xC4C4D0),
                Color::from_hex(0x474751),
                Color::from_hex(0xA2A2B0),
                Color::from_hex(0x77E3AB),
                Color::from_hex(0xFFCD78),
                Color::from_hex(0xFF9CAB),
            )
        } else {
            (
                Color::from_hex(0xF3F3F6),
                Color::from_hex(0xFFFFFF),
                Color::from_hex(0xFCFCFE),
                Color::from_hex(0xEBEBF1),
                Color::from_hex(0xE1E1E9),
                Color::from_hex(0x19191F),
                Color::from_hex(0x555563),
                Color::from_hex(0xDEDEE6),
                Color::from_hex(0x747480),
                Color::from_hex(0x146639),
                Color::from_hex(0x864600),
                Color::from_hex(0xAC2036),
            )
        };

        // Resolve accent roles from Windows 11 UISettings or Section 5.1 fallback.
        let (raw_accent, raw_hover, raw_press, accent_base, raw_selected, raw_focus) =
            if let Some(sh) = inp.accents {
                if dark {
                    (
                        sh.light2,
                        sh.light1,
                        sh.light3,
                        sh.base,
                        surface.lerp(sh.dark1, 0.30),
                        sh.light3,
                    )
                } else {
                    (
                        sh.dark1,
                        sh.base,
                        sh.dark2,
                        sh.base,
                        surface.lerp(sh.light3, 0.32),
                        sh.dark2,
                    )
                }
            } else if dark {
                (
                    Color::from_hex(0xB7ADFF),
                    Color::from_hex(0xC6BEFF),
                    Color::from_hex(0x9E92F5),
                    Color::from_hex(0x5743BD),
                    Color::from_hex(0x3E375A),
                    Color::from_hex(0xD6CFFF),
                )
            } else {
                (
                    Color::from_hex(0x5743BD),
                    Color::from_hex(0x4A37AB),
                    Color::from_hex(0x3D2C94),
                    Color::from_hex(0x5743BD),
                    Color::from_hex(0xEAE6FB),
                    Color::from_hex(0x35238E),
                )
            };

        // Bound neutral luminance even over white/black wallpaper (see the
        // canvas scrim below). Leave headroom for 8-bit surface quantization.
        let limit = Color::from_hex(if dark { 0x4D4D58 } else { 0xD3D3D3 });
        let on_accent = Color::from_hex(if dark { 0x171329 } else { 0xFFFFFF });
        // A single foreground must work throughout hover and press animations.
        // Accent is also used directly for markers and glyphs on neutral fills.
        let fill = |raw| {
            let paint = ensure_contrast(raw, limit, 3.1, dark);
            ensure_contrast(paint, on_accent, 4.6, dark)
        };
        let accent = fill(raw_accent);
        let accent_hover = fill(raw_hover);
        let accent_press = fill(raw_press);
        let focus = ensure_contrast(raw_focus, limit, 3.1, dark);
        let within_limit = if dark {
            relative_luminance(raw_selected) <= relative_luminance(limit)
        } else {
            relative_luminance(raw_selected) >= relative_luminance(limit)
        };
        let selected = if within_limit {
            raw_selected
        } else {
            surface.lerp(accent_base, 0.12)
        };

        let dwm_border = inp
            .border_accent_prevalence
            .then(|| accent_base.to_colorref());

        // Glass material layers (used ONLY when `transparent == true`; opaque path uses `canvas`/`surface`).
        let (wash_top, wash_bottom) = if transparent {
            if inp.shell_accent_prevalence {
                let tint = if dark {
                    inp.accents.map_or(accent_base, |a| a.dark2)
                } else {
                    inp.accents.map_or(accent_base, |a| a.light3)
                };
                (tint.with_alpha(0.05), tint.with_alpha(0.02))
            } else if dark {
                (
                    Color::rgba(1.0, 1.0, 1.0, 0.035),
                    Color::rgba(0.0, 0.0, 0.0, 0.0),
                )
            } else {
                (
                    Color::rgba(1.0, 1.0, 1.0, 0.18),
                    Color::rgba(1.0, 1.0, 1.0, 0.05),
                )
            }
        } else {
            (canvas, canvas)
        };

        let (surface_glass, raised_glass, hover_glass, pressed_glass, top_highlight) = if dark {
            (
                if transparent {
                    Color::rgba(0.16, 0.16, 0.19, 0.62)
                } else {
                    surface
                },
                if transparent {
                    Color::rgba(0.21, 0.21, 0.25, 0.78)
                } else {
                    raised
                },
                if transparent {
                    hover.with_alpha(0.65)
                } else {
                    hover
                },
                if transparent {
                    pressed.with_alpha(0.75)
                } else {
                    pressed
                },
                Color::rgba(1.0, 1.0, 1.0, if transparent { 0.14 } else { 0.08 }),
            )
        } else {
            (
                if transparent {
                    Color::rgba(1.0, 1.0, 1.0, 0.72)
                } else {
                    surface
                },
                if transparent {
                    Color::rgba(1.0, 1.0, 1.0, 0.86)
                } else {
                    raised
                },
                if transparent {
                    hover.with_alpha(0.75)
                } else {
                    hover
                },
                if transparent {
                    pressed.with_alpha(0.85)
                } else {
                    pressed
                },
                Color::rgba(1.0, 1.0, 1.0, if transparent { 0.88 } else { 0.60 }),
            )
        };

        Self {
            dark,
            transparent,
            high_contrast: false,
            canvas,
            surface,
            raised,
            hover,
            pressed,
            selected,
            text,
            button_text: text,
            muted,
            divider,
            edge,
            accent,
            accent_hover,
            accent_press,
            on_accent,
            focus,
            success,
            warning,
            critical,
            backdrop_clear: if transparent {
                // Text also sits directly on the title and navigation areas.
                // Keep part of the DWM material visible, but bound its impact.
                canvas.with_alpha(if dark { 0.86 } else { 0.92 })
            } else {
                canvas
            },
            wash_top,
            wash_bottom,
            surface_glass,
            raised_glass,
            hover_glass,
            pressed_glass,
            top_highlight,
            dwm_border,
        }
    }

    pub fn accent_fill(&self, hover: f32, press: f32) -> Color {
        mix_light(
            mix_light(self.accent, self.accent_hover, hover),
            self.accent_press,
            press,
        )
    }

    pub fn selection_marker(&self) -> Color {
        if self.high_contrast {
            self.on_accent
        } else {
            self.accent
        }
    }

    /// Keep a full-contrast thumb as it travels across the track. In High
    /// Contrast the hovered row has already been painted with Highlight.
    pub fn switch_colors(&self, enabled: bool, on: bool, hovered: bool) -> (Color, Color, Color) {
        if self.high_contrast && enabled && hovered {
            return if on {
                (self.on_accent, self.accent, self.on_accent)
            } else {
                (self.accent, self.on_accent, self.on_accent)
            };
        }
        if !enabled {
            return (self.surface, self.muted, self.divider);
        }
        if on {
            (
                self.accent,
                self.on_accent,
                if self.high_contrast {
                    self.edge
                } else {
                    self.accent
                },
            )
        } else {
            (self.surface, self.edge, self.edge)
        }
    }

    pub fn can_blend(&self, other: &Self) -> bool {
        !self.high_contrast
            && !other.high_contrast
            && self.dark == other.dark
            && self.transparent == other.transparent
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        if t >= 0.999 || !self.can_blend(other) {
            return *other;
        }
        if t <= 0.001 {
            return *self;
        }
        Self {
            dark: other.dark,
            transparent: other.transparent,
            high_contrast: other.high_contrast,
            canvas: self.canvas.lerp(other.canvas, t),
            surface: self.surface.lerp(other.surface, t),
            raised: self.raised.lerp(other.raised, t),
            hover: self.hover.lerp(other.hover, t),
            pressed: self.pressed.lerp(other.pressed, t),
            selected: mix_light(self.selected, other.selected, t),
            text: self.text.lerp(other.text, t),
            button_text: self.button_text.lerp(other.button_text, t),
            muted: self.muted.lerp(other.muted, t),
            divider: self.divider.lerp(other.divider, t),
            edge: self.edge.lerp(other.edge, t),
            accent: mix_light(self.accent, other.accent, t),
            accent_hover: mix_light(self.accent_hover, other.accent_hover, t),
            accent_press: mix_light(self.accent_press, other.accent_press, t),
            on_accent: self.on_accent.lerp(other.on_accent, t),
            focus: mix_light(self.focus, other.focus, t),
            success: self.success.lerp(other.success, t),
            warning: self.warning.lerp(other.warning, t),
            critical: self.critical.lerp(other.critical, t),
            backdrop_clear: self.backdrop_clear.lerp(other.backdrop_clear, t),
            wash_top: self.wash_top.lerp(other.wash_top, t),
            wash_bottom: self.wash_bottom.lerp(other.wash_bottom, t),
            surface_glass: self.surface_glass.lerp(other.surface_glass, t),
            raised_glass: self.raised_glass.lerp(other.raised_glass, t),
            hover_glass: self.hover_glass.lerp(other.hover_glass, t),
            pressed_glass: self.pressed_glass.lerp(other.pressed_glass, t),
            top_highlight: self.top_highlight.lerp(other.top_highlight, t),
            dwm_border: other.dwm_border,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_palette_wcag(p: &ThemePalette, label: &str) {
        let backgrounds = [
            ("canvas", p.canvas),
            ("surface", p.surface),
            ("raised", p.raised),
            ("hover", p.hover),
            ("pressed", p.pressed),
            ("selected", p.selected),
        ];
        for (name, bg) in backgrounds {
            let ct = contrast_ratio(p.text, bg);
            assert!(ct >= 4.5, "{label}: text on {name} contrast {ct:.2} < 4.5");
            let cm = contrast_ratio(p.muted, bg);
            assert!(cm >= 4.5, "{label}: muted on {name} contrast {cm:.2} < 4.5");
        }
        for hover in [0.0, 0.5, 1.0] {
            for press in [0.0, 0.5, 1.0] {
                let fill = p.accent_fill(hover, press);
                let ca = contrast_ratio(p.on_accent, fill);
                assert!(
                    ca >= 4.5,
                    "{label}: on_accent/accent({hover}, {press}) {ca:.2} < 4.5"
                );
            }
        }
        let cf_s = contrast_ratio(p.focus, p.surface);
        let cf_c = contrast_ratio(p.focus, p.canvas);
        assert!(
            cf_s >= 3.0 && cf_c >= 3.0,
            "{label}: focus {cf_s:.2}/{cf_c:.2} < 3.0"
        );
        let ce = contrast_ratio(p.edge, p.surface);
        assert!(ce >= 3.0, "{label}: edge/surface {ce:.2} < 3.0");
        for (sname, col) in [
            ("success", p.success),
            ("warning", p.warning),
            ("critical", p.critical),
        ] {
            let cs = contrast_ratio(col, p.surface);
            assert!(cs >= 3.0, "{label}: {sname}/surface {cs:.2} < 3.0");
        }
    }

    #[test]
    fn section_5_1_fallback_palettes_meet_wcag_aa() {
        for dark in [false, true] {
            let p = ThemePalette::build(ThemeInputs {
                dark,
                transparent: false,
                high_contrast: None,
                accents: None,
                shell_accent_prevalence: false,
                border_accent_prevalence: false,
            });
            assert_palette_wcag(
                &p,
                if dark {
                    "fallback-dark"
                } else {
                    "fallback-light"
                },
            );
        }
    }

    #[test]
    fn extreme_windows_accents_preserve_contrast_in_both_themes() {
        let accents = [
            0x0078D4, // Windows Blue
            0xFFFF00, // Bright Yellow
            0xF5F5F5, // Near White
            0x080808, // Near Black
            0x00FF00, // Neon Green
            0xFF3399, // Vivid Pink
            0x8B0000, // Deep Red
            0xE74856, // Windows Coral
            0x744DA9, // Windows Iris
        ];
        for hex in accents {
            let shades = AccentShades::derive_from_base(Color::from_hex(hex));
            for dark in [false, true] {
                let p = ThemePalette::build(ThemeInputs {
                    dark,
                    transparent: true,
                    high_contrast: None,
                    accents: Some(shades),
                    shell_accent_prevalence: true,
                    border_accent_prevalence: true,
                });
                assert_palette_wcag(&p, &format!("hex={hex:#08X} dark={dark}"));
                assert!(p.dwm_border.is_some());
            }
        }
    }

    fn palette(dark: bool, rgb: u32, tint: bool) -> ThemePalette {
        ThemePalette::build(ThemeInputs {
            dark,
            transparent: true,
            high_contrast: None,
            accents: Some(AccentShades::derive_from_base(Color::from_hex(rgb))),
            shell_accent_prevalence: tint,
            border_accent_prevalence: false,
        })
    }

    fn assert_roles_on(p: &ThemePalette, bg: Color) {
        for (role, fg, min) in [
            ("text", p.text, 4.5),
            ("muted", p.muted, 4.5),
            ("marker", p.selection_marker(), 3.0),
            ("edge", p.edge, 3.0),
            ("focus", p.focus, 3.0),
            ("success", p.success, 3.0),
            ("warning", p.warning, 3.0),
            ("critical", p.critical, 3.0),
        ] {
            let ratio = contrast_ratio(fg, bg);
            assert!(ratio >= min, "{role}: {fg:?} on {bg:?} = {ratio:.3}");
        }
    }

    #[test]
    fn text_and_markers_survive_composited_glass() {
        for dark in [true, false] {
            for tint in [true, false] {
                for rgb in [
                    0, 0xffffff, 0x00ff00, 0x0000ff, 0xffff00, 0xff00ff, 0x0078d4,
                ] {
                    let p = palette(dark, rgb, tint);
                    assert_roles_on(&p, p.selected);
                    for wallpaper in [0, 0xffffff, 0xff0000, 0x003cff, 0xecef73] {
                        for wash in [p.wash_top, p.wash_bottom] {
                            let canvas =
                                wash.over(p.backdrop_clear.over(Color::from_hex(wallpaper)));
                            let group = p.surface_glass.over(canvas);
                            for base in [
                                canvas,
                                group,
                                p.raised_glass.over(canvas),
                                p.raised_glass.over(group),
                            ] {
                                assert_roles_on(&p, base);
                                assert_roles_on(&p, p.hover_glass.over(base));
                                assert_roles_on(&p, p.pressed_glass.over(base));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn arbitrary_accents_and_theme_transitions_keep_their_contrast() {
        for dark in [true, false] {
            let start = palette(dark, 0xff0030, false);
            for r in (0..=255).step_by(51) {
                for g in (0..=255).step_by(51) {
                    for b in (0..=255).step_by(51) {
                        let end = palette(dark, (r << 16) | (g << 8) | b, true);
                        for t in [0.25, 0.5, 0.75, 1.0] {
                            let p = start.lerp(&end, t);
                            assert_palette_wcag(&p, "accent transition");
                            for bg in [p.canvas, p.hover, p.pressed, p.raised, p.selected] {
                                assert_roles_on(&p, bg);
                            }
                        }
                    }
                }
            }
            let opposite = palette(!dark, 0x0078d4, false);
            assert_eq!(start.lerp(&opposite, 0.5), opposite);
        }
    }

    #[test]
    fn high_contrast_disables_transparency_and_uses_system_pairs() {
        let hc = HighContrastColors {
            window: Color::from_hex(0x000000),
            window_text: Color::from_hex(0xFFFFFF),
            btn_face: Color::from_hex(0xFFFFFF),
            btn_text: Color::from_hex(0x100077),
            highlight: Color::from_hex(0x1AEBFF),
            highlight_text: Color::from_hex(0x000000),
        };
        let p = ThemePalette::build(ThemeInputs {
            dark: false,
            transparent: true,
            high_contrast: Some(hc),
            accents: None,
            shell_accent_prevalence: true,
            border_accent_prevalence: true,
        });
        assert!(p.high_contrast);
        assert!(!p.transparent);
        assert_eq!(p.canvas, hc.window);
        assert_eq!(p.text, hc.window_text);
        assert_eq!(p.raised, hc.btn_face);
        assert_eq!(p.button_text, hc.btn_text);
        assert_eq!(p.accent, hc.highlight);
        assert_eq!(p.on_accent, hc.highlight_text);
        assert!(p.dwm_border.is_none());
        assert_eq!(p.selection_marker(), hc.highlight_text);
        assert_eq!(
            p.switch_colors(true, false, true),
            (hc.highlight, hc.highlight_text, hc.highlight_text)
        );
        assert_eq!(
            p.switch_colors(true, true, true),
            (hc.highlight_text, hc.highlight, hc.highlight_text)
        );
        assert_eq!(palette(true, 0x123456, true).lerp(&p, 0.25), p);
    }
}
