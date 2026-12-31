//! STA callbacks can synchronously re-enter the message loop. Keep the app
//! borrow local to a state update, then execute owned work without any guard.
use crate::{
    anim::{MAX_DT, TimedTransition},
    config::MotionStyle,
    layout::SlideEdge,
};
use std::cell::RefCell;
use std::time::Instant;

pub(super) struct UiCell<T> {
    state: RefCell<Option<T>>,
    pending: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl<T> UiCell<T> {
    pub const fn new() -> Self {
        Self {
            state: RefCell::new(None),
            pending: RefCell::new(Vec::new()),
        }
    }

    pub fn replace(&self, value: Option<T>) -> Option<T> {
        self.state.replace(value)
    }

    pub fn busy(&self) -> bool {
        self.state.try_borrow().is_err()
    }

    pub fn update<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        let result = {
            let mut state = self.state.try_borrow_mut().ok()?;
            f(state.as_mut()?)
        };
        // Nested modal loops must be able to schedule and run their own work.
        for job in self.pending.take() {
            job();
        }
        Some(result)
    }

    pub fn when_free(&self, job: impl FnOnce() + 'static) {
        if self.busy() {
            self.pending.borrow_mut().push(Box::new(job));
        } else {
            job();
        }
    }
}

pub(super) fn refresh_choices(mut rates: Vec<u32>, current: u32) -> Vec<u32> {
    if current > 1 {
        rates.push(current);
    }
    rates.retain(|&hz| hz > 1);
    rates.sort_unstable_by_key(|&hz| (hz != current, std::cmp::Reverse(hz)));
    rates.dedup();
    rates.truncate(12);
    rates.sort_unstable();
    rates
}

pub(super) fn next_focus(index: Option<usize>, count: usize, reverse: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    Some(match index.filter(|&i| i < count) {
        Some(0) if reverse => count - 1,
        Some(i) if reverse => i - 1,
        Some(i) => (i + 1) % count,
        None if reverse => count - 1,
        None => 0,
    })
}

#[derive(Default)]
pub(super) struct FrameClock(Option<Instant>);
impl FrameClock {
    pub fn idle(&mut self) {
        self.0 = None;
    }
    pub fn next(&mut self, now: Instant) -> f32 {
        // Reset only on a blocking wait, never on a burst of pointer messages.
        self.0.replace(now).map_or(0.0, |t| {
            now.saturating_duration_since(t).as_secs_f32().min(MAX_DT)
        })
    }
}

/// Interruptible popup open/close state with generation guard so a stale close
/// completion can never hide a reopened panel (Sections 8.2 & 11).
#[derive(Debug, Clone, Copy)]
pub(super) struct PopupState {
    pub visible: bool,
    pub closing: bool,
    pub generation: u64,
    pub transition: TimedTransition,
    pub edge: SlideEdge,
}

impl PopupState {
    pub const fn new(duration_in: f32, duration_out: f32) -> Self {
        Self {
            visible: false,
            closing: false,
            generation: 0,
            transition: TimedTransition::new(0.0, duration_in, duration_out),
            edge: SlideEdge::Bottom,
        }
    }

    pub fn begin_open(&mut self, edge: SlideEdge, motion: MotionStyle) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.visible = true;
        self.closing = false;
        self.edge = edge;
        if motion == MotionStyle::Off {
            self.transition.snap(1.0);
        } else {
            self.transition.set_target(1.0);
        }
        self.generation
    }

    pub fn begin_close(&mut self, motion: MotionStyle) -> Option<u64> {
        if !self.visible || self.closing {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        if motion == MotionStyle::Off {
            self.visible = false;
            self.closing = false;
            self.transition.snap(0.0);
        } else {
            self.closing = true;
            self.transition.set_target(0.0);
        }
        Some(self.generation)
    }

    pub fn is_animating(&self) -> bool {
        self.closing || (self.visible && self.transition.is_active())
    }

    /// Returns `true` when closing just finished and the native HWND should hide.
    pub fn step(&mut self, dt: f32, motion: MotionStyle) -> bool {
        if !self.visible && !self.closing {
            return false;
        }
        let still = self.transition.step(dt, motion);
        if self.closing && !still {
            self.visible = false;
            self.closing = false;
            self.transition.snap(0.0);
            true
        } else {
            false
        }
    }
}

/// Displacement `(dx_px, dy_px)` for Flyout/OSD emergence (Section 8.1: max 8 DIP from anchor).
pub(super) fn popup_slide_px(
    eased: f32,
    scale: f32,
    edge: SlideEdge,
    motion: MotionStyle,
) -> (i32, i32) {
    if motion == MotionStyle::Off {
        return (0, 0);
    }
    let dist = ((1.0 - eased.clamp(0.0, 1.0)) * 8.0 * scale).round() as i32;
    match edge {
        SlideEdge::Bottom => (0, dist),
        SlideEdge::Top => (0, -dist),
        SlideEdge::Left => (-dist, 0),
        SlideEdge::Right => (dist, 0),
    }
}

/// Precision touchpad sends fine sub-`WHEEL_DELTA` increments; avoid double-smoothing (Section 8.2).
#[inline]
pub(super) fn is_precision_wheel(delta: f32) -> bool {
    let abs = delta.abs();
    abs > 0.0 && (abs < 119.5 || (abs % 120.0).abs() > 0.5)
}

pub(super) fn scrollbar_thumb(view: f32, content: f32) -> f32 {
    let available = (view - 8.0).max(0.0);
    (view * view / content.max(view).max(1.0)).clamp(24.0_f32.min(available), available)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::{DURATION_FLYOUT_IN, DURATION_FLYOUT_OUT};
    use std::rc::Rc;

    #[test]
    fn nested_modal_loop_can_paint_and_process_dpi_before_returning() {
        let app = Rc::new(UiCell::new());
        app.replace(Some(Vec::new()));
        app.update(|log| {
            log.push("input");
            let nested = app.clone();
            app.when_free(move || {
                assert!(!nested.busy());
                nested.update(|log| {
                    log.push("dpi");
                    let paint = nested.clone();
                    nested.when_free(move || {
                        paint.update(|log| log.push("paint"));
                    });
                });
                nested.update(|log| log.push("selection"));
            });
            assert_eq!(log.as_slice(), ["input"]);
        });
        assert_eq!(
            app.replace(None).unwrap(),
            ["input", "dpi", "paint", "selection"]
        );
        assert_eq!(app.update(|_| true), None);
    }

    #[test]
    fn deferred_notifications_preserve_order_and_release_borrows() {
        let app = Rc::new(UiCell::new());
        app.replace(Some(Vec::new()));
        app.update(|_| {
            for event in ["deactivate", "lock", "unlock"] {
                let nested = app.clone();
                app.when_free(move || {
                    nested.update(|log| log.push(event));
                });
            }
        });
        assert_eq!(app.replace(None).unwrap(), ["deactivate", "lock", "unlock"]);
    }

    #[test]
    fn tab_handles_wrapping_and_stale_indices() {
        assert_eq!(next_focus(None, 0, true), None);
        assert_eq!(next_focus(Some(7), 3, true), Some(2));
        assert_eq!(next_focus(Some(2), 3, false), Some(0));
        assert_eq!(next_focus(Some(0), 3, true), Some(2));
    }

    #[test]
    fn keeps_current_and_fastest_rates_without_driver_sentinels() {
        let mut rates = (0..20).collect::<Vec<_>>();
        rates.extend([144, 240, 240]);
        let result = refresh_choices(rates, 6);
        assert_eq!(result.len(), 12);
        assert_eq!(result.first(), Some(&6));
        assert_eq!(result.last(), Some(&240));
        assert_eq!(refresh_choices(vec![0, 1, 120, 120], 60), [60, 120]);
    }

    #[test]
    fn idle_reset_discards_wait_without_starving_input_frames() {
        use std::time::Duration;
        let mut clock = FrameClock::default();
        let now = Instant::now();
        assert_eq!(clock.next(now), 0.0);
        assert!(clock.next(now + Duration::from_millis(8)) > 0.007);
        assert_eq!(clock.next(now + Duration::from_secs(2)), MAX_DT);
        clock.idle();
        assert_eq!(clock.next(now + Duration::from_secs(60)), 0.0);
    }

    #[test]
    fn reopen_during_close_invalidates_stale_close_and_keeps_position() {
        let mut pop = PopupState::new(DURATION_FLYOUT_IN, DURATION_FLYOUT_OUT);
        let g1 = pop.begin_open(SlideEdge::Bottom, MotionStyle::Fluid);
        for _ in 0..30 {
            pop.step(0.01, MotionStyle::Fluid);
        }
        assert!(!pop.is_animating());
        let g_close = pop.begin_close(MotionStyle::Fluid).unwrap();
        assert_ne!(g_close, g1);
        assert!(!pop.step(0.05, MotionStyle::Fluid));
        let mid = pop.transition.raw();
        assert!(mid > 0.3 && mid < 0.7, "mid={mid}");

        // Reopen mid-close: generation advances, closing clears, position does not jump!
        let g_reopen = pop.begin_open(SlideEdge::Bottom, MotionStyle::Fluid);
        assert_ne!(g_reopen, g_close);
        assert!(pop.visible && !pop.closing);
        assert_eq!(pop.transition.raw(), mid);
        for _ in 0..25 {
            assert!(!pop.step(0.01, MotionStyle::Fluid));
        }
        assert!(pop.visible);
        assert_eq!(pop.transition.raw(), 1.0);
    }

    #[test]
    fn popup_slide_stays_within_8_dip_and_distinguishes_precision_scroll() {
        assert_eq!(
            popup_slide_px(0.0, 1.5, SlideEdge::Bottom, MotionStyle::Fluid),
            (0, 12)
        );
        assert_eq!(
            popup_slide_px(0.0, 1.0, SlideEdge::Top, MotionStyle::Fluid),
            (0, -8)
        );
        assert_eq!(
            popup_slide_px(0.0, 2.0, SlideEdge::Bottom, MotionStyle::Off),
            (0, 0)
        );
        assert!(!is_precision_wheel(120.0));
        assert!(!is_precision_wheel(-240.0));
        assert!(is_precision_wheel(18.0));
        assert!(is_precision_wheel(-45.0));
    }

    #[test]
    fn tiny_scroll_tracks_never_panic() {
        assert_eq!(scrollbar_thumb(20.0, 400.0), 12.0);
        assert_eq!(scrollbar_thumb(180.0, 900.0), 36.0);
    }
}

/// Reveal keyboard focus at once, including the 2 DIP ring and its gap.
/// An oversized control aligns its leading edge rather than oscillating.
pub(super) fn reveal(offset: f32, max: f32, start: f32, end: f32, top: f32, bottom: f32) -> f32 {
    let delta = if start < top + 4. || end - start > bottom - top - 8. {
        start - top - 4.
    } else {
        (end - bottom + 4.).max(0.)
    };
    (offset + delta).clamp(0., max.max(0.))
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    #[test]
    fn reveal_handles_both_scroll_origins_and_oversized_controls() {
        assert_eq!(reveal(0., 300., 250., 304., 60., 260.), 48.);
        assert_eq!(reveal(60., 300., 20., 80., 60., 260.), 16.);
        assert_eq!(reveal(10., 300., 64., 364., 60., 260.), 10.);
        assert_eq!(reveal(0., 100., 190., 290., 60., 100.), 100.);
    }
}
