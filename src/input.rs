use crate::contracts::MonitorInfo;
use std::mem::size_of;
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{HWND, LPARAM, POINT},
    System::{SystemInformation::GetTickCount64, Threading::GetCurrentProcessId},
    UI::{
        Input::*,
        WindowsAndMessaging::{
            GetAncestor, GetClassNameW, GetMessagePos, GetShellWindow, GetWindowThreadProcessId,
            WindowFromPoint, GA_ROOT,
        },
    },
};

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
        let serial = self.press_serial;
        *self = Self { press_serial: serial, ..Self::default() };
    }
    fn value(&self, ms: u32, c: &crate::contracts::Config) -> f32 {
        let dt = ms.wrapping_sub(self.at) as f32 * 0.001;
        ((self.energy * (-dt * c.click_recovery / 0.64).exp() - self.attack * (-dt / 0.033).exp())
            * c.click_sensitivity)
            .clamp(0., 1.)
    }
}
/// Native left-down edges are independent of stress and persist across render skips.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClickPulse {
    pub serial: u64,
    pub age_ms: Option<u32>,
}
/// RIDEV_INPUTSINK only. Never suppress legacy input or register for the keyboard.
#[derive(Default)]
pub struct Clicks {
    enabled: bool,
    failed: bool,
    recovery: f32,
    response: Response,
    fresh: bool,
    idle_activity: bool,
}
fn click_surface(class: &[u16], pid: u32, shell_pid: u32, own_pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let is = |name: &str| class.iter().copied().eq(name.encode_utf16());
    (pid == shell_pid && (is("Progman") || is("WorkerW")))
        || (pid == own_pid && is("VoidEye.PreviewSurface.1"))
}

// Raw input arrives even when a different application owns the click.
// Test the message point, including negative monitor coordinates. The root
// of the Explorer icon list is a desktop host, unlike a folder or taskbar.
fn desktop_click(settings_hwnd: HWND) -> bool {
    unsafe {
        let pos = GetMessagePos();
        let hit = WindowFromPoint(POINT {
            x: pos as i16 as i32,
            y: (pos >> 16) as i16 as i32,
        });
        if hit.is_invalid() {
            return false;
        }
        let root = GetAncestor(hit, GA_ROOT);
        if root.is_invalid() || root == settings_hwnd {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(root, &mut class);
        let mut pid = 0;
        let mut shell_pid = 0;
        GetWindowThreadProcessId(root, Some(&mut pid));
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut shell_pid));
        click_surface(&class[..len as usize], pid, shell_pid, GetCurrentProcessId())
    }
}
impl Clicks {
    pub fn reset(&mut self) {
        self.response.clear_energy();
        self.fresh = false;
        self.idle_activity = false;
    }
    pub fn enable(&mut self, hwnd: HWND, on: bool, recovery: f32) -> Result<(), String> {
        self.recovery = recovery;
        if !on {
            self.reset();
        }
        if on == self.enabled || self.failed {
            return Ok(());
        }
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { hwnd } else { HWND::default() },
        };
        unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }.map_err(
            |e| {
                self.failed = true;
                format!("Raw Input: {e}")
            },
        )?;
        self.enabled = on;
        Ok(())
    }
    fn buttons_with_filter(&mut self, flags: u16, ms: u32, blocked: bool) {
        const LEFT_DOWN: u16 = 1;
        // All button-down and wheel edges count as real activity for Original's
        // autonomous episode. Only left-down on the desktop or preview drives the effect.
        const ACTIVITY: u16 = 0x0d55;
        if self.enabled && flags & ACTIVITY != 0 {
            self.idle_activity = true;
        }
        if self.enabled && !blocked && flags & LEFT_DOWN != 0 {
            self.response.press(ms, self.recovery);
            self.fresh = true;
        }
    }
    #[cfg(test)]
    fn buttons(&mut self, flags: u16, ms: u32) {
        self.buttons_with_filter(flags, ms, false);
    }
    pub fn receive_filtered(&mut self, l: LPARAM, settings_hwnd: HWND) {
        if !self.enabled || self.failed {
            return;
        }
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        unsafe {
            let read = GetRawInputData(
                HRAWINPUT(l.0 as _),
                RID_INPUT,
                Some((&mut raw as *mut RAWINPUT).cast()),
                &mut size,
                size_of::<RAWINPUTHEADER>() as u32,
            );
            if read == size_of::<RAWINPUT>() as u32 && raw.header.dwType == RIM_TYPEMOUSE.0 {
                let flags = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
                if flags != 0 {
                    let blocked = flags & 1 != 0 && !desktop_click(settings_hwnd);
                    self.buttons_with_filter(
                        flags,
                        windows::Win32::UI::WindowsAndMessaging::GetMessageTime() as u32,
                        blocked,
                    );
                }
            }
        }
    }
    #[allow(dead_code)]
    pub fn receive(&mut self, l: LPARAM) {
        self.receive_filtered(l, HWND::default());
    }
    pub fn pulse(&self) -> ClickPulse {
        self.response.pulse(unsafe { GetTickCount64() } as u32)
    }
    pub fn sample(&mut self, c: &crate::contracts::Config) -> (bool, f32) {
        if !self.enabled || self.failed {
            return (false, 0.);
        }
        let strength = if c.react_clicks {
            self.response.value(unsafe { GetTickCount64() } as u32, c)
        } else {
            // Observation for inactivity is not an implicit re-enable of the
            // real click effect; discard energy while the latter is disabled.
            self.response.clear_energy();
            0.
        };
        let left = std::mem::take(&mut self.fresh);
        let any = std::mem::take(&mut self.idle_activity);
        (left || (c.spontaneous_anger_enabled() && any), strength)
    }
}
impl Drop for Clicks {
    fn drop(&mut self) {
        let _ = self.enable(HWND::default(), false, 1.);
    }
}
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub xy: [i32; 2],
    pub speed: f32,
    pub idle: Duration,
    pub known: bool,
    pub stress: f32,
    pub click_pulse: ClickPulse,
}
pub struct Cursor {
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
    pub fn poll(&mut self, now: Instant, click: (bool, f32, ClickPulse)) -> Sample {
        if click.0 {
            self.last_motion = now;
        }
        let mut p = POINT::default();
        let pos = if unsafe { GetCursorPos(&mut p) }.is_ok() {
            Some([p.x, p.y])
        } else {
            None
        };
        Sample {
            stress: click.1,
            click_pulse: click.2,
            ..self.update(now, pos)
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
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_shell_desktop_and_own_preview_accept_clicks() {
        let accepts = |name: &str, pid| {
            click_surface(&name.encode_utf16().collect::<Vec<_>>(), pid, 11, 22)
        };
        assert!(accepts("Progman", 11));
        assert!(accepts("WorkerW", 11));
        assert!(accepts("VoidEye.PreviewSurface.1", 22));
        for (name, pid) in [
            ("Chrome_WidgetWin_1", 33), ("MozillaWindowClass", 33),
            ("CabinetWClass", 11), ("Shell_TrayWnd", 11), ("#32768", 22),
            ("WorkerW", 33), ("VoidEye.PreviewSurface.1", 33), ("", 0),
        ] {
            assert!(!accepts(name, pid), "{name}");
        }
    }
    #[test]
    fn ui_clicks_are_ignored_and_reset_clears_energy_before_next_desktop_click() {
        let mut clicks = Clicks::default();
        clicks.enabled = true;
        clicks.recovery = 1.0;
        // Click over our own UI must NOT charge click energy or set fresh
        clicks.buttons_with_filter(1, 100, true);
        assert_eq!(clicks.response.energy, 0.0);
        assert!(!clicks.fresh);
        // Clicks on desktop charge normally
        clicks.buttons_with_filter(1, 200, false);
        clicks.buttons_with_filter(1, 260, false);
        assert!(clicks.response.energy > 0.35);
        assert!(clicks.fresh);
        // Design switch calls reset() -> immediately cleared
        clicks.reset();
        assert_eq!(clicks.response.energy, 0.0);
        assert_eq!(clicks.response.attack, 0.0);
        assert!(!clicks.fresh);
        // Very next genuine desktop click activates cleanly without delay
        clicks.buttons_with_filter(1, 300, false);
        assert_eq!(clicks.response.energy, 0.245);
        assert!(clicks.fresh);
        clicks.enabled = false;
    }
    #[test]
    fn raw_button_edges_ignore_motion_release_and_disabled_input() {
        let mut clicks = Clicks::default();
        clicks.buttons(1, 21);
        assert!(!clicks.fresh);
        clicks.enabled = true;
        clicks.recovery = 1.;
        for flags in [0, 2, 4, 8, 0x400] {
            clicks.buttons(flags, 82);
        }
        assert!(!clicks.fresh);
        clicks.buttons(1, 100);
        clicks.buttons(0, 115);
        clicks.buttons(2, 118);
        assert!(clicks.fresh);
        assert_eq!(clicks.response.energy, 0.245);
        clicks.enabled = false;
        clicks.enable(HWND::default(), false, 1.).unwrap();
        assert_eq!(clicks.response.energy, 0.);
        assert!(!clicks.fresh);
    }
    #[test]
    fn press_serial_tracks_even_saturated_edges_and_discards_reset_age() {
        let mut clicks = Clicks::default();
        clicks.enabled = true;
        clicks.recovery = 1.;
        for i in 0..40 {
            clicks.buttons(1, 100 + i * 5);
        }
        let p = clicks.response.pulse(300);
        assert_eq!(p.serial, 40);
        assert_eq!(p.age_ms, Some(5));
        clicks.buttons_with_filter(1, 301, true);
        clicks.buttons(2, 302);
        assert_eq!(clicks.response.pulse(302).serial, 40);
        clicks.reset();
        assert_eq!(clicks.response.pulse(302).serial, 40);
        assert_eq!(clicks.response.pulse(302).age_ms, None);
        clicks.buttons(1, 303);
        assert_eq!(clicks.response.pulse(303).serial, 41);
        assert_eq!(clicks.response.pulse(303).age_ms, Some(0));
        clicks.enabled = false;
    }
    #[test]
    fn click_train_is_time_based_and_recovers() {
        let c = crate::contracts::Config::default();
        for fps in [30, 60, 120, 144, 165] {
            let mut r = Response::default();
            r.press(0, 1.);
            assert_eq!(r.value(0, &c), 0.);
            let weak = r.value(100, &c);
            assert!((0.15..0.23).contains(&weak));
            let mut next = 100;
            for n in 1..=fps {
                let t = 1000 * n / fps;
                while next <= t && next < 1000 {
                    r.press(next, 1.);
                    next += 100;
                }
                let _ = r.value(t, &c);
            }
            assert_eq!(r.value(1000, &c), 1.);
            assert!((0.21..0.28).contains(&r.value(2000, &c)));
            assert!(r.value(5000, &c) < 0.004);
            let mut slow = Response::default();
            for i in 0..10 {
                slow.press(i * 1500, 1.);
            }
            assert!(slow.value(13600, &c) < 0.25);
        }
    }
    #[test]
    fn quiet_anger_observes_physical_button_or_wheel_without_fake_clicks() {
        let mut c = crate::contracts::Config {
            react_clicks: false,
            ..Default::default()
        };
        let mut clicks = Clicks::default();
        // Synthetic event fixture only; no Raw Input registration.
        clicks.enabled = true;
        for flag in [0x1, 0x4, 0x10, 0x100, 0x400, 0x800] {
            clicks.buttons(flag, 100);
            assert_eq!(clicks.sample(&c), (true, 0.));
            assert_eq!(clicks.response.energy, 0.);
        }
        clicks.buttons(0x2, 100);
        assert_eq!(clicks.sample(&c), (false, 0.));
        c.preset = crate::contracts::Preset::Crimson;
        clicks.buttons(0x4, 100);
        assert_eq!(clicks.sample(&c), (false, 0.));
        clicks.enabled = false;
    }
    #[test]
    #[ignore = "D3D11 review frames from timed synthetic button edges, no system input"]
    fn native_click_sequence() {
        use crate::{animation::Animation, contracts::Config, renderer::Gpu};
        let m = MonitorInfo {
            id: "test".into(),
            width: 1920,
            height: 1080,
            top: 0,
            left: 0,
            dpi: 96,
            refresh_hz: 120,
            primary: true,
        };
        let gpu = Gpu::new().unwrap();
        let mut target = gpu.offscreen_target(m.width, m.height).unwrap();
        let dir = std::env::current_dir().unwrap().join("qa-artifacts/clicks");
        std::fs::create_dir_all(&dir).unwrap();
        let c = Config {
            enable_blink: false,
            enable_micro: false,
            ..Default::default()
        };
        let mut envelope = Response::default();
        let mut anim = Animation::new(1 << 33);
        let mut summary = vec![];
        for step in 0..=600 {
            let time = step * 1000 / 120;
            if (120..=228).contains(&step) && step % 12 == 0 {
                envelope.press(time, c.click_recovery);
            }
            let stress = envelope.value(time, &c);
            let input = Sample {
                xy: [741, 575],
                speed: 0.,
                idle: Duration::ZERO,
                known: true,
                stress,
                click_pulse: envelope.pulse(time),
            };
            let f = anim.frame(&m, &c, input, 1. / 120., 1.);
            if [108, 130, 154, 178, 202, 226, 250, 283, 333, 425, 506, 600].contains(&step) {
                gpu.draw(&mut target, &f).unwrap();
                let data = gpu.read_rgba(&target).unwrap();
                assert!(data.chunks_exact(4).any(|p| p[0] > 100));
                std::fs::write(dir.join(format!("{step}.rgba")), data).unwrap();
                summary.push(serde_json::json!({"step":step,"ms":time,"stress":stress,"slit":f.shape[0],"pupil":f.motion[2],"tear":f.clock[1]}));
            }
        }
        assert!(summary[0]["slit"].as_f64().unwrap() < 0.1);
        assert!(summary[5]["slit"].as_f64().unwrap() > 0.9);
        assert!(summary[11]["slit"].as_f64().unwrap() < 0.1);
        assert!(summary[11]["stress"].as_f64().unwrap() < 0.02);
        std::fs::write(
            dir.join("series.json"),
            serde_json::to_vec_pretty(&summary).unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn negative_monitor_coordinates() {
        let m = MonitorInfo {
            id: "left".into(),
            left: -1600,
            top: -240,
            width: 1600,
            height: 1200,
            refresh_hz: 60,
            dpi: 144,
            primary: false,
        };
        let mut s = Sample {
            xy: [-800, 360],
            speed: 0.,
            idle: Duration::ZERO,
            known: true,
            stress: 0.,
            click_pulse: ClickPulse::default(),
        };
        assert_eq!(target(s, &m, [0.5; 2]), [0., 0.]);
        s.xy = [6000, -3000];
        let g = target(s, &m, [0.5; 2]);
        assert!(g[0] > 0. && g[1] < 0. && g[0].hypot(g[1]) <= 1.00001);
    }
    #[test]
    fn wakes_only_on_real_motion() {
        let now = Instant::now();
        let mut c = Cursor::new(now);
        c.update(now, Some([2, 4]));
        assert_eq!(
            c.update(now + Duration::from_secs(22), Some([2, 4]))
                .idle
                .as_secs(),
            22
        );
        assert_eq!(
            c.update(now + Duration::from_secs(23), Some([3, 4])).idle,
            Duration::ZERO
        );
    }
}
