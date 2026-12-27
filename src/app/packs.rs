//! Keep the last accepted shader available when a pack fails or the GPU is rebuilt.
use crate::{
    contracts::{i18n::lfmt, Design},
    eye_packs::Packs,
    renderer::Gpu,
    ui::Ui,
};

// Compile first, without releasing old DXGI targets. A failed import never replaces a
// functioning shader with uncompiled bytes. Recovery uses the in-memory accepted source.
pub(super) struct ActivePack {
    pub(super) id: Option<String>,
    pub(super) source: Option<Vec<u8>>,
    pub(super) material_abi: u32,
}
impl ActivePack {
    pub(super) fn restore(&self) -> Result<Gpu, String> {
        if let Some(src) = self.source.as_deref() {
            return Gpu::from_hlsl(src, false);
        }
        let mut g = Gpu::new()?;
        if let Some(d) = self.id.as_deref().and_then(Design::from_id) {
            g.select(Some(d), None)?;
        }
        Ok(g)
    }
    pub(super) fn select(
        &mut self,
        packs: &Packs,
        desired: &mut Option<String>,
        gpu: &mut Option<Gpu>,
        mut notify: impl FnMut(&str),
    ) -> bool {
        let design = desired
            .as_deref()
            .map_or(Some(Design::ALL[0]), Design::from_id);
        let mut load = || -> Result<(Option<Vec<u8>>, u32), String> {
            let (local, abi) = match (design, desired.as_deref()) {
                (None, Some(id)) => {
                    let (source, abi) = packs.source_with_abi(id)?;
                    (Some(source), abi)
                }
                _ => (None, 2),
            };
            if gpu.is_none() {
                *gpu = Some(Gpu::new()?);
            }
            gpu.as_mut().unwrap().select(design, local.as_deref())?;
            Ok((local, abi))
        };
        match load() {
            Ok((source, abi)) => {
                self.id = desired.clone();
                self.source = source;
                self.material_abi = abi;
                true
            }
            Err(e) => {
                *desired = self.id.clone();
                notify(&lfmt!(
                    "Look could not load. The previous selection was kept. {}",
                    "Образ не загружен. Сохранён предыдущий выбор. {}",
                    e.chars().take(400).collect::<String>()
                ));
                false
            }
        }
    }
}

pub(super) fn scan_packs(packs: &Packs, ui: &mut Ui, feedback: bool) {
    match packs.list() {
        Ok((list, invalid)) => {
            ui.set_eye_packs(&list);
            if feedback {
                ui.notify(&lfmt!(
                    "Found {} packs. Skipped {invalid} invalid packs.",
                    "Найдено наборов: {}. Некорректных пропущено: {invalid}.",
                    list.len()
                ))
            }
        }
        Err(e) => {
            ui.set_eye_packs(&[]);
            ui.notify(&lfmt!(
                "The eyes folder is unavailable: {e}",
                "Папка eyes недоступна: {e}"
            ))
        }
    }
}
