//! The portable console owns only its children. The Windows v0.1.1 config, UI and
//! desktop are never touched. The small monitor embeds the actual wallpaper pass.
#[cfg(target_os = "linux")]
mod linux_desktop;
#[cfg(any(target_os = "linux", test))]
mod gnome_setup;
#[cfg(target_os = "macos")]
mod macos_desktop;
mod children;
mod controls;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod local_packs;
mod displays;
mod preview;
mod strings;
#[cfg(test)]
mod tests;
use children::Process;
use eframe::egui::{self, Color32, FontFamily, FontId, RichText};
use preview::Preview;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use strings::Label as L;
use voideye_core::{
    config::{reset_look, Store},
    contracts::{
        i18n::{self, tr, TextId as T},
        Config, Design, Language, Preset,
    },
};

const ACCENT: Color32 = Color32::from_rgb(125, 228, 190);
const INK: Color32 = Color32::from_rgb(10, 17, 21);
const SURFACE: Color32 = Color32::from_rgb(20, 30, 34);
const SAVE_DELAY: Duration = Duration::from_millis(300);
fn native_options() -> eframe::NativeOptions {
    let mut native = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000., 650.])
            .with_min_inner_size([420., 420.]),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut native.wgpu_options.wgpu_setup {
        let baseline = setup.device_descriptor.clone();
        setup.device_descriptor = Arc::new(move |a| {
            let mut desc = baseline(a);
            if let Ok(needed) = crate::gpu::required_limits(a) {
                desc.required_limits.max_uniform_buffer_binding_size = desc
                    .required_limits
                    .max_uniform_buffer_binding_size
                    .max(needed.max_uniform_buffer_binding_size);
            }
            desc
        });
    }
    native
}
pub fn run(config_dir: PathBuf) -> Result<(), String> { run_mode(config_dir, false) }
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn run_at_login(config_dir: PathBuf) -> Result<(), String> { run_mode(config_dir, true) }
fn run_mode(config_dir: PathBuf, _at_login: bool) -> Result<(), String> {
    let native = native_options();
    let final_error = Arc::new(Mutex::new(None));
    let err = final_error.clone();
    eframe::run_native(
        "VoidEye | Signal Studio",
        native,
        Box::new(move |cc| {
            theme(&cc.egui_ctx);
            let console = Console::new(
                config_dir,
                cc.wgpu_render_state.clone(),
                err,
            );
            #[cfg(target_os = "linux")]
            let console = { let mut c = console; if _at_login { c.session_start(); } c };
            #[cfg(target_os = "macos")]
            let console = { let mut c = console; if _at_login { c.mac_session_start(); } c };
            Ok(Box::new(console))
        }),
    )
    .map_err(|e| e.to_string())?;
    let result = final_error
        .lock()
        .map_err(|_| "Settings result unavailable".to_string())?
        .take();
    if let Some(e) = result {
        Err(e)
    } else {
        Ok(())
    }
}
fn theme(ctx: &egui::Context) {
    let mut s = (*ctx.style()).clone();
    s.visuals = egui::Visuals::dark();
    s.visuals.panel_fill = INK;
    s.visuals.extreme_bg_color = Color32::from_rgb(5, 11, 14);
    s.visuals.widgets.inactive.bg_fill = SURFACE;
    s.visuals.selection.bg_fill = Color32::from_rgb(31, 80, 74);
    s.visuals.hyperlink_color = ACCENT;
    s.spacing.item_spacing = egui::vec2(8., 8.);
    s.spacing.button_padding = egui::vec2(10., 6.);
    for font in s.text_styles.values_mut() {
        font.family = FontFamily::Monospace;
    }
    s.text_styles
        .insert(egui::TextStyle::Heading, FontId::monospace(19.));
    ctx.set_style(s);
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Looks,
    Optics,
    Motion,
    Texture,
    System,
    Profiles,
}
const TABS: [(Tab, T); 6] = [
    (Tab::Looks, T::TabLook),
    (Tab::Optics, T::TabOptics),
    (Tab::Motion, T::TabMotion),
    (Tab::Texture, T::TabTexture),
    (Tab::System, T::NavSystem),
    (Tab::Profiles, T::NavProfiles),
];
struct Console {
    #[cfg(target_os = "linux")]
    desktop: linux_desktop::Desktop,
    #[cfg(target_os = "linux")]
    gnome_offer: bool,
    #[cfg(target_os = "linux")]
    gnome_job: Option<std::sync::mpsc::Receiver<Result<gnome_setup::Outcome,String>>>,
    #[cfg(target_os = "macos")]
    desktop_mac: macos_desktop::Desktop,
    dir: PathBuf,
    store: Store,
    c: Config,
    tab: Tab,
    preview: Option<Preview>,
    wall: Process,
    external: Process,
    pending: Option<Instant>,
    save_error: Option<String>,
    notice: Option<String>,
    displays: Vec<String>,
    query: Option<displays::Query>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    local_packs: Vec<voideye_core::contracts::EyePackInfo>,
    reset: bool,
    profile: String,
    replace: Option<String>,
    exit_error: Arc<Mutex<Option<String>>>,
}
impl Console {
    fn new(
        dir: PathBuf,
        state: Option<eframe::egui_wgpu::RenderState>,
        exit_error: Arc<Mutex<Option<String>>>,
    ) -> Self {
        let store = Store::open(dir.clone());
        let c = store.config();
        i18n::set(c.language);
        let notice = store.warning.clone();
        Self {
            dir,
            store,
            c,
            tab: Tab::Looks,
            preview: state.map(Preview::new),
            #[cfg(target_os = "linux")]
            desktop: linux_desktop::Desktop::new(),
            #[cfg(target_os = "linux")]
            gnome_offer: false,
            #[cfg(target_os = "linux")]
            gnome_job: None,
            #[cfg(target_os = "macos")]
            desktop_mac: macos_desktop::Desktop::new(),
            wall: Process::default(),
            external: Process::default(),
            pending: None,
            save_error: None,
            notice,
            displays: Vec::new(),
            query: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            local_packs: Vec::new(),
            reset: false,
            profile: String::new(),
            replace: None,
            exit_error,
        }
    }
    fn persist(&mut self) -> bool {
        match self.store.save(&self.c) {
            Ok(()) => {
                self.pending = None;
                self.save_error = None;
                true
            }
            Err(e) => {
                self.save_error = Some(e);
                self.pending = None;
                false
            }
        }
    }
    fn select(&mut self, p: Preset, id: Option<&str>) {
        self.store.remember(&self.c);
        self.c = self.store.switch(&self.c, p, id.map(str::to_owned));
        self.reset = false;
    }
    fn start_wallpaper(&mut self) {
        #[cfg(target_os = "linux")]
        if crate::gnome::is_gnome_wayland() {
            match crate::gnome::bridge_available() {
                Ok(false) => { self.gnome_offer = true; return; }
                Err(e) => { self.notice = Some(e); return; }
                Ok(true) => {}
            }
        }
        if self.persist() {
            if let Err(e) = self.wall.start("--wallpaper", &self.dir) { self.notice = Some(e); }
        }
    }
    #[cfg(target_os = "linux")]
    fn gnome_setup_panel(&mut self, ui: &mut egui::Ui) {
        use std::sync::mpsc::TryRecvError;
        let ru = i18n::is_russian();
        let result = self.gnome_job.as_ref().map(|job| job.try_recv());
        match result {
            Some(Ok(result)) => {
                self.gnome_job = None;
                self.gnome_offer = false;
                match result {
                    Ok(gnome_setup::Outcome::Ready) => { self.notice = None; self.start_wallpaper(); }
                    Ok(gnome_setup::Outcome::Relogin) => self.notice = Some(if ru {"Расширение установлено. Сохраните работу, выйдите из сеанса GNOME и войдите снова. Затем нажмите «Запустить обои». Перезагрузка ПК не нужна."} else {"Bridge installed. Save your work, log out of GNOME and log back in. Then press Start Wallpaper. No reboot is needed."}.into()),
                    Err(e) => self.notice = Some(e),
                }
            }
            Some(Err(TryRecvError::Disconnected)) => { self.gnome_job = None; self.notice = Some("GNOME bridge setup was interrupted.".into()); }
            Some(Err(TryRecvError::Empty)) => { ui.ctx().request_repaint_after(Duration::from_millis(100)); }
            None => {}
        }
        if !self.gnome_offer { return; }
        ui.separator();
        ui.label(if ru {"Для обоев GNOME требуется локальное расширение VoidEye Desktop Bridge. Установить, обновить или включить его для текущего пользователя? Без sudo, без загрузок. После установки может потребоваться повторный вход."} else {"GNOME wallpaper requires the bundled VoidEye Desktop Bridge. Install, update or enable it for this user? No sudo or downloads. A new login may be required."});
        ui.horizontal_wrapped(|ui| {
            if self.gnome_job.is_some() {
                ui.spinner(); ui.label(if ru {"Настройка расширения…"} else {"Setting up bridge…"});
            } else {
                if ui.button(if ru {"Установить / включить"} else {"Install / enable"}).clicked() {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let ctx = ui.ctx().clone();
                    std::thread::spawn(move || { let _ = tx.send(gnome_setup::setup()); ctx.request_repaint(); });
                    self.gnome_job = Some(rx);
                }
                if ui.button(tr(T::ButtonCancel)).clicked() { self.gnome_offer = false; }
            }
        });
    }
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("VOID / EYE").color(ACCENT).size(20.).strong());
            ui.label(format!(":: {}", L::Strip.t()));
            ui.separator();
            ui.label(if self.wall.running() {
                L::Running.t()
            } else {
                L::Idle.t()
            });
            ui.separator();
            for (l, name) in [(Language::English, "EN"), (Language::Russian, "RU")] {
                if ui.selectable_label(self.c.language == l, name).clicked() {
                    self.c.language = l;
                    i18n::set(l);
                }
            }
        });
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let on = self.wall.running();
            let start_supported = cfg!(any(target_os = "linux", target_os = "macos"));
            if ui
                .add_enabled(
                    on || start_supported,
                    egui::Button::new(if on { L::Stop.t() } else { L::Start.t() }),
                )
                .clicked()
            {
                if on {
                    if let Err(e) = self.wall.stop() {
                        self.notice = Some(e.to_string());
                    }
                } else {
                    self.start_wallpaper();
                }
            }
            let on = self.external.running();
            if ui
                .button(if on {
                    L::EndPreview.t()
                } else {
                    L::Preview.t()
                })
                .clicked()
            {
                if on {
                    if let Err(e) = self.external.stop() {
                        self.notice = Some(e.to_string());
                    }
                } else if self.persist() {
                    if let Err(e) = self.external.start("--preview", &self.dir) {
                        self.notice = Some(e);
                    }
                }
            }
        });
        #[cfg(target_os = "linux")]
        self.gnome_setup_panel(ui);
    }
    fn editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (tab, id) in TABS {
                ui.selectable_value(&mut self.tab, tab, tr(id));
            }
        });
        ui.separator();
        match self.tab {
            Tab::Looks => {
                ui.heading(tr(T::TitleLooks));
                let selected = Design::selected(&self.c);
                let columns = if ui.available_width() >= 448. { 2 } else { 1 };
                egui::Grid::new("looks")
                    .num_columns(columns)
                    .spacing([10., 6.])
                    .show(ui, |ui| {
                        for (n, d) in Design::ALL.into_iter().enumerate() {
                            if ui
                                .selectable_label(
                                    selected == Some(d),
                                    format!("{:02}  {}", n + 1, d.name),
                                )
                                .clicked()
                            {
                                self.select(d.preset, d.id);
                            }
                            if (n + 1) % columns == 0 {
                                ui.end_row();
                            }
                        }
                        if ui
                            .selectable_label(
                                self.c.eye_pack.as_deref() == Some("vesper"),
                                format!("10  {}", L::BuiltinVesper.t()),
                            )
                            .clicked()
                        {
                            self.select(Preset::Original, Some("vesper"));
                        }
                        ui.end_row();
                    });
                ui.separator();
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                self.local_pack_controls(ui);
                ui.label(tr(T::HintResetLook));
                let reset = if self.reset {
                    T::ButtonConfirm
                } else {
                    T::ButtonResetLook
                };
                if ui.button(tr(reset)).clicked() {
                    if self.reset {
                        reset_look(&mut self.c);
                        self.reset = false;
                    } else {
                        self.reset = true;
                    }
                }
                if self.reset {
                    ui.label(tr(T::ConfirmResetSelected));
                    if ui.button(tr(T::ButtonCancel)).clicked() {
                        self.reset = false;
                    }
                }
            }
            Tab::Texture => controls::texture(ui, &mut self.c.material),
            Tab::Optics => controls::optics(ui, &mut self.c),
            Tab::Motion => controls::motion(ui, &mut self.c),
            Tab::Profiles => self.profiles(ui),
            Tab::System => self.system(ui),
        }
    }
    fn profiles(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr(T::SectionProfiles));
        let names = self.store.names();
        if names.is_empty() {
            ui.label(tr(T::EmptyProfiles));
        } else {
            for n in &names {
                if ui.selectable_label(self.profile == *n, n).clicked() {
                    self.profile = n.clone();
                    self.replace = None;
                }
            }
        }
        ui.separator();
        ui.label(tr(T::ProfileName));
        if ui.text_edit_singleline(&mut self.profile).changed() {
            self.replace = None;
        }
        let existing = names.iter().any(|n| n == self.profile.trim());
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.profile.trim().is_empty(),
                    egui::Button::new(tr(T::ButtonSaveProfile)),
                )
                .clicked()
            {
                if existing && self.replace.as_deref() != Some(self.profile.trim()) {
                    self.replace = Some(self.profile.trim().into());
                } else {
                    match self.store.save_preset(self.profile.trim(), &self.c) {
                        Ok(()) => {
                            self.pending = None;
                            self.save_error = None;
                            self.replace = None;
                            self.notice = Some(tr(T::StatusProfileSaved).into());
                        }
                        Err(e) => self.notice = Some(e),
                    }
                }
            }
            if ui
                .add_enabled(existing, egui::Button::new(tr(T::ButtonLoadProfile)))
                .clicked()
            {
                self.store.remember(&self.c);
                match self.store.load_preset(self.profile.trim(), &self.c) {
                    Ok(c) => {
                        #[cfg(any(target_os = "linux", target_os = "macos"))]
                        if let Some(id) = c.eye_pack.as_deref().filter(|id| crate::shader::linux_packs::is_local(id)) {
                            let validation = self.preview.as_mut().ok_or_else(|| tr(T::PreviewUnavailable).to_owned())
                                .and_then(|p| crate::shader::linux_packs::checked(id, |k| p.try_local_shader(k)).map(|_| ()));
                            if let Err(e) = validation { self.notice = Some(e); return; }
                        }
                        self.c = c;
                        i18n::set(self.c.language);
                        self.reset = false;
                        self.replace = None;
                    }
                    Err(e) => self.notice = Some(e),
                }
            }
        });
        if self.replace.is_some() {
            ui.label(L::ProfileReplace.t());
        }
    }
    fn system(&mut self, ui: &mut egui::Ui) {
        ui.heading(tr(T::SectionPerformance));
        #[cfg(target_os = "linux")]
        ui.checkbox(&mut self.c.gaming_mode, tr(T::PauseBehindGames));
        #[cfg(target_os = "macos")]
        {
            ui.checkbox(&mut self.c.gaming_mode, L::MacPauseCovered.t());
            ui.label(L::MacPowerHint.t());
        }
        ui.add(egui::Slider::new(&mut self.c.fps_limit, 1..=240).text(tr(T::FpsLimit)));
        ui.add(egui::Slider::new(&mut self.c.quality, 0.25..=1.0).text(tr(T::RenderQuality)));
        ui.separator();
        ui.heading(tr(T::SectionDisplays));
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(self.query.is_none(), egui::Button::new(tr(T::ButtonReload)))
                .clicked()
            {
                match displays::Query::start() {
                    Ok(q) => self.query = Some(q),
                    Err(e) => self.notice = Some(e),
                }
            }
            if self.c.monitors.is_empty() {
                ui.label(tr(T::DisplaysSelected));
            } else if ui.button(tr(T::ButtonSelectDisplays)).clicked() {
                self.c.monitors.clear();
            }
        });
        if self.displays.is_empty() {
            for m in &self.c.monitors {
                ui.monospace(m);
            }
        }
        for monitor in &self.displays {
            let mut selected = self.c.monitors.is_empty() || self.c.monitors.contains(monitor);
            let enabled = !selected
                || if self.c.monitors.is_empty() {
                    self.displays.len() > 1
                } else {
                    self.c.monitors.len() > 1
                };
            if ui
                .add_enabled(
                    enabled,
                    egui::Checkbox::new(&mut selected, monitor.as_str()),
                )
                .changed()
            {
                displays::select(&mut self.c, &self.displays, monitor, selected);
            }
        }
        ui.separator();
        ui.label(L::Backend.t());
        ui.label(if cfg!(target_os = "macos") {
            L::Mac.t()
        } else if cfg!(target_os = "linux") {
            L::Linux.t()
        } else {
            L::WindowsPreview.t()
        });
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        ui.label(L::Limited.t());
        #[cfg(target_os = "linux")]
        self.linux_session_panel(ui);
        #[cfg(target_os = "macos")]
        self.mac_session_panel(ui);
        ui.label(L::StopHint.t());
    }
    fn monitor(&mut self, ui: &mut egui::Ui) {
        let key = self.c.eye_pack.as_deref();
        let name = Design::selected(&self.c)
            .map(|d| d.name)
            .or(key)
            .unwrap_or("?");
        ui.label(RichText::new(format!("// {} : {}", L::Live.t(), name)).color(ACCENT));
        let w = ui.available_width().clamp(120., 700.);
        if let Some(p) = self.preview.as_mut() {
            p.set_other_renderer(self.wall.running() || self.external.running());
            p.ui(ui, &self.c, w);
        } else {
            ui.label(tr(T::PreviewUnavailable));
        }
        ui.small(L::Hint.t());
        ui.separator();
    }
}
impl eframe::App for Console {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        {
            static FIRST: std::sync::Once = std::sync::Once::new();
            FIRST.call_once(|| eprintln!("macOS settings runtime: first UI update"));
        }
        #[cfg(target_os = "linux")]
        self.linux_tick(ctx);
        let before = self.c.clone();
        let now = Instant::now();
        if let Some(q) = self.query.as_mut() {
            if let Some(result) = q.poll() {
                self.query = None;
                match result {
                    Ok(ids) => self.displays = ids,
                    Err(e) => self.notice = Some(e),
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        for p in [&mut self.wall, &mut self.external] {
            if let Some(e) = p.poll() {
                self.notice = Some(e);
            }
        }
        #[cfg(target_os = "macos")]
        self.mac_tick(ctx);
        if self.wall.running() || self.external.running() {
            ctx.request_repaint_after(Duration::from_millis(400));
        }
        egui::TopBottomPanel::top("head").show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            if let Some(err) = self.save_error.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(Color32::LIGHT_RED, err);
                    if ui.button(L::Retry.t()).clicked() {
                        self.persist();
                    }
                });
            } else if let Some(m) = self.notice.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(m);
                    if ui.small_button("×").clicked() {
                        self.notice = None;
                    }
                });
            } else {
                ui.small(if self.pending.is_some() {
                    L::Pending.t()
                } else {
                    L::Saved.t()
                });
            }
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if ui.available_width() >= 790. {
                ui.columns(2, |cols| {
                    self.monitor(&mut cols[0]);
                    egui::ScrollArea::vertical()
                        .id_salt("controls")
                        .auto_shrink([false, false])
                        .show(&mut cols[1], |ui| self.editor(ui));
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("compact")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.monitor(ui);
                        self.editor(ui);
                    });
            }
        });
        if self.c != before {
            self.pending = Some(now + SAVE_DELAY);
            self.save_error = None;
        }
        if let Some(due) = self.pending {
            if now >= due {
                self.persist();
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        if self.pending.is_some() || self.save_error.is_some() {
            if !self.persist() {
                if let Ok(mut e) = self.exit_error.lock() {
                    *e = self.save_error.clone();
                }
            }
        }
    }
}
