//! Native-only portable eye renderer. No surface ownership, global input, or CPU effect substitute.
//! Render into a *non-sRGB* UNORM view: the original HLSL already returns display-space RGB.
//! The caller clears the entire attachment to opaque black before draw, using physical pixels.
use crate::shader::{load_builtin, ShaderKey};
use std::{borrow::Cow, collections::HashMap, mem::size_of, num::NonZeroU64, sync::Mutex};
use voideye_core::{
    contracts::{FrameUniforms, LookUniforms},
    renderer::ParticleUniforms,
};

const ABI: [u64; 3] = [112, 80, 64544];
const _: () = {
    assert!(size_of::<FrameUniforms>() as u64 == ABI[0]);
    assert!(size_of::<LookUniforms>() as u64 == ABI[1]);
    assert!(size_of::<ParticleUniforms>() as u64 == ABI[2]);
    assert!(std::mem::offset_of!(ParticleUniforms, slots) == 32);
};

/// This limit is per binding (NOT max_buffer_size). Some GL/GLES adapters only offer 16KiB.
pub fn required_limits(adapter: &wgpu::Adapter) -> Result<wgpu::Limits, String> {
    let have = adapter.limits();
    let mut need = wgpu::Limits::downlevel_defaults()
        .using_resolution(have.clone())
        .using_alignment(have.clone());
    need.max_uniform_buffer_binding_size = ABI[2] as u32;
    if have.max_uniform_buffer_binding_size < need.max_uniform_buffer_binding_size {
        return Err(format!("{} supports only {} bytes per uniform binding; VoidEye requires {} for its particle ABI",
            adapter.get_info().name, have.max_uniform_buffer_binding_size, ABI[2]));
    }
    if !need.check_limits(&have) {
        return Err(format!(
            "{} does not meet the portable downlevel GPU limits",
            adapter.get_info().name
        ));
    }
    Ok(need)
}

fn validated<T>(
    device: &wgpu::Device,
    label: &str,
    build: impl FnOnce() -> T,
) -> Result<T, String> {
    device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    device.push_error_scope(wgpu::ErrorFilter::Validation);
    let value = build();
    let invalid = pollster::block_on(device.pop_error_scope());
    let oom = pollster::block_on(device.pop_error_scope());
    match invalid.or(oom) {
        Some(e) => Err(format!("{label}: {e}")),
        None => Ok(value),
    }
}

// These are three concrete, entirely initialized repr(C,align(16)) scalar-array structs.
// The size = sum of field sizes and the core's b2 offsets ensure none has padding.
// Keep this private: do NOT provide a blanket byte reader for arbitrary Rust types.
macro_rules! gpu_bytes {
    ($value:expr, $ty:ty) => {{
        let v: &$ty = $value;
        // SAFETY: see above. The slice cannot outlive the borrowed value in Queue::write_buffer.
        unsafe {
            std::slice::from_raw_parts((v as *const $ty).cast::<u8>(), std::mem::size_of::<$ty>())
        }
    }};
}

#[derive(Clone, Copy, Default)]
struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}
// Same conservative screen-space bounds as the Windows backend. Never cut off a detached glyph.
fn scissor(f: &FrameUniforms, classic: bool, particles: bool) -> Rect {
    let w = f.screen[0];
    let h = f.screen[1];
    let id = f.effects[3];
    let full = Rect {
        x: 0,
        y: 0,
        w: w as u32,
        h: h as u32,
    };
    let awake = f.clock[2] < 0.995 && f.eye[3] > 0.006;
    let enabled = f.effects[2] > 0.001 && f.clock[2] < 0.85;
    const NORMAL: (f32, f32) = (0.66, 0.44);
    // Match the native D3D11 scissor and PSMain. Void's tidal impulse expands
    // only its local gravitational field, not the quiet plasma tail.
    let ext = if classic && (2.5..3.5).contains(&id) {
        let pull = f.clock[1].clamp(0., 1.);
        if awake && pull > 0. {
            (NORMAL.0 + 0.48 * pull, NORMAL.1 + 0.24 * pull)
        } else {
            NORMAL
        }
    } else if classic && (4.5..5.5).contains(&id) {
        // Opening, falling, signed braking/impact and recovery share one
        // full-frame effect gate, even with the legacy glitch toggle disabled.
        let active = f.shape[3] > 0.008 || f.shape[0] > 0.008 || f.clock[1].abs() > 0.008;
        if awake && active {
            return full;
        }
        NORMAL
    } else if classic
        && enabled
        && (((0.0..0.5).contains(&id) && f.shape[3] > 0.12 && f.eye[3] > 0.08)
            || ((0.5..1.5).contains(&id) && f.shape[3] > 0.10 && f.eye[3] > 0.08)
            || (1.5..2.5).contains(&id)
            || ((3.5..4.5).contains(&id)
                && f.eye[3] > 0.06
                && (f.shape[3] > 0.04 || f.clock[1] > 0.10 || particles)))
    {
        return full;
    } else if classic && enabled && (3.5..4.5).contains(&id) && f.eye[3] > 0.06 {
        (0.96, 0.68)
    } else {
        (0.66, 0.44)
    };
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return Rect::default();
    }
    let s = f.eye[2].max(0.0) * w.min(h);
    let xe = ext.0 * s + 4.0;
    let ye = ext.1 * s + 4.0;
    let cx = f.eye[0] * w;
    let cy = f.eye[1] * h;
    let x = (cx - xe).floor().clamp(0.0, w) as u32;
    let y = (cy - ye).floor().clamp(0.0, h) as u32;
    let right = (cx + xe).ceil().clamp(0.0, w) as u32;
    let bottom = (cy + ye).ceil().clamp(0.0, h) as u32;
    Rect {
        x,
        y,
        w: right.saturating_sub(x),
        h: bottom.saturating_sub(y),
    }
}

pub struct EyeRenderer {
    format: wgpu::TextureFormat,
    active: ShaderKey,
    cache: HashMap<ShaderKey, wgpu::RenderPipeline>,
    layout: wgpu::PipelineLayout,
    uniforms: [wgpu::Buffer; 3],
    group: wgpu::BindGroup,
    rect: Mutex<Rect>,
}

impl EyeRenderer {
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        key: ShaderKey,
    ) -> Result<Self, String> {
        if !matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
        ) {
            return Err(format!("VoidEye needs an 8-bit non-sRGB UNORM attachment, got {format:?}; use a compatible non-sRGB texture view"));
        }
        let max = device.limits().max_uniform_buffer_binding_size;
        if max < ABI[2] as u32 {
            return Err(format!(
                "device requested only {max} bytes per UBO; request at least {}",
                ABI[2]
            ));
        }
        let (uniforms, group, layout) = validated(device, "creating eye uniform buffers", || {
            let entries = [0, 1, 2].map(|i| wgpu::BindGroupLayoutEntry {
                binding: i,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(ABI[i as usize]),
                },
                count: None,
            });
            let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("eye b0,b1,b2"),
                entries: &entries,
            });
            let uniforms = [0, 1, 2].map(|i| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(["frame b0", "look b1", "particles b2"][i]),
                    size: ABI[i],
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("eye uniforms"),
                layout: &bindings,
                entries: &[0u32, 1, 2].map(|i| wgpu::BindGroupEntry {
                    binding: i,
                    resource: uniforms[i as usize].as_entire_binding(),
                }),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("eye layout"),
                bind_group_layouts: &[&bindings],
                push_constant_ranges: &[],
            });
            (uniforms, group, layout)
        })?;
        let mut r = Self {
            format,
            active: key,
            cache: HashMap::new(),
            layout,
            uniforms,
            group,
            rect: Mutex::new(Rect::default()),
        };
        r.ensure_shader(device, key)?;
        Ok(r)
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub fn active_shader(&self) -> ShaderKey { self.active }
    /// Transactional switch: keep the previous active pipeline when a new one fails validation.
    pub fn ensure_shader(&mut self, device: &wgpu::Device, key: ShaderKey) -> Result<(), String> {
        if !self.cache.contains_key(&key) {
            let pair = load_builtin(key)?;
            let pipeline = validated(device, &format!("shader {key:?}"), || {
                let module = |label, words| {
                    device.create_shader_module(wgpu::ShaderModuleDescriptor {
                        label: Some(label),
                        source: wgpu::ShaderSource::SpirV(Cow::Owned(words)),
                    })
                };
                let vs = module("VoidEye VS", pair.vertex);
                let fs = module("VoidEye PS", pair.fragment);
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("VoidEye authored GPU shader"),
                    layout: Some(&self.layout),
                    vertex: wgpu::VertexState {
                        module: &vs,
                        entry_point: Some("VSMain"),
                        buffers: &[],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &fs,
                        entry_point: Some("PSMain"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: self.format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    // No vertex attributes, UVs or second Y inversion. SV_Position.xy reaches PSMain in
                    // physical pixels with top-left origin on both Metal and Vulkan; raster winding is ignored.
                    primitive: wgpu::PrimitiveState {
                        cull_mode: None,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview: None,
                    cache: None,
                })
            })?;
            // Keep at most the last and the new local pipeline. Keeping the last
            // also makes a multi-output switch reversible if another adapter rejects it.
            #[cfg(any(target_os = "linux", target_os = "macos", all(test, windows)))]
            if matches!(key, ShaderKey::Local(_)) {
                let previous = self.active;
                self.cache.retain(|k, _| !matches!(k, ShaderKey::Local(_)) || *k == previous);
            }
            self.cache.insert(key, pipeline);
        }
        self.active = key;
        Ok(())
    }
    /// Each renderer owns its buffers. For multiple outputs use separate renderers, or submit
    /// the first output before writing a second frame; queue writes precede that submit.
    pub fn prepare(
        &self,
        queue: &wgpu::Queue,
        f: &FrameUniforms,
        look: &LookUniforms,
        particles: &ParticleUniforms,
    ) {
        // Every bundled PSMain returns exact opaque black in full sleep.
        // The dedicated pass already clears to that color; skip all uploads and fragments.
        if f.clock[2] >= 0.995 {
            *self.rect.lock().unwrap_or_else(|e| e.into_inner()) = Rect::default();
            return;
        }
        queue.write_buffer(&self.uniforms[0], 0, gpu_bytes!(f, FrameUniforms));
        queue.write_buffer(&self.uniforms[1], 0, gpu_bytes!(look, LookUniforms));
        let active = particles.meta[0] > 0.5;
        let classic = self.active == ShaderKey::Classic;
        if classic {
            let bytes = gpu_bytes!(particles, ParticleUniforms);
            // Empty active count gates slot/head reads in PSMain; still update meta and bounds
            // (including the independent fading envelope), so no detached particles persist.
            queue.write_buffer(
                &self.uniforms[2],
                0,
                if active { bytes } else { &bytes[..32] },
            );
        }
        *self.rect.lock().unwrap_or_else(|e| e.into_inner()) = scissor(f, classic, active);
    }
    /// Dedicated render pass. The physical size MUST equal frame.screen[0..2].
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let r = *self.rect.lock().unwrap_or_else(|e| e.into_inner());
        if r.w == 0 || r.h == 0 {
            return;
        }
        pass.set_scissor_rect(r.x, r.y, r.w, r.h);
        pass.set_pipeline(&self.cache[&self.active]);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[path = "gpu_probe.rs"]
mod probe;
pub use probe::self_test;

#[cfg(test)]
mod tests {
    use super::*;
    fn f(id: f32) -> FrameUniforms {
        let mut f = FrameUniforms::default();
        f.screen = [1280., 720., 1. / 1280., 1. / 720.];
        f.eye = [0.35, 0.6, 0.5, 1.];
        f.effects = [0., 0., 0.4, id];
        f
    }
    fn size(r: Rect) -> (u32, u32) {
        (r.w, r.h)
    }
    #[test]
    fn fullscreen_and_scissored_cases_match_the_prefab_contract() {
        let mut original = f(0.);
        let ordinary = scissor(&original, true, false);
        assert!(ordinary.w < 1280 && ordinary.h < 720 && ordinary.x > 0);
        original.shape[3] = 0.13;
        assert_eq!(size(scissor(&original, true, false)), (1280, 720));
        assert_eq!(
            size(scissor(&original, false, true)),
            size(ordinary),
            "packs do not inherit legacy fullscreen"
        );
        assert_eq!(size(scissor(&f(2.), true, false)), (1280, 720));
        let mut void = f(3.);
        void.effects[2] = 0.;
        // Plasma energy alone does not expand the draw.
        void.shape[3] = 0.9;
        assert_eq!(size(scissor(&void, true, false)), size(ordinary));
        void.clock[1] = 0.5;
        let expanded = scissor(&void, true, false);
        assert!(expanded.w > ordinary.w && expanded.h > ordinary.h);
        assert!(expanded.w < 1280 && expanded.h < 720);
        assert_eq!(size(scissor(&void, false, false)), size(ordinary));
        void.clock[2] = 0.995;
        assert_eq!(size(scissor(&void, true, false)), size(ordinary));
        void.clock[2] = 0.;
        void.eye[3] = 0.006;
        assert_eq!(size(scissor(&void, true, false)), size(ordinary));
        let mut corrupt = f(4.);
        assert!(scissor(&corrupt, true, false).w > ordinary.w);
        assert_eq!(size(scissor(&corrupt, true, true)), (1280, 720));
        corrupt.eye[3] = 0.;
        assert_eq!(size(scissor(&corrupt, true, true)), size(ordinary));
        let mut abyss = f(5.);
        abyss.effects[2] = 0.;
        assert_eq!(size(scissor(&abyss, true, false)), size(ordinary));
        // Match every signed portal/brake/impact gate, including exact threshold.
        for (shape0, shape3, fx) in [(0.01, 0., 0.), (0., 0.01, 0.), (0., 0., -0.01), (0., 0., 0.01)] {
            abyss.shape[0] = shape0;
            abyss.shape[3] = shape3;
            abyss.clock[1] = fx;
            assert_eq!(size(scissor(&abyss, true, false)), (1280, 720));
            assert_eq!(size(scissor(&abyss, false, false)), size(ordinary));
        }
        abyss.shape[0] = 0.008;
        abyss.shape[3] = 0.008;
        abyss.clock[1] = -0.008;
        assert_eq!(size(scissor(&abyss, true, false)), size(ordinary));
        abyss.shape[3] = 1.;
        abyss.clock[2] = 0.995;
        assert_eq!(size(scissor(&abyss, true, false)), size(ordinary));
        abyss.clock[2] = 0.;
        abyss.eye[3] = 0.006;
        assert_eq!(size(scissor(&abyss, true, false)), size(ordinary));
        // After recovery all channels must return to the same quiet eye rectangle.
        abyss.eye[3] = 1.;
        abyss.shape = [0.; 4];
        abyss.clock[1] = 0.;
        assert_eq!(size(scissor(&abyss, true, false)), size(ordinary));
    }
    #[test]
    fn scissor_clips_an_off_center_eye_to_physical_pixels() {
        let mut f = f(0.);
        f.eye[0] = 0.;
        f.eye[1] = 0.;
        let r = scissor(&f, true, false);
        assert_eq!((r.x, r.y), (0, 0));
        assert_eq!(size(r), (242, 163));
        f.eye[0] = 1.;
        f.eye[1] = 1.;
        let r = scissor(&f, true, false);
        assert_eq!((r.x + r.w, r.y + r.h), (1280, 720));
        f.screen = [0., 0., 0., 0.];
        assert_eq!(size(scissor(&f, true, false)), (0, 0));
    }
}
#[path = "gpu_soft.rs"]
mod soft;
pub use soft::{scaled_input, SoftwarePacer, SoftwarePolicy, SoftwareTarget};
