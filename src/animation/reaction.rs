//! Design-specific attack, hold, release, lag and rotation envelopes.
use super::{approach, Config, Preset};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShapedDesign {
    Terminal,
    Void,
    Corrupted,
    Abyss,
    Lacuna,
    Rubric,
}
impl ShapedDesign {
    pub(super) fn from_config(c: &Config) -> Option<Self> {
        match c.eye_pack.as_deref() {
            Some(id) if id.eq_ignore_ascii_case("lacuna") => Some(Self::Lacuna),
            Some(id) if id.eq_ignore_ascii_case("rubric") => Some(Self::Rubric),
            None => match c.preset {
                Preset::Terminal => Some(Self::Terminal),
                Preset::Void => Some(Self::Void),
                Preset::Corrupted => Some(Self::Corrupted),
                Preset::Abyss => Some(Self::Abyss),
                _ => None,
            },
            _ => None,
        }
    }
    /// (gain, gamma, tau_up, hold_s, tau_down, lag_up, lag_down, phase_env, phase_lag)
    fn params(self) -> (f32, f32, f32, f32, f32, f32, f32, f64, f64) {
        match self {
            Self::Rubric => (4.2, 0.52, 0.14, 0.42, 0.48, 0.22, 0.72, 0.0, 0.0),
            Self::Lacuna => (4.4, 0.50, 0.17, 0.58, 0.52, 0.32, 0.85, 0.25, 0.55),
            Self::Void => (4.2, 0.52, 0.16, 0.40, 0.56, 0.28, 0.96, 1.15, 1.45),
            Self::Abyss => (4.3, 0.50, 0.15, 0.42, 0.52, 0.34, 1.05, 0.95, 1.15),
            Self::Terminal => (3.8, 0.55, 0.10, 0.35, 0.65, 0.18, 1.50, 0.0, 0.0),
            Self::Corrupted => (4.0, 0.52, 0.08, 0.30, 0.52, 0.18, 0.92, 0.0, 0.0),
        }
    }
}
#[derive(Default)]
pub(super) struct ReactionState {
    pub(super) kind: Option<ShapedDesign>,
    pub(super) env: f32,
    pub(super) lag: f32,
    hold: f32,
    pub(super) phase: f64,
    ang_vel: f32,
    spin_drive: f32,
    last_raw: f32,
    pub(super) lens_remaining: f32,
}
impl ReactionState {
    pub(super) fn reset(&mut self, kind: Option<ShapedDesign>) {
        *self = Self {
            kind,
            ..Self::default()
        };
    }
    pub(super) fn step(
        &mut self,
        kind: Option<ShapedDesign>,
        raw_stress: f32,
        dt: f32,
        awake: f32,
        recovery: f32,
    ) {
        if kind != self.kind {
            self.reset(kind);
        }
        let Some(k) = kind else {
            return;
        };
        if awake < 0.005 {
            self.reset(kind);
            return;
        }
        let (gain, gamma, tau_up, hold_s, tau_down, lag_up, lag_down, phase_env, phase_lag) =
            k.params();
        let rec = recovery.clamp(0.25, 3.0);
        let raw = raw_stress.clamp(0., 1.);
        let driven = (raw * gain).powf(gamma).clamp(0., 1.) * awake;
        let pulse = raw > self.last_raw + 0.012 || (driven > 0.22 && raw > self.last_raw + 0.004);
        if pulse {
            self.hold = self.hold.max(hold_s);
            if k == ShapedDesign::Rubric {
                // Smoothly accelerate high-speed spin on every click without resetting angle
                self.spin_drive = (self.spin_drive + 3.6).min(8.5);
            }
        }
        if k == ShapedDesign::Void {
            // Keep the short lens impulse independent of the longer plasma tail.
            // A rapid series clips the input at one, hiding individual edges.
            self.lens_remaining = if pulse || raw >= 0.999 {
                1.
            } else {
                (self.lens_remaining - dt).max(0.)
            };
        }
        self.last_raw = raw;
        let target_env = if self.hold > 0. {
            self.hold = (self.hold - dt).max(0.);
            driven.max(self.env)
        } else {
            driven
        };
        let env_tau = if target_env > self.env {
            tau_up
        } else {
            tau_down / rec
        };
        approach(&mut self.env, target_env, dt, env_tau);
        let lag_tau = if self.env > self.lag {
            lag_up
        } else {
            lag_down / rec
        };
        approach(&mut self.lag, self.env, dt, lag_tau);
        if self.env < 0.0005 && target_env == 0. {
            self.env = 0.;
        }
        if self.lag < 0.0005 && self.env == 0. {
            self.lag = 0.;
        }
        let wrap = 64.0 * std::f64::consts::TAU;
        if k == ShapedDesign::Rubric {
            // Active phase holds spin, then gently brakes to a silky stop
            if self.hold <= 0.0 && raw < 0.08 {
                approach(&mut self.spin_drive, 0.0, dt, 0.56 / rec);
            }
            let target_vel = self.spin_drive * awake;
            let vel_tau = if target_vel > self.ang_vel { 0.13 } else { 0.46 / rec };
            approach(&mut self.ang_vel, target_vel, dt, vel_tau);
            if self.ang_vel < 0.001 && target_vel == 0.0 {
                self.ang_vel = 0.0;
            }
            self.phase = (self.phase + dt as f64 * self.ang_vel as f64) % wrap;
        } else if phase_env != 0. || phase_lag != 0. {
            self.phase = (self.phase
                + dt as f64 * (phase_env * self.env as f64 + phase_lag * self.lag as f64))
                % wrap;
        }
    }
}

#[cfg(test)]
#[path = "reaction_tests.rs"]
mod tests;
