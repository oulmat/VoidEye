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
