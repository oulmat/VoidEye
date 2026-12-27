//! On-demand catalog cards and debounced appearance previews; never a second animation loop.
use super::{packs::ActivePack, Runtime};
use crate::{
    animation::{look_for, settings_frame_for},
    contracts::{Config, Design, PreviewPose},
    renderer::Gpu,
};
use std::time::{Duration, Instant};

// The settings thumbnail is one snapshot of exactly the loaded shader, not a second
// continuously animated wallpaper. No GPU work if the appearance page is hidden.
pub(super) const PREVIEW_SIZE: (u32, u32) = (512, 288);
pub(super) const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(180);
#[derive(Default)]
pub(super) struct SettingsPreview {
    pending: Option<(Instant, Config, PreviewPose)>,
    pub(super) temporary: Option<Gpu>,
    pub(super) temporary_attempted: bool,
}
impl SettingsPreview {
    pub(super) fn queue(&mut self, c: Config, pose: PreviewPose, now: Instant) {
        self.pending = Some((now + PREVIEW_DEBOUNCE, c, pose));
    }
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.pending.as_ref().map(|(due, _, _)| *due)
    }
    pub(super) fn take_if_due(&mut self, now: Instant) -> Option<(Config, PreviewPose)> {
        if self.deadline().is_some_and(|due| now >= due) {
            self.pending.take().map(|(_, c, pose)| (c, pose))
        } else {
            None
        }
    }
    fn release_temporary(&mut self) {
        self.temporary = None;
        self.temporary_attempted = false;
    }
    pub(super) fn clear(&mut self) {
        self.pending = None;
        self.release_temporary();
    }
    pub(super) fn render(
        &mut self,
        c: &Config,
        pose: PreviewPose,
        active: &ActivePack,
        gpu: Option<&Gpu>,
    ) -> Result<Vec<u8>, String> {
        if c.eye_pack != active.id {
            return Err("Select and apply the eye pack first".into());
        }
        let renderer = if let Some(g) = gpu {
            self.release_temporary();
            g
        } else {
            if !self.temporary_attempted {
                self.temporary_attempted = true;
                // WorkerW can be unavailable or no outputs selected. Use only a temporary
                // hardware renderer and accepted in-memory source; never read/compile an
                // unselected pack on every slider movement.
                self.temporary = Some(active.restore()?);
            }
            self.temporary
                .as_ref()
                .ok_or("Hardware preview unavailable")?
        };
        let (frame, look) =
            settings_frame_for(c, pose, PREVIEW_SIZE.0, PREVIEW_SIZE.1, active.material_abi);
        let pixels = renderer.offscreen_rgba_with_look(&frame, &look)?;
        if pixels.len() != PREVIEW_SIZE.0 as usize * PREVIEW_SIZE.1 as usize * 4 {
            return Err("Incomplete preview frame".into());
        }
        Ok(pixels)
    }
}

impl Runtime {
    pub(super) fn update_previews(&mut self, allow_ui: bool) {
        if allow_ui && self.ui.catalog_visible() {
            if let Some(i) = self.ui.next_card() {
                let d = Design::ALL[i];
                let card = self.store.card_config(&self.config, d);
                let f = crate::animation::card_frame_for(&card);
                let look = look_for(&card, 2, None);
                let image = match self.gpu.as_mut() {
                    Some(g) => g.thumbnail_with_look(d, &f, &look),
                    None => self.active_pack.restore().and_then(|mut g| {
                        let v = g.thumbnail_with_look(d, &f, &look);
                        self.gpu = Some(g);
                        v
                    }),
                };
                self.ui.cache_card(i, image.unwrap_or_default());
            }
        }
        if !self.ui.preview_visible() {
            self.settings_preview.clear();
        } else if !allow_ui {
            self.settings_preview.release_temporary();
        } else {
            if self.gpu.is_some() && self.settings_preview.temporary_attempted {
                self.settings_preview.release_temporary();
            }
            let preview_now = Instant::now();
            if let Some((draft, pose)) = self.ui.take_preview_request() {
                self.settings_preview.queue(draft, pose, preview_now);
            }
            if let Some((draft, pose)) = self.settings_preview.take_if_due(preview_now) {
                match self.settings_preview.render(
                    &draft,
                    pose,
                    &self.active_pack,
                    self.gpu.as_ref(),
                ) {
                    Ok(bytes) => self
                        .ui
                        .set_preview_rgba(PREVIEW_SIZE.0, PREVIEW_SIZE.1, bytes),
                    Err(_) => self.ui.set_preview_rgba(0, 0, Vec::new()),
                }
            }
        }
    }
}
