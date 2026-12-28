//! Replay the release-polish/design_review fixed 12 s scenario. Unchanged goldens
//! originated in the native v0.1.1 Windows run; Void/Abyss were refreshed by the
//! native Windows examples/design_review.rs --dry-run (source 244009e) after
//! their intentional motion update. Tests CPU animation, not pixel or desktop parity.
use super::*;
use crate::{
    animation::{look_for, Animation},
    config,
    contracts::Design,
};
const WIDTH: u32 = 1280;
const HEIGHT: u32 = 720;
const STEP: u32 = 120;
const FPS: u32 = 24;
fn ease(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn cursor_xy(t: f32, dur: f32) -> [i32; 2] {
    // Calm -> single click center -> cardinal/diagonal sweeps -> burst center -> recovery/idle
    let p = if t < 2.6 {
        [0.5, 0.5]
    } else if t < 3.2 {
        let f = ease((t - 2.6) / 0.6);
        [0.5 - 0.46 * f, 0.5]
    } else if t < 3.8 {
        let f = ease((t - 3.2) / 0.6);
        [0.04 + 0.92 * f, 0.5]
    } else if t < 4.4 {
        let f = ease((t - 3.8) / 0.6);
        [0.96 - 0.46 * f, 0.5 - 0.46 * f]
    } else if t < 5.0 {
        let f = ease((t - 4.4) / 0.6);
        [0.5, 0.04 + 0.92 * f]
    } else if t < 5.7 {
        let f = ease((t - 5.0) / 0.7);
        [0.5 + 0.40 * f, 0.96 - 0.84 * f]
    } else if t < 6.4 {
        let f = ease((t - 5.7) / 0.7);
        [0.90 - 0.40 * f, 0.12 + 0.38 * f]
    } else if t < dur {
        [0.5, 0.5]
    } else {
        [0.5, 0.5]
    };
    [
        (p[0] * WIDTH as f32).round() as i32,
        (p[1] * HEIGHT as f32).round() as i32,
    ]
}

fn replay(builtin: Option<Design>, golden: &str, id: &str) {
    let mut lines = golden.lines();
    let header = lines.next().unwrap();
    let mut actual = format!("{header}\n");
    let mut c = Config::default();
    if let Some(d) = builtin {
        config::design(&mut c, d);
    } else {
        config::design(&mut c, Design::ALL[0]);
        c.eye_pack = Some("vesper".into());
    }
    c.size = 1.05;
    // Higher blink cadence so 12s proof reliably captures natural blinks
    c.blink_frequency = 2.1;
    config::validate(&mut c);

    let monitor = MonitorInfo {
        id: "design-review".into(),
        left: 0,
        top: 0,
        width: WIDTH,
        height: HEIGHT,
        refresh_hz: STEP,
        dpi: 96,
        primary: true,
    };
    let mut anim = Animation::new(1989);
    let origin = Instant::now();
    let mut cursor = Cursor::new(origin);
    let mut response = Response::default();
    // Single click at 1.2s + rapid click burst at 6.5..8.3s + recovery
    let click_times: Vec<u32> = std::iter::once(1200)
        .chain((0..12).map(|i| 6500 + i * 82))
        .chain((0..8).map(|i| 7620 + i * 82))
        .collect();
    let mut index = 0usize;

    let dur_f = 12u32 as f32;
    for n in 1..=(12u32 * STEP) {
        let t = n as f32 / STEP as f32;
        let ms = (t * 1000.).round() as u32;
        let start = index;
        while click_times.get(index).is_some_and(|&edge| edge <= ms) {
            index += 1;
        }
        let now = origin + Duration::from_secs_f32(t);
        for &press in &click_times[start..index] {
            response.press(press, c.click_recovery);
            cursor.last_motion = now;
        }
        let sample = Sample {
            stress: response.value(ms, &c),
            ..cursor.update(now, Some(cursor_xy(t, dur_f)))
        };
        let frame = anim.frame(&monitor, &c, sample, 1. / STEP as f32, 1.);
        if n % (STEP / FPS) == 0 {
            let l = look_for(&c, 2, Some(&anim));
            let f = frame;
            let fields = [
                (n / (STEP / FPS) - 1) as f32 / FPS as f32,
                f.motion[0],
                f.motion[1],
                f.motion[2],
                f.eye[3],
                f.shape[0],
                f.shape[3],
                f.clock[1],
                f.effects[2],
                l.geometry[3],
                l.material3[3].round(),
            ];
            let g: Vec<f32> = lines
                .next()
                .expect("missing golden frame")
                .split(',')
                .map(|s| s.parse().unwrap())
                .collect();
            assert_eq!(g.len(), fields.len());
            for (i, (a, b)) in fields.iter().zip(g.iter()).enumerate() {
                // Source CSV rounds to 4-5 decimals. Allow libc transcendentals to
                // differ by a few ULP on other targets; a genuine timestep matters.
                assert!(
                    (*a - *b).abs() < 0.0002,
                    "{id} at {n}/120 s column {i}: port {a}, native {b}"
                );
            }
            use std::fmt::Write;
            writeln!(
                actual,
                "{:.4},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.5},{:.0}",
                fields[0],
                fields[1],
                fields[2],
                fields[3],
                fields[4],
                fields[5],
                fields[6],
                fields[7],
                fields[8],
                fields[9],
                fields[10]
            )
            .unwrap();
        }
    }

    assert!(lines.next().is_none(), "extra golden frames for {id}");
    // Exact trace serialization on the same target as baseline generation.
    #[cfg(all(windows, target_arch = "x86_64", target_env = "gnu"))]
    assert_eq!(
        actual, golden,
        "native/port trace bytes must agree for {id}"
    );
}
macro_rules! check {
    ($test:ident,$d:expr,$name:literal) => {
        #[test]
        fn $test() {
            replay(
                $d,
                include_str!(concat!("../tests/data/", $name, ".csv")),
                $name,
            )
        }
    };
}
check!(native_trace_original, Some(Design::ALL[0]), "original");
check!(native_trace_crimson, Some(Design::ALL[1]), "crimson");
check!(native_trace_terminal, Some(Design::ALL[2]), "terminal");
check!(native_trace_void, Some(Design::ALL[3]), "void");
check!(native_trace_corrupted, Some(Design::ALL[4]), "corrupted");
check!(native_trace_abyss, Some(Design::ALL[5]), "abyss");
check!(native_trace_lacuna, Some(Design::ALL[6]), "lacuna");
check!(native_trace_noctiluca, Some(Design::ALL[7]), "noctiluca");
check!(native_trace_rubric, Some(Design::ALL[8]), "rubric");
check!(native_trace_vesper, None, "vesper");
