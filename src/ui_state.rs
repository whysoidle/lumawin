//! STA callbacks can synchronously re-enter the message loop. Keep the app
//! borrow local to a state update, then execute owned work without any guard.
use std::cell::RefCell;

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

use crate::{
    anim::{MAX_DT, Spring},
    config::MotionStyle,
};
use std::time::Instant;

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

pub(super) fn popup_active(visible: bool, closing: bool, open: &Spring, progress: bool) -> bool {
    closing || (visible && (open.is_active() || progress))
}

pub(super) fn popup_offset(open: f32, scale: f32, osd: bool, motion: MotionStyle) -> i32 {
    // One trajectory in both directions. Reversing must not jump to a
    // different height or reset the spring's velocity.
    if motion == MotionStyle::Off {
        return 0;
    }
    let distance = if osd { 10.0 } else { 14.0 };
    ((1.0 - open.clamp(0.0, 1.0)) * scale * distance).round() as i32
}

pub(super) fn scrollbar_thumb(view: f32, content: f32) -> f32 {
    let available = (view - 8.0).max(0.0);
    (view * view / content.max(view).max(1.0)).clamp(24.0_f32.min(available), available)
}

pub(super) fn content_x(x: f32, slide: f32, scrollable: bool) -> f32 {
    if scrollable { x - slide } else { x }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn hidden_osd_progress_does_not_keep_flyout_alive() {
        let mut open = Spring::smooth_layout(0.0);
        assert!(!popup_active(false, false, &open, true));
        assert!(popup_active(true, true, &open, false));
        open.set_target(1.0);
        assert!(popup_active(true, false, &open, false));
        open.step(0.0, MotionStyle::Off);
        assert!(!popup_active(true, false, &open, false));
    }

    #[test]
    fn reverse_at_new_dpi_preserves_current_top() {
        let mut open = Spring::smooth_layout(1.0);
        open.set_target(0.0);
        open.step(0.05, MotionStyle::Fluid);
        let anchor = -410 - popup_offset(open.value, 2.0, false, MotionStyle::Fluid);
        open.set_target(1.0);
        assert_eq!(
            anchor + popup_offset(open.value, 2.0, false, MotionStyle::Fluid),
            -410
        );
        assert_eq!(popup_offset(0.5, 2.0, true, MotionStyle::Off), 0);
    }

    #[test]
    fn tiny_scroll_tracks_and_translated_hit_coordinates() {
        assert_eq!(scrollbar_thumb(20.0, 400.0), 12.0);
        assert_eq!(scrollbar_thumb(180.0, 900.0), 36.0);
        assert_eq!(content_x(43.0, 22.0, true), 21.0);
        assert_eq!(content_x(43.0, 22.0, false), 43.0);
    }
}
