use crate::{gpu::EyeRenderer, shader::for_pack};
use eframe::{egui, egui_wgpu::RenderState};
use std::time::{Duration, Instant};
use voideye_core::{
    animation::{look_for, seed, Animation},
    contracts::{Config, MonitorInfo},
    input::Pointer,
};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
#[cfg(test)]
#[path = "preview_probe.rs"]
mod probe;
struct Target {
    #[cfg(test)]
    source: wgpu::Texture,
    size: [u32; 2],
    view: wgpu::TextureView,
    id: egui::TextureId,
}
pub(super) struct Preview {
    state: RenderState,
    target: Option<Target>,
    engine: Option<EyeRenderer>,
    anim: Animation,
    pointer: Pointer,
    key: String,
    last: Instant,
    prev: Option<Config>,
    error: Option<String>,
}
impl Preview {
    pub fn new(state: RenderState) -> Self {
        let now = Instant::now();
        Self {
            state,
            target: None,
            engine: None,
            anim: Animation::new(seed("settings-preview")),
            pointer: Pointer::new(now),
            key: String::new(),
            last: now,
            prev: None,
            error: None,
        }
    }
    fn target(&mut self, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        self.free();
        let texture = self.state.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("VoidEye settings monitor"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | if cfg!(test) {
                    wgpu::TextureUsages::COPY_SRC
                } else {
                    wgpu::TextureUsages::empty()
                },
            view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
        });
        let view = texture.create_view(&Default::default());
        // HLSL outputs display-encoded RGB into UNORM. egui's shader expects a
        // sampled sRGB view (decode -> linear, then gamma composition); sharing
        // the attachment view would apply gamma twice and bleach dark tones.
        let sampled = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(wgpu::TextureFormat::Rgba8UnormSrgb),
            ..Default::default()
        });
        let id = self.state.renderer.write().register_native_texture(
            &self.state.device,
            &sampled,
            wgpu::FilterMode::Linear,
        );
        self.target = Some(Target {
            size,
            view,
            id,
            #[cfg(test)]
            source: texture,
        });
    }
    fn free(&mut self) {
        if let Some(t) = self.target.take() {
            self.state.renderer.write().free_texture(&t.id);
        }
    }
    pub fn ui(&mut self, ui: &mut egui::Ui, c: &Config, width: f32) {
        let now = Instant::now();
        let key = c.design_key();
        if key != self.key {
            self.key = key;
            self.anim = Animation::new(seed("settings-preview"));
            self.pointer.reset(now);
            self.prev = None;
            self.error = None;
            self.last = now;
        }
        let size = egui::vec2(width, width * 9. / 16.);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        if !ui.is_rect_visible(rect) {
            self.last = now;
            return;
        }
        let pix = ui.ctx().pixels_per_point();
        // Keep a responsive preview without rendering a 4K monitor inside the editor.
        let w = (((rect.width() * pix).clamp(128., 704.) / 16.).round() as u32) * 16;
        let dims = [w, w * 9 / 16];
        let pos = if response.hovered() {
            ui.input(|i| i.pointer.hover_pos())
        } else {
            None
        };
        let xy = pos.map(|p| {
            [
                ((p.x - rect.left()) / rect.width() * w as f32) as i32,
                ((p.y - rect.top()) / rect.height() * dims[1] as f32) as i32,
            ]
        });
        let left = ui.input(|i| i.pointer.primary_down());
        // Consume short press/release pairs that share an egui input batch.
        if response.clicked_by(egui::PointerButton::Primary)
            && !left
            && xy.is_some()
            && ui.input(|i| {
                i.pointer.button_pressed(egui::PointerButton::Primary)
                    && i.pointer.button_released(egui::PointerButton::Primary)
            })
        {
            self.pointer.sample(now, xy, false, false, c);
            self.pointer.sample(now, xy, true, false, c);
        }
        let input = self.pointer.sample(now, xy, left, false, c);
        let frame_time = Duration::from_secs_f32(1. / (c.fps_limit.clamp(1, 24) as f32));
        let dt = now.saturating_duration_since(self.last);
        let changed =
            self.prev.as_ref() != Some(c) || self.target.as_ref().is_none_or(|t| t.size != dims);
        if self.error.is_none() && (changed || dt >= frame_time) {
            let result = (|| -> Result<(), String> {
                let shader = for_pack(c.eye_pack.as_deref())?;
                if let Some(renderer) = self.engine.as_mut() {
                    renderer.ensure_shader(&self.state.device, shader)?;
                } else {
                    self.engine = Some(EyeRenderer::new(&self.state.device, FORMAT, shader)?);
                }
                self.target(dims);
                let target = self.target.as_ref().unwrap();
                let gpu = self.engine.as_ref().unwrap();
                let monitor = MonitorInfo {
                    id: "settings".into(),
                    left: 0,
                    top: 0,
                    width: w,
                    height: dims[1],
                    refresh_hz: 24,
                    dpi: 96,
                    primary: true,
                };
                let f = self
                    .anim
                    .frame(&monitor, c, input, dt.as_secs_f32().min(0.1), c.quality);
                gpu.prepare(
                    &self.state.queue,
                    &f,
                    &look_for(c, 2, Some(&self.anim)),
                    self.anim.particles_uniform(),
                );
                let mut enc =
                    self.state
                        .device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("VoidEye preview"),
                        });
                {
                    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Eye at physical texture origin"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &target.view,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        occlusion_query_set: None,
                        timestamp_writes: None,
                    });
                    gpu.draw(&mut pass);
                }
                self.state.queue.submit(Some(enc.finish()));
                Ok(())
            })();
            self.error = result.err();
            self.last = now;
            self.prev = Some(c.clone());
        }
        if let Some(err) = self.error.as_ref() {
            ui.painter().rect_filled(rect, 1., egui::Color32::BLACK);
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "[ NO SIGNAL ]",
                egui::FontId::monospace(17.),
                egui::Color32::LIGHT_GRAY,
            );
            ui.colored_label(egui::Color32::LIGHT_RED, err);
            if ui.button(super::strings::Label::Retry.t()).clicked() {
                self.error = None;
                self.prev = None;
            }
        } else if let Some(t) = self.target.as_ref() {
            ui.painter().image(
                t.id,
                rect,
                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.)),
                egui::Color32::WHITE,
            );
            ui.ctx()
                .request_repaint_after(frame_time.saturating_sub(self.last.elapsed()));
        }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.free();
    }
}
