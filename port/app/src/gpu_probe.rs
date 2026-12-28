//! Headless hardware/software-adapter probe; no surface, recording or desktop access.
//! Per-run checks are qualitative rather than cross-driver byte-goldens. Report the adapter.
use super::{required_limits, EyeRenderer};
use crate::shader::{for_pack, ShaderKey};
use std::collections::HashSet;
use voideye_core::{
    animation::{look_for, pose_frame},
    config,
    contracts::{Config, Design, MaterialMode, PreviewPose},
};

const WIDTH: u32 = 256;
const HEIGHT: u32 = 144;
const STRIDE: u32 = WIDTH * 4; // already copy aligned
const _: () = assert!(STRIDE % wgpu::COPY_BYTES_PER_ROW_ALIGNMENT == 0);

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
    for (idx, (name, mut cfg)) in designs.into_iter().enumerate() {
        renderer.ensure_shader(&device, for_pack(cfg.eye_pack.as_deref())?)?;
        cfg.size = 1.00;
        cfg.position = [0.49, 0.42]; // not symmetric: catches a severe vertical origin/scale error.
        for (pose, mode) in [
            (PreviewPose::Center, MaterialMode::Native),
            (PreviewPose::Side, MaterialMode::Ascii),
            (PreviewPose::Stress, MaterialMode::Braille),
        ] {
            cfg.material.mode = mode;
            let (f, anim) = pose_frame(&cfg, pose, WIDTH, HEIGHT);
            let l = look_for(&cfg, 2, Some(&anim));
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
    Ok(report)
}
