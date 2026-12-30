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
}
