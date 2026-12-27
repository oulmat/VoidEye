//! Coordinates cursor motion, per-look reactions and uniform generation.
use crate::contracts::{Config, FrameUniforms, MonitorInfo, Preset};
use crate::input::Sample;

#[path = "animation/frame.rs"]
mod frame;
#[path = "animation/original.rs"]
mod original;
#[path = "animation/particles.rs"]
mod particles;
#[path = "animation/preview.rs"]
mod preview;
#[path = "animation/reaction.rs"]
mod reaction;
#[cfg(test)]
#[path = "animation/tests.rs"]
mod tests;

use self::original::{IdleAnger, OriginalBlink};
use self::particles::ParticleSystem;
pub use self::preview::{card_frame, card_frame_for, look_for, pose_frame, settings_frame_for};
use self::reaction::{ReactionState, ShapedDesign};
pub use crate::renderer::{ParticleUniforms, MAX_PARTICLES};

#[derive(Clone, Copy, Default)]
struct Spring {
    p: f32,
    v: f32,
}
impl Spring {
    // Closed form for a stationary target. Inertia varies damping, not the clock.
    fn step(&mut self, t: f32, omega: f32, damping: f32, dt: f32) {
        let x = self.p - t;
        let a = damping * omega;
        let b = omega * (1. - damping * damping).max(0.).sqrt();
        let (sn, cs) = (b * dt).sin_cos();
        let scale = if b < 0.0001 { dt } else { sn / b };
        let decay = (-a * dt).exp();
        self.p = t + decay * (x * cs + (self.v + a * x) * scale);
        self.v = decay * (self.v * cs - (a * self.v + omega * omega * x) * scale);
    }
}
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        ((x >> 40) as u32) as f32 / 16_777_216.
    }
}
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn approach(v: &mut f32, t: f32, dt: f32, tau: f32) {
    *v += (t - *v) * (1. - (-dt / tau).exp());
}
pub fn seed(id: &str) -> u64 {
    id.bytes().fold(0xcbf29ce484222325u64, |h, c| {
        (h ^ (c as u64)).wrapping_mul(0x100000001b3)
    })
}

pub struct Animation {
    gaze: [Spring; 2],
    rng: Rng,
    elapsed: f64,
    phase: f32,
    sleep: f32,
    pupil: f32,
    blink_at: f64,
    blink_until: f64,
    double_pending: bool,
    original_blink: OriginalBlink,
    idle_anger: IdleAnger,
    idle_anger_allowed: bool,
    glitch_at: f64,
    glitch_until: f64,
    slit: f32,
    idle_blend: f32,
    idle_phase: f64,
    idle_visual: f32,
    palette_index: u32,
    palette_changed_for_blink: bool,
    reaction: ReactionState,
    particles: Box<ParticleSystem>,
}
impl Animation {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng(seed.max(1));
        let phase = r.f() * 6.2831855;
        let blink_at = 2. + r.f() as f64 * 5.;
        let glitch_at = 6. + r.f() as f64 * 17.;
        Self {
            gaze: [Spring::default(); 2],
            rng: r,
            elapsed: 0.,
            phase,
            sleep: 0.,
            pupil: 0.32,
            blink_at,
            blink_until: -1.,
            double_pending: false,
            original_blink: OriginalBlink::new(seed),
            idle_anger: IdleAnger::new(seed),
            idle_anger_allowed: true,
            glitch_at,
            glitch_until: -1.,
            slit: 0.,
            idle_blend: 0.,
            idle_phase: 0.,
            idle_visual: 0.,
            palette_index: 0,
            palette_changed_for_blink: false,
            reaction: ReactionState::default(),
            particles: Box::default(),
        }
    }
    /// Clears all transient reaction/click/particle/spin state when switching designs,
    /// while preserving smooth cursor gaze tracking, elapsed clock, sleep and pupil baseline.
    pub fn reset_transient_effects(&mut self) {
        self.reaction.reset(None);
        self.particles.clear();
        self.slit = 0.;
        self.glitch_until = -1.;
        self.idle_anger.suppress();
        self.palette_index = 0;
        self.palette_changed_for_blink = false;
    }
    pub fn particles_uniform(&self) -> &ParticleUniforms {
        &self.particles.uniforms
    }
    pub fn idle_visual(&self) -> f32 {
        self.idle_visual
    }
    #[allow(dead_code)]
    pub fn palette_index(&self) -> u32 {
        self.palette_index
    }
    pub fn material3_aux(&self, c: &Config) -> f32 {
        match ShapedDesign::from_config(c) {
            Some(
                ShapedDesign::Void
                | ShapedDesign::Abyss
                | ShapedDesign::Lacuna
                | ShapedDesign::Rubric,
            ) => self.reaction.phase as f32,
            Some(ShapedDesign::Terminal | ShapedDesign::Corrupted) => self.reaction.lag,
            None => self.palette_index as f32,
        }
    }
    /// Called only when presentation is actually blocked. No catch-up storm
    /// can survive a hidden, sleeping, locked or gaming-paused output.
    pub fn suspend_idle_anger(&mut self) {
        self.idle_anger.suppress();
    }
    pub fn set_idle_anger_allowed(&mut self, allowed: bool) {
        self.idle_anger_allowed = allowed;
        if !allowed {
            self.suspend_idle_anger();
        }
    }
}
