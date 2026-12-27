use crate::contracts::{Config, FrameUniforms, LookUniforms, MonitorInfo, Preset, PreviewPose};
use crate::input::{self, Sample};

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
/// Original's textured lid has three distinct phases. Timing is based on the
/// 30 FPS reference: roughly 60–90 ms shut, 35–70 ms covered, 100–140 ms open.
/// A separate RNG preserves the existing blink/glitch sequence on other looks.
struct OriginalBlink {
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
    fn new(seed: u64) -> Self {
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

    fn sample(&mut self, now: f64, frequency: f32) -> (f32, f32) {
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
struct IdleAnger {
    rng: Rng,
    quiet: f64,
    due: f64,
    episode: Option<AngerEpisode>,
    value: f32,
    cancel_from: f32,
    cancel_age: f32,
}
impl IdleAnger {
    fn new(seed: u64) -> Self {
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
    fn suppress(&mut self) {
        self.restart();
        self.value = 0.;
        self.cancel_from = 0.;
        self.cancel_age = 0.;
    }
    fn step(&mut self, dt: f32, enabled: bool, quiet: bool) -> f32 {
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
pub use crate::renderer::{ParticleUniforms, MAX_PARTICLES};
use crate::renderer::CORRUPTED_PARTICLES;

#[derive(Clone, Copy, Default)]
struct ParticleSlot {
    active: bool,
    pos: [f32; 2],
    origin: [f32; 2],
    vel: [f32; 2],
    half_sz: [f32; 2],
    region_seed: f32,
    age: f32,
    life: f32,
    birth: [[f32; 4]; 2],
    launch: [f32; 2],
}

// A cell covers at most 2 x 2 tiles. Tile parity uniquely selects the next
// pointer, even for cells straddling a boundary. No per-frame allocations.
fn index_cell(u: &mut ParticleUniforms, index: usize, p: [f32; 2], pitch: f32, shift: u32) {
    let tile = |x: f32, n: usize| ((x * 8. + n as f32 * 0.5) as usize).min(n - 1);
    let mask = 0xffff << shift;
    for y in tile(p[1] - pitch, 32)..=tile(p[1] + pitch, 32) {
        for x in tile(p[0] - pitch, 64)..=tile(p[0] + pitch, 64) {
            let head = &mut u.heads[y * 64 + x];
            let next = &mut u.links[index][(x & 1) + 2 * (y & 1)];
            *next = (*next & !mask) | (*head & mask);
            *head = (*head & !mask) | (((index + 1) as u32) << shift);
        }
    }
}

struct ParticleSystem {
    slots: [ParticleSlot; MAX_PARTICLES],
    head: usize,
    accum: f32,
    uniforms: ParticleUniforms,
}
impl Default for ParticleSystem {
    fn default() -> Self {
        Self {
            slots: [ParticleSlot::default(); MAX_PARTICLES],
            head: 0,
            accum: 0.,
            uniforms: ParticleUniforms::default(),
        }
    }
}
impl ParticleSystem {
    fn clear(&mut self) {
        self.slots.fill(ParticleSlot::default());
        self.head = 0;
        self.accum = 0.;
        self.uniforms.meta = [0.; 4];
    }
    fn spawn(&mut self, slot: ParticleSlot, limit: usize) {
        self.slots[self.head] = slot;
        self.head = (self.head + 1) % limit;
    }
    #[allow(clippy::too_many_arguments)]
    fn step(
        &mut self,
        kind: Option<ShapedDesign>,
        c: &Config,
        frame: &FrameUniforms,
        lag: f32,
        glitch_burst: f32,
        living: f32,
        awake: f32,
        dt: f32,
        rng: &mut Rng,
    ) {
        let active_kind = match kind {
            Some(ShapedDesign::Terminal) if c.enable_glitch && awake > 0.05 => Some(2.0f32),
            Some(ShapedDesign::Corrupted) if c.enable_glitch && awake > 0.05 => Some(4.0f32),
            _ => None,
        };
        if active_kind.is_none() {
            if self.uniforms.meta[0] > 0.5 || self.accum > 0.0 {
                self.clear();
            }
            return;
        }
        let preset_tag = active_kind.unwrap();
        let terminal = preset_tag == 2.;
        let limit = if terminal { MAX_PARTICLES } else { CORRUPTED_PARTICLES };
        if self.uniforms.meta[2] != preset_tag {
            self.clear();
            self.uniforms.meta[2] = preset_tag;
        }
        if terminal && self.uniforms.meta[0] == 0. && frame.shape[3] <= 0.02 && lag <= 0.04 {
            return;
        }
        let gaze = [frame.motion[0], frame.motion[1]];
        let stress = frame.shape[3];
        let deform = frame.shape[1];
        let pitch = (0.020 - 0.009 * c.density.clamp(0., 1.)).max(0.0088);
        let cell_w = pitch;
        let cell_h = pitch * 1.50;

        // Advance existing detached fragments strictly along their own trajectory
        // (independent of subsequent gaze movement!).
        let mut alive = 0;
        for s in &mut self.slots[..limit] {
            if !s.active {
                continue;
            }
            s.age += dt;
            if s.age >= s.life {
                s.active = false;
                continue;
            }
            alive += 1;
            if terminal {
                // Closed-form linear drag with a small, seeded tangential drift.
                let distance = (1. - (-0.62 * s.age).exp()) / 0.62;
                let curl = (s.region_seed - 0.475) * 0.44 * distance * distance;
                s.pos = [
                    s.origin[0] + s.vel[0] * distance - s.vel[1] * curl,
                    s.origin[1] + s.vel[1] * distance + s.vel[0] * curl,
                ];
                continue;
            }
            // Smooth ease-in lift-off from eye cell before drifting outward
            let lift = smooth((s.age / 0.16).clamp(0., 1.));
            s.pos[0] += s.vel[0] * lift * dt;
            s.pos[1] += s.vel[1] * lift * dt;
        }

        // Emit new particles from actual visible eye geometry (cell-exact for Terminal, tile-exact for Corrupted)
        let rate = if terminal {
            if (stress > 0.02 || lag > 0.04) && frame.eye[3] > 0.25 {
                let room = smooth((limit - alive) as f32 / 96.);
                16.0 * room * (44.0 * stress + 64.0 * stress * stress + 22.0 * lag)
                    * c.glitch.clamp(0.65, 1.5)
            } else {
                0.0
            }
        } else {
            let calm_ok = deform > 0.001 || living > 0.001;
            let base = if calm_ok { 5.0 * c.glitch } else { 0.0 };
            base + (18.0 + 44.0 * stress.max(glitch_burst)) * (stress.max(glitch_burst * 0.85))
        };
        if alive == 0 && rate == 0. && self.uniforms.meta[0] == 0. {
            return;
        }
        let budget = if terminal { (limit - alive).min(64) as f32 } else { 8. };
        self.accum = (self.accum + rate * dt).min(budget);
        while self.accum >= 1.0 {
            self.accum -= 1.0;
            let r_pick = rng.f();
            if terminal {
                // The emission budget never exceeds the free slot count.
                while self.slots[self.head].active {
                    self.head = (self.head + 1) % limit;
                }
                // Bias towards lit ring cells. Dark holes stay dark in the shader.
                let (ox, oy) = if r_pick < 0.62 {
                    // Iris ring around current gaze
                    let ang = rng.f() * std::f32::consts::TAU;
                    let rad = 0.24 + rng.f() * 0.16;
                    (gaze[0] * 0.44 + ang.cos() * rad, gaze[1] * 0.145 + ang.sin() * rad * 0.96)
                } else if r_pick < 0.84 {
                    // Upper / lower eyelid arch
                    let x = (rng.f() * 2.0 - 1.0) * 0.92;
                    let arch = 0.380 * (1.0 - x * x).max(0.0).powf(0.62);
                    let sgn = if rng.f() < 0.5 { -1.0 } else { 1.0 };
                    (x, sgn * (arch + (rng.f() - 0.3) * 0.06))
                } else {
                    // Visible open sclera
                    let x = (rng.f() * 2.0 - 1.0) * 0.80;
                    let arch = 0.320 * (1.0 - x * x).max(0.0).powf(0.65);
                    let y = (rng.f() * 2.0 - 1.0) * arch;
                    (x, y)
                };
                // Snap strictly to typeInk cell center so detached character matches source 1:1
                let cx = (ox / cell_w).floor() * cell_w + 0.5 * cell_w;
                let cy = (oy / cell_h).floor() * cell_h + 0.5 * cell_h;
                let base_ang = (cy * 1.38).atan2(cx * 0.78 + 1e-5);
                let ang = base_ang + (rng.f() - 0.5) * 0.86;
                let spd = 2.65 * (0.22 + rng.f() * 0.24);
                let life = 1.85 + rng.f() * 0.95;
                self.spawn(ParticleSlot {
                    active: true,
                    pos: [cx, cy],
                    origin: [cx, cy],
                    vel: [ang.cos() * spd, ang.sin() * spd],
                    half_sz: [0.5 * cell_w, 0.5 * cell_h],
                    region_seed: rng.f() * 0.95,
                    age: 0.0,
                    life,
                    launch: [lag, frame.effects[2]],
                    birth: [
                        [gaze[0], gaze[1], frame.motion[2], frame.clock[0]],
                        [frame.shape[0], deform, stress, frame.eye[3]],
                    ],
                }, limit);
            } else {
                // Corrupted: pick actual visible fragment on iris, sclera tiles, or tilted socket rim
                let (ox, oy, region) = if r_pick < 0.46 {
                    let ang = rng.f() * std::f32::consts::TAU;
                    let rad = 0.21 + rng.f() * 0.22;
                    (gaze[0] * 0.41 + ang.cos() * rad, gaze[1] * 0.148 + ang.sin() * rad * 0.96, 2.0f32)
                } else if r_pick < 0.74 {
                    let x = (rng.f() * 2.0 - 1.0) * 0.80;
                    let arch = 0.310 * (1.0 - x * x).max(0.0).powf(0.64);
                    let y = (rng.f() * 2.0 - 1.0) * arch - 0.058 * x;
                    (x, y, 1.0f32)
                } else {
                    let x = (rng.f() * 2.0 - 1.0) * 0.92;
                    let arch = 0.370 * (1.0 - x * x).max(0.0).powf(0.64);
                    let sgn = if rng.f() < 0.5 { -1.0 } else { 1.0 };
                    (x, sgn * arch - 0.058 * x, 0.0f32)
                };
                // Pixel-authentic fragment shapes (no arbitrary giant rectangles!)
                let shape_roll = rng.f();
                let (hw, hh) = if shape_roll < 0.45 {
                    (0.022 + rng.f() * 0.014, 0.018 + rng.f() * 0.012) // memory tile
                } else if shape_roll < 0.75 {
                    (0.012 + rng.f() * 0.008, 0.011 + rng.f() * 0.007) // micro-cell
                } else {
                    (0.036 + rng.f() * 0.028, 0.007 + rng.f() * 0.005) // thin tear strip
                };
                let base_ang = (oy * 1.30).atan2(ox * 0.80 + 1e-5);
                let ang = base_ang + (rng.f() - 0.5) * 0.36;
                let spd = 0.26 + rng.f() * 0.40 * (0.55 + 0.45 * stress);
                let life = 1.2 + rng.f() * 1.4;
                self.spawn(ParticleSlot {
                    active: true,
                    pos: [ox, oy],
                    origin: [ox, oy],
                    vel: [ang.cos() * spd, ang.sin() * spd],
                    half_sz: [hw, hh],
                    region_seed: region + rng.f() * 0.95,
                    age: 0.0,
                    life,
                    birth: [[0.; 4]; 2],
                    launch: [0.; 2],
                }, limit);
            }
        }

        // Pack active slots into GPU constant buffer with tight bounding box
        let mut count = 0usize;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (1e9f32, 1e9f32, -1e9f32, -1e9f32);
        if terminal {
            self.uniforms.heads.fill(0);
        }
        for s in &self.slots[..limit] {
            if !s.active {
                continue;
            }
            if terminal {
                let age = s.age / s.life;
                let pitch = s.half_sz[0] * 2.;
                let u = &mut self.uniforms;
                u.slots[count * 2] = [s.pos[0], s.pos[1], s.origin[0], s.origin[1]];
                u.slots[count * 2 + 1] = [pitch, s.launch[0], s.launch[1], age];
                u.birth[count * 2] = s.birth[0];
                u.birth[count * 2 + 1] = s.birth[1];
                // Match the detached glyph scale in terminalEjectFX.
                let extent = pitch * 1.25;
                index_cell(u, count, s.pos, extent, 0);
                if age < 0.19 {
                    index_cell(u, count, s.origin, pitch, 16);
                }
                min_x = min_x.min(s.pos[0] - extent);
                min_y = min_y.min(s.pos[1] - extent);
                max_x = max_x.max(s.pos[0] + extent);
                max_y = max_y.max(s.pos[1] + extent);
                count += 1;
                continue;
            }
            let dist = (s.pos[0] * s.pos[0] + (s.pos[1] * 1.25) * (s.pos[1] * 1.25)).sqrt();
            let shrink = 1.0 - 0.40 * ((dist - 0.45) / 1.8).clamp(0.0, 1.0);
            let hw = s.half_sz[0] * shrink;
            let hh = s.half_sz[1] * shrink;
            self.uniforms.slots[count * 2] = [s.pos[0], s.pos[1], s.origin[0], s.origin[1]];
            self.uniforms.slots[count * 2 + 1] = [hw, hh, s.region_seed, (s.age / s.life).clamp(0., 1.)];
            let pad = 0.02;
            min_x = min_x.min(s.pos[0] - hw - pad).min(s.origin[0] - s.half_sz[0] - pad);
            min_y = min_y.min(s.pos[1] - hh - pad).min(s.origin[1] - s.half_sz[1] - pad);
            max_x = max_x.max(s.pos[0] + hw + pad).max(s.origin[0] + s.half_sz[0] + pad);
            max_y = max_y.max(s.pos[1] + hh + pad).max(s.origin[1] + s.half_sz[1] + pad);
            count += 1;
        }
        self.uniforms.meta = [count as f32, stress.max(lag), preset_tag, pitch];
        self.uniforms.bounds = if count > 0 {
            [min_x, min_y, max_x, max_y]
        } else {
            [0.; 4]
        };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShapedDesign {
    Terminal,
    Void,
    Corrupted,
    Abyss,
    Lacuna,
    Rubric,
}
impl ShapedDesign {
    fn from_config(c: &Config) -> Option<Self> {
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
struct ReactionState {
    kind: Option<ShapedDesign>,
    env: f32,
    lag: f32,
    hold: f32,
    phase: f64,
    ang_vel: f32,
    spin_drive: f32,
    last_raw: f32,
    lens_remaining: f32,
}
impl ReactionState {
    fn reset(&mut self, kind: Option<ShapedDesign>) {
        *self = Self {
            kind,
            ..Self::default()
        };
    }
    fn step(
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
    pub fn frame(
        &mut self,
        m: &MonitorInfo,
        c: &Config,
        input: Sample,
        dt: f32,
        quality: f32,
    ) -> FrameUniforms {
        // A resumed device never simulates time for the missed minutes/hours.
        let dt = if dt.is_finite() { dt.clamp(0., 1.) } else { 0. };
        self.elapsed += dt as f64;
        let t = self.elapsed;
        let phase = self.phase;
        // Limit float shader phase to maintain precision after multi-day runs.
        let clock = (t % 8192.) as f32;
        let angle = |rate: f64| ((t * rate + phase as f64) % std::f64::consts::TAU) as f32;
        let idle = input.idle.as_secs_f32();
        let sleepy = if c.sleep_enabled {
            smooth((idle - c.sleep_delay_s) / 22.)
        } else {
            0.
        };
        let sleep_tau = if sleepy > self.sleep { 3.4 } else { 0.21 };
        approach(&mut self.sleep, sleepy, dt, sleep_tau);
        let awake = 1. - self.sleep;
        // Living idle is a different envelope from deep sleep. Only the latter
        // closes the eye. A cursor movement or click dissolves this layer gently
        // without injecting acceleration into the spring.
        let idle_target = if c.idle_life {
            smooth((idle - 1.2) / 3.2)
        } else {
            0.
        };
        let tau = if idle_target > self.idle_blend {
            0.9
        } else {
            0.26
        };
        approach(&mut self.idle_blend, idle_target, dt, tau);
        self.idle_visual = if c.idle_life {
            self.idle_blend * c.idle_intensity * awake
        } else {
            0.
        };
        self.idle_phase += (dt * c.idle_rate * awake) as f64;
        let idle_angle =
            |rate: f64| ((self.idle_phase * rate + phase as f64) % std::f64::consts::TAU) as f32;
        let living = self.idle_visual;
        let speed = if c.cursor_reaction {
            input.speed.clamp(0., 1.)
        } else {
            0.
        };
        let mut target = if c.cursor_reaction {
            input::target(input, m, c.position)
        } else {
            [0.; 2]
        };
        let micro = match c.preset {
            Preset::Terminal => 0.62,
            Preset::Abyss => 1.5,
            Preset::Void => 0.5,
            _ => 1.,
        };
        if c.enable_micro {
            target[0] += 0.019 * micro * angle(1.43).sin() + 0.008 * angle(0.53).cos();
            target[1] += 0.012 * micro * angle(1.12).cos();
        }
        // Incommensurate slow phases give the idle eye gentle exploratory scans,
        // not an obviously repeating pendulum. Movement stays near the tracked
        // target and does not fight the user's real pointer.
        target[0] += living * (0.055 * idle_angle(0.53).sin() + 0.020 * idle_angle(0.91).cos());
        target[1] += living * (0.033 * idle_angle(0.67).cos() + 0.013 * idle_angle(0.37).sin());
        let length = target[0].hypot(target[1]).max(1.);
        let omega = 27. * c.tracking_speed;
        let damping = 1. - 0.32 * c.inertia;
        let shaped = ShapedDesign::from_config(c);
        let is_void = shaped == Some(ShapedDesign::Void);
        let click_stress = if c.react_clicks {
            input.stress.clamp(0., 1.) * awake
        } else {
            0.
        };
        let anger_enabled = self.idle_anger_allowed
            && c.spontaneous_anger_enabled()
            && input.known
            && self.sleep < 0.10
            && (!c.sleep_enabled || idle < c.sleep_delay_s);
        let quiet = idle >= 1.0 && input.speed <= 0.025 && input.stress <= 0.015;
        let spontaneous = self.idle_anger.step(dt, anger_enabled, quiet);
        // The same bounded stress channel drives the existing eye/ripple
        // shaders, but clicking is still an independent user response.
        let raw_stress = click_stress.max(spontaneous);
        if c.react_clicks {
            self.reaction
                .step(shaped, click_stress, dt, awake, c.click_recovery);
        } else {
            self.reaction.reset(shaped);
        }
        let stress = if shaped.is_some() && c.react_clicks {
            self.reaction.env
        } else {
            if shaped.is_none() && self.reaction.kind.is_some() {
                self.reaction.reset(None);
            }
            raw_stress
        };
        for i in 0..2 {
            self.gaze[i].step(target[i] / length * awake, omega, damping, dt);
        }
        let mut gaze = [self.gaze[0].p, self.gaze[1].p];
        // Zero-mean tremor never feeds velocity back into the tracking spring.
        let tremor_scale = if is_void { 0.22 } else { 1.0 };
        let shake = (click_stress * click_stress * c.click_shake)
            .max(spontaneous * spontaneous * 0.72)
            * tremor_scale;
        gaze[0] += shake * (0.024 * angle(82.).sin() + 0.014 * angle(131.).cos());
        gaze[1] += shake * 0.036 * angle(107.).sin();
        let len = gaze[0].hypot(gaze[1]).max(1.);
        gaze[0] /= len;
        gaze[1] /= len;
        let breath = if c.enable_micro {
            0.018 * angle(0.89).sin() + 0.009 * angle(2.07).cos()
        } else {
            0.
        };
        // Two independent phases and a sparse smooth contraction crest.
        // The scalar pupil changes more than the aperture; surface engraving
        // uses its own shader clock instead of uniformly scaling the eye.
        let quiet_breath = living
            * (0.042 * idle_angle(0.83).sin() + 0.017 * idle_angle(1.37).cos()
                - 0.029 * smooth((idle_angle(0.23).sin() - 0.62) / 0.38));
        let desired =
            (c.pupil_size + 0.12 * self.sleep - 0.09 * speed + breath * awake + quiet_breath)
                .clamp(0.05, 0.95);
        approach(&mut self.pupil, desired, dt, 0.32);
        if t >= self.blink_at {
            self.palette_changed_for_blink = false;
            self.blink_until = t + 0.24;
            if !self.double_pending && self.rng.f() < 0.095 {
                self.blink_at = t + 0.40 + self.rng.f() as f64 * 0.08;
                self.double_pending = true
            } else {
                self.blink_at =
                    t + (3.8 + 6.9 * self.rng.f() as f64) / c.blink_frequency.max(0.15) as f64;
                self.double_pending = false
            }
        }
        let legacy_blink = if c.enable_blink && t < self.blink_until {
            let u = (1. - (self.blink_until - t) as f32 / 0.24).clamp(0., 1.);
            if u < 0.36 {
                1. - smooth(u / 0.36)
            } else {
                smooth((u - 0.36) / 0.64)
            }
        } else {
            1.
        };
        let mut blink_fx = 0.;
        let blink = if is_void {
            // Void is a cosmic black hole, not a biological eye: no blinking while awake.
            1.
        } else if c.eye_pack.is_none() && c.preset == Preset::Original {
            let (openness, envelope) = self.original_blink.sample(t, c.blink_frequency);
            if c.enable_blink {
                if c.enable_glitch {
                    // Deep sleep isn't a repeated blink. Fade the opening
                    // tear away during drowsiness, even if an event is due.
                    blink_fx = envelope * awake * (1. - smooth((self.sleep - 0.15) / 0.55));
                }
                openness
            } else {
                1.
            }
        } else {
            legacy_blink
        };
        // Only switch Noctiluca's alternate palette under the eyelid. A
        // low-FPS frame can miss a fully closed pose; skip instead of flashing.
        let noctiluca = c
            .eye_pack
            .as_deref()
            .is_some_and(|id| id.eq_ignore_ascii_case("noctiluca"));
        if !c.idle_life || c.idle_intensity == 0. || !noctiluca {
            self.palette_index = 0;
        } else if blink < 0.16 && living > 0.15 && !self.palette_changed_for_blink {
            self.palette_index = (self.palette_index + 1) % 3;
            self.palette_changed_for_blink = true;
        }
        if t >= self.glitch_at {
            let corrupted = c.eye_pack.is_none() && c.preset == Preset::Corrupted;
            let dur = if corrupted {
                0.24 + 0.26 * self.rng.f() as f64
            } else {
                0.09 + 0.08 * self.rng.f() as f64
            };
            self.glitch_until = t + dur;
            let delay = if corrupted { 2.2 } else { 16. };
            self.glitch_at = t + delay * (1. + self.rng.f() as f64);
        }
        let glitch = if c.enable_glitch {
            let denom = if c.eye_pack.is_none() && c.preset == Preset::Corrupted {
                0.38
            } else {
                0.16
            };
            ((self.glitch_until - t) as f32 / denom).clamp(0., 1.) * awake
        } else {
            0.
        };
        let tearing = if c.enable_glitch {
            let t_src = if shaped == Some(ShapedDesign::Corrupted)
                || shaped == Some(ShapedDesign::Terminal)
            {
                stress
            } else {
                click_stress
            };
            (t_src * t_src * c.click_glitch).max(spontaneous * spontaneous * 0.86)
        } else {
            0.
        };
        let contraction = (click_stress * c.click_contraction).max(spontaneous);
        let deform = if c.enable_deformation {
            ((0.5 + 0.25 * angle(0.71).sin() + 0.25 * angle(1.19).cos()) * awake
                + living * (0.12 * idle_angle(0.38).sin() + 0.08 * idle_angle(0.96).cos()))
            .clamp(0., 1.)
        } else {
            0.
        };
        let slit = if c.enable_deformation {
            match c.preset {
                Preset::Original => smooth((angle(0.26).sin() - 0.72) / 0.24) * 0.92,
                Preset::Crimson => 0.72 + 0.25 * deform,
                Preset::Terminal => 0.16,
                Preset::Void => 0.1 * deform,
                Preset::Corrupted => 0.25 + 0.5 * deform + 0.2 * glitch,
                Preset::Abyss => 0.35 + 0.5 * deform,
            }
        } else {
            0.
        };
        approach(&mut self.slit, slit, dt, 0.68);
        let shape_x = match shaped {
            Some(
                ShapedDesign::Void
                | ShapedDesign::Abyss
                | ShapedDesign::Lacuna
                | ShapedDesign::Rubric,
            ) => self.reaction.lag,
            _ => self.slit.max(smooth((contraction - 0.18) / 0.76)),
        };
        let (w, h) = (m.width.max(1) as f32, m.height.max(1) as f32);
        let frame = FrameUniforms {
            screen: [w, h, 1. / w, 1. / h],
            eye: [
                c.position[0],
                c.position[1],
                c.size,
                blink * (1. - 0.89 * self.sleep),
            ],
            motion: [
                gaze[0],
                gaze[1],
                (self.pupil * (1. - 0.66 * contraction)).max(0.05),
                speed,
            ],
            clock: [
                clock,
                // The built-in Void uses the transient FX channel for gravity.
                if is_void { self.reaction.lens_remaining } else { glitch.max(tearing).max(blink_fx) },
                self.sleep,
                quality.clamp(0.25, 1.),
            ],
            color: [c.color[0], c.color[1], c.color[2], c.glow],
            effects: [
                c.noise,
                c.density,
                if c.enable_glitch {
                    c.glitch.max(tearing)
                } else {
                    0.
                },
                c.preset as u32 as f32,
            ],
            shape: [
                shape_x,
                deform,
                if c.cursor_reaction { 1. } else { 0. },
                stress,
            ],
        };
        self.particles.step(
            shaped, c, &frame, self.reaction.lag, glitch, living, awake, dt, &mut self.rng,
        );
        frame
    }
}
pub fn look_for(c: &Config, abi: u32, animation: Option<&Animation>) -> LookUniforms {
    let mut look = LookUniforms::from_config(c);
    if abi < 2 {
        // Old packs are authored-only. Do not opt them into undocumented
        // material/depth data merely because a different eye was customized.
        look = LookUniforms::default();
        look.geometry = [0.; 4];
    } else if let Some(a) = animation {
        look.geometry[3] = a.idle_visual();
        look.material3[3] = a.material3_aux(c);
    } else {
        look.geometry[3] = 0.;
    }
    look
}

/// Shared by the settings renderer and isolated UI probe. This is a fixed
/// requested snapshot, not a render loop or desktop cursor read.
pub fn settings_frame_for(
    config: &Config,
    pose: PreviewPose,
    width: u32,
    height: u32,
    material_abi: u32,
) -> (FrameUniforms, LookUniforms) {
    let mut c = config.clone();
    crate::config::validate(&mut c);
    let (frame, animation) = pose_frame(&c, pose, width, height);
    (frame, look_for(&c, material_abi, Some(&animation)))
}

pub fn pose_frame(
    config: &Config,
    pose: PreviewPose,
    width: u32,
    height: u32,
) -> (FrameUniforms, Animation) {
    let mut c = config.clone();
    crate::config::validate(&mut c);
    let monitor = MonitorInfo {
        id: "settings-thumbnail".into(),
        left: 0,
        top: 0,
        width,
        height,
        refresh_hz: 60,
        dpi: 96,
        primary: true,
    };
    let (offset, idle, stress, seconds) = match pose {
        PreviewPose::Center => ([0., 0.], 0, 0., 1.),
        PreviewPose::Side => ([0.48, -0.22], 0, 0., 1.),
        PreviewPose::Idle => ([0., 0.], 12, 0., 6.),
        PreviewPose::Stress => ([0.17, -0.08], 0, 1., 1.),
    };
    let mouse = Sample {
        xy: [
            (width as f32 * (c.position[0] + offset[0])) as i32,
            (height as f32 * (c.position[1] + offset[1])) as i32,
        ],
        speed: 0.,
        idle: std::time::Duration::from_secs(idle),
        known: true,
        stress,
    };
    let mut anim = Animation::new(seed("settings-thumbnail"));
    // Ignore blinking in the requested preview so an idle thumbnail doesn't
    // accidentally show a shutter. The real runtime keeps the user toggle.
    c.enable_blink = false;
    if pose == PreviewPose::Idle {
        c.sleep_enabled = false;
    }
    let mut frame = anim.frame(&monitor, &c, mouse, 0., c.quality);
    for _ in 0..(seconds * 30.) as usize {
        frame = anim.frame(&monitor, &c, mouse, 1. / 30., c.quality);
    }
    (frame, anim)
}

pub fn card_frame(d: crate::contracts::Design) -> FrameUniforms {
    let mut c = Config::default();
    crate::config::design(&mut c, d);
    card_frame_for(&c)
}
pub fn card_frame_for(c: &Config) -> FrameUniforms {
    let mut c = c.clone();
    c.position = [0.5, 0.5];
    c.size = 1.42;
    c.enable_micro = false;
    let m = MonitorInfo {
        id: String::new(),
        left: 0,
        top: 0,
        width: 384,
        height: 192,
        refresh_hz: 60,
        dpi: 96,
        primary: true,
    };
    let mouse = Sample {
        xy: [192, 96],
        speed: 0.,
        known: true,
        stress: 0.,
        idle: std::time::Duration::ZERO,
    };
    Animation::new(seed("catalog")).frame(&m, &c, mouse, 1., 1.)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn m() -> MonitorInfo {
        MonitorInfo {
            id: "x".into(),
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            refresh_hz: 144,
            dpi: 96,
            primary: true,
        }
    }
    fn sample(idle: u64) -> Sample {
        Sample {
            xy: [2000, 1100],
            speed: 0.5,
            idle: Duration::from_secs(idle),
            known: true,
            stress: 0.,
        }
    }
    #[test]
    fn spring_frame_rate_invariance() {
        let mut a = Spring::default();
        let mut b = Spring::default();
        for _ in 0..15 {
            a.step(1., 9., 0.8, 1. / 30.)
        }
        for _ in 0..72 {
            b.step(1., 9., 0.8, 1. / 144.)
        }
        assert!((a.p - b.p).abs() < 0.00001);
    }
    #[test]
    fn original_blink_reference_timing_across_refresh_rates() {
        for seed in 1..=12 {
            for fps in [15, 30, 60, 144] {
                let mut b = OriginalBlink::new(seed);
                b.next = 1.019;
                b.double_pending = true; // one isolated blink
                let mut min_open: f32 = 1.;
                let mut max_fx: f32 = 0.;
                for i in 0..(2 * fps) {
                    let t = i as f64 / fps as f64;
                    let (open, fx) = b.sample(t, 1.);
                    assert!((0.0..=1.0).contains(&open));
                    assert!((0.0..=0.620001).contains(&fx));
                    min_open = min_open.min(open);
                    max_fx = max_fx.max(fx);
                }
                assert!(min_open < 0.04, "closed pose skipped at {fps} fps");
                assert!(max_fx > 0.3);
                assert!((0.060..=0.082).contains(&b.close));
                assert!((0.055..=0.070).contains(&b.hold));
                assert!((0.105..=0.138).contains(&b.reopen));
                // Analytic exact hold and reopening, same path regardless of fps.
                let t = b.start + (b.close + b.hold * 0.5) as f64;
                assert_eq!(b.sample(t, 1.).0, 0.);
                let t = b.start + (b.close + b.hold + b.reopen * 0.5) as f64;
                assert!((b.sample(t, 1.).0 - 0.5).abs() < 0.00001);
            }
        }
    }
    #[test]
    fn original_blink_has_nonperiodic_singles_and_reference_double_gap() {
        let mut doubles = 0;
        let mut singles = 0;
        for seed in 1..=12 {
            let mut b = OriginalBlink::new(seed);
            let mut prev = -1.;
            for i in 0..(90 * 60) {
                b.sample(i as f64 / 60., 1.);
                if b.start >= 0. && b.start != prev {
                    if prev >= 0. {
                        let gap = b.start - prev;
                        if gap < 1. {
                            assert!((0.294..=0.371).contains(&gap));
                            doubles += 1;
                        } else {
                            assert!((3.399..=8.201).contains(&gap));
                            singles += 1;
                        }
                    }
                    prev = b.start;
                }
            }
        }
        assert!(doubles > 4 && singles > 50);
    }
    #[test]
    fn original_blink_fx_toggles_click_max_and_pause() {
        let mut c = Config::default();
        c.sleep_enabled = false;
        let mut a = Animation::new(1);
        a.original_blink.next = 0.;
        a.glitch_at = f64::INFINITY;
        a.frame(&m(), &c, sample(0), 0., 1.);
        let t = a.original_blink.close + 0.85 * a.original_blink.hold;
        let f = a.frame(&m(), &c, sample(0), t, 1.);
        assert_eq!(f.eye[3], 0.);
        assert!((0.35..=0.62).contains(&f.clock[1]));
        // A frozen render/paused interval must not advance phases.
        for _ in 0..50 {
            let frozen = a.frame(&m(), &c, sample(0), 0., 1.);
            assert_eq!(frozen.eye[3], f.eye[3]);
            assert_eq!(frozen.clock[1], f.clock[1]);
        }
        let mut click = sample(0);
        click.stress = 1.;
        let combined = a.frame(&m(), &c, click, 0., 1.);
        assert_eq!(combined.clock[1], c.click_glitch);
        assert_eq!(combined.shape[3], 1.);
        c.enable_glitch = false;
        let no_fx = a.frame(&m(), &c, click, 0., 1.);
        assert_eq!(no_fx.eye[3], 0.);
        assert_eq!(no_fx.clock[1], 0.);
        c.enable_glitch = true;
        c.enable_blink = false;
        let no_blink = a.frame(&m(), &c, sample(0), 0., 1.);
        assert_eq!(no_blink.eye[3], 1.);
        assert_eq!(no_blink.clock[1], 0.);
    }
    #[test]
    fn original_blink_fx_never_leaks_into_other_looks_or_deep_sleep() {
        let mut looks = Vec::new();
        for d in crate::contracts::Design::ALL.into_iter().skip(1) {
            let mut c = Config::default();
            crate::config::design(&mut c, d);
            looks.push(c);
        }
        looks.push(Config {
            eye_pack: Some("local-legacy".into()),
            ..Default::default()
        });
        for c in looks {
            let mut a = Animation::new(1);
            a.blink_at = 0.;
            a.original_blink.next = 0.;
            a.glitch_at = f64::INFINITY;
            a.frame(&m(), &c, sample(0), 0., 1.);
            let actual = a.frame(&m(), &c, sample(0), 0.1, 1.);
            let expected = if c.eye_pack.is_none() && c.preset == Preset::Void {
                1.0
            } else {
                smooth(((0.1 / 0.24) - 0.36) / 0.64)
            };
            assert!((actual.eye[3] - expected).abs() < 0.00001);
            assert_eq!(actual.clock[1], 0.);
        }
        let mut a = Animation::new(1);
        a.sleep = 0.95;
        a.original_blink.next = 0.;
        a.glitch_at = f64::INFINITY;
        let c = Config::default();
        let s = sample(250);
        a.frame(&m(), &c, s, 0., 1.);
        let t = a.original_blink.close + a.original_blink.hold;
        let f = a.frame(&m(), &c, s, t, 1.);
        assert_eq!(f.clock[1], 0.);
        assert!(f.clock[2] > 0.9 && f.eye[3] < 0.01);
    }
    #[test]
    fn idle_anger_scheduler_is_rare_bounded_and_rate_independent() {
        let mut baseline: Option<Vec<(f64, f64, f32)>> = None;
        for fps in [15, 30, 60, 144] {
            let mut a = IdleAnger::new(19);
            let mut episodes: Vec<(f64, f64, f32)> = Vec::new();
            let mut last_end = 0.;
            for _ in 0..(220 * fps) {
                let stress = a.step(1. / fps as f32, true, true);
                assert!((0.0..=0.960001).contains(&stress));
                if let Some(ep) = a.episode {
                    if episodes
                        .last()
                        .is_none_or(|(start, _, _)| *start != ep.start)
                    {
                        assert!((25.0..=70.0).contains(&(ep.start - last_end)));
                        assert!((1.5..=3.0).contains(&ep.duration()));
                        assert!((0.82..=0.96).contains(&ep.peak));
                        last_end = ep.start + ep.duration();
                        episodes.push((ep.start, ep.duration(), ep.peak));
                    }
                }
            }
            assert!(episodes.len() >= 2 && episodes.len() <= 8);
            if let Some(ref expected) = baseline {
                assert_eq!(&episodes, expected);
            } else {
                baseline = Some(episodes);
            }
        }
    }

    fn anger_at_peak(c: &Config) -> (Animation, Sample, FrameUniforms) {
        let mut a = Animation::new(21);
        a.idle_anger.due = 0.1;
        a.glitch_at = f64::INFINITY;
        let mut s = sample(70);
        s.speed = 0.;
        let f = a.frame(&m(), c, s, 0.6, 1.);
        (a, s, f)
    }
    #[test]
    fn idle_anger_ripples_without_clicks_and_yields_to_activity() {
        let mut c = Config {
            react_clicks: false,
            enable_blink: false,
            ..Default::default()
        };
        let (mut a, mut s, f) = anger_at_peak(&c);
        assert!(f.shape[3] > 0.75 && f.clock[1] > 0.47 && f.effects[2] > 0.47);
        assert!(f.motion[2] < c.pupil_size * 0.65);
        let peak = f.shape[3];
        s.idle = Duration::ZERO;
        s.speed = 0.4;
        let fading = a.frame(&m(), &c, s, 0.055, 1.);
        assert!(fading.shape[3] < peak && fading.shape[3] > 0.);
        let calm = a.frame(&m(), &c, s, 0.18, 1.);
        assert_eq!(calm.shape[3], 0.);
        assert_eq!(calm.clock[1], 0.);
        assert_eq!(a.idle_anger.quiet, 0.);
        assert!((25.0..=70.0).contains(&a.idle_anger.due));
        // Real click effects are neither fabricated nor scaled by an episode.
        c.react_clicks = true;
        let (mut a, mut s, _) = anger_at_peak(&c);
        s.idle = Duration::ZERO;
        s.stress = 1.;
        let click = a.frame(&m(), &c, s, 0.01, 1.);
        assert_eq!(click.shape[3], 1.);
        assert_eq!(click.clock[1], c.click_glitch);
        assert!(click.motion[2] < c.pupil_size * 0.5);
        s.stress = 0.;
        let recovered = a.frame(&m(), &c, s, 0.23, 1.);
        assert_eq!(recovered.shape[3], 0.);
    }
    #[test]
    fn idle_anger_gates_and_pause_never_replay_old_episode() {
        let c = Config {
            enable_blink: false,
            ..Default::default()
        };
        let mut alternatives = vec![
            Config {
                spontaneous_anger: false,
                ..c.clone()
            },
            Config {
                idle_life: false,
                ..c.clone()
            },
            Config {
                enable_glitch: false,
                ..c.clone()
            },
            Config {
                sleep_delay_s: 30.,
                ..c.clone()
            },
            Config {
                eye_pack: Some("local-legacy".into()),
                ..c.clone()
            },
        ];
        for d in crate::contracts::Design::ALL.into_iter().skip(1) {
            let mut other = c.clone();
            crate::config::design(&mut other, d);
            alternatives.push(other);
        }
        for other in alternatives {
            let (_, _, f) = anger_at_peak(&other);
            assert_eq!(f.shape[3], 0.);
            assert_eq!(f.clock[1], 0.);
        }
        let (mut a, mut s, _) = anger_at_peak(&c);
        s.known = false;
        assert_eq!(a.frame(&m(), &c, s, 0.01, 1.).shape[3], 0.);
        let (mut a, s, _) = anger_at_peak(&c);
        a.suspend_idle_anger();
        assert_eq!(a.frame(&m(), &c, s, 0., 1.).shape[3], 0.);
        assert_eq!(a.idle_anger.quiet, 0.);
        // Another monitor may stay active while a game opens on the first.
        a.set_idle_anger_allowed(false);
        for _ in 0..150 {
            assert_eq!(a.frame(&m(), &c, s, 1., 1.).shape[3], 0.);
        }
        a.set_idle_anger_allowed(true);
        assert_eq!(a.frame(&m(), &c, s, 0., 1.).shape[3], 0.);
        assert_eq!(a.idle_anger.quiet, 0.);
    }
    #[test]
    fn tracking_and_stress_across_refresh_rates() {
        let c = Config {
            enable_micro: false,
            enable_deformation: false,
            ..Default::default()
        };
        for fps in [30, 60, 120, 144, 165] {
            let dt = 1. / fps as f32;
            let mut left = m();
            left.left = -1920;
            left.refresh_hz = 165;
            for monitor in [m(), left] {
                let mut a = Animation::new(1);
                let mut s = sample(0);
                let dest = input::target(s, &monitor, c.position);
                let mut prev = 0.;
                for i in 1..=fps {
                    let f = a.frame(&monitor, &c, s, dt, 1.);
                    let x = f.motion[0] / dest[0];
                    assert!(f.motion[0].hypot(f.motion[1]) <= 1.00001);
                    assert!(x <= 1.025 && (x - prev).abs() < 0.44);
                    if i == fps / 10 {
                        assert!((0.74..0.95).contains(&x));
                    }
                    prev = x;
                }
                assert!((prev - 1.).abs() < 0.0001);
                s.xy = [-4000, 0];
                let resumed = a.frame(&monitor, &c, s, 0., 1.);
                assert!((resumed.motion[0] - dest[0]).abs() < 0.0001);
                s.stress = 1.;
                let f = a.frame(&monitor, &c, s, dt, 1.);
                assert!(
                    f.motion[2] < resumed.motion[2] * 0.5 && f.clock[1] > 0.7 && f.shape[0] > 0.95
                );
                for _ in 0..fps {
                    a.frame(&monitor, &c, s, dt, 1.);
                }
                let f = a.frame(
                    &monitor,
                    &Config {
                        react_clicks: false,
                        ..c.clone()
                    },
                    s,
                    dt,
                    1.,
                );
                assert!(f.motion[0] < -0.8 && f.shape[3] == 0. && f.shape[0] == 0.);
            }
        }
    }
    #[test]
    fn idle_sleep_and_wake() {
        let mut a = Animation::new(1);
        let mut f = FrameUniforms::default();
        for _ in 0..1800 {
            f = a.frame(&m(), &Config::default(), sample(250), 1. / 60., 1.)
        }
        assert!(f.clock[2] > 0.99 && f.eye[3] < 0.12);
        for _ in 0..120 {
            f = a.frame(&m(), &Config::default(), sample(0), 1. / 60., 1.)
        }
        assert!(f.clock[2] < 0.01);
    }
    #[test]
    fn living_idle_is_not_sleep_and_remains_bounded() {
        let c = Config {
            enable_blink: false,
            ..Default::default()
        };
        let mut s = sample(70);
        s.speed = 0.;
        let mut end = Vec::new();
        for fps in [15, 30, 60, 144] {
            let mut a = Animation::new(4);
            let mut range = [1., 0.];
            let mut last = FrameUniforms::default();
            for _ in 0..(12 * fps) {
                last = a.frame(&m(), &c, s, 1. / fps as f32, 1.);
                range[0] = f32::min(range[0], last.motion[2]);
                range[1] = f32::max(range[1], last.motion[2]);
                assert!(last.motion[0].hypot(last.motion[1]) <= 1.00001);
                assert_eq!(last.eye[3], 1.);
                assert_eq!(last.clock[2], 0.);
            }
            assert!(a.idle_visual() > 0.6 && range[1] - range[0] > 0.025);
            end.push(last.motion[2]);
            s.idle = Duration::ZERO;
            for _ in 0..fps {
                a.frame(&m(), &c, s, 1. / fps as f32, 1.);
            }
            assert!(a.idle_visual() < 0.025);
            s.idle = Duration::from_secs(70);
        }
        assert!(end.iter().all(|p| (p - end[0]).abs() < 0.008));
    }
    #[test]
    fn palette_changes_once_under_noctiluca_lid() {
        let mut c = Config {
            sleep_enabled: false,
            ..Default::default()
        };
        c.eye_pack = Some("noctiluca".into());
        let mut s = sample(12);
        s.speed = 0.;
        let mut a = Animation::new(7);
        let mut changes = 0;
        let mut previous = 0;
        for _ in 0..(60 * 35) {
            let f = a.frame(&m(), &c, s, 1. / 60., 1.);
            let next = a.palette_index();
            if next != previous {
                assert_eq!(next, (previous + 1) % 3);
                assert!(f.eye[3] < 0.16);
                changes += 1;
            }
            previous = next;
        }
        assert!(changes >= 2 && changes <= 12, "palette changes = {changes}");
        c.idle_life = false;
        a.frame(&m(), &c, s, 1. / 60., 1.);
        assert_eq!(a.idle_visual(), 0.);
        assert_eq!(a.palette_index(), 0);
    }
    #[test]
    fn void_never_blinks_while_awake_but_sleeps_cleanly() {
        let mut c = Config::default();
        crate::config::preset(&mut c, Preset::Void);
        c.enable_blink = true;
        c.blink_frequency = 3.0;
        let mut a = Animation::new(11);
        for _ in 0..(60 * 30) {
            let f = a.frame(&m(), &c, sample(0), 1. / 60., 1.);
            assert_eq!(f.eye[3], 1.0, "Void must never blink while awake");
        }
        for _ in 0..1800 {
            a.frame(&m(), &c, sample(250), 1. / 60., 1.);
        }
        let f = a.frame(&m(), &c, sample(250), 1. / 60., 1.);
        assert!(f.clock[2] > 0.99 && f.eye[3] < 0.12, "Void must still enter deep sleep");
    }
    #[test]
    fn rubric_envelope_cadence_continuous_phase_and_repeated_click_continuation() {
        let mut c = Config::default();
        crate::config::design(&mut c, crate::contracts::Design::from_id("rubric").unwrap());
        let mut s = sample(0);
        let mut end_peaks = Vec::new();
        for hz in [30u32, 60, 120] {
            let mut a = Animation::new(19);
            let mut prev_phase = 0.0f32;
            let mut max_env = 0.0f32;
            let mut peak_time = 0.0f32;
            let mut env_after_hold = 0.0f32;
            let mut env_recovered = 0.0f32;
            for step in 0..(hz * 4) {
                let t = step as f32 / hz as f32;
                // Single click pulse (peak raw ~0.195 at 0.10s, decays smoothly)
                s.stress = if t < 0.02 {
                    0.0
                } else {
                    (0.245 * ((-(t - 0.02) / 0.64).exp() - (-(t - 0.02) / 0.033).exp())).max(0.0)
                };
                let f = a.frame(&m(), &c, s, 1. / hz as f32, 1.);
                let l = look_for(&c, 2, Some(&a));
                assert!(l.material3[3] >= prev_phase - 1e-5, "phase must be monotonic");
                prev_phase = l.material3[3];
                if f.shape[3] > max_env {
                    max_env = f.shape[3];
                    peak_time = t;
                }
                if (t - 0.85).abs() < 0.6 / hz as f32 {
                    env_after_hold = f.shape[3];
                }
                if (t - 3.6).abs() < 0.6 / hz as f32 {
                    env_recovered = f.shape[3];
                }
            }
            assert!(max_env > 0.65, "Rubric single click should be clearly visible: {max_env}");
            assert!((0.15..=0.75).contains(&peak_time), "attack/hold timing: {peak_time}");
            assert!(env_after_hold > 0.25, "Rubric peak should hold/brake smoothly: {env_after_hold}");
            assert!(env_recovered < 0.12, "Rubric should recover smoothly: {env_recovered}");
            end_peaks.push(max_env);
        }
        assert!(end_peaks.iter().all(|v| (v - end_peaks[0]).abs() < 0.08));
        // Repeated clicks accelerate high angular velocity smoothly without jump or restart
        let mut a = Animation::new(19);
        let mut prev_phase = 0.0f32;
        s.stress = 0.20;
        for _ in 0..18 {
            a.frame(&m(), &c, s, 1. / 60., 1.);
            let ph = look_for(&c, 2, Some(&a)).material3[3];
            assert!(ph >= prev_phase - 1e-5);
            prev_phase = ph;
        }
        let vel_single = a.reaction.ang_vel;
        assert!(vel_single > 2.0, "Rubric single click should spin briskly: {vel_single}");
        let before = a.frame(&m(), &c, s, 1. / 60., 1.);
        let before_phase = look_for(&c, 2, Some(&a)).material3[3];
        s.stress = 0.42;
        for _ in 0..12 {
            a.frame(&m(), &c, s, 1. / 60., 1.);
        }
        let after = a.frame(&m(), &c, s, 1. / 60., 1.);
        let after_phase = look_for(&c, 2, Some(&a)).material3[3];
        assert!(after.shape[3] >= before.shape[3], "repeated click must not reset env");
        assert!(after_phase >= before_phase, "repeated click must not reset phase");
        assert!(a.reaction.ang_vel > vel_single + 0.8, "repeated click must accelerate spin: {} vs {vel_single}", a.reaction.ang_vel);
    }
    #[test]
    fn design_switch_resets_transient_effects_and_preserves_smooth_gaze() {
        let mut c = Config::default();
        crate::config::preset(&mut c, Preset::Terminal);
        let mut a = Animation::new(41);
        let mut s = sample(0);
        s.xy = [1400, 400];
        s.stress = 0.72;
        for _ in 0..24 {
            a.frame(&m(), &c, s, 1. / 60., 1.);
        }
        let gaze_before = [a.gaze[0].p, a.gaze[1].p];
        assert!(a.particles_uniform().meta[0] > 0.0, "Terminal burst should spawn particles");
        // Switch design cleanly (as app.rs does)
        a.reset_transient_effects();
        crate::config::design(&mut c, crate::contracts::Design::from_id("rubric").unwrap());
        s.stress = 0.0;
        let f = a.frame(&m(), &c, s, 1. / 60., 1.);
        assert_eq!(f.shape[3], 0.0, "new design must appear calm");
        assert_eq!(f.shape[0], 0.0, "new design lag must be zero");
        assert_eq!(a.particles_uniform().meta[0], 0.0, "old particles must clear");
        assert!((f.motion[0] - gaze_before[0]).abs() < 0.08, "gaze tracking stays continuous");
        // First real click activates the new eye cleanly
        s.stress = 0.22;
        let clicked = a.frame(&m(), &c, s, 1. / 60., 1.);
        assert!(clicked.shape[3] > 0.0);
        assert!(a.reaction.spin_drive > 2.5);
    }
    #[test]
    fn terminal_particles_born_on_eye_and_keep_trajectory_when_gaze_moves() {
        let mut c = Config::default();
        crate::config::preset(&mut c, Preset::Terminal);
        let mut a = Animation::new(77);
        let mut s = sample(0);
        s.stress = 0.65;
        for _ in 0..10 {
            a.frame(&m(), &c, s, 1. / 60., 1.);
        }
        let count = a.particles_uniform().meta[0] as usize;
        assert!(count > 20);
        let birth = a.particles_uniform().birth[0];
        let origin_x = a.particles_uniform().slots[0][2];
        let origin_y = a.particles_uniform().slots[0][3];
        let pos0_x = a.particles_uniform().slots[0][0];
        // Move cursor sharply away; already-released particle keeps its own origin & trajectory
        s.xy = [100, 950];
        for _ in 0..20 {
            a.frame(&m(), &c, s, 1. / 60., 1.);
        }
        assert_eq!(a.particles_uniform().slots[0][2], origin_x);
        assert_eq!(a.particles_uniform().slots[0][3], origin_y);
        assert!((a.particles_uniform().slots[0][0] - pos0_x).abs() > 0.005);
        // Keep the first cohort through a second burst, even under pressure.
        s.stress = 1.;
        for _ in 0..60 {
            a.frame(&m(), &c, s, 1. / 60., 1.);
        }
        let u = a.particles_uniform();
        assert_eq!(u.birth[0], birth);
        assert!(u.meta[0] >= 5. * CORRUPTED_PARTICLES as f32 && u.meta[0] <= MAX_PARTICLES as f32);
        for i in 0..u.meta[0] as usize {
            let [x, y, ..] = u.slots[i * 2];
            let tx = ((x * 8. + 32.) as usize).min(63);
            let ty = ((y * 8. + 16.) as usize).min(31);
            let mut head = u.heads[ty * 64 + tx] & 0xffff;
            while head > i as u32 + 1 {
                let next = u.links[head as usize - 1][(tx & 1) + 2 * (ty & 1)] & 0xffff;
                assert!(next < head);
                head = next;
            }
            assert_eq!(head, i as u32 + 1);
        }
    }

    #[test]
    fn void_lens_releases_before_plasma_even_with_glitch_disabled() {
        let mut c = Config::default();
        crate::config::preset(&mut c, Preset::Void);
        c.enable_glitch = false;
        let mut a = Animation::new(72);
        let mut s = sample(0);
        s.stress = 0.21;
        let peak = a.frame(&m(), &c, s, 1. / 60., 1.);
        assert_eq!(peak.clock[1], 1.);
        let mut f = peak;
        for _ in 0..62 {
            s.stress *= 0.975;
            f = a.frame(&m(), &c, s, 1. / 60., 1.);
        }
        assert_eq!(f.clock[1], 0.);
        assert!(f.shape[3] > 0.25);
        s.stress += 0.2;
        assert_eq!(a.frame(&m(), &c, s, 1. / 60., 1.).clock[1], 1.);
        s.stress = 1.;
        for _ in 0..90 {
            assert_eq!(a.frame(&m(), &c, s, 1. / 60., 1.).clock[1], 1.);
        }
    }
    #[test]
    fn lacuna_and_abyss_lag_trails_attack_and_resets_on_design_switch() {
        for is_lacuna in [true, false] {
            let mut c = Config::default();
            if is_lacuna {
                crate::config::design(&mut c, crate::contracts::Design::from_id("lacuna").unwrap());
            } else {
                crate::config::preset(&mut c, Preset::Abyss);
            }
            let mut a = Animation::new(23);
            let mut s = sample(0);
            s.stress = 0.55;
            let mut early = FrameUniforms::default();
            for _ in 0..6 {
                early = a.frame(&m(), &c, s, 1. / 60., 1.);
            }
            assert!(early.shape[3] > early.shape[0], "lag must trail attack");
            // Switch to Original -> stale reaction resets cleanly
            crate::config::design(&mut c, crate::contracts::Design::ALL[0]);
            s.stress = 0.0;
            let switched = a.frame(&m(), &c, s, 1. / 60., 1.);
            assert_eq!(switched.shape[3], 0.0);
        }
    }
    #[test]
    fn untouched_designs_match_baseline_contract() {
        for p in [Preset::Original, Preset::Crimson] {
            let mut c = Config::default();
            crate::config::preset(&mut c, p);
            let mut a = Animation::new(31);
            let mut s = sample(0);
            s.stress = 0.25;
            let f = a.frame(&m(), &c, s, 1. / 60., 1.);
            assert_eq!(f.shape[3], 0.25);
            assert_eq!(look_for(&c, 2, Some(&a)).material3[3], 0.0);
        }
    }
    #[test]
    fn toggles_and_abi() {
        assert_eq!(std::mem::size_of::<FrameUniforms>(), 112);
        let c = Config {
            cursor_reaction: false,
            enable_deformation: false,
            enable_blink: false,
            enable_micro: false,
            enable_glitch: false,
            sleep_enabled: false,
            idle_life: false,
            ..Default::default()
        };
        let mut a = Animation::new(3);
        for _ in 0..200 {
            let f = a.frame(&m(), &c, sample(70), 0.17, 0.42);
            assert_eq!(f.shape, [0.; 4]);
            assert_eq!(f.eye[3], 1.);
            assert_eq!(f.motion[0], 0.);
            assert_eq!(f.effects[2], 0.);
            assert_eq!(f.clock[1], 0.);
        }
    }
}
