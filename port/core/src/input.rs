//! An explicit pointer sample from the presentation host, in physical pixels.
//! No hooks, synthetic input, accessibility permission, or keyboard monitoring.
use crate::contracts::{Config, MonitorInfo};
use std::time::{Duration, Instant};
/// Sum of exponential impulses. A fast attack and slower tail keep even a
/// down/up pair between two frames visible, without counting held buttons.
#[derive(Default)]
struct Response {
    at: u32,
    energy: f32,
    attack: f32,
    press_serial: u64,
}
impl Response {
    fn advance(&mut self, ms: u32, recovery: f32) {
        let dt = ms.wrapping_sub(self.at) as f32 * 0.001;
        self.at = ms;
        self.energy *= (-dt * recovery / 0.64).exp();
        self.attack *= (-dt / 0.033).exp();
    }
    fn press(&mut self, ms: u32, recovery: f32) {
        self.advance(ms, recovery);
        let impulse = (2. - self.energy).clamp(0., 0.245);
        self.energy += impulse;
        self.attack += impulse;
        self.press_serial = self.press_serial.wrapping_add(1);
    }
    fn pulse(&self, ms: u32) -> ClickPulse {
        ClickPulse {
            serial: self.press_serial,
            age_ms: (self.energy > 0.).then(|| ms.wrapping_sub(self.at)),
        }
    }
    fn clear_energy(&mut self) {
        *self = Self { press_serial: self.press_serial, ..Self::default() };
    }
    fn value(&self, ms: u32, c: &crate::contracts::Config) -> f32 {
        let dt = ms.wrapping_sub(self.at) as f32 * 0.001;
        ((self.energy * (-dt * c.click_recovery / 0.64).exp() - self.attack * (-dt / 0.033).exp())
            * c.click_sensitivity)
            .clamp(0., 1.)
    }
}

/// Edges explicitly reported by the host; independent of the saturated stress envelope.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClickPulse {
    pub serial: u64,
    pub age_ms: Option<u32>,
}
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub xy: [i32; 2],
    pub speed: f32,
    pub idle: Duration,
    pub known: bool,
    pub stress: f32,
    pub click_pulse: ClickPulse,
}
struct Cursor {
    xy: [i32; 2],
    known: bool,
    last_poll: Instant,
    last_motion: Instant,
    speed: f32,
}
impl Cursor {
    pub fn new(now: Instant) -> Self {
        Self {
            xy: [0, 0],
            known: false,
            last_poll: now,
            last_motion: now,
            speed: 0.,
        }
    }
    fn update(&mut self, now: Instant, p: Option<[i32; 2]>) -> Sample {
        let dt = now.saturating_duration_since(self.last_poll).as_secs_f32();
        // Messages (e.g. sliders) can interrupt timed waits. Do not lose movement samples
        // or divide by zero if multiple messages arrive in the same clock tick.
        if dt >= 0.001 || !self.known {
            if let Some(xy) = p {
                let dx = (xy[0] as f64 - self.xy[0] as f64) as f32;
                let dy = (xy[1] as f64 - self.xy[1] as f64) as f32;
                let moved = self.known && xy != self.xy;
                if !self.known || moved {
                    self.last_motion = now
                }
                let target = if moved {
                    (dx.hypot(dy) / dt.max(0.001) / 1900.).min(1.)
                } else {
                    0.
                };
                self.speed += (target - self.speed)
                    * (1. - (-dt / if target > self.speed { 0.045 } else { 0.22 }).exp());
                self.xy = xy;
                self.known = true;
            }
            self.last_poll = now;
        }
        Sample {
            xy: self.xy,
            speed: self.speed,
            idle: now.saturating_duration_since(self.last_motion),
            known: self.known,
            stress: 0.,
            click_pulse: ClickPulse::default(),
        }
    }
}
pub fn target(sample: Sample, monitor: &MonitorInfo, center: [f32; 2]) -> [f32; 2] {
    if !sample.known {
        return [0., 0.];
    }
    let w = monitor.width.max(1) as f64;
    let h = monitor.height.max(1) as f64;
    let x = ((sample.xy[0] as f64 - monitor.left as f64) / w - center[0] as f64) * 2.5;
    let y = ((sample.xy[1] as f64 - monitor.top as f64) / h - center[1] as f64) * 2.25;
    let len = x.hypot(y);
    let scale = if len < 1e-8 { 1. } else { len.tanh() / len };
    [(x * scale) as f32, (y * scale) as f32]
}

/// Edges are observed from host-provided state, not inferred from global OS
/// events. An unknown pointer or blocked UI click cannot fire on reacquisition.
pub struct Pointer {
    start: Instant,
    cursor: Cursor,
    response: Response,
    down: Option<bool>,
}
impl Pointer {
    pub fn new(now: Instant) -> Self {
        Self {
            start: now,
            cursor: Cursor::new(now),
            response: Response::default(),
            down: None,
        }
    }
    /// Clear transient charge on select/resume. A held button needs a release
    /// before it can fire again. Reacquire position without an artificial spike.
    pub fn reset(&mut self, now: Instant) {
        self.cursor = Cursor::new(now);
        self.start = now;
        self.down = None;
        self.response.clear_energy();
    }
    pub fn sample(
        &mut self,
        now: Instant,
        xy: Option<[i32; 2]>,
        left_down: bool,
        suppress_click: bool,
        c: &Config,
    ) -> Sample {
        if xy.is_none() {
            self.down = None;
            self.response.clear_energy();
            self.cursor.known = false;
            self.cursor.speed = 0.0;
            return Sample { click_pulse: self.response.pulse(0), ..self.cursor.update(now, None) };
        }
        let edge = self.down == Some(false) && left_down;
        self.down = Some(left_down);
        // Same wrapping millisecond clock and exact envelope as Win32 Raw Input.
        let ms = now.saturating_duration_since(self.start).as_millis() as u32;
        if edge {
            self.cursor.last_motion = now;
        }
        if !c.react_clicks {
            self.response.clear_energy();
        } else if edge && !suppress_click {
            self.response.press(ms, c.click_recovery);
        }
        Sample {
            stress: self.response.value(ms, c),
            click_pulse: self.response.pulse(ms),
            ..self.cursor.update(now, xy)
        }
    }
}
#[cfg(test)]
mod portable_input_tests {
    use super::*;
    #[test]
    fn transient_edges_match_native_and_ui_unknown_and_reset_are_silent() {
        let start = Instant::now();
        let cfg = Config::default();
        let mut p = Pointer::new(start);
        let sample = |p: &mut Pointer, ms, xy, down, ui| {
            p.sample(start + Duration::from_millis(ms), xy, down, ui, &cfg)
        };
        let pos = Some([-700, 210]);
        sample(&mut p, 0, pos, true, false);
        assert_eq!(sample(&mut p, 50, pos, true, false).stress, 0.);
        sample(&mut p, 100, pos, false, false);
        sample(&mut p, 120, pos, true, false);
        let mut reference = Response::default();
        reference.press(120, cfg.click_recovery);
        assert_eq!(
            sample(&mut p, 160, pos, true, false).stress,
            reference.value(160, &cfg)
        );
        assert!(reference.value(160, &cfg) > 0.);
        assert_eq!(sample(&mut p, 165, pos, true, false).click_pulse.serial, 1);
        p.reset(start + Duration::from_millis(170));
        let cleared = sample(&mut p, 170, pos, true, false).click_pulse;
        assert_eq!((cleared.serial, cleared.age_ms), (1, None));
        assert_eq!(sample(&mut p, 180, pos, true, false).stress, 0.);
        sample(&mut p, 190, pos, false, false);
        sample(&mut p, 200, pos, true, true);
        assert_eq!(sample(&mut p, 230, pos, true, false).stress, 0.);
        assert!(!sample(&mut p, 240, None, false, false).known);
        assert_eq!(sample(&mut p, 270, pos, true, false).stress, 0.);
        for i in 0..40 {
            let at = 300 + 5 * i;
            sample(&mut p, at, pos, false, false);
            let edge = sample(&mut p, at + 1, pos, true, false).click_pulse;
            assert_eq!((edge.serial, edge.age_ms), (2+i, Some(0)));
        }
        let held = sample(&mut p, 650, pos, true, false).click_pulse;
        assert_eq!((held.serial, held.age_ms), (41, Some(154)));
    }
}

#[cfg(test)]
#[path = "trace_tests.rs"]
mod trace_tests;
