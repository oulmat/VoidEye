use super::{IdleAnger, OriginalBlink};
use super::super::{smooth, Animation, Config, FrameUniforms, Preset, Sample};
use super::super::tests::{m, sample};
use std::time::Duration;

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
