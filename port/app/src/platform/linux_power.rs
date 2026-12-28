//! Wallpaper-only power policy. Never interpreted as a permission or a screen lock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    locked: bool,
    battery: bool,
}

impl Snapshot {
    pub(crate) fn paused(self, gaming_mode: bool, fullscreen_on_output: bool) -> bool {
        self.locked || (gaming_mode && fullscreen_on_output)
    }
    pub(crate) fn cap_fps(self, requested: u32) -> u32 {
        if self.battery {
            requested.min(15)
        } else {
            requested
        }
    }
}

// X11 client positions are translated to root coordinates before this test.
// Maximization or a merely overlapping window is not fullscreen evidence.
pub(crate) fn covers_output(client: (i32, i32, i32, i32), output: (i32, i32, u32, u32)) -> bool {
    let (x, y, w, h) = client;
    let (ox, oy, ow, oh) = output;
    if w <= 0 || h <= 0 || ow == 0 || oh == 0 {
        return false;
    }
    x <= ox
        && y <= oy
        && i64::from(x) + i64::from(w) >= i64::from(ox) + i64::from(ow)
        && i64::from(y) + i64::from(h) >= i64::from(oy) + i64::from(oh)
}

// On missing services start normally. A brief D-Bus restart does not cause
// a flash behind a locked screen; a departed service cannot freeze the app forever.
#[derive(Default)]
struct Hint(Option<(std::time::Instant, bool)>);
impl Hint {
    fn resolve(
        &mut self,
        now: std::time::Instant,
        value: Option<bool>,
        ttl: std::time::Duration,
    ) -> bool {
        if let Some(value) = value {
            self.0 = Some((now, value));
        }
        self.0
            .is_some_and(|(t, v)| v && now.saturating_duration_since(t) < ttl)
    }
}

#[cfg(target_os = "linux")]
mod bus;
#[cfg(target_os = "linux")]
pub(crate) use bus::SessionPower;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    fn lock_is_unconditional_game_is_opt_in() {
        for locked in [false, true] {
            for gaming in [false, true] {
                for full in [false, true] {
                    let state = Snapshot {
                        locked,
                        battery: false,
                    };
                    assert_eq!(state.paused(gaming, full), locked || (gaming && full));
                }
            }
        }
    }
    #[test]
    fn battery_is_a_cap_never_changes_requested_profile() {
        let battery = Snapshot {
            battery: true,
            ..Default::default()
        };
        for fps in [1, 8, 15, 30, 60, 144, 240] {
            assert_eq!(battery.cap_fps(fps), fps.min(15));
            assert_eq!(Snapshot::default().cap_fps(fps), fps);
        }
    }
    #[test]
    fn pause_only_the_screen_genuinely_covered() {
        assert!(covers_output(
            (-1920, 0, 1920, 1080),
            (-1920, 0, 1920, 1080)
        ));
        assert!(!covers_output((-1920, 0, 1920, 1080), (0, 0, 1920, 1080)));
        assert!(!covers_output((-100, 0, 1920, 1080), (0, 0, 1920, 1080)));
        assert!(covers_output((-1920, 0, 3840, 1080), (0, 0, 1920, 1080)));
        assert!(!covers_output((0, 0, 1920, 1080), (0, 0, 0, 1080)));
        assert!(covers_output((i32::MAX - 2, 0, 8, 8), (i32::MAX, 0, 6, 8)));
    }
    #[test]
    fn transport_failure_expires_but_an_explicit_unlock_is_immediate() {
        let t = Instant::now();
        let ttl = Duration::from_secs(8);
        let mut h = Hint::default();
        assert!(!h.resolve(t, None, ttl));
        assert!(h.resolve(t, Some(true), ttl));
        assert!(h.resolve(t + ttl / 2, None, ttl));
        assert!(!h.resolve(t + ttl, None, ttl));
        assert!(h.resolve(t + ttl, Some(true), ttl));
        assert!(!h.resolve(t + ttl, Some(false), ttl));
    }
}
