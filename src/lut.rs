//! Color LUT & 16-bit Windows GDI Gamma Ramp computation.
//!
//! Produces a `[u16; 256]` ramp per RGB channel for `SetDeviceGammaRamp`:
//! - Sub-zero night dimming (`brightness` in `-0.50..0.0`) smoothly scales luminance below hardware 0%.
//! - Software brightness fallback (`software_brightness` in `0.0..1.0`) when DDC/WMI is unavailable.
//! - Contrast, Gain, Gamma, and Warmth (color temperature) curves.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LutParams {
    /// Total user brightness in `-0.50..=1.0`. Values `< 0.0` apply sub-zero dimming via LUT.
    pub brightness: f32,
    /// When true, `brightness` in `0.0..1.0` is also applied via LUT (for monitors without DDC/LCD backlight).
    pub software_brightness: bool,
    /// Contrast adjustment in `-0.50..=0.50`.
    pub contrast: f32,
    /// Gain (white-point scale) in `-0.50..=0.50`.
    pub gain: f32,
    /// Gamma adjustment in `-0.50..=0.50` (`0.0` = neutral gamma `1.0`).
    pub gamma: f32,
    /// Warmth / night-light color temperature in `0.0..=1.0` (`0.0` = neutral 6500K, `1.0` = warm ~2700K).
    pub warmth: f32,
}

impl Default for LutParams {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            software_brightness: false,
            contrast: 0.0,
            gain: 0.0,
            gamma: 0.0,
            warmth: 0.0,
        }
    }
}

impl LutParams {
    pub fn is_identity(&self) -> bool {
        let sub_zero = self.brightness < -0.001;
        let soft_dim = self.software_brightness && self.brightness < 0.999;
        !sub_zero
            && !soft_dim
            && self.contrast.abs() < 0.001
            && self.gain.abs() < 0.001
            && self.gamma.abs() < 0.001
            && self.warmth < 0.001
    }
}

/// Windows `SetDeviceGammaRamp` 3×256 16-bit LUT layout (`R[256], G[256], B[256]`).
#[repr(C)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GammaRamp {
    pub red: [u16; 256],
    pub green: [u16; 256],
    pub blue: [u16; 256],
}

impl GammaRamp {
    pub fn identity() -> Self {
        let mut ramp = Self {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
        };
        for i in 0..256 {
            let v = (i * 257) as u16;
            ramp.red[i] = v;
            ramp.green[i] = v;
            ramp.blue[i] = v;
        }
        ramp
    }

    pub fn from_params(p: LutParams) -> Self {
        if p.is_identity() {
            return Self::identity();
        }

        // Brightness multiplier:
        // - If brightness < 0.0 (-0.50..0.0): sub-zero dimming from 1.0 down to 0.28.
        // - If software_brightness && brightness in 0.0..1.0: scale from 0.20..1.0.
        let dim_mult = if p.brightness < 0.0 {
            let t = p.brightness.clamp(-0.5, 0.0) / -0.5; // 0..1
            let base = if p.software_brightness { 0.20 } else { 1.0 };
            (base * (1.0 - 0.72 * t)).max(0.08)
        } else if p.software_brightness {
            0.20 + 0.80 * p.brightness.clamp(0.0, 1.0)
        } else {
            1.0
        };

        let contrast_slope = (1.0 + p.contrast.clamp(-0.5, 0.5) * 1.4).max(0.25);
        let gain_mult = (1.0 + p.gain.clamp(-0.5, 0.5) * 0.8).clamp(0.4, 1.4);
        // gamma > 0 brightens midtones (exponent < 1), gamma < 0 deepens midtones (exponent > 1)
        let gamma_exp = 2.0_f32.powf(-p.gamma.clamp(-0.5, 0.5) * 1.6);

        // Smooth Planckian warmth tint (neutral 6500K -> warm ~2700K)
        let w = p.warmth.clamp(0.0, 1.0);
        let chan_mult = [
            1.0_f32,        // Red
            1.0 - 0.22 * w, // Green
            1.0 - 0.56 * w, // Blue
        ];

        let mut ramp = Self {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
        };

        for i in 0..256 {
            let x = (i as f32) / 255.0;
            // Apply gamma -> contrast around midpoint 0.5 -> gain -> dimming
            let g = x.powf(gamma_exp);
            let c = ((g - 0.5) * contrast_slope + 0.5).clamp(0.0, 1.0);
            let base = (c * gain_mult * dim_mult).clamp(0.0, 1.0);

            let r = (base * chan_mult[0]).clamp(0.0, 1.0);
            let gr = (base * chan_mult[1]).clamp(0.0, 1.0);
            let b = (base * chan_mult[2]).clamp(0.0, 1.0);

            // Windows may silently reject extreme ramps even when monotonic.
            ramp.red[i] = (r * 65535.0).round() as u16;
            ramp.green[i] = (gr * 65535.0).round() as u16;
            ramp.blue[i] = (b * 65535.0).round() as u16;
        }

        // Preserve pure black anchor at index 0
        ramp.red[0] = 0;
        ramp.green[0] = 0;
        ramp.blue[0] = 0;

        ramp
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_ramp_is_linear() {
        let ramp = GammaRamp::from_params(LutParams::default());
        assert_eq!(ramp.red[0], 0);
        assert_eq!(ramp.red[128], 128 * 257);
        assert_eq!(ramp.red[255], 65535);
        assert_eq!(ramp.red, ramp.green);
        assert_eq!(ramp.red, ramp.blue);
    }

    #[test]
    fn sub_zero_dimming_reduces_white_point() {
        let ramp = GammaRamp::from_params(LutParams {
            brightness: -0.5,
            ..Default::default()
        });
        assert!(ramp.red[255] < 25000);
        assert!(ramp.red[255] > 10000);
        assert_eq!(ramp.red[0], 0);
    }

    #[test]
    fn warmth_attenuates_blue_more_than_green_and_red() {
        let ramp = GammaRamp::from_params(LutParams {
            warmth: 0.8,
            ..Default::default()
        });
        assert!(ramp.red[255] > ramp.green[255]);
        assert!(ramp.green[255] > ramp.blue[255]);
    }

    #[test]
    fn extreme_software_ramps_remain_monotonic() {
        for brightness in [-0.5, 0.0, 0.5, 1.0] {
            for contrast in [-0.5, 0.5] {
                for gamma in [-0.5, 0.5] {
                    for gain in [-0.5, 0.5] {
                        let ramp = GammaRamp::from_params(LutParams {
                            brightness,
                            software_brightness: true,
                            contrast,
                            gain,
                            gamma,
                            warmth: 1.0,
                        });
                        for channel in [ramp.red, ramp.green, ramp.blue] {
                            assert_eq!(channel[0], 0);
                            assert!(channel.is_sorted());
                            assert!(channel[255] > 0);
                        }
                    }
                }
            }
        }
    }
}
