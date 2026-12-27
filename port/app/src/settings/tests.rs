use super::*;
use std::{
    fs, io,
    sync::atomic::{AtomicU64, Ordering},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        // SystemTime may have microsecond resolution (e.g. on macOS), so
        // parallel tests cannot use process ID + timestamp as a unique ID.
        static SEQUENCE: AtomicU64 = AtomicU64::new(0);
        let temp = std::env::temp_dir();
        let process = std::process::id();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        for _ in 0..1024 {
            let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
            let dir = temp.join(format!("voideye-console-test-{process}-{stamp}-{seq}"));
            match fs::create_dir(&dir) {
                Ok(()) => return Self(dir),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => panic!("could not create isolated test directory: {e}"),
            }
        }
        panic!("could not reserve a unique test directory");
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

#[test]
fn parallel_test_directories_remain_isolated() {
    // All workers reserve a directory at once and retain ownership until join.
    let barrier = Arc::new(std::sync::Barrier::new(16));
    let handles: Vec<_> = (0..16)
        .map(|_| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                (0..8).map(|_| Scratch::new()).collect::<Vec<_>>()
            })
        })
        .collect();
    let dirs: Vec<_> = handles
        .into_iter()
        .flat_map(|h| h.join().unwrap())
        .collect();
    let unique: std::collections::HashSet<_> = dirs.iter().map(|d| &d.0).collect();
    assert_eq!(unique.len(), 128);
    assert!(dirs
        .iter()
        .all(|d| fs::read_dir(&d.0).unwrap().next().is_none()));
}
