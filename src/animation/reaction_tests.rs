use super::super::{look_for, Animation, Config, Preset};
use super::super::tests::{m, sample};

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
    s.click_pulse = crate::input::ClickPulse { serial: 1, age_ms: Some(0) };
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

fn pulse_train(times_s: &[f32], t: f32) -> f32 {
    let mut energy = 0.0f32;
    let mut attack = 0.0f32;
    let mut last_t = 0.0f32;
    for &ct in times_s {
        if ct > t {
            break;
        }
        let dt = (ct - last_t).max(0.0);
        energy *= (-dt / 0.64).exp();
        attack *= (-dt / 0.033).exp();
        let impulse = (2.0 - energy).clamp(0.0, 0.245);
        energy += impulse;
        attack += impulse;
        last_t = ct;
    }
    let dt = (t - last_t).max(0.0);
    (energy * (-dt / 0.64).exp() - attack * (-dt / 0.033).exp()).clamp(0.0, 1.0)
}

#[test]
fn void_click_train_builds_to_singularity_and_returns_to_idle() {
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Void);
    for (hz, spacing) in [(30, 0.15), (60, 0.10), (120, 0.08), (144, 0.12)] {
        let mut peaks = Vec::new();
        for count in 1..=10 {
            let mut a = Animation::new(72);
            let mut s = sample(0);
            let times: Vec<_> = (0..count).map(|i| i as f32 * spacing).collect();
            let mut prev = 0.0_f32;
            let mut peak = 0.0_f32;
            let mut heat = 0.0_f32;
            let dt = 1. / hz as f32;
            for i in 1..=hz * 12 {
                s.stress = pulse_train(&times, i as f32 * dt);
                let f = a.frame(&m(), &c, s, dt, 1.);
                let g = f.clock[1];
                assert!((g - prev).abs() < 4. * dt);
                if i as f32 * dt < times[count - 1] {
                    assert!(g >= prev - 0.001);
                }
                prev = g;
                peak = peak.max(g);
                heat = heat.max(f.shape[3]);
            }
            assert_eq!([prev, a.reaction.env, a.reaction.lag], [0.; 3]);
            if count == 1 {
                assert!(heat < 0.18);
            }
            peaks.push(peak);
        }
        eprintln!("{hz} Hz, {spacing} s between presses: {peaks:.3?}");
        assert!(peaks[..7].windows(2).all(|p| p[1] > p[0] + 0.06));
        assert!((0.12..0.17).contains(&peaks[0]));
        assert!((0.52..0.65).contains(&peaks[3]));
        assert!((0.80..0.95).contains(&peaks[5]));
        assert!(peaks[6..].iter().all(|&g| g >= 0.97));
    }
}

#[test]
fn abyss_single_click_is_shorter_and_partial_while_rapid_clicks_engulf_with_inertia() {
    use super::AbyssStage;
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Abyss);
    c.enable_micro = false;
    c.enable_blink = false;

    // 1. Single click: partial portal, shorter cycle, brakes -> impact -> calm
    let mut a = Animation::new(101);
    let mut single_peak_portal = 0.0f32;
    let mut single_peak_speed = 0.0f32;
    let mut saw_brake = false;
    let mut saw_impact = false;
    let mut recovered_at = None;
    let clicks = [0.05f32];
    for step in 0..360 {
        let t = step as f32 / 60.0;
        let mut s = sample(0);
        s.stress = pulse_train(&clicks, t);
        let f = a.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        single_peak_portal = single_peak_portal.max(f.shape[3]);
        single_peak_speed = single_peak_speed.max(f.shape[0]);
        if f.clock[1] < -0.02 {
            saw_brake = true;
        }
        if f.clock[1] > 0.02 {
            saw_impact = true;
        }
        if step > 90 && recovered_at.is_none() && a.reaction.abyss.stage == AbyssStage::Calm {
            recovered_at = Some(t);
        }
    }
    assert!(
        (0.11..0.32).contains(&single_peak_portal),
        "single click should be modest partial portal, got {single_peak_portal}"
    );
    assert!(single_peak_speed > 0.05 && single_peak_speed < 0.35);
    assert!(saw_brake, "single click should include short braking phase");
    assert!(saw_impact, "single click should include impact phase");
    assert!(
        recovered_at.is_some_and(|t| t < 3.5),
        "single click should recover quickly, got {recovered_at:?}"
    );

    // 1b. Five rapid clicks (115 ms) must stay clearly partial, not fullscreen
    let mut a5 = Animation::new(103);
    let five: Vec<f32> = (0..5).map(|i| 0.05 + i as f32 * 0.115).collect();
    let mut max_p5 = 0.0f32;
    for step in 0..160 {
        let mut s = sample(0);
        s.stress = pulse_train(&five, step as f32 / 60.0);
        max_p5 = max_p5.max(a5.frame(&m(), &c, s, 1.0 / 60.0, 1.0).shape[3]);
    }
    assert!(
        (0.45..0.72).contains(&max_p5),
        "5 rapid clicks should open partially without fullscreen immersion, got {max_p5}"
    );

    // 1c. Ten rare clicks (800 ms spacing) must decay smoothly and never engulf screen
    let mut a_rare = Animation::new(104);
    let rare: Vec<f32> = (0..10).map(|i| 0.05 + i as f32 * 0.80).collect();
    let mut max_rare = 0.0f32;
    for step in 0..600 {
        let mut s = sample(0);
        s.stress = pulse_train(&rare, step as f32 / 60.0);
        max_rare = max_rare.max(a_rare.frame(&m(), &c, s, 1.0 / 60.0, 1.0).shape[3]);
    }
    assert!(
        max_rare < 0.35,
        "rare clicks should decay instead of entering fullscreen tunnel, got {max_rare}"
    );

    // 2. Rapid click train (8-12 clicks): gradual inertia buildup to full immersion, monotonic depth, full cycle
    let mut a = Animation::new(102);
    let rapid: Vec<f32> = (0..12).map(|i| 0.05 + i as f32 * 0.105).collect();
    let mut prev_depth = 0.0f64;
    let mut max_portal = 0.0f32;
    let mut max_speed = 0.0f32;
    let mut max_fall_cam = 0.0f32;
    let mut max_impact_cam = 0.0f32;
    let mut seen_brake = false;
    let mut seen_impact = false;
    let mut seen_recover = false;
    let mut returned_calm = false;
    let mut portal_after_1 = 0.0f32;
    let mut portal_after_3 = 0.0f32;
    let mut final_frame = crate::contracts::FrameUniforms::default();
    for step in 0..460 {
        let t = step as f32 / 60.0;
        let mut s = sample(0);
        s.stress = pulse_train(&rapid, t);
        let f = a.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        final_frame = f;
        let depth = a.reaction.abyss.depth;
        assert!(depth >= prev_depth - 1e-6, "depth must never restart/jump backwards");
        prev_depth = depth;
        max_portal = max_portal.max(f.shape[3]);
        max_speed = max_speed.max(f.shape[0]);
        if (t - 0.16).abs() < 0.01 {
            portal_after_1 = f.shape[3];
        }
        if (t - 0.37).abs() < 0.01 {
            portal_after_3 = f.shape[3];
        }
        let cam_mag = (f.eye[0] - c.position[0]).hypot(f.eye[1] - c.position[1]);
        assert!(cam_mag < 0.08, "camera shake must stay controlled: {cam_mag}");
        match a.reaction.abyss.stage {
            AbyssStage::Falling => max_fall_cam = max_fall_cam.max(cam_mag),
            AbyssStage::Braking => {
                seen_brake = true;
                assert!(f.clock[1] <= 0.0);
            }
            AbyssStage::Impact => {
                seen_impact = true;
                assert!(f.clock[1] > 0.0);
                max_impact_cam = max_impact_cam.max(cam_mag);
            }
            AbyssStage::Recovering => seen_recover = true,
            AbyssStage::Calm if seen_recover => returned_calm = true,
            _ => {}
        }
    }
    assert!(
        portal_after_1 < portal_after_3 && portal_after_3 < max_portal,
        "portal must build gradually: {portal_after_1} < {portal_after_3} < {max_portal}"
    );
    assert!(max_portal >= 0.94, "rapid clicks must engulf full screen: {max_portal}");
    assert!(max_speed >= 0.88, "rapid clicks must reach high speed: {max_speed}");
    assert!(seen_brake && seen_impact && seen_recover && returned_calm);
    assert_eq!(final_frame.shape[3], 0.0);
    assert_eq!(final_frame.shape[0], 0.0);
    assert_eq!(final_frame.clock[1], 0.0);
    assert_eq!(final_frame.eye[0], c.position[0]);
    assert_eq!(final_frame.eye[1], c.position[1]);
    assert!(
        max_impact_cam > max_fall_cam,
        "impact jolt ({max_impact_cam}) should exceed fall vibration ({max_fall_cam})"
    );
    assert!(prev_depth > 8.0, "deep continuous vertical travel expected: {prev_depth}");
}

#[test]
fn abyss_reclick_during_recovery_and_impact_resumes_flight_seamlessly() {
    use super::AbyssStage;
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Abyss);
    c.enable_micro = false;
    c.enable_blink = false;

    // Re-click mid-recovery
    let mut a = Animation::new(201);
    let mut s = sample(0);
    s.stress = 1.0;
    for _ in 0..90 {
        a.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
    }
    s.stress = 0.0;
    let mut mid_rec_portal = 0.0f32;
    for _ in 0..180 {
        let f = a.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        if a.reaction.abyss.stage == AbyssStage::Recovering && f.shape[3] < 0.62 && f.shape[3] > 0.25 {
            mid_rec_portal = f.shape[3];
            break;
        }
    }
    assert!(
        (0.25..0.62).contains(&mid_rec_portal),
        "failed to reach mid-recovery window: {mid_rec_portal}"
    );
    let depth_before = a.reaction.abyss.depth;
    let mut resumed_peak = mid_rec_portal;
    let mut min_after = mid_rec_portal;
    for step in 0..36 {
        let t = step as f32 / 60.0;
        s.stress = pulse_train(&[0.0, 0.08, 0.16, 0.24], t);
        let f = a.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        assert!(a.reaction.abyss.depth >= depth_before - 1e-6);
        resumed_peak = resumed_peak.max(f.shape[3]);
        min_after = min_after.min(f.shape[3]);
    }
    assert_eq!(a.reaction.abyss.stage, AbyssStage::Falling);
    assert!(min_after > 0.20, "re-click during recovery must not collapse to calm: {min_after}");
    assert!(resumed_peak > mid_rec_portal + 0.10, "re-click must climb smoothly: {resumed_peak} vs {mid_rec_portal}");

    // Re-click mid-impact
    let mut b = Animation::new(202);
    s.stress = 1.0;
    for _ in 0..75 {
        b.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
    }
    s.stress = 0.0;
    let mut hit_impact = false;
    for _ in 0..90 {
        b.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        if b.reaction.abyss.stage == AbyssStage::Impact {
            hit_impact = true;
            break;
        }
    }
    assert!(hit_impact);
    let d0 = b.reaction.abyss.depth;
    for step in 0..30 {
        s.stress = pulse_train(&[0.0, 0.09, 0.18], step as f32 / 60.0);
        let f = b.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        assert!(f.shape[3].is_finite() && f.shape[0].is_finite() && f.clock[1].is_finite());
        assert!(b.reaction.abyss.depth >= d0 - 1e-6);
    }
    assert_eq!(b.reaction.abyss.stage, AbyssStage::Falling);
}

#[test]
fn abyss_design_switch_and_gates_reset_cleanly() {
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Abyss);
    c.enable_micro = false;
    c.enable_blink = false;
    let mut a = Animation::new(301);
    let mut s = sample(0);
    s.xy = [1500, 380];
    s.stress = 1.0;
    for _ in 0..60 {
        a.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
    }
    let gaze_before = [a.gaze[0].p, a.gaze[1].p];
    assert!(a.reaction.abyss.portal > 0.8);

    // Switch to Void and Original -> all Abyss state resets cleanly, gaze persists
    for target_preset in [Preset::Void, Preset::Original] {
        let mut switched_c = c.clone();
        crate::config::preset(&mut switched_c, target_preset);
        let mut a2 = Animation::new(301);
        for _ in 0..60 {
            a2.frame(&m(), &c, s, 1.0 / 60.0, 1.0);
        }
        s.stress = 0.0;
        let f = a2.frame(&m(), &switched_c, s, 1.0 / 60.0, 1.0);
        assert_eq!(a2.reaction.abyss.portal, 0.0);
        assert_eq!(a2.reaction.abyss.speed, 0.0);
        assert_eq!(a2.reaction.abyss.depth, 0.0);
        assert_eq!(f.clock[1], 0.0);
        assert_eq!(f.eye[0], switched_c.position[0]);
        assert_eq!(f.eye[1], switched_c.position[1]);
        assert!((f.motion[0] - gaze_before[0]).abs() < 0.08);
        s.stress = 1.0;
    }

    // react_clicks = false gates everything
    let mut no_react = c.clone();
    no_react.react_clicks = false;
    let f = a.frame(&m(), &no_react, s, 1.0 / 60.0, 1.0);
    assert_eq!(f.shape[3], 0.0);
    assert_eq!(f.shape[0], 0.0);
    assert_eq!(f.clock[1], 0.0);
    assert_eq!(f.eye[0], no_react.position[0]);
    assert_eq!(f.eye[1], no_react.position[1]);

    // click_shake = 0 keeps eye strictly locked at center even during impact
    let mut no_shake = c.clone();
    no_shake.click_shake = 0.0;
    let mut a3 = Animation::new(303);
    s.stress = 1.0;
    for _ in 0..60 {
        let f = a3.frame(&m(), &no_shake, s, 1.0 / 60.0, 1.0);
        assert_eq!(f.eye[0], no_shake.position[0]);
        assert_eq!(f.eye[1], no_shake.position[1]);
    }
    s.stress = 0.0;
    for _ in 0..90 {
        let f = a3.frame(&m(), &no_shake, s, 1.0 / 60.0, 1.0);
        assert_eq!(f.eye[0], no_shake.position[0]);
        assert_eq!(f.eye[1], no_shake.position[1]);
    }

    // Deep sleep shuts Abyss cleanly
    let mut a4 = Animation::new(304);
    let mut sleep_s = sample(300);
    sleep_s.stress = 1.0;
    for _ in 0..180 {
        a4.frame(&m(), &c, sleep_s, 0.1, 1.0);
    }
    let f_sleep = a4.frame(&m(), &c, sleep_s, 0.1, 1.0);
    assert_eq!(f_sleep.shape[3], 0.0);
    assert_eq!(f_sleep.clock[1], 0.0);
}

#[test]
fn abyss_timing_is_independent_of_refresh_rate() {
    use super::AbyssStage;
    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Abyss);
    c.enable_micro = false;
    c.enable_blink = false;

    for (label, clicks, dur_s) in [
        ("single", vec![0.05f32], 3.0f32),
        ("rapid", (0..10).map(|i| 0.05 + i as f32 * 0.105).collect::<Vec<_>>(), 3.2f32),
    ] {
        let mut peaks_p = Vec::new();
        let mut peaks_s = Vec::new();
        let mut impact_t = Vec::new();
        for hz in [30u32, 60, 120, 144] {
            let mut a = Animation::new(401);
            let mut mp = 0.0f32;
            let mut ms = 0.0f32;
            let mut it = None;
            let total = (dur_s * hz as f32) as usize;
            for step in 0..=total {
                let t = step as f32 / hz as f32;
                let mut s = sample(0);
                s.stress = pulse_train(&clicks, t);
                let f = a.frame(&m(), &c, s, 1.0 / hz as f32, 1.0);
                mp = mp.max(f.shape[3]);
                ms = ms.max(f.shape[0]);
                if it.is_none() && a.reaction.abyss.stage == AbyssStage::Impact {
                    it = Some(t);
                }
            }
            peaks_p.push(mp);
            peaks_s.push(ms);
            impact_t.push(it.expect("should reach impact"));
        }
        let span = |v: &[f32]| v.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - v.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(span(&peaks_p) < 0.09, "{label} portal span too large: {peaks_p:?}");
        assert!(span(&peaks_s) < 0.09, "{label} speed span too large: {peaks_s:?}");
        assert!(span(&impact_t) < 0.14, "{label} impact onset span too large: {impact_t:?}");
    }
}

#[cfg(all(windows, feature = "native-d3d11-test"))]
#[test]
#[ignore = "Hardware D3D11 full-cycle preview capture for Abyss infinite fall"]
fn abyss_infinite_fall_gpu_preview() {
    use super::AbyssStage;
    use crate::renderer::Gpu;
    use std::time::Instant;

    let gpu = Gpu::new().expect("hardware D3D11 required for preview");
    let (w, h) = (1920u32, 1080u32);
    let mut target = gpu.offscreen_target(w, h).unwrap();
    let mon = crate::contracts::MonitorInfo {
        id: "preview".into(),
        left: 0,
        top: 0,
        width: w,
        height: h,
        refresh_hz: 60,
        dpi: 96,
        primary: true,
    };
    let dir = std::env::current_dir().unwrap().join("qa-artifacts/abyss-preview");
    std::fs::create_dir_all(&dir).unwrap();

    let mut c = Config::default();
    crate::config::preset(&mut c, Preset::Abyss);
    c.enable_blink = false;
    c.enable_micro = false;

    let mut anim = Animation::new(777);
    let mut s = sample(0);
    s.xy = [960, 540];

    let lit_exterior = |bytes: &[u8]| -> usize {
        let sc = c.size * h as f32;
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let (hx, hy) = (0.66 * sc + 4.0, 0.44 * sc + 4.0);
        let mut count = 0usize;
        for y in 0..h as usize {
            let dy = (y as f32 + 0.5 - cy).abs();
            for x in 0..w as usize {
                let dx = (x as f32 + 0.5 - cx).abs();
                if dx > hx || dy > hy {
                    let i = (y * w as usize + x) * 4;
                    if bytes[i] > 0 || bytes[i + 1] > 0 || bytes[i + 2] > 0 {
                        count += 1;
                    }
                }
            }
        }
        count
    };
    let corner_luma = |bytes: &[u8]| -> Vec<u8> {
        [(8usize, 8usize), (w as usize - 9, 8), (8, h as usize - 9), (w as usize - 9, h as usize - 9)]
            .into_iter()
            .map(|(x, y)| {
                let i = (y * w as usize + x) * 4;
                bytes[i].max(bytes[i + 1]).max(bytes[i + 2])
            })
            .collect()
    };
    let center_max = |bytes: &[u8]| -> u8 {
        let mut m = 0u8;
        for y in (h as usize / 2 - 12)..=(h as usize / 2 + 12) {
            for x in (w as usize / 2 - 12)..=(w as usize / 2 + 12) {
                let i = (y * w as usize + x) * 4;
                m = m.max(bytes[i]).max(bytes[i + 1]).max(bytes[i + 2]);
            }
        }
        m
    };
    let core_min = |bytes: &[u8]| -> u8 {
        let mut m = 255u8;
        for y in (h as usize / 2 - 90)..=(h as usize / 2 + 90) {
            for x in (w as usize / 2 - 120)..=(w as usize / 2 + 120) {
                let i = (y * w as usize + x) * 4;
                m = m.min(bytes[i].max(bytes[i + 1]).max(bytes[i + 2]));
            }
        }
        m
    };
    let total_lit = |bytes: &[u8]| -> usize {
        bytes.chunks_exact(4).filter(|p| p[0] > 4 || p[1] > 4 || p[2] > 4).count()
    };
    let capture = |name: &str, anim: &Animation, f: &crate::contracts::FrameUniforms, c: &Config, gpu: &Gpu, target: &mut crate::renderer::Target| -> (Vec<u8>, serde_json::Value) {
        let look = look_for(c, 2, Some(anim));
        gpu.draw_with_look(target, f, &look).unwrap();
        let bytes = gpu.read_rgba(target).unwrap();
        std::fs::write(dir.join(format!("{name}.rgba")), &bytes).unwrap();
        let meta = serde_json::json!({
            "name": name,
            "stage": format!("{:?}", anim.reaction.abyss.stage),
            "portal": f.shape[3],
            "speed": f.shape[0],
            "clock_fx": f.clock[1],
            "depth": anim.reaction.abyss.depth,
            "eye": f.eye,
            "ext_lit": lit_exterior(&bytes),
            "total_lit": total_lit(&bytes),
            "corners": corner_luma(&bytes),
            "center_max_rgb": center_max(&bytes),
            "core_min_rgb": core_min(&bytes),
        });
        (bytes, meta)
    };

    let mut metas = Vec::new();
    // 01: Calm
    s.stress = 0.0;
    let mut f = anim.frame(&mon, &c, s, 0.0, 1.0);
    for _ in 0..10 {
        f = anim.frame(&mon, &c, s, 1.0 / 60.0, 1.0);
    }
    let (_, m01) = capture("01_calm", &anim, &f, &c, &gpu, &mut target);
    assert_eq!(m01["ext_lit"].as_u64().unwrap(), 0, "calm must stay inside scissor");
    metas.push(m01);

    // 02: Single click peak (partial portal, corners still black)
    let single = [0.0f32];
    for step in 0..22 {
        s.stress = pulse_train(&single, step as f32 / 60.0);
        f = anim.frame(&mon, &c, s, 1.0 / 60.0, 1.0);
    }
    let (_, m02) = capture("02_single_click", &anim, &f, &c, &gpu, &mut target);
    assert!(m02["total_lit"].as_u64().unwrap() > metas[0]["total_lit"].as_u64().unwrap());
    assert!(
        m02["corners"].as_array().unwrap().iter().all(|v| v.as_u64().unwrap() < 4),
        "single click corners should stay dark: {}",
        m02["corners"]
    );
    metas.push(m02);

    // Let single click finish cleanly
    for step in 22..210 {
        s.stress = pulse_train(&single, step as f32 / 60.0);
        let _ = anim.frame(&mon, &c, s, 1.0 / 60.0, 1.0);
    }
    assert_eq!(anim.reaction.abyss.stage, AbyssStage::Calm);

    // 03..06: Rapid click series -> gradual buildup -> full immersion -> deep continuous plunge
    let rapid: Vec<f32> = (0..14).map(|i| i as f32 * 0.10).collect();
    let mut step = 0usize;
    let run_until = |target_step: usize, anim: &mut Animation, s: &mut super::super::Sample, step: &mut usize| {
        let mut lf = crate::contracts::FrameUniforms::default();
        while *step <= target_step {
            s.stress = pulse_train(&rapid, *step as f32 / 60.0);
            lf = anim.frame(&mon, &c, *s, 1.0 / 60.0, 1.0);
            *step += 1;
        }
        lf
    };
    f = run_until(31, &mut anim, &mut s, &mut step); // ~5 rapid clicks (must still be partial!)
    let (_, m03) = capture("03_buildup_5clicks", &anim, &f, &c, &gpu, &mut target);
    assert!(
        m03["corners"].as_array().unwrap().iter().all(|v| v.as_u64().unwrap() < 4),
        "5 rapid clicks must NOT enter fullscreen yet: {}",
        m03["corners"]
    );
    metas.push(m03);
    f = run_until(45, &mut anim, &mut s, &mut step); // ~7-8 clicks opening to edges
    metas.push(capture("04_buildup_8clicks", &anim, &f, &c, &gpu, &mut target).1);
    f = run_until(72, &mut anim, &mut s, &mut step); // ~10+ clicks full immersion
    let (bytes_full_a, m05) = capture("05_full_immersion_a", &anim, &f, &c, &gpu, &mut target);
    assert!(
        m05["corners"].as_array().unwrap().iter().all(|v| v.as_u64().unwrap() > 0),
        "full immersion must fill all 4 corners: {}",
        m05["corners"]
    );
    assert!(
        m05["core_min_rgb"].as_u64().unwrap() < 8,
        "bottomless dark core must stay pure dark: {}",
        m05["core_min_rgb"]
    );
    metas.push(m05);

    f = run_until(102, &mut anim, &mut s, &mut step); // 0.5s deeper fall
    let (bytes_full_b, m06) = capture("06_full_immersion_b", &anim, &f, &c, &gpu, &mut target);
    let diff_ab: usize = bytes_full_a.chunks_exact(4).zip(bytes_full_b.chunks_exact(4))
        .filter(|(a, b)| a[0].abs_diff(b[0]) > 4 || a[1].abs_diff(b[1]) > 4 || a[2].abs_diff(b[2]) > 4)
        .count();
    assert!(diff_ab > 20_000, "tunnel should show continuous motion: {diff_ab}");
    metas.push(m06);

    // 07..11: Stop clicking -> Braking -> Impact Peak -> Mid-Recovery -> Late Recovery (original eye) -> Restored Calm
    let mut pre_impact = bytes_full_b;
    let mut cap_brake = false;
    let mut cap_impact_peak = false;
    let mut cap_mid_rec = false;
    let mut cap_late_rec = false;
    let mut cap_calm = false;
    let mut impact_diff = 0usize;
    let calm_lit = metas[0]["total_lit"].as_u64().unwrap();
    for extra in 0..380 {
        s.stress = pulse_train(&rapid, (step + extra) as f32 / 60.0);
        f = anim.frame(&mon, &c, s, 1.0 / 60.0, 1.0);
        if !cap_brake && anim.reaction.abyss.stage == AbyssStage::Braking && f.clock[1] < -0.35 {
            let (b, m) = capture("07_braking", &anim, &f, &c, &gpu, &mut target);
            pre_impact = b;
            metas.push(m);
            cap_brake = true;
        }
        if !cap_impact_peak && anim.reaction.abyss.stage == AbyssStage::Impact && f.clock[1] >= 0.22 {
            let (b, m) = capture("08_impact_peak", &anim, &f, &c, &gpu, &mut target);
            impact_diff = pre_impact.chunks_exact(4).zip(b.chunks_exact(4))
                .filter(|(a, b)| a[0].abs_diff(b[0]) > 10 || a[1].abs_diff(b[1]) > 10 || a[2].abs_diff(b[2]) > 10)
                .count();
            assert!(impact_diff > 40_000, "impact wave must visibly deform screen: {impact_diff}");
            metas.push(m);
            cap_impact_peak = true;
        }
        if !cap_mid_rec && anim.reaction.abyss.stage == AbyssStage::Recovering && f.shape[3] < 0.40 {
            metas.push(capture("09_recovery_mid", &anim, &f, &c, &gpu, &mut target).1);
            cap_mid_rec = true;
        }
        if !cap_late_rec && anim.reaction.abyss.stage == AbyssStage::Recovering && f.shape[3] < 0.16 {
            let (_, m) = capture("10_recovery_original_eye", &anim, &f, &c, &gpu, &mut target);
            assert!(
                m["corners"].as_array().unwrap().iter().all(|v| v.as_u64().unwrap() < 4),
                "late recovery corners should be black: {}",
                m["corners"]
            );
            metas.push(m);
            cap_late_rec = true;
        }
        if cap_late_rec && !cap_calm && anim.reaction.abyss.stage == AbyssStage::Calm {
            let (_, m) = capture("11_restored_calm", &anim, &f, &c, &gpu, &mut target);
            assert_eq!(m["ext_lit"].as_u64().unwrap(), 0, "restored calm must stay inside scissor");
            let restored_lit = m["total_lit"].as_u64().unwrap();
            let lit_delta = restored_lit.abs_diff(calm_lit);
            assert!(
                lit_delta < calm_lit / 10,
                "restored calm must match original Abyss eye ({restored_lit} vs {calm_lit})"
            );
            metas.push(m);
            cap_calm = true;
            break;
        }
    }
    assert!(cap_brake && cap_impact_peak && cap_mid_rec && cap_late_rec && cap_calm);

    // 12: Switch design to Void -> clean reset
    let mut void_c = c.clone();
    crate::config::preset(&mut void_c, Preset::Void);
    s.stress = 0.0;
    f = anim.frame(&mon, &void_c, s, 1.0 / 60.0, 1.0);
    let (_, m12) = capture("12_switch_void", &anim, &f, &void_c, &gpu, &mut target);
    assert_eq!(m12["ext_lit"].as_u64().unwrap(), 0, "switched calm Void must stay inside scissor");
    metas.push(m12);

    // Hardware FPS benchmark over 180 full-immersion 1920x1080 frames
    let mut bench_anim = Animation::new(888);
    let mut bs = sample(0);
    bs.stress = 1.0;
    for _ in 0..70 {
        bench_anim.frame(&mon, &c, bs, 1.0 / 60.0, 1.0);
    }
    let bf = bench_anim.frame(&mon, &c, bs, 1.0 / 60.0, 1.0);
    let bl = look_for(&c, 2, Some(&bench_anim));
    gpu.draw_with_look(&mut target, &bf, &bl).unwrap();
    drop(gpu.read_rgba(&target).unwrap());
    let t0 = Instant::now();
    for _ in 0..180 {
        let bf = bench_anim.frame(&mon, &c, bs, 1.0 / 60.0, 1.0);
        let bl = look_for(&c, 2, Some(&bench_anim));
        gpu.draw_with_look(&mut target, &bf, &bl).unwrap();
    }
    drop(gpu.read_rgba(&target).unwrap());
    let elapsed = t0.elapsed().as_secs_f64();
    let fps = 180.0 / elapsed;

    let report = serde_json::json!({
        "adapter": gpu.adapter_name(),
        "width": w,
        "height": h,
        "full_immersion_fps": fps,
        "mean_frame_ms": 1000.0 / fps,
        "elapsed_s": elapsed,
        "flow_diff_pixels": diff_ab,
        "impact_diff_pixels": impact_diff,
        "frames": metas,
    });
    let json_text = serde_json::to_string_pretty(&report).unwrap();
    std::fs::write(dir.join("metrics.json"), &json_text).unwrap();
    println!("{json_text}");
}
