//! Design-specific attack, hold, release, lag and rotation envelopes.
use super::{approach, smooth, Config, Preset, Spring};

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
            Self::Void => (0.63, 1.0, 0.16, 0.36, 0.56, 0.28, 0.96, 1.15, 1.45),
            Self::Abyss => (4.3, 0.50, 0.15, 0.42, 0.52, 0.34, 1.05, 0.95, 1.15),
            Self::Terminal => (3.8, 0.55, 0.10, 0.35, 0.65, 0.18, 1.50, 0.0, 0.0),
            Self::Corrupted => (4.0, 0.52, 0.08, 0.30, 0.52, 0.18, 0.92, 0.0, 0.0),
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum AbyssStage {
    #[default]
    Calm,
    Falling,
    Braking,
    Impact,
    Recovering,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct AbyssFall {
    pub(super) stage: AbyssStage,
    pub(super) impulse: f32,
    pub(super) portal: f32,
    pub(super) speed: f32,
    pub(super) depth: f64,
    hold: f32,
    peak: f32,
    brake: f32,
    stage_t: f32,
    stage_dur: f32,
    impact_u: f32,
    impact_power: f32,
    jolt_dir: [f32; 2],
    last_raw: f32,
}
impl AbyssFall {
    fn step(&mut self, raw_stress: f32, dt: f32, awake: f32, recovery: f32, contraction: f32) {
        let rec = recovery.clamp(0.25, 3.0);
        let raw = raw_stress.clamp(0.0, 1.0) * awake;
        let dr_pos = (raw - self.last_raw).max(0.0);
        self.last_raw = raw;
        let rising = if dt > 1e-5 {
            dr_pos / dt > 0.16
        } else {
            dr_pos > 0.01
        };
        let saturated = raw >= 0.995;
        let active_click = rising || saturated;

        if dr_pos > 0.0 {
            self.impulse = (self.impulse + dr_pos * 0.95).min(1.0);
        }
        if raw > 0.75 && (rising || saturated || self.hold > 0.0) {
            // High-density clicks (6..10) compress dr_pos due to exponential saturation
            // in input::Response; sustain smooth buildup proportional to excess above 0.75.
            let hi = ((raw - 0.75) / 0.25).clamp(0.0, 1.0);
            let sat_mult = if saturated { 1.35 } else { 1.0 };
            self.impulse = (self.impulse + dt * 1.25 * hi * sat_mult).min(1.0);
        }
        if rising {
            self.hold = self.hold.max(0.17 + 0.14 * self.impulse);
        }
        if saturated {
            self.hold = self.hold.max(0.18);
        }

        if active_click {
            if self.stage != AbyssStage::Falling {
                self.stage = AbyssStage::Falling;
                self.impulse = self.impulse.max(self.portal * 0.58);
            }
            self.peak = self.peak.max(self.impulse).max(self.portal);
        }

        match self.stage {
            AbyssStage::Calm => {
                self.impulse = 0.0;
                self.portal = 0.0;
                self.speed = 0.0;
                self.hold = 0.0;
                self.peak = 0.0;
                self.brake = 0.0;
                self.stage_t = 0.0;
                self.stage_dur = 0.0;
                self.impact_u = 0.0;
                self.impact_power = 0.0;
            }
            AbyssStage::Falling => {
                approach(&mut self.brake, 0.0, dt, 0.06);
                if self.brake < 0.001 {
                    self.brake = 0.0;
                }
                if self.impact_u > 0.0 {
                    self.impact_u += dt * 2.4 / self.stage_dur.max(0.45);
                    if self.impact_u >= 1.0 {
                        self.impact_u = 0.0;
                        self.impact_power = 0.0;
                    }
                }
                if self.hold > 0.0 {
                    self.hold = (self.hold - dt).max(0.0);
                    self.impulse *= (-dt * 0.62 * rec).exp();
                } else if !active_click {
                    let peak = self.peak.max(self.portal).max(self.speed);
                    if peak > 0.05 {
                        self.stage = AbyssStage::Braking;
                        self.stage_t = 0.0;
                        self.stage_dur = (0.15 + 0.13 * peak) / rec.sqrt();
                        self.peak = peak;
                    } else {
                        self.stage = AbyssStage::Recovering;
                    }
                }
                if self.stage == AbyssStage::Falling {
                    let target_portal =
                        (self.impulse.powf(0.96) * (0.72 + 0.28 * contraction.clamp(0.0, 1.0)))
                            .clamp(0.0, 1.0);
                    let target_speed = self.impulse.powf(1.04).clamp(0.0, 1.0);
                    let p_tau = if target_portal > self.portal {
                        0.13
                    } else {
                        0.34 / rec
                    };
                    let s_tau = if target_speed > self.speed {
                        0.24
                    } else {
                        0.42 / rec
                    };
                    approach(&mut self.portal, target_portal, dt, p_tau);
                    approach(&mut self.speed, target_speed, dt, s_tau);
                    self.peak = self.peak.max(self.portal).max(self.speed);
                }
            }
            AbyssStage::Braking => {
                self.stage_t += dt;
                let u = (self.stage_t / self.stage_dur.max(0.05)).clamp(0.0, 1.0);
                approach(&mut self.speed, 0.0, dt, (0.085 / rec.sqrt()).max(0.04));
                approach(&mut self.portal, (self.peak * 0.96).min(1.0), dt, 0.16);
                self.impulse *= (-dt * 1.6 * rec).exp();
                self.brake = smooth(u) * self.peak;
                if self.stage_t >= self.stage_dur {
                    self.stage = AbyssStage::Impact;
                    self.stage_t = 0.0;
                    self.stage_dur = (0.44 + 0.24 * self.peak) / rec.sqrt();
                    self.impact_power = (0.28 + 0.72 * self.peak).clamp(0.0, 1.0);
                    self.impact_u = 0.001;
                    self.brake = 0.0;
                    self.speed *= 0.25;
                    let a = ((self.depth * 1.61803398875).fract() * std::f64::consts::TAU) as f32;
                    self.jolt_dir = [0.42 * a.cos(), 0.78 + 0.22 * a.sin()];
                }
            }
            AbyssStage::Impact => {
                self.stage_t += dt;
                let u = (self.stage_t / self.stage_dur.max(0.10)).clamp(0.0, 1.0);
                self.impact_u = u.max(0.001);
                approach(&mut self.speed, 0.0, dt, 0.10 / rec.sqrt());
                self.impulse *= (-dt * 2.2 * rec).exp();
                let fold_s = smooth((u - 0.35) / 0.65);
                approach(&mut self.portal, self.peak * (1.0 - 0.38 * fold_s), dt, 0.14);
                if self.stage_t >= self.stage_dur {
                    self.stage = AbyssStage::Recovering;
                    self.impact_u = 0.0;
                    self.impact_power = 0.0;
                }
            }
            AbyssStage::Recovering => {
                self.brake = 0.0;
                self.impact_u = 0.0;
                self.impact_power = 0.0;
                approach(&mut self.impulse, 0.0, dt, 0.24 / rec);
                approach(&mut self.speed, 0.0, dt, 0.18 / rec);
                let fold_tau = (0.32 + 0.24 * self.portal) / rec;
                approach(&mut self.portal, 0.0, dt, fold_tau);
                self.peak *= (-dt * 1.4 * rec).exp();
                if self.portal < 0.002 && self.speed < 0.002 {
                    self.stage = AbyssStage::Calm;
                    self.portal = 0.0;
                    self.speed = 0.0;
                    self.impulse = 0.0;
                    self.peak = 0.0;
                    self.brake = 0.0;
                    self.impact_u = 0.0;
                    self.impact_power = 0.0;
                }
            }
        }

        let vel_z = match self.stage {
            AbyssStage::Falling | AbyssStage::Braking => {
                0.55 * self.portal + 9.8 * self.speed.powf(1.25)
            }
            AbyssStage::Impact => 1.4 * self.speed,
            AbyssStage::Recovering => 0.45 * self.portal * self.portal,
            AbyssStage::Calm => 0.0,
        };
        self.depth = (self.depth + dt as f64 * vel_z as f64) % 1024.0;
    }

    pub(super) fn clock_fx(&self) -> f32 {
        if self.impact_u > 0.0 {
            self.impact_u
        } else if self.brake > 0.0 {
            -self.brake
        } else {
            0.0
        }
    }

    pub(super) fn camera_offset(
        &self,
        click_shake: f32,
        awake: f32,
        angle: impl Fn(f64) -> f32,
    ) -> [f32; 2] {
        let shake_k = click_shake.clamp(0.0, 1.0) * awake.clamp(0.0, 1.0);
        if self.stage == AbyssStage::Calm || shake_k <= 0.0 {
            return [0.0, 0.0];
        }
        let fall_vib = (self.speed * self.speed * 0.65 + self.brake * 0.55) * self.portal;
        let mut dx = 0.0055 * fall_vib * shake_k * (0.62 * angle(67.).sin() + 0.38 * angle(113.).cos());
        let mut dy = 0.0055 * fall_vib * shake_k * (0.58 * angle(83.).cos() + 0.42 * angle(127.).sin());
        if self.impact_u > 0.0 {
            let u = self.impact_u.clamp(0.0, 1.0);
            let jolt = self.impact_power
                * shake_k
                * (smooth(u / 0.06) * (-u * 7.5).exp() - 0.28 * (-u * 5.2).exp() * (u * 14.0).sin())
                * 0.022;
            let ring = self.impact_power
                * shake_k
                * (-u * 4.2).exp()
                * (1.0 - smooth((u - 0.80) / 0.20))
                * 0.011;
            dx += self.jolt_dir[0] * jolt + ring * (0.60 * angle(97.).sin() + 0.40 * angle(149.).cos());
            dy += self.jolt_dir[1] * jolt + ring * (0.55 * angle(119.).sin() + 0.45 * angle(173.).cos());
        }
        [dx, dy]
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
    pub(super) gravity: Spring,
    void_charge: f32,
    pub(super) abyss: AbyssFall,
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
        contraction: f32,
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
        if k == ShapedDesign::Abyss {
            self.abyss.step(raw_stress, dt, awake, recovery, contraction);
            self.env = self.abyss.portal;
            self.lag = self.abyss.speed;
            self.phase = self.abyss.depth;
            return;
        }
        let (gain, gamma, tau_up, hold_s, tau_down, lag_up, lag_down, phase_env, phase_lag) =
            k.params();
        let rec = recovery.clamp(0.25, 3.0);
        let raw = raw_stress.clamp(0., 1.);
        let driven = if k == ShapedDesign::Void {
            // Subtract the natural decay of input::Response. A press contributes
            // about .23 across its attack frames, even on top of a fading train.
            let added = raw - self.last_raw * (-dt * rec / 0.64).exp();
            if added > 0.001 + dt * 0.08 || raw >= 0.999 {
                // At the input ceiling individual edges merge into a plateau.
                let sustain = if raw >= 0.999 { 0.56 * dt } else { 0. };
                self.void_charge = (self.void_charge + gain * added.max(0.) + sustain).min(1.);
                self.hold = hold_s;
            }
            if self.hold > hold_s - 0.23 {
                self.gravity.step(self.void_charge * awake, 19., 0.90, dt);
            } else {
                self.gravity.step(0., 7.6 * rec.sqrt(), 0.82, dt);
                if self.gravity.p <= 0. {
                    self.gravity = Spring::default();
                }
                // A new press builds on the remaining pull without resetting velocity.
                self.void_charge = self.gravity.p;
            }
            self.void_charge * awake
        } else {
            (raw * gain).powf(gamma).clamp(0., 1.) * awake
        };
        let pulse = raw > self.last_raw + 0.012 || (driven > 0.22 && raw > self.last_raw + 0.004);
        if pulse && k != ShapedDesign::Void {
            self.hold = self.hold.max(hold_s);
            if k == ShapedDesign::Rubric {
                // Smoothly accelerate high-speed spin on every click without resetting angle
                self.spin_drive = (self.spin_drive + 3.6).min(8.5);
            }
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
            let tide = if k == ShapedDesign::Void {
                2.4 * self.gravity.p as f64
            } else {
                0.
            };
            self.phase = (self.phase
                + dt as f64 * (phase_env * self.env as f64 + phase_lag * self.lag as f64 + tide))
                % wrap;
        }
    }
}

#[cfg(test)]
#[path = "reaction_tests.rs"]
mod tests;
