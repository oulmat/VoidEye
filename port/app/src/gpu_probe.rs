//! Headless hardware/software-adapter probe; no surface, recording or desktop access.
//! Per-run checks are qualitative rather than cross-driver byte-goldens. Report the adapter.
use super::{required_limits, EyeRenderer};
use crate::shader::{for_pack, ShaderKey};
use std::collections::HashSet;
use voideye_core::{
    animation::{look_for, pose_frame, Animation},
    config,
    contracts::{Config, Design, FrameUniforms, MaterialMode, MonitorInfo, Preset, PreviewPose},
    input::Pointer,
};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 144;
const STRIDE: u32 = WIDTH * 4; // already copy aligned
const _: () = assert!(STRIDE % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT == 0);

// Four extra low-resolution runtime frames in the ordinary stock GPU smoke.
// A real portable input envelope drives the animation: no artificial b0 edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RuntimeStage {
    VoidPeak,
    AbyssImmersed,
    AbyssImpact,
    AbyssRecovered,
}
fn runtime_frame(cfg: &Config, stage: RuntimeStage) -> Result<(FrameUniforms, Animation), String> {
    use std::time::{Duration, Instant};
    const HZ: u32 = 120;
    let mon = MonitorInfo {
        id: "offscreen-effect-smoke".into(), left: 0, top: 0,
        width: WIDTH, height: HEIGHT, refresh_hz: HZ, dpi: 96, primary: true,
    };
    let start = Instant::now();
    let mut pointer = Pointer::new(start);
    let mut anim = Animation::new(1989);
    let mut immersed = false;
    let mut braking = false;
    let mut impacted = false;
    // 20 desktop-local presses, about 83 ms apart. Sampling both edges avoids
    // missed short clicks; the full recovery must complete within 12 seconds.
    for i in 0..12*HZ {
        let t = Duration::from_secs_f64(i as f64 / HZ as f64);
        let down = (12..212).contains(&i) && (i - 12) % 10 < 2;
        let input = pointer.sample(start + t, Some([WIDTH as i32*3/5, HEIGHT as i32/2]), down, false, cfg);
        let frame = anim.frame(&mon, cfg, input, 1. / HZ as f32, 1.);
        if frame.shape[3] >= 0.94 { immersed = true; }
        if immersed && frame.clock[1] < -0.02 { braking = true; }
        if braking && frame.clock[1] > 0.20 { impacted = true; }
        let ready = match stage {
            RuntimeStage::VoidPeak => frame.clock[1] >= 0.90,
            RuntimeStage::AbyssImmersed => immersed,
            RuntimeStage::AbyssImpact => impacted,
            RuntimeStage::AbyssRecovered => impacted && frame.clock[1] == 0.
                && frame.shape[0] == 0. && frame.shape[3] == 0.,
        };
        if ready { return Ok((frame, anim)); }
    }
    Err(format!("{stage:?}: click-driven runtime phase was not reached"))
}

pub fn self_test() -> Result<String, String> {
    // The animation's CPU b2 is intentionally large; leave room for debug-build frame temporaries.
    std::thread::Builder::new()
        .name("VoidEye GPU smoke".into())
        .stack_size(8 << 20)
        .spawn(run)
        .map_err(|e| format!("could not start GPU probe: {e}"))?
        .join()
        .map_err(|_| "GPU probe panicked; rendering has not been verified".to_owned())?
}

fn run() -> Result<String, String> {
    // Respect WGPU_BACKEND for diagnostics/cross-backend testing. The normal native paths are
    // Metal/macOS and Vulkan/Linux. Never treat software (or a WARP Windows run) as hardware.
    let native = if cfg!(target_os = "macos") {
        wgpu::Backends::METAL
    } else if cfg!(target_os = "windows") {
        wgpu::Backends::VULKAN | wgpu::Backends::DX12
    } else {
        wgpu::Backends::VULKAN
    };
    let backends = match std::env::var("WGPU_BACKEND").as_deref() {
        Ok("vulkan" | "vk") => wgpu::Backends::VULKAN,
        Ok("metal") => wgpu::Backends::METAL,
        Ok("dx12" | "d3d12") => wgpu::Backends::DX12,
        Ok(other) => {
            return Err(format!(
                "unsupported WGPU_BACKEND={other:?}; choose vulkan, metal, dx12 or unset"
            ))
        }
        Err(_) => native,
    };
    let software = std::env::var_os("VOIDEYE_GPU_SOFTWARE").is_some_and(|v| v == "1");
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends,
        ..Default::default()
    });
    let adapter=pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        compatible_surface:None, power_preference:wgpu::PowerPreference::None,force_fallback_adapter:software,
    })).ok_or_else(||format!("no native graphics adapter available for {backends:?} (no desktop capture or substitute used)"))?;
    let info = adapter.get_info();
    if software && info.device_type != wgpu::DeviceType::Cpu {
        return Err(format!("Requested software-only probe, but adapter {} is {:?}; refusing to mislabel a hardware result", info.name, info.device_type));
    }
    let limits = required_limits(&adapter)?;
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("VoidEye validation"),
            required_features: wgpu::Features::empty(),
            required_limits: limits,
            memory_hints: Default::default(),
        },
        None,
    ))
    .map_err(|e| format!("GPU device {}: {e}", info.name))?;
    let mut report = format!(
        "adapter={} backend={:?} type={:?} driver={} {} offscreen={}x{} format=RGBA8_UNORM\n",
        info.name, info.backend, info.device_type, info.driver, info.driver_info, WIDTH, HEIGHT
    );
    let extent = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("eye probe"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&Default::default());
    let read = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("eye readback"),
        size: (STRIDE * HEIGHT) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut renderer =
        EyeRenderer::new(&device, wgpu::TextureFormat::Rgba8Unorm, ShaderKey::Classic)?;
    let mut designs = Vec::new();
    for d in Design::ALL {
        let mut c = Config::default();
        config::design(&mut c, d);
        designs.push((d.name, c));
    }
    let mut c = Config::default();
    c.eye_pack = Some("vesper".into());
    designs.push(("Vesper", c));
    // Opt-in QA only, run with a temporary --config-dir containing a prepared pack.
    // Replace the built-in sweep in this test so one pack edit takes three frames, not 33.
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if let Ok(id)=std::env::var("VOIDEYE_QA_LOCAL_PACK"){
        if !crate::shader::linux_packs::is_local(&id){return Err("Expected custom QA pack ID".into());}
        let mut c=Config::default();c.eye_pack=Some(id);designs=vec![("Local pack",c)];
    }
    // Optional evidence only. Refuse existing directories, never overwrite a user capture.
    let witnesses = std::env::var_os("VOIDEYE_GPU_WITNESS").map(std::path::PathBuf::from);
    if let Some(dir) = &witnesses {
        std::fs::create_dir(dir).map_err(|e| {
            format!(
                "witness folder {} must be a NEW directory with an existing parent: {e}",
                dir.display()
            )
        })?;
    }
    let mut style_signatures = HashSet::new();
    let mut nframes = 0;
    let mut runtime_count = 0;
    for (idx, (name, mut cfg)) in designs.into_iter().enumerate() {
        renderer.ensure_shader(&device, for_pack(cfg.eye_pack.as_deref())?)?;
        cfg.size = 1.00;
        cfg.position = [0.49, 0.42]; // not symmetric: catches a severe vertical origin/scale error.
        let mut cases = vec![
            (PreviewPose::Center, MaterialMode::Native, None),
            (PreviewPose::Side, MaterialMode::Ascii, None),
            (PreviewPose::Stress, MaterialMode::Braille, None),
        ];
        if cfg.eye_pack.is_none() {
            let stages: &[RuntimeStage] = match cfg.preset {
                Preset::Void => &[RuntimeStage::VoidPeak],
                Preset::Abyss => &[RuntimeStage::AbyssImmersed, RuntimeStage::AbyssImpact, RuntimeStage::AbyssRecovered],
                _ => &[],
            };
            for &stage in stages {
                cases.push((PreviewPose::Stress, MaterialMode::Native, Some(stage)));
            }
        }
        let mut runtime_hashes = HashSet::new();
        for (pose, mode, stage) in cases {
            cfg.material.mode = mode;
            let mut effect_cfg = cfg.clone();
            let (f, anim) = if let Some(stage) = stage {
                effect_cfg.size = 0.60;
                effect_cfg.enable_glitch = false;
                effect_cfg.enable_blink = false;
                effect_cfg.enable_micro = false;
                runtime_frame(&effect_cfg, stage)?
            } else {
                pose_frame(&cfg, pose, WIDTH, HEIGHT)
            };
            let l = look_for(&effect_cfg, 2, Some(&anim));
            renderer.prepare(&queue, &f, &l, anim.particles_uniform());
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("eye probe render"),
            });
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("clear then render"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                renderer.draw(&mut pass);
            }
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &read,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(STRIDE),
                        rows_per_image: Some(HEIGHT),
                    },
                },
                extent,
            );
            queue.submit(Some(enc.finish()));
            let slice = read.slice(..);
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            slice.map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            // Poll non-blocking so a stalled fence cannot trap this readback wait forever.
            let start = std::time::Instant::now();
            loop {
                let _ = device.poll(wgpu::Maintain::Poll);
                match rx.try_recv() {
                    Ok(v) => {
                        v.map_err(|e| format!("{name} readback: {e}"))?;
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        return Err(format!("{name}: readback callback dropped"))
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {}
                }
                if start.elapsed() > std::time::Duration::from_secs(30) {
                    return Err(format!("{name}: readback timed out after 30s"));
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            let bytes = slice.get_mapped_range();
            let mut lit = 0usize;
            let mut fingerprint = 0xcbf29ce484222325u64;
            for p in bytes.chunks_exact(4) {
                if p[3] != 255 {
                    return Err(format!(
                        "{name} {pose:?}/{mode:?}: non-opaque alpha {}",
                        p[3]
                    ));
                }
                if p[..3].iter().any(|&v| v > 8) {
                    lit += 1;
                }
                // Non-secret pixel fingerprint used only to detect identical render paths.
                fingerprint = (fingerprint ^ u32::from_le_bytes([p[0], p[1], p[2], p[3]]) as u64)
                    .wrapping_mul(0x100000001b3);
            }
            if let Some(stage) = stage {
                let rect = *renderer.rect.lock().unwrap_or_else(|e| e.into_inner());
                let mut quiet = f;
                quiet.shape[0] = 0.; quiet.shape[3] = 0.; quiet.clock[1] = 0.;
                let calm = super::scissor(&quiet, true, false);
                let mut outside_lit = 0;
                for (i,p) in bytes.chunks_exact(4).enumerate() {
                    let x = i as u32 % WIDTH; let y = i as u32 / WIDTH;
                    if (x < calm.x || x >= calm.x+calm.w || y < calm.y || y >= calm.y+calm.h)
                        && p[..3].iter().any(|&v| v > 8) { outside_lit += 1; }
                }
                let valid = match stage {
                    RuntimeStage::VoidPeak => rect.w > calm.w && rect.h > calm.h
                        && f.eye[..2] == effect_cfg.position,
                    RuntimeStage::AbyssImmersed => rect.w == WIDTH && rect.h == HEIGHT && outside_lit >= 32,
                    RuntimeStage::AbyssImpact => rect.w == WIDTH && rect.h == HEIGHT,
                    RuntimeStage::AbyssRecovered => (rect.x,rect.y,rect.w,rect.h) == (calm.x,calm.y,calm.w,calm.h)
                        && outside_lit == 0 && f.eye[..2] == effect_cfg.position,
                };
                if !valid || lit < 12 || !runtime_hashes.insert(fingerprint) {
                    return Err(format!("{stage:?}: runtime GPU frame failed (lit={lit}, outside={outside_lit}, rect={}x{}, calm={}x{})",rect.w,rect.h,calm.w,calm.h));
                }
                report.push_str(&format!("{stage:?}: real runtime readback, lit={lit}, outside={outside_lit}, scissor={}x{}, rgba={fingerprint:016x}\n",rect.w,rect.h));
                runtime_count += 1;
                drop(bytes);
                read.unmap();
                continue;
            }
            // Preserve the established 30-frame D3D11 witness dataset exactly.
            if let Some(dir) = &witnesses {
                let key = format!("{idx:02}-{pose:?}-{mode:?}");
                let put = |suffix: &str, data: &[u8]| {
                    std::fs::write(dir.join(format!("{key}.{suffix}")), data)
                        .map_err(|e| format!("GPU witness {key}.{suffix}: {e}"))
                };
                let rect = *renderer.rect.lock().unwrap_or_else(|e| e.into_inner());
                put(
                    "rect",
                    format!("{} {} {} {}\n", rect.x, rect.y, rect.w, rect.h).as_bytes(),
                )?;
                put("rgba", &bytes)?;
                put("b0", gpu_bytes!(&f, voideye_core::contracts::FrameUniforms))?;
                put("b1", gpu_bytes!(&l, voideye_core::contracts::LookUniforms))?;
                put(
                    "b2",
                    gpu_bytes!(
                        anim.particles_uniform(),
                        voideye_core::renderer::ParticleUniforms
                    ),
                )?;
            }
            drop(bytes);
            read.unmap();
            if lit < 12 {
                return Err(format!("{name} {pose:?}/{mode:?}: only {lit} visible pixels; black or missing geometry"));
            }
            if pose == PreviewPose::Center && !style_signatures.insert(fingerprint) {
                return Err(format!(
                    "{name}: identical Native image to a different design"
                ));
            }
            report.push_str(&format!(
                "{name} {pose:?}/{mode:?}: lit={lit} rgba={fingerprint:016x}\n"
            ));
            nframes += 1;
        }
    }
    report.push_str(&format!("PASS {nframes} real GPU readbacks / {} distinct designs. This does not test desktop integration.\n",style_signatures.len()));
    if nframes == 30 {
        if runtime_count != 4 { return Err(format!("expected 4 runtime effect readbacks, got {runtime_count}")); }
        report.push_str("PASS 4 click-driven Void/Abyss runtime GPU checkpoints (peak, immersion, impact, restoration).\n");
    }
    Ok(report)
}
