//! Blink and idle-anger schedules isolated to the Original eye.
use super::{smooth, Rng};

/// Original's textured lid has three distinct phases. Timing is based on the
/// 30 FPS reference: roughly 60–90 ms shut, 35–70 ms covered, 100–140 ms open.
/// A separate RNG preserves the existing blink/glitch sequence on other looks.
pub(super) struct OriginalBlink {
    rng: Rng,
    next: f64,
    start: f64,
    close: f32,
    hold: f32,
    reopen: f32,
    pulse: f32,
    double_pending: bool,
}
impl OriginalBlink {
    pub(super) fn new(seed: u64) -> Self {
        let mut rng = Rng((seed ^ 0x4d63565c2af48e79).max(1));
        let next = 1.8 + rng.f() as f64 * 2.4;
        Self {
            rng,
            next,
            start: -1.,
            close: 0.07,
            hold: 0.06,
            reopen: 0.12,
            pulse: 0.56,
            double_pending: false,
        }
    }

    pub(super) fn sample(&mut self, now: f64, frequency: f32) -> (f32, f32) {
        if now >= self.next {
            if now - self.next > 0.35 {
                // The Original variant may not have been selected for a
                // while. Do not fast-forward or replay stale blinks.
                self.start = -1.;
                self.next = now + 0.12;
                self.double_pending = false;
                return (1., 0.);
            }
            self.start = self.next;
            self.close = 0.060 + 0.022 * self.rng.f();
            self.hold = 0.055 + 0.015 * self.rng.f();
            self.reopen = 0.105 + 0.033 * self.rng.f();
            self.pulse = 0.48 + 0.14 * self.rng.f();

            if !self.double_pending && self.rng.f() < 0.115 {
                // The reference double blink has a ~0.3 s onset spacing.
                // Preserve a small fully open gap between both events.
                let gap =
                    (0.295 + 0.04 * self.rng.f()).max(self.close + self.hold + self.reopen + 0.033);
                self.next = self.start + gap as f64;
                self.double_pending = true;
            } else {
                self.next =
                    self.start + (3.4 + 4.8 * self.rng.f() as f64) / frequency.max(0.15) as f64;
                self.double_pending = false;
            }
        }

        let u = (now - self.start) as f32;
        let covered_until = self.close + self.hold;
        let end = covered_until + self.reopen;
        if self.start < 0. || !(0.0..end).contains(&u) {
            return (1., 0.);
        }
        let openness = if u < self.close {
            1. - smooth(u / self.close)
        } else if u < covered_until {
            0.
        } else {
            smooth((u - covered_until) / self.reopen)
        };
        // A short, smooth tear envelope spans the final closing edge and
        // initial reopening. It is not a brightness multiplier; the shader
        // treats it as local distortion and grain. No new ABI field needed.
        let onset = self.close * 0.57;
        let peak = covered_until + self.reopen * 0.08;
        let tail = covered_until + self.reopen * 0.82;
        let envelope = self.pulse
            * if u < peak {
                smooth((u - onset) / (peak - onset))
            } else {
                1. - smooth((u - peak) / (tail - peak))
            };
        (openness, envelope)
    }
}
/// An occasional autonomous anger episode, driven solely by rendered quiet
/// time. Its own random stream does not alter blink/click/legacy animation.
#[derive(Clone, Copy)]
struct AngerEpisode {
    start: f64,
    attack: f32,
    hold: f32,
    release: f32,
    peak: f32,
}
impl AngerEpisode {
    fn duration(&self) -> f64 {
        (self.attack + self.hold + self.release) as f64
    }
    fn amplitude(&self, quiet: f64) -> f32 {
        let u = (quiet - self.start) as f32;
        if u < self.attack {
            self.peak * smooth(u / self.attack)
        } else if u < self.attack + self.hold {
            self.peak
        } else {
            self.peak * (1. - smooth((u - self.attack - self.hold) / self.release))
        }
    }
}
pub(super) struct IdleAnger {
    rng: Rng,
    quiet: f64,
    due: f64,
    episode: Option<AngerEpisode>,
    value: f32,
    cancel_from: f32,
    cancel_age: f32,
}
impl IdleAnger {
    pub(super) fn new(seed: u64) -> Self {
        let mut rng = Rng((seed ^ 0xa2c8a9d64db73151).max(1));
        let due = 25. + 45. * rng.f() as f64;
        Self {
            rng,
            quiet: 0.,
            due,
            episode: None,
            value: 0.,
            cancel_from: 0.,
            cancel_age: 0.,
        }
    }
    fn cooldown(&mut self) -> f64 {
        25. + 45. * self.rng.f() as f64
    }
    fn restart(&mut self) {
        // A paused or disabled renderer never advances/rolls the schedule.
        // Generate a new delay only when abandoning real accumulated time.
        if self.quiet > 0. || self.episode.is_some() {
            self.due = self.cooldown();
        }
        self.quiet = 0.;
        self.episode = None;
    }
    pub(super) fn suppress(&mut self) {
        self.restart();
        self.value = 0.;
        self.cancel_from = 0.;
        self.cancel_age = 0.;
    }
    pub(super) fn step(&mut self, dt: f32, enabled: bool, quiet: bool) -> f32 {
        if !enabled {
            self.suppress();
            return 0.;
        }
        if !quiet {
            if self.quiet > 0. || self.episode.is_some() {
                self.cancel_from = self.value;
                self.cancel_age = 0.;
                self.restart();
            }
            self.cancel_age = (self.cancel_age + dt).min(0.22);
            self.value = self.cancel_from * (1. - smooth(self.cancel_age / 0.22));
            return self.value;
        }
        // The idle clock cannot be jumped forward by a timestamp from before
        // the eye was visible. Frame-rate invariance comes from analytic
        // envelopes anchored at the scheduled onset, not a frame count.
        self.quiet += dt as f64;
        self.cancel_from = 0.;
        self.cancel_age = 0.;
        if self.episode.is_none() && self.quiet >= self.due {
            self.episode = Some(AngerEpisode {
                start: self.due,
                attack: 0.35 + 0.20 * self.rng.f(),
                hold: 0.55 + 0.40 * self.rng.f(),
                release: 0.65 + 0.35 * self.rng.f(),
                peak: 0.82 + 0.14 * self.rng.f(),
            });
        }
        if let Some(ep) = self.episode {
            let end = ep.start + ep.duration();
            if self.quiet >= end {
                self.episode = None;
                self.due = end + self.cooldown();
                self.value = 0.;
            } else {
                self.value = ep.amplitude(self.quiet);
            }
        } else {
            self.value = 0.;
        }
        self.value
    }
}

#[cfg(test)]
#[path = "original_tests.rs"]
mod tests;
