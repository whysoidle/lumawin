//! Frame-rate-independent Fluent 2 & Airy Glass motion engine (60/120/240+ Hz).
//!
//! Provides interruptible damped springs, exponential smoothing, Point-of-Contact
//! radial glow ripples, and Fluent 2 easing curves. Settled values snap to their
//! exact targets so the message loop can block.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::config::MotionStyle;

/// Maximum time step accepted per frame (prevents instability after window drag or pause).
pub const MAX_DT: f32 = 0.05;
/// Sub-step quantum for stable integration of the spring presets across 30..240+ Hz displays.
const SPRING_SUBSTEP: f32 = 1.0 / 240.0;

// Section 8.1 Windows 11 Fluent 2 canonical durations (seconds)
#[allow(dead_code)]
pub const DURATION_PRESS: f32 = 0.083;
#[allow(dead_code)]
pub const DURATION_HOVER: f32 = 0.167;
#[allow(dead_code)]
pub const DURATION_PAGE: f32 = 0.250;
pub const DURATION_FLYOUT_IN: f32 = 0.200;
pub const DURATION_FLYOUT_OUT: f32 = 0.120;
pub const DURATION_OSD_IN: f32 = 0.180;
pub const DURATION_OSD_OUT: f32 = 0.130;

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Fluent 2 Fast-Out-Slow-In (Entrance / Decelerate).
#[inline]
pub fn fluent_decelerate(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    let inv = 1.0 - x;
    1.0 - inv * inv * inv
}

/// Fluent 2 Slow-Out-Fast-In (Exit / Accelerate).
#[inline]
pub fn fluent_accelerate(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * x
}

/// Interruptible linear-progress transition (`0.0..=1.0`) with exact Fluent 2
/// entrance (`DURATION_FLYOUT_IN`, decelerate) and exit (`DURATION_FLYOUT_OUT`, accelerate).
#[derive(Debug, Clone, Copy)]
pub struct TimedTransition {
    raw: f64,
    pub target: f32,
    pub duration_in: f32,
    pub duration_out: f32,
}

impl TimedTransition {
    pub const fn new(initial: f32, duration_in: f32, duration_out: f32) -> Self {
        let clamped = if initial <= 0.0 {
            0.0
        } else if initial >= 1.0 {
            1.0
        } else {
            initial
        };
        Self {
            raw: clamped as f64,
            target: clamped,
            duration_in,
            duration_out,
        }
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target.clamp(0.0, 1.0);
    }

    #[inline]
    pub fn snap(&mut self, value: f32) {
        let v = value.clamp(0.0, 1.0);
        self.raw = f64::from(v);
        self.target = v;
    }

    #[inline]
    pub fn raw(&self) -> f32 {
        self.raw as f32
    }

    /// Eased progress (`0.0..=1.0`): Fast-Out-Slow-In when entering, Slow-Out-Fast-In when exiting.
    #[inline]
    pub fn eased(&self) -> f32 {
        let t = self.raw();
        if self.target >= 0.5 {
            fluent_decelerate(t)
        } else {
            1.0 - fluent_accelerate(1.0 - t)
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        (self.raw - f64::from(self.target)).abs() > 1e-5
    }

    pub fn step(&mut self, dt: f32, style: MotionStyle) -> bool {
        if style == MotionStyle::Off || !self.is_active() {
            self.snap(self.target);
            return false;
        }
        let target = f64::from(self.target);
        let dur = if target > self.raw {
            self.duration_in
        } else {
            self.duration_out
        }
        .max(0.016);
        let delta = f64::from(dt.clamp(0.0, MAX_DT) / dur);
        if target > self.raw {
            self.raw = (self.raw + delta).min(target);
        } else {
            self.raw = (self.raw - delta).max(target);
        }
        if !self.is_active() {
            self.snap(self.target);
            false
        } else {
            true
        }
    }
}

/// Calm ambient breathing pulse (`0.0..=1.0`, ~2.4 s period) for subtle attention cues.
#[allow(dead_code)]
#[inline]
pub fn attention_pulse(elapsed_s: f32) -> f32 {
    let phase = (elapsed_s * std::f32::consts::TAU / 2.4).sin();
    0.5 + 0.5 * phase
}

/// Interruptible physical damped spring preserving velocity across target changes.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    // Keep sub-pixel steps across frames. Updating the f32 drawing coordinate
    // directly can round every step to zero while velocity stays nonzero.
    position: f64,
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub epsilon: f32,
}

impl Spring {
    pub const fn new(initial: f32, stiffness: f32, damping: f32, epsilon: f32) -> Self {
        Self {
            position: initial as f64,
            value: initial,
            velocity: 0.0,
            target: initial,
            stiffness,
            damping,
            epsilon,
        }
    }

    /// Snappy control spring (`dampingRatio ~ 0.78`): ToggleSwitch, Slider thumb, press bounce.
    pub const fn snappy_control(initial: f32) -> Self {
        Self::new(initial, 420.0, 32.0, 0.001)
    }

    /// Critically-damped layout spring (`dampingRatio ~ 0.96`): flowing tab pill, Flyout, OSD, Toast.
    pub const fn smooth_layout(initial: f32) -> Self {
        Self::new(initial, 310.0, 34.0, 0.001)
    }

    /// Gentle accent spring (`dampingRatio ~ 0.74`): pointer lift & icon micro-hop.
    #[allow(dead_code)]
    pub const fn gentle_accent(initial: f32) -> Self {
        Self::new(initial, 260.0, 24.0, 0.001)
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn snap(&mut self, value: f32) {
        self.position = value.into();
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    #[allow(dead_code)]
    #[inline]
    pub fn impulse(&mut self, dv: f32, style: MotionStyle) {
        if style == MotionStyle::Fluid {
            self.velocity += dv;
        }
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        (self.value - self.target).abs() > self.epsilon || self.velocity.abs() > self.epsilon * 2.5
    }

    /// Advance spring by `dt` seconds. Returns `true` if still animating.
    pub fn step(&mut self, dt: f32, style: MotionStyle) -> bool {
        if style == MotionStyle::Off || !self.is_active() {
            self.snap(self.target);
            return false;
        }

        let target = f64::from(self.target);
        let (k, c) = match style {
            MotionStyle::Fluid => (self.stiffness, self.damping),
            MotionStyle::Calm => {
                // Inherited Fluid velocity can point away from a new target.
                if f64::from(self.velocity) * (target - self.position) <= 0.0 {
                    self.velocity = 0.0;
                }
                let k_calm = self.stiffness * 0.85;
                let c_calm = 2.0 * k_calm.sqrt() * 1.12;
                (k_calm, c_calm)
            }
            MotionStyle::Off => unreachable!(),
        };

        let mut remaining = dt.clamp(0.0, MAX_DT);
        while remaining > 0.0 {
            let h = remaining.min(SPRING_SUBSTEP);
            let distance = target - self.position;
            let force = k * distance as f32 - c * self.velocity;
            self.velocity += force * h;
            self.position += f64::from(self.velocity * h);
            // Even overdamping cannot prevent crossing a nearby target at high speed.
            if style == MotionStyle::Calm && distance * (target - self.position) <= 0.0 {
                self.snap(self.target);
                return false;
            }
            remaining -= h;
        }

        self.value = self.position as f32;
        if !self.is_active() {
            self.snap(self.target);
            false
        } else {
            true
        }
    }
}

/// Frame-rate-independent exponential smoother for hover opacity, scroll inertia, and crossfades.
#[derive(Debug, Clone, Copy)]
pub struct Smooth {
    // Accumulate short frames at full precision, as in Spring.
    position: f64,
    pub value: f32,
    pub target: f32,
    pub speed: f32,
    pub epsilon: f32,
}

impl Smooth {
    pub const fn new(initial: f32, speed: f32, epsilon: f32) -> Self {
        Self {
            position: initial as f64,
            value: initial,
            target: initial,
            speed,
            epsilon,
        }
    }

    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    pub fn snap(&mut self, value: f32) {
        self.position = value.into();
        self.value = value;
        self.target = value;
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        (self.value - self.target).abs() > self.epsilon
    }

    /// Advance smoother by `dt` seconds. Returns `true` if still animating.
    pub fn step(&mut self, dt: f32, style: MotionStyle) -> bool {
        if style == MotionStyle::Off || !self.is_active() {
            self.snap(self.target);
            return false;
        }
        let rate = match style {
            MotionStyle::Fluid => self.speed,
            MotionStyle::Calm => self.speed * 1.15,
            MotionStyle::Off => unreachable!(),
        };
        let alpha = -f64::from(-rate * dt.clamp(0.0, MAX_DT)).exp_m1();
        self.position += (f64::from(self.target) - self.position) * alpha;
        self.value = self.position as f32;
        if !self.is_active() {
            self.snap(self.target);
            false
        } else {
            true
        }
    }
}

/// Smooth-style Point-of-Contact Glow expanding from exact pointer click coordinates `(x, y)`.
#[derive(Debug, Clone, Copy)]
pub struct ContactGlow {
    pub key: u64,
    pub x: f32,
    pub y: f32,
    pub progress: f32,
    pub duration: f32,
}

impl ContactGlow {
    pub const fn new(key: u64, x: f32, y: f32) -> Self {
        Self {
            key,
            x,
            y,
            progress: 0.0,
            duration: 0.32,
        }
    }

    /// Advance ripple. Returns `true` while still visible.
    pub fn step(&mut self, dt: f32, style: MotionStyle) -> bool {
        // A ripple expands in space. Retire it when switching to reduced motion.
        if style != MotionStyle::Fluid {
            self.progress = 1.0;
            return false;
        }
        self.progress = (self.progress + dt.clamp(0.0, MAX_DT) / self.duration).min(1.0);
        self.progress < 1.0
    }

    #[inline]
    pub fn radius(&self, max_radius: f32) -> f32 {
        let ease = fluent_decelerate(self.progress);
        max_radius * (0.18 + 0.82 * ease)
    }

    #[inline]
    pub fn alpha(&self, peak_alpha: f32) -> f32 {
        let t = self.progress.clamp(0.0, 1.0);
        let fade_in = (t / 0.14).min(1.0);
        let fade_out = 1.0 - fluent_decelerate(((t - 0.14) / 0.86).clamp(0.0, 1.0));
        peak_alpha * fade_in * fade_out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_smoothly_and_reaches_idle() {
        let mut s = Spring::snappy_control(0.0);
        s.set_target(1.0);
        let mut steps = 0;
        while s.step(1.0 / 120.0, MotionStyle::Fluid) && steps < 400 {
            steps += 1;
        }
        assert!(steps > 10 && steps < 240, "steps={steps}");
        assert!(!s.is_active());
        assert!((s.value - 1.0).abs() < 1e-5);
    }

    #[test]
    fn spring_calm_has_no_overshoot_and_off_snaps_instantly() {
        let mut calm = Spring::snappy_control(0.0);
        calm.set_target(1.0);
        let mut max_val = 0.0f32;
        for _ in 0..300 {
            calm.step(1.0 / 120.0, MotionStyle::Calm);
            max_val = max_val.max(calm.value);
        }
        assert!(max_val <= 1.001, "calm overshot to {max_val}");
        assert!(!calm.is_active());

        let mut off = Spring::smooth_layout(0.0);
        off.set_target(100.0);
        assert!(!off.step(1.0 / 60.0, MotionStyle::Off));
        assert_eq!(off.value, 100.0);
    }

    #[test]
    fn spring_is_interruptible_and_preserves_momentum() {
        let mut s = Spring::smooth_layout(0.0);
        s.set_target(100.0);
        for _ in 0..10 {
            s.step(1.0 / 120.0, MotionStyle::Fluid);
        }
        let mid_pos = s.value;
        let mid_vel = s.velocity;
        assert!(mid_pos > 0.0 && mid_vel > 0.0);
        // Reverse target mid-flight: position must not jump, velocity smoothly reverses.
        s.set_target(0.0);
        assert_eq!((s.value, s.velocity), (mid_pos, mid_vel));
        s.step(1.0 / 120.0, MotionStyle::Fluid);
        assert!(s.velocity > 0.0 && s.velocity < mid_vel);
        assert!((s.value - mid_pos).abs() < 15.0);
        for _ in 0..300 {
            s.step(1.0 / 120.0, MotionStyle::Fluid);
        }
        assert!(!s.is_active());
        assert!((s.value - 0.0).abs() < 1e-4);
    }

    #[test]
    fn large_coordinates_and_short_frames_reach_exact_idle() {
        for style in [MotionStyle::Fluid, MotionStyle::Calm] {
            for (target, hz) in [(360.0, 240), (8192.5, 144), (-32768.0, 10_000)] {
                let mut spring = Spring::smooth_layout(0.0);
                let mut smooth = Smooth::new(0.0, 18.0, 0.001);
                spring.set_target(target);
                smooth.set_target(target);
                let dt = 1.0 / hz as f32;
                for _ in 0..3 * hz {
                    let a = spring.step(dt, style);
                    let b = smooth.step(dt, style);
                    if !a && !b {
                        break;
                    }
                }
                assert!(!spring.is_active(), "{style:?}, {hz} Hz, {spring:?}");
                assert!(!smooth.is_active(), "{style:?}, {hz} Hz, {smooth:?}");
                assert_eq!(
                    (spring.value, spring.velocity, smooth.value),
                    (target, 0.0, target)
                );
            }
        }
    }

    #[test]
    fn calm_retargets_without_moving_away_or_crossing_the_target() {
        let mut moving = Spring::snappy_control(0.0);
        moving.set_target(1.0);
        moving.step(MAX_DT, MotionStyle::Fluid);
        assert!(moving.velocity > 0.0);
        for target in [0.0, moving.value, moving.value + 0.01] {
            let mut s = moving;
            s.set_target(target);
            s.impulse(-100.0, MotionStyle::Calm);
            assert_eq!(s.velocity, moving.velocity);
            for _ in 0..240 {
                let before = s.value;
                s.step(1.0 / 120.0, MotionStyle::Calm);
                assert!((before.min(target)..=before.max(target)).contains(&s.value));
            }
            assert_eq!((s.value, s.velocity), (target, 0.0));
        }
    }

    #[test]
    fn off_cancels_in_flight_motion_even_without_elapsed_time() {
        let mut spring = Spring::gentle_accent(0.0);
        let mut smooth = Smooth::new(0.0, 18.0, 0.001);
        let mut glow = ContactGlow::new(1, 0.0, 0.0);
        spring.set_target(1.0);
        smooth.set_target(1.0);
        assert!(spring.step(MAX_DT, MotionStyle::Fluid));
        assert!(smooth.step(MAX_DT, MotionStyle::Fluid));
        assert!(glow.step(MAX_DT, MotionStyle::Fluid));
        assert!(!spring.step(0.0, MotionStyle::Off));
        assert!(!smooth.step(0.0, MotionStyle::Off));
        assert!(!glow.step(0.0, MotionStyle::Off));
        spring.impulse(30.0, MotionStyle::Off);
        assert_eq!(
            (spring.value, spring.velocity, smooth.value),
            (1.0, 0.0, 1.0)
        );
        assert_eq!(glow.alpha(0.2), 0.0);
    }

    #[test]
    fn smooth_exponential_converges_independently_of_frame_rate() {
        let mut s60 = Smooth::new(0.0, 18.0, 0.001);
        let mut s120 = Smooth::new(0.0, 18.0, 0.001);
        s60.set_target(1.0);
        s120.set_target(1.0);
        for _ in 0..12 {
            s60.step(1.0 / 60.0, MotionStyle::Fluid);
        }
        for _ in 0..24 {
            s120.step(1.0 / 120.0, MotionStyle::Fluid);
        }
        assert!((s60.value - s120.value).abs() < 0.005);
    }

    #[test]
    fn contact_glow_expands_and_expires() {
        let mut g = ContactGlow::new(42, 10.0, 10.0);
        assert!(g.alpha(0.2) == 0.0);
        assert!(g.step(0.05, MotionStyle::Fluid));
        assert!(g.alpha(0.2) > 0.05);
        assert!(g.radius(100.0) > 20.0);
        let mut interrupted = g;
        assert!(!interrupted.step(0.0, MotionStyle::Calm));
        assert_eq!(interrupted.alpha(0.2), 0.0);
        assert!(!interrupted.step(0.01, MotionStyle::Fluid));
        let mut alive = true;
        for _ in 0..60 {
            alive = g.step(0.01, MotionStyle::Fluid);
        }
        assert!(!alive);
        assert!(g.alpha(0.2) <= 0.001);
    }

    #[test]
    fn attention_pulse_stays_bounded() {
        for i in 0..100 {
            let p = attention_pulse(i as f32 * 0.1);
            assert!((0.0..=1.0).contains(&p));
        }
    }

    #[test]
    fn timed_transition_matches_fluent_durations_and_is_interruptible() {
        let mut tr = TimedTransition::new(0.0, DURATION_FLYOUT_IN, DURATION_FLYOUT_OUT);
        tr.set_target(1.0);
        // Halfway in (~100 ms)
        for _ in 0..12 {
            tr.step(1.0 / 120.0, MotionStyle::Fluid);
        }
        let mid = tr.raw();
        assert!(mid > 0.4 && mid < 0.6, "mid={mid}");
        // Reverse mid-flight without jumping
        tr.set_target(0.0);
        assert_eq!(tr.raw(), mid);
        for _ in 0..12 {
            tr.step(1.0 / 120.0, MotionStyle::Fluid);
        }
        assert!(!tr.is_active());
        assert_eq!(tr.raw(), 0.0);

        // Off snaps immediately
        tr.set_target(1.0);
        assert!(!tr.step(0.0, MotionStyle::Off));
        assert_eq!(tr.raw(), 1.0);
    }
}
