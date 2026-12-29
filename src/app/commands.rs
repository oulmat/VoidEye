//! Apply commands as a batch, then synchronize the settings window once.
use super::{packs::scan_packs, Runtime};
use crate::{
    config,
    contracts::{
        i18n::{lfmt, tr, TextId},
        Config, Design, UiCommand,
    },
};
use std::{
    ops::ControlFlow,
    time::{Duration, Instant},
};

enum CommandEffect {
    Skip,
    Exit,
    Update { reload_pack: bool, refresh: bool },
}

impl Runtime {
    pub(super) fn dispatch_commands(&mut self, now: Instant) -> ControlFlow<()> {
        let mut sync_ui = false;
        for cmd in self.ui.take_commands() {
            let old = self.config.clone();
            let explicit_design = matches!(
                &cmd,
                UiCommand::SelectDesign(_) | UiCommand::SelectEyePack(_)
            );
            let (reload_pack, mut refresh) = match self.apply_command(cmd, &old, now, &mut sync_ui)
            {
                CommandEffect::Skip => continue,
                CommandEffect::Exit => return ControlFlow::Break(()),
                CommandEffect::Update {
                    reload_pack,
                    refresh,
                } => (reload_pack, refresh),
            };
            if reload_pack || old.eye_pack != self.config.eye_pack {
                if self.active_pack.select(
                    &self.packs,
                    &mut self.config.eye_pack,
                    &mut self.gpu,
                    |msg| self.ui.notify(msg),
                ) {
                    self.ui.set_active_material_abi(
                        self.active_pack.id.as_deref(),
                        self.active_pack.material_abi,
                    );
                    self.settings_preview.clear();
                    refresh = true;
                } else {
                    self.config = old;
                    self.ui.restore_selection();
                    continue;
                }
                sync_ui = true;
            }
            if old.design_key() != self.config.design_key() {
                // Switching designs immediately resets accumulated click/spin/particle/anger state
                // without interrupting smooth cursor tracking or user settings.
                self.ui.reset_clicks();
                for layer in &mut self.layers {
                    layer.anim.reset_transient_effects();
                }
            }
            if explicit_design || old.design_key() != self.config.design_key() {
                for layer in &mut self.layers {
                    layer.repaint_pending = !self.preview;
                    layer.occlusion_repaint_sent = false;
                }
                refresh = true;
            }
            if refresh || old != self.config {
                self.performance.request_refresh();
                for layer in &mut self.layers {
                    layer.edited = Some(now);
                }
                if self.ui.preview_visible() {
                    self.ui.request_preview();
                }
            }
            if old != self.config {
                self.store.remember(&old);
                if self.store.remember(&self.config) {
                    if let Some(i) = Design::ALL
                        .iter()
                        .position(|d| Design::selected(&self.config) == Some(*d))
                    {
                        self.ui.invalidate_card(i);
                    }
                }
                if old.monitors != self.config.monitors {
                    self.surfaces.rebuild_at = Some(now);
                }
                self.save_at = Some(now + Duration::from_millis(450));
                sync_ui = true;
            }
        }
        if sync_ui {
            self.ui
                .sync(&self.config, &self.monitors, self.paused, &self.names);
        }
        ControlFlow::Continue(())
    }

    fn apply_command(
        &mut self,
        cmd: UiCommand,
        old: &Config,
        now: Instant,
        sync_ui: &mut bool,
    ) -> CommandEffect {
        let mut reload_pack = false;
        let mut refresh = false;
        match cmd {
            UiCommand::SetLanguage(language) => {
                if self.config.language != language {
                    self.config.language = language;
                    *sync_ui = true;
                    // Locale is presentation only; no GPU refresh, input reset or look change.
                    self.save_at = Some(now + Duration::from_millis(450));
                }
                return CommandEffect::Skip;
            }
            UiCommand::SelectEyePack(id) => {
                self.config = self.store.switch(&self.config, self.config.preset, id);
                reload_pack = old.eye_pack != self.config.eye_pack;
            }
            UiCommand::ReloadEyePacks => {
                scan_packs(&self.packs, &mut self.ui, true);
                reload_pack =
                    self.config.eye_pack.is_some() && Design::selected(&self.config).is_none();
            }
            UiCommand::OpenEyeFolder => {
                if let Err(e) = self.packs.open_folder() {
                    self.ui.notify(&e)
                }
            }
            UiCommand::Exit => return CommandEffect::Exit,
            UiCommand::PauseToggle => {
                self.paused = !self.paused;
                *sync_ui = true;
            }
            UiCommand::ShowSettings => self.ui.show_settings(),
            UiCommand::ShowPerformance => self.ui.show_performance(),
            UiCommand::ToggleGaming => self.config.gaming_mode = !self.config.gaming_mode,
            UiCommand::SelectDesign(p) => {
                self.config = self
                    .store
                    .switch(&self.config, p.preset, p.id.map(str::to_owned));
                refresh = true;
            }
            UiCommand::ResetMaterial => {
                self.config.material = Default::default();
            }
            UiCommand::ResetCurrentLook => {
                config::reset_look(&mut self.config);
                // An already-default saved look can still have an edited local draft.
                // Acknowledge the reset and refresh even when no persisted value changed.
                *sync_ui = true;
                refresh = true;
            }
            UiCommand::CopyMaterialTo(key) => {
                if self.active_pack.material_abi < 2 {
                    self.ui.notify(tr(TextId::ErrAuthoredMaterialOnly));
                    return CommandEffect::Skip;
                }
                let supported = key.strip_prefix("pack:").map_or(true, |id| {
                    self.packs.material_abi(id).is_ok_and(|abi| abi >= 2)
                });
                if !supported {
                    self.ui.notify(tr(TextId::ErrTargetMaterial));
                    return CommandEffect::Skip;
                }
                match self.store.copy_material_to(&key, &self.config) {
                    Ok(()) => {
                        if let Some(i) = Design::ALL.iter().position(|d| {
                            let mut defaults = Config::default();
                            config::design(&mut defaults, *d);
                            defaults.design_key() == key
                        }) {
                            self.ui.invalidate_card(i);
                        }
                        self.save_at = Some(now + Duration::from_millis(450));
                        self.ui.notify(tr(TextId::StatusTextureCopied));
                    }
                    Err(e) => self.ui.notify(&e),
                }
            }
            UiCommand::Reset => {
                let old_language = self.config.language;
                let old_autostart = self.config.autostart;
                self.config = Config::default();
                self.config.language = old_language;
                self.config.autostart = old_autostart;
            }
            UiCommand::SavePreset(s) => match self.store.save_preset(&s, &self.config) {
                Ok(()) => {
                    self.names = self.store.names();
                    self.ui.notify(tr(TextId::StatusProfileSaved));
                    *sync_ui = true;
                }
                Err(e) => self.ui.notify(&e),
            },
            UiCommand::LoadPreset(s) => match self.store.load_preset(&s, &self.config) {
                Ok(p) => self.config = p,
                Err(e) => self.ui.notify(&e),
            },
            UiCommand::Apply(mut next) => {
                next.language = self.config.language;
                config::validate(&mut next);
                if next.autostart != self.config.autostart {
                    if self.preview {
                        next.autostart = self.config.autostart;
                        self.ui.notify(tr(TextId::ErrStartupMode));
                    } else if let Err(e) = config::set_autostart(&self.exe, next.autostart) {
                        next.autostart = self.config.autostart;
                        self.ui.notify(&lfmt!(
                            "Could not change startup: {e}",
                            "Не удалось изменить автозапуск: {e}"
                        ))
                    }
                    *sync_ui = true;
                }
                self.config = next;
            }
        }
        CommandEffect::Update {
            reload_pack,
            refresh,
        }
    }
}
