use super::*;
use crate::input;
use crate::renderer::CORRUPTED_PARTICLES;
use std::time::Duration;
pub(super) fn m() -> MonitorInfo {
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
pub(super) fn sample(idle: u64) -> Sample {
    Sample {
        xy: [2000, 1100],
        speed: 0.5,
        idle: Duration::from_secs(idle),
        known: true,
        stress: 0.,
        click_pulse: crate::input::ClickPulse::default(),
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
fn terminal_particles_born_on_eye_and_keep_trajectory_when_gaze_moves() {
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Terminal);
    let mut a = Animation::new(77);
    let mut s = sample(0);
    s.stress = 0.65;
    s.click_pulse = crate::input::ClickPulse { serial: 1, age_ms: Some(0) };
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
    for i in 0..60 {
        if i % 12 == 0 { s.click_pulse.serial += 1; }
        a.frame(&m(), &c, s, 1. / 60., 1.);
    }
    let u = a.particles_uniform();
    assert_eq!(u.birth[0], birth);
    assert!(u.meta[0] >= 3. * CORRUPTED_PARTICLES as f32 && u.meta[0] <= MAX_PARTICLES as f32);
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
    let mut f = a.frame(&m(), &c, s, 1. / 60., 1.);
    assert!((0.001..0.08).contains(&f.clock[1]));
    let mut peak = 0.0_f32;
    for _ in 0..62 {
        s.stress *= 0.975;
        let last = f.clock[1];
        f = a.frame(&m(), &c, s, 1. / 60., 1.);
        assert!((f.clock[1] - last).abs() < 0.15);
        peak = peak.max(f.clock[1]);
    }
    assert!((0.11..0.17).contains(&peak));
    assert_eq!(f.clock[1], 0.);
    assert!((0.01..0.13).contains(&f.shape[3]));
    s.stress += 0.2;
    assert!(a.frame(&m(), &c, s, 1. / 60., 1.).clock[1] < 0.08);
    s.stress = 1.;
    for i in 0..90 {
        let g = a.frame(&m(), &c, s, 1. / 60., 1.).clock[1];
        if i >= 32 {
            assert!((0.99..=1.).contains(&g));
        }
    }
}
#[test]
fn void_retrigger_keeps_gaze_and_orbits_continuous_then_clears_on_switch() {
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Void);
    c.enable_micro = false;
    let mut a = Animation::new(73);
    let mut s = sample(0);
    for _ in 0..90 {
        a.frame(&m(), &c, s, 1. / 60., 1.);
    }
    let rest = a.frame(&m(), &c, s, 1. / 60., 1.);
    let (mut last, mut phase) = (0.0_f32, 0.0_f32);
    for i in 0..120 {
        s.stress = if i == 0 || i == 28 {
            0.24
        } else {
            s.stress * 0.96
        };
        let f = a.frame(&m(), &c, s, 1. / 60., 1.);
        assert_eq!(f.eye, rest.eye);
        assert_eq!(&f.motion[..2], &rest.motion[..2]);
        assert!((f.clock[1] - last).abs() < 0.15);
        if i == 27 {
            assert!((0.03..0.12).contains(&f.clock[1]));
        }
        if i == 43 {
            assert!((0.15..0.30).contains(&f.clock[1]));
        }
        last = f.clock[1];
        let next = a.material3_aux(&c);
        assert!((0.0..0.09).contains(&(next - phase)));
        phase = next;
    }
    s.stress = 1.;
    for _ in 0..16 {
        a.frame(&m(), &c, s, 1. / 60., 1.);
    }
    s.stress = 0.;
    for preset in [Preset::Abyss, Preset::Void] {
        crate::config::preset(&mut c, preset);
        let f = a.frame(&m(), &c, s, 1. / 60., 1.);
        assert_eq!(
            [f.clock[1], f.shape[0], f.shape[3], a.material3_aux(&c)],
            [0.; 4]
        );
    }
}
#[test]
fn void_single_press_timing_is_independent_of_refresh_rate() {
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Void);
    for hz in [30, 60, 120, 144] {
        let mut a = Animation::new(72);
        let mut s = sample(0);
        let mut peak_time = 0.0;
        let mut peak = 0.0;
        let mut release = 0.0;
        for i in 1..=hz {
            let t = i as f32 / hz as f32;
            s.stress = 0.245 * ((-t / 0.64).exp() - (-t / 0.033).exp());
            let g = a.frame(&m(), &c, s, 1. / hz as f32, 1.).clock[1];
            if g > peak {
                peak = g;
                peak_time = t;
            }
            if g > 0. {
                release = t;
            }
        }
        assert!((0.12..0.17).contains(&peak) && (0.24..0.39).contains(&peak_time));
        assert!((0.79..0.99).contains(&release));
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

#[test]
fn terminal_click_edges_retrigger_at_saturation_without_delayed_spawns() {
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Terminal);
    c.enable_blink = false;
    for hz in [30u32, 60, 120, 144] {
        let mut a = Animation::new(108);
        let mut s = sample(0);
        let dt = 1. / hz as f32;
        // Calm base frame; even when stress becomes saturated, only edges spawn.
        a.frame(&m(), &c, s, dt, 1.);
        let born = |a: &Animation| {
            let u = a.particles_uniform();
            (0..u.meta[0] as usize).filter(|&i| u.slots[i*2+1][3] == 0.).count()
        };
        s.stress = 1.;
        for i in 0..(hz * 2) {
            let click = i % (hz / 12).max(1) == 0;
            if click { s.click_pulse.serial += 1; s.click_pulse.age_ms = Some(0); }
            a.frame(&m(), &c, s, dt, 1.);
            assert_eq!(born(&a) > 0, click, "hz={hz}, step={i}");
            assert!(a.particles_uniform().meta[0] <= MAX_PARTICLES as f32);
        }
        // Keep stress high intentionally: no new particles without real edges.
        for _ in 0..(hz * 3) {
            a.frame(&m(), &c, s, dt, 1.);
            assert_eq!(born(&a), 0);
        }
        assert_eq!(a.particles_uniform().meta[0], 0.);
        assert_eq!(a.particles_uniform().meta[2], 2., "bound empty pool must not activate legacy shader");
        // Recently expired presses are discarded, not replayed.
        s.click_pulse.serial += 1;
        s.click_pulse.age_ms = Some(300);
        a.frame(&m(), &c, s, dt, 1.);
        assert_eq!(born(&a), 0);
        s.click_pulse.serial += 1;
        s.click_pulse.age_ms = Some(0);
        a.frame(&m(), &c, s, dt, 1.);
        assert!(born(&a) > 0);
    }
}

#[test]
#[cfg(all(windows, feature = "native-d3d11-test"))]
#[ignore = "Hardware D3D11: rendered click and empty-pool regression"]
fn native_terminal_click_sync() {
    use crate::renderer::Gpu;
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Terminal);
    c.enable_blink = false;
    let mut monitor = m();
    monitor.width = 640;
    monitor.height = 360;
    let mut a = Animation::new(109);
    let gpu = Gpu::new().expect("hardware D3D11");
    let mut t = gpu.offscreen_target(monitor.width, monitor.height).unwrap();
    let mut s = sample(0);
    s.stress = 1.;
    let dt = 1. / 60.;
    let mut f = a.frame(&monitor, &c, s, dt, 1.);
    for _ in 0..60 { f = a.frame(&monitor, &c, s, dt, 1.); }
    let look = look_for(&c, 2, Some(&a));
    let frame_no_edge = f;
    let empty = a.particles_uniform();
    assert_eq!(empty.meta[0], 0.);
    assert_eq!(empty.meta[2], 2.);
    gpu.set_particles(empty);
    gpu.draw_with_look(&mut t, &frame_no_edge, &look).unwrap();
    let bound = gpu.read_rgba(&t).unwrap();
    gpu.set_particles(&ParticleUniforms::default());
    gpu.draw_with_look(&mut t, &frame_no_edge, &look).unwrap();
    let legacy = gpu.read_rgba(&t).unwrap();
    assert!(bound != legacy, "bound empty pool must suppress legacy synthetic streams");
    s.click_pulse = crate::input::ClickPulse { serial: 1, age_ms: Some(0) };
    for _ in 0..24 { f = a.frame(&monitor, &c, s, dt, 1.); }
    assert!(a.particles_uniform().meta[0] > 0.);
    let look = look_for(&c, 2, Some(&a));
    gpu.set_particles(a.particles_uniform());
    gpu.draw_with_look(&mut t, &f, &look).unwrap();
    let flying = gpu.read_rgba(&t).unwrap();
    let mut no_particles = ParticleUniforms::default();
    no_particles.meta[2] = 2.;
    gpu.set_particles(&no_particles);
    gpu.draw_with_look(&mut t, &f, &look).unwrap();
    assert!(flying != gpu.read_rgba(&t).unwrap(), "actual clicked digits must be visible");
}
