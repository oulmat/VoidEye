//! Source-coupled particles for the Terminal and Corrupted looks.
use super::{smooth, Config, FrameUniforms, ParticleUniforms, Rng, ShapedDesign, MAX_PARTICLES};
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

pub(super) struct ParticleSystem {
    slots: [ParticleSlot; MAX_PARTICLES],
    head: usize,
    accum: f32,
    last_press_serial: Option<u64>,
    pub(super) uniforms: ParticleUniforms,
}
impl Default for ParticleSystem {
    fn default() -> Self {
        Self {
            slots: [ParticleSlot::default(); MAX_PARTICLES],
            head: 0,
            accum: 0.,
            last_press_serial: None,
            uniforms: ParticleUniforms::default(),
        }
    }
}
impl ParticleSystem {
    pub(super) fn clear(&mut self) {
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
    pub(super) fn step(
        &mut self,
        kind: Option<ShapedDesign>,
        c: &Config,
        frame: &FrameUniforms,
        lag: f32,
        glitch_burst: f32,
        living: f32,
        awake: f32,
        dt: f32,
        pulse: crate::input::ClickPulse,
        rng: &mut Rng,
    ) {
        // Consume each physical press sequence at most once per output, even
        // while the effect is disabled. Skip old events after a paused frame.
        let previous = self.last_press_serial.replace(pulse.serial);
        let fresh = pulse.age_ms.is_some_and(|age| age <= 150);
        let presses = if fresh && c.react_clicks {
            match previous {
                Some(last) => {
                    let delta = pulse.serial.wrapping_sub(last);
                    if delta > 0 && (dt == 0. || dt > 0.15 || delta > 4) { 1 } else { delta.min(4) }
                }
                None => u64::from(pulse.serial != 0),
            }
        } else { 0 };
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
        if terminal && self.uniforms.meta[0] == 0. && presses == 0 {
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
            0.0 // Only real click edges emit Terminal digits; stress only colors their source.
        } else {
            let calm_ok = deform > 0.001 || living > 0.001;
            let base = if calm_ok { 5.0 * c.glitch } else { 0.0 };
            base + (18.0 + 44.0 * stress.max(glitch_burst)) * (stress.max(glitch_burst * 0.85))
        };
        if terminal {
            // A bounded instant cohort per press. Never queue deferred work.
            self.accum = if frame.eye[3] > 0.25 {
                ((presses as f32 * 80. * c.glitch.clamp(0.65, 1.5)).round()).min(192.)
            } else { 0. };
        } else {
            if alive == 0 && rate == 0. && self.uniforms.meta[0] == 0. { return; }
            self.accum = (self.accum + rate * dt).min(8.);
        }
        while self.accum >= 1.0 {
            self.accum -= 1.0;
            let r_pick = rng.f();
            if terminal {
                // Prefer a vacant slot, otherwise retire the oldest visible
                // digit. New clicks must remain responsive when all slots are full.
                if self.slots[self.head].active {
                    if let Some(offset) = (1..limit).find(|&n| !self.slots[(self.head + n) % limit].active) {
                        self.head = (self.head + offset) % limit;
                    } else {
                        self.head = (0..limit).max_by(|&a, &b| {
                            let a = &self.slots[a];
                            let b = &self.slots[b];
                            (a.age / a.life).total_cmp(&(b.age / b.life))
                        }).unwrap_or(self.head);
                    }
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
