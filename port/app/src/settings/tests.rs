use super::*;
use std::fs;

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "voideye-console-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("VoidEye.json"));
        let _ = fs::remove_dir(&self.0);
    }
}
#[test]
fn console_retains_custom_look_language_and_active_profile_across_restart() {
    let test = Scratch::new();
    let mut app = Console::new(test.0.clone(), None, Default::default());
    assert_eq!(app.c.language, Language::English);
    assert!(!app.wall.running() && !app.external.running());
    app.select(Preset::Original, Some("rubric"));
    app.c.pupil_size = 0.56;
    app.c.language = Language::Russian;
    app.select(Preset::Terminal, None);
    app.c.quality = 0.67;
    app.select(Preset::Original, Some("rubric"));
    assert_eq!(app.c.pupil_size, 0.56);
    app.store.save_preset("test", &app.c).unwrap();
    reset_look(&mut app.c);
    assert_ne!(app.c.pupil_size, 0.56);
    assert_eq!(app.c.quality, 0.67);
    app.c = app.store.load_preset("test", &app.c).unwrap();
    assert_eq!(app.c.pupil_size, 0.56);
    app.pending = Some(Instant::now() + SAVE_DELAY);
    drop(app);
    let restored = Store::open(test.0.clone()).config();
    assert_eq!(restored.language, Language::Russian);
    assert_eq!(restored.eye_pack.as_deref(), Some("rubric"));
    assert_eq!(restored.pupil_size, 0.56);
}
#[test]
fn every_panel_builds_without_gpu_or_desktop_writes() {
    let test = Scratch::new();
    let ctx = egui::Context::default();
    theme(&ctx);
    let mut app = Console::new(test.0.clone(), None, Default::default());
    for w in [400., 940.] {
        for lang in [Language::Russian, Language::English] {
            app.c.language = lang;
            i18n::set(lang);
            for (tab, _) in TABS {
                app.tab = tab;
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, 600.),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        app.toolbar(ui);
                        app.monitor(ui);
                        app.editor(ui);
                    });
                });
                assert!(!out.shapes.is_empty());
            }
        }
    }
    assert_eq!(fs::read_dir(&test.0).unwrap().count(), 0);
}
