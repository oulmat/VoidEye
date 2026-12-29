//! Advance the animation state and produce shader uniforms for a single frame.
use super::{approach, smooth, Animation, Config, FrameUniforms, MonitorInfo, Preset, Sample, ShapedDesign};
use crate::input;

impl Animation {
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
        let is_abyss = shaped == Some(ShapedDesign::Abyss);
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
            self.reaction.step(
                shaped,
                click_stress,
                dt,
                awake,
                c.click_recovery,
                c.click_contraction,
            );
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
        let tremor_scale = if is_void || is_abyss { 0. } else { 1.0 };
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
        } else if is_abyss {
            // Keep calm blinking and deep-sleep closing, but hold the portal wide open.
            let p = self.reaction.abyss.portal;
            legacy_blink + (1. - legacy_blink) * smooth(p / 0.22)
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
        let gravity = self.reaction.gravity.p.clamp(0., 1.);
        let contraction = if is_void {
            gravity * c.click_contraction
        } else {
            (click_stress * c.click_contraction).max(spontaneous)
        };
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
        let eye_pos = if is_abyss {
            let cam = self.reaction.abyss.camera_offset(c.click_shake, awake, &angle);
            [
                (c.position[0] + cam[0]).clamp(0.02, 0.98),
                (c.position[1] + cam[1]).clamp(0.02, 0.98),
            ]
        } else {
            c.position
        };
        let (w, h) = (m.width.max(1) as f32, m.height.max(1) as f32);
        let frame = FrameUniforms {
            screen: [w, h, 1. / w, 1. / h],
            eye: [
                eye_pos[0],
                eye_pos[1],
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
                // Abyss uses signed braking (-brake) / impact progress (+impact_u).
                if is_void {
                    gravity
                } else if is_abyss {
                    self.reaction.abyss.clock_fx()
                } else {
                    glitch.max(tearing).max(blink_fx)
                },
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
            shaped, c, &frame, self.reaction.lag, glitch, living, awake, dt, input.click_pulse, &mut self.rng,
        );
        frame
    }
}
