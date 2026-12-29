//! Noninteractive diagnostics; neither entry point touches the user's desktop or prefs.
use crate::{
    animation::Animation,
    config,
    contracts::{Config, Design, LookUniforms, MaterialMode, MonitorInfo},
    input::Sample,
    renderer::Gpu,
    Mode, Options,
};
use serde_json::{json, Value};
use std::time::{Duration, Instant};
pub fn run(o: &Options) -> Result<(), String> {
    let value = if o.mode == Mode::SelfTest {
        if let Some(id) = &o.eye_pack {
            check_pack(o, id)?
        } else {
            self_test()?
        }
    } else {
        benchmark(o)?
    };
    let result = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    if let Some(p) = o.report.as_deref() {
        config::atomic_write(p, result.as_bytes())
            .map_err(|e| format!("Could not save report: {e}"))?
    }
    println!("{result}");
    Ok(())
}
fn monitor(w: u32, h: u32, hz: u32) -> MonitorInfo {
    MonitorInfo {
        id: "offscreen".into(),
        left: 0,
        top: 0,
        width: w,
        height: h,
        refresh_hz: hz,
        dpi: 96,
        primary: true,
    }
}
fn sample(m: &MonitorInfo, t: f32) -> Sample {
    Sample {
        xy: [
            ((0.5 + 0.32 * (t * 0.9).sin()) * m.width as f32) as i32,
            ((0.5 + 0.21 * (t * 0.7).cos()) * m.height as f32) as i32,
        ],
        speed: 0.19,
        idle: Duration::ZERO,
        known: true,
        stress: 0.,
        click_pulse: crate::input::ClickPulse::default(),
    }
}
fn pixel_info(bytes: &[u8]) -> (u64, usize) {
    let mut hash = 0xcbf29ce484222325u64;
    let mut lit = 0;
    for pixel in bytes.chunks_exact(4) {
        if pixel[..3].iter().any(|&v| v > 8) {
            lit += 1;
        }
        for x in &pixel[..3] {
            hash = (hash ^ (*x as u64)).wrapping_mul(0x100000001b3);
        }
    }
    (hash, lit)
}
fn check_pack(o: &Options, id: &str) -> Result<Value, String> {
    let dir = match &o.config_dir {
        Some(d) => d.clone(),
        None => std::env::current_exe()
            .map_err(|e| e.to_string())?
            .parent()
            .ok_or("Missing executable folder")?
            .to_owned(),
    };
    let pack = crate::eye_packs::Packs::new(dir);
    let src = pack.source(id)?;
    let (gpu, driver) = match Gpu::from_hlsl(&src, false) {
        Ok(g) => (g, "hardware"),
        Err(first) => (
            Gpu::from_hlsl(&src, true).map_err(|e| format!("Hardware: {first}; fallback: {e}"))?,
            "warp",
        ),
    };
    let m = monitor(640, 360, 60);
    let mut target = gpu.offscreen_target(m.width, m.height)?;
    let mut anim = Animation::new(1989);
    let c = Config::default();
    let frame = anim.frame(&m, &c, sample(&m, 0.), 0.01, 1.);
    gpu.draw_with_look(&mut target, &frame, &LookUniforms::from_config(&c))?;
    let bytes = gpu.read_rgba(&target)?;
    if bytes.len() != m.width as usize * m.height as usize * 4 {
        return Err("Incomplete GPU readback".into());
    }
    let (hash, lit) = pixel_info(&bytes);
    Ok(
        json!({"success":true,"mode":"eye-pack-test","id":id,"driver":driver,"adapter":gpu.adapter_name(),"width":m.width,"height":m.height,"lit_pixels":lit,"fingerprint":format!("{hash:016x}")}),
    )
}
fn self_test() -> Result<Value, String> {
    let (mut gpu, driver) = match Gpu::new() {
        Ok(g) => (g, "hardware"),
        Err(first) => (
            Gpu::new_with_warp(true).map_err(|e| format!("Hardware: {first}; fallback: {e}"))?,
            "warp",
        ),
    };
    let m = monitor(640, 360, 60);
    let mut t = gpu.offscreen_target(m.width, m.height)?;
    let mut entries = Vec::new();
    let mut hashes = std::collections::BTreeSet::new();
    for p in Design::ALL {
        gpu.select(Some(p), None)?;
        let mut a = Animation::new(1989);
        let mut c = Config::default();
        config::design(&mut c, p);
        let mut f = Default::default();
        for n in 0..28 {
            f = a.frame(&m, &c, sample(&m, n as f32 / 60.), 1. / 60., 1.)
        }
        let mut look = LookUniforms::from_config(&c);
        look.material0[0] = MaterialMode::Native as u32 as f32;
        gpu.draw_with_look(&mut t, &f, &look)?;
        let bytes = gpu.read_rgba(&t)?;
        if bytes.len() != m.width as usize * m.height as usize * 4 {
            return Err("Incomplete GPU readback".into());
        }
        let (hash, lit) = pixel_info(&bytes);
        if lit < 100 || lit >= m.width as usize * m.height as usize {
            return Err(format!(
                "{}: frame lacks eye or background (lit={lit})",
                p.name
            ));
        }
        if !hashes.insert(hash) {
            return Err(format!("{} duplicates a previous preset", p.name));
        }
        // The shipped EXE should expose *working* material controls on every built-in.
        // Fixed frame/time/target isolate these readbacks from idle animation and input.
        let mut material_hashes = vec![hash];
        for mode in [MaterialMode::Ascii, MaterialMode::Braille] {
            look.material0[0] = mode as u32 as f32;
            gpu.draw_with_look(&mut t, &f, &look)?;
            let (variant, _) = pixel_info(&gpu.read_rgba(&t)?);
            if material_hashes.contains(&variant) {
                return Err(format!(
                    "{}: {} has no distinct rendering",
                    p.name,
                    mode.name()
                ));
            }
            material_hashes.push(variant);
        }
        entries.push(json!({"preset":p.name,"lit_pixels":lit,"fingerprint":format!("{hash:016x}"),
            "ascii":format!("{:016x}",material_hashes[1]),"braille":format!("{:016x}",material_hashes[2])}));
    }
    Ok(
        json!({"success":true,"mode":"self-test","driver":driver,"adapter":gpu.adapter_name(),"width":m.width,"height":m.height,"presets":entries}),
    )
}
fn benchmark(o: &Options) -> Result<Value, String> {
    let gpu = Gpu::new()?;
    let m = monitor(o.width, o.height, o.fps);
    let mut t = gpu.offscreen_target(m.width, m.height)?;
    let mut a = Animation::new(137);
    let c = Config::default();
    let look = LookUniforms::from_config(&c);
    let dur = o.duration.unwrap_or(Duration::from_secs(12));
    let frame = Duration::from_secs_f64(1. / o.fps as f64);
    // Warm up outside the measured interval and fence once. Paused measurements create
    // a real target just as the resident app would, but submit exactly zero frames.
    let warm = a.frame(&m, &c, sample(&m, 0.), 0., 1.);
    gpu.draw_with_look(&mut t, &warm, &look)?;
    drop(gpu.read_rgba(&t)?);
    let start = Instant::now();
    let until = start + dur;
    let mut last = start;
    let mut next = start;
    let mut n = 0u64;
    let mut work = Duration::ZERO;
    while Instant::now() < until {
        if o.paused {
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
            continue;
        }
        let now = Instant::now();
        if now < next {
            std::thread::sleep(next.min(until) - now);
            continue;
        }
        let f = a.frame(
            &m,
            &c,
            sample(&m, (now - start).as_secs_f32()),
            (now - last).as_secs_f32(),
            1.,
        );
        last = now;
        gpu.draw_with_look(&mut t, &f, &look)?;
        work += now.elapsed();
        n += 1;
        next += frame;
        if next <= now {
            next = now + frame
        }
    }
    let bytes = gpu.read_rgba(&t)?;
    let sec = start.elapsed().as_secs_f64();
    let (h, lit) = pixel_info(&bytes);
    Ok(
        json!({"success":true,"mode":"benchmark","driver":"hardware","adapter":gpu.adapter_name(),"target":"offscreen","width":o.width,"height":o.height,"requested_fps":o.fps,"paused":o.paused,"frames":n,"elapsed_seconds":sec,"fps":n as f64/sec.max(0.001),"mean_cpu_submit_ms":if n>0{work.as_secs_f64()*1000./n as f64}else{0.},"lit_pixels":lit,"fingerprint":format!("{h:016x}"),"notes":"Final readback fences submitted work. Submit time is not GPU time or process CPU utilisation."}),
    )
}
