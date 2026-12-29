use crate::{
    gpu::{EyeRenderer, SoftwarePacer, SoftwarePolicy},
    shader::for_pack,
};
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
    software: Option<SoftwarePolicy>,
    pacer: SoftwarePacer,
    other_renderer: bool,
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
        let software = SoftwarePolicy::from_adapter(&state.adapter);
        Self {
            state,
            software,
            pacer: SoftwarePacer::default(),
            other_renderer: false,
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
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(super) fn try_local_shader(&mut self,key:crate::shader::ShaderKey)->Result<(),String> {
        if let Some(renderer)=self.engine.as_mut(){renderer.ensure_shader(&self.state.device,key)?;}
        else{self.engine=Some(EyeRenderer::new(&self.state.device,FORMAT,key)?);}
        self.error=None;self.prev=None;Ok(())
    }
    pub fn set_other_renderer(&mut self, active: bool) {
        if self.software.is_some() && self.other_renderer && !active {
            self.last = Instant::now();
            self.prev = None;
            self.pointer.reset(self.last);
        }
        self.other_renderer = active;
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
        let russian = c.language == voideye_core::contracts::Language::Russian;
        if let Some(policy) = self.software {
            if self.other_renderer {
                // A stale preview must be visibly labelled; do not compile/rasterize
                // another eye while the software wallpaper process uses CPU.
                ui.painter().rect_filled(rect, 1., egui::Color32::BLACK);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if russian {
                        "[ ПРЕДПРОСМОТР НА ПАУЗЕ ]"
                    } else {
                        "[ PREVIEW PAUSED ]"
                    },
                    egui::FontId::monospace(14.),
                    egui::Color32::LIGHT_GRAY,
                );
                ui.small(if russian {"Программный GPU: останови обои для живого предпросмотра, чтобы интерфейс не зависал."}else{"Software graphics: stop wallpaper/external preview to resume the live monitor and keep the interface responsive."});
                self.last = now;
                self.pointer.reset(now);
                return;
            }
            ui.small(if russian{format!("CPU-рендер: до {} кадр/с, 320px максимум, адаптивная задержка; параметры сохранены.",policy.rate(4,1))}
                else{format!("CPU rendering: up to {} FPS, max 320px, adaptive delay; saved settings unchanged.",policy.rate(4,1))});
        }
        let pix = ui.ctx().pixels_per_point();
        // Keep a responsive preview without rendering a 4K monitor inside the editor.
        let w = (((rect.width() * pix).clamp(128., 704.) / 16.).round() as u32) * 16;
        let dims = self
            .software
            .map_or([w, w * 9 / 16], |p| p.preview_size(w, w * 9 / 16));
        let w = dims[0];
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
        let rate = self
            .software
            .map_or(c.fps_limit.clamp(1, 24), |p| p.rate(c.fps_limit.min(4), 1));
        let frame_time = Duration::from_secs_f32(1. / rate as f32);
        let ready = self.software.is_none() || self.pacer.ready(now, rate, &self.state.device);
        let dt = now.saturating_duration_since(self.last);
        let changed =
            self.prev.as_ref() != Some(c) || self.target.as_ref().is_none_or(|t| t.size != dims);
        if self.error.is_none() && ready && (changed || dt >= frame_time) {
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
                    refresh_hz: if self.software.is_some() { rate } else { 24 },
                    dpi: 96,
                    primary: true,
                };
                let f = self.anim.frame(
                    &monitor,
                    c,
                    input,
                    dt.as_secs_f32()
                        .min(if self.software.is_some() { 1.0 } else { 0.1 }),
                    self.software.map_or(c.quality, |p| p.quality(c.quality)),
                );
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
                let began = Instant::now();
                self.state.queue.submit(Some(enc.finish()));
                if self.software.is_some() {
                    self.pacer.submitted(began, &self.state.queue);
                }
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
            ui.ctx().request_repaint_after(if self.software.is_some() {
                frame_time
            } else {
                frame_time.saturating_sub(self.last.elapsed())
            });
        }
    }
}
impl Drop for Preview {
    fn drop(&mut self) {
        self.free();
    }
}
