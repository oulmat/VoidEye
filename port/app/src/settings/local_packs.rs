use super::*;
use crate::shader::linux_packs;
use voideye_core::eye_packs::Packs;

impl Console {
    pub(super) fn local_pack_controls(&mut self, ui: &mut egui::Ui) {
        let ru = self.c.language == Language::Russian;
        ui.separator();
        ui.collapsing(if ru {"Пользовательские паки (Linux)"} else {"Local shader packs (Linux)"},|ui|{
            ui.monospace(self.dir.join("eyes").display().to_string());
            ui.small(if ru {"Только доверенные паки: manifest.json, HLSL и подготовленный linux.vpack. Нажми на имя для применения или перезагрузки."}
                     else {"Trusted packs only: manifest.json, HLSL and prepared linux.vpack. Click a name to apply or reload it."});
            if ui.button(if ru {"Обновить список"} else {"Scan packs"}).clicked(){
                match Packs::new(self.dir.clone()).list() {
                    Ok((rows,skipped))=>{
                        self.local_packs=rows.into_iter().filter(|row|linux_packs::is_local(&row.id)).collect();
                        self.notice=Some(if ru{format!("Паков: {}. Пропущено: {skipped}.",self.local_packs.len())}
                            else{format!("Found {} packs; skipped {skipped} invalid entries.",self.local_packs.len())});
                    }
                    Err(e)=>self.notice=Some(e)
                }
            }
            let mut selected=None;
            for p in &self.local_packs {
                if ui.selectable_label(self.c.eye_pack.as_deref()==Some(&p.id),format!("{}  [{}]",p.name,p.id)).clicked(){selected=Some(p.id.clone());}
            }
            if let Some(id)=selected {
                let Some(preview)=self.preview.as_mut() else {self.notice=Some(tr(T::PreviewUnavailable).into());return;};
                match linux_packs::checked(&id,|key|preview.try_local_shader(key)) {
                    Ok(_)=>{
                        self.select(Preset::Original,Some(&id));
                        // Publish even for a same-ID reload to wake existing wallpaper processes.
                        if self.persist(){self.notice=Some(if ru{format!("Загружен пак: {id}")}else{format!("Loaded pack: {id}")});}
                    }
                    Err(e)=>self.notice=Some(e),
                }
            }
        });
    }
}
