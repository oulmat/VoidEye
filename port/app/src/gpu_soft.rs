//! Explicit low-cost path for CPU rasterizers (llvmpipe/lavapipe/WARP) and
//! positively identified paravirtual Intel Metal. The saved Config and normal
//! physical-GPU render path are never changed.
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
use voideye_core::contracts::MonitorInfo;
use voideye_core::input::Sample;

#[derive(Clone, Copy, Debug)]
pub struct SoftwarePolicy {
    max_edge: u32,
    pub fps: u32,
}
impl SoftwarePolicy {
    pub fn from_adapter(adapter: &wgpu::Adapter) -> Option<Self> {
        if adapter.get_info().device_type != wgpu::DeviceType::Cpu {
            return None;
        }
        Some(Self::for_cores(
            std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2),
        ))
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    pub(crate) fn for_intel_paravirtual() -> Self {
        // Reuse the tested scaled authored render and measured duty pacer
        // only for a positively identified virtual Metal device.
        Self { max_edge: 384, fps: 4 }
    }
    fn for_cores(cores: usize) -> Self {
        if cores <= 2 {
            Self {
                max_edge: 384,
                fps: 4,
            }
        } else {
            Self {
                max_edge: 512,
                fps: 6,
            }
        }
    }
    pub fn wallpaper_size(self, w: u32, h: u32, displays: usize) -> [u32; 2] {
        let edge = ((self.max_edge as f64) / (displays.max(1) as f64).sqrt())
            .round()
            .max(128.) as u32;
        fit(w, h, edge)
    }
    pub fn preview_size(self, w: u32, h: u32) -> [u32; 2] {
        fit(w, h, self.max_edge.min(320))
    }
    pub fn quality(self, q: f32) -> f32 {
        q.min(0.55)
    }
    pub fn rate(self, requested: u32, displays: usize) -> u32 {
        requested
            .max(1)
            .min((self.fps as usize / displays.max(1)).max(1) as u32)
    }
}
fn fit(w: u32, h: u32, edge: u32) -> [u32; 2] {
    let scale = (edge as f64 / w.max(h).max(1) as f64).min(1.0);
    [
        (w as f64 * scale).round().max(1.) as u32,
        (h as f64 * scale).round().max(1.) as u32,
    ]
}
/// Keep click/pointer measurements in actual desktop pixels, then map only the sample used
/// by the shader animation into the lower-resolution target. Never alter global input.
pub fn scaled_input(m: &MonitorInfo, mut sample: Sample, size: [u32; 2]) -> (MonitorInfo, Sample) {
    let mut next = m.clone();
    if sample.known {
        sample.xy = [
            (((sample.xy[0] as f64 - m.left as f64) * size[0] as f64 / m.width.max(1) as f64)
                .round()
                + m.left as f64) as i32,
            (((sample.xy[1] as f64 - m.top as f64) * size[1] as f64 / m.height.max(1) as f64)
                .round()
                + m.top as f64) as i32,
        ];
    }
    next.width = size[0];
    next.height = size[1];
    (next, sample)
}

// MAX is a sentinel for one submitted frame still in flight. Once work is complete, the
// worker writes elapsed microseconds (including queue submission and actual GPU work).
const PENDING: u64 = u64::MAX;
pub struct SoftwarePacer {
    finished: Arc<AtomicU64>,
    submitted: Option<Instant>,
    duty_delay: Duration,
}
impl Default for SoftwarePacer {
    fn default() -> Self {
        Self {
            finished: Arc::new(AtomicU64::new(0)),
            submitted: None,
            duty_delay: Duration::ZERO,
        }
    }
}
impl SoftwarePacer {
    pub fn pending(&self) -> bool {
        self.finished.load(Ordering::Acquire) == PENDING
    }
    pub fn poll_pending(&self, device: &wgpu::Device) {
        if self.pending() {
            let _ = device.poll(wgpu::Maintain::Poll);
        }
    }

    fn update_budget(&mut self, completed: u64) {
        let delay = Duration::from_secs_f64((completed as f64 / 1e6 * 3.4).clamp(0.0, 12.0));
        self.duty_delay = delay.max(self.duty_delay.mul_f64(0.75));
    }
    /// Poll nonblocking; never queue shader frames ahead of an occupied software device.
    pub fn ready(&mut self, now: Instant, fps: u32, device: &wgpu::Device) -> bool {
        if self.finished.load(Ordering::Acquire) == PENDING {
            let _ = device.poll(wgpu::Maintain::Poll);
        }
        let completed = self.finished.load(Ordering::Acquire);
        if completed == PENDING {
            return false;
        }
        if completed != 0 {
            self.finished.store(0, Ordering::Release);
            // 30% duty cycle at most, bounded to keep the wallpaper usable. React quickly
            // when slow, recover moderately over several inexpensive frames.
            self.update_budget(completed);
        }
        let interval = self
            .duty_delay
            .max(Duration::from_secs_f64(1.0 / fps.max(1) as f64));
        self.submitted
            .is_none_or(|t| now.saturating_duration_since(t) >= interval)
    }
    pub fn submitted(&mut self, began: Instant, queue: &wgpu::Queue) {
        self.submitted = Some(began);
        self.finished.store(PENDING, Ordering::Release);
        let done = self.finished.clone();
        queue.on_submitted_work_done(move || {
            done.store(
                began
                    .elapsed()
                    .as_micros()
                    .max(1)
                    .min((PENDING - 1) as u128) as u64,
                Ordering::Release,
            );
        });
    }
}
/// Render the genuine shader once into a small UNORM target and perform a single bilinear
/// texture lookup per destination pixel. All pixels still come from authored HLSL.
pub struct SoftwareTarget {
    pub size: [u32; 2],
    pub view: wgpu::TextureView,
    _texture: wgpu::Texture,
    group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}
impl SoftwareTarget {
    pub fn new(
        device: &wgpu::Device,
        size: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        super::validated(device, "software presentation", || {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("CPU eye target"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                view_formats: &[],
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
            });
            let view = tex.create_view(&Default::default());
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            });
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("CPU sampled eye"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("CPU sampled eye"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                ],
            });
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("CPU blit"),
                bind_group_layouts: &[&layout],
                push_constant_ranges: &[],
            });
            let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("CPU blit"),
                source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(BLIT)),
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("CPU blit"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            });
            Self {
                size,
                view,
                _texture: tex,
                group,
                pipeline,
            }
        })
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.draw(0..3, 0..1);
    }
}
const BLIT: &str = r#"
struct VOut {
    @builtin(position) position: vec4f,
    @location(0) uv: vec2f,
};
@vertex fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let uv=vec2f(f32((i<<1u)&2u), f32(i&2u));
    return VOut(vec4f(uv*vec2f(2.0,-2.0)+vec2f(-1.0,1.0),0.0,1.0),uv);
}
@group(0) @binding(0) var eye: texture_2d<f32>;
@group(0) @binding(1) var eye_sampler: sampler;
@fragment fn fs(i: VOut) -> @location(0) vec4f {
    return vec4f(textureSample(eye,eye_sampler,i.uv).rgb,1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn software_budget_preserves_user_ceiling_and_aspect() {
        let weak = SoftwarePolicy::for_cores(2);
        assert_eq!(weak.wallpaper_size(1920, 1080, 1), [384, 216]);
        assert_eq!(weak.wallpaper_size(1080, 1920, 1), [216, 384]);
        assert_eq!(weak.wallpaper_size(200, 100, 1), [200, 100]);
        assert!(weak.wallpaper_size(1920, 1080, 2)[0] < 384);
        assert_eq!(weak.preview_size(704, 396), [320, 180]);
        assert_eq!(weak.rate(60, 1), 4);
        assert_eq!(weak.rate(2, 1), 2);
        assert_eq!(weak.rate(60, 2), 2);
        assert_eq!(weak.quality(0.35), 0.35);
        assert_eq!(weak.quality(1.), 0.55);
    }
    #[test]
    fn pacing_immediately_backs_off_on_expensive_frame_and_recovers_gradually() {
        let mut p = SoftwarePacer::default();
        p.update_budget(400_000);
        assert!(p.duty_delay >= Duration::from_millis(1350));
        let slow = p.duty_delay;
        p.update_budget(10_000);
        assert!(p.duty_delay < slow && p.duty_delay >= Duration::from_secs(1));
    }
    #[test]
    fn scaled_coordinates_keep_other_monitor_and_negative_origins() {
        let m = MonitorInfo {
            id: "test".into(),
            left: -1920,
            top: -1080,
            width: 1920,
            height: 1080,
            refresh_hz: 60,
            dpi: 96,
            primary: false,
        };
        let sample = Sample {
            xy: [-480, -810],
            speed: 0.2,
            idle: Duration::ZERO,
            known: true,
            stress: 0.6,
            click_pulse: Default::default(),
        };
        let (small, scaled) = scaled_input(&m, sample, [384, 216]);
        let a = voideye_core::input::target(sample, &m, [0.5, 0.5]);
        let b = voideye_core::input::target(scaled, &small, [0.5, 0.5]);
        assert!((a[0] - b[0]).abs() < 0.001 && (a[1] - b[1]).abs() < 0.001);
        assert_eq!(sample.stress, scaled.stress);
    }
}
