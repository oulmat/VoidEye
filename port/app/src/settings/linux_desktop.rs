//! GNOME/KDE/Xfce tray when an SNI host exists; login entry is explicit and per-user.
mod autostart;
use super::*;
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
};
const ADAPTER: &str = include_str!("linux_desktop/tray.py");
enum Event {
    Ready,
    NoHost,
    Show,
    Start,
    Stop,
    Quit,
    Gone,
}
struct Tray {
    child: Child,
    input: ChildStdin,
    events: Receiver<Event>,
    ready: bool,
    previous: Option<(bool, bool)>,
}
impl Tray {
    fn new(ctx: egui::Context) -> Result<Self, String> {
        // Absolute system interpreter, isolated mode: never import from cwd or a user's PYTHONPATH.
        let mut child = Command::new("/usr/bin/python3")
            .args(["-I", "-u", "-c", ADAPTER])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let input = child.stdin.take().expect("piped stdin");
        let out = child.stdout.take().expect("piped stdout");
        let (tx, events) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                let ev = match line.as_str() {
                    "READY" => Event::Ready,
                    "NO_HOST" => Event::NoHost,
                    "SHOW" => Event::Show,
                    "START" => Event::Start,
                    "STOP" => Event::Stop,
                    "QUIT" => Event::Quit,
                    _ => continue,
                };
                if tx.send(ev).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
            let _ = tx.send(Event::Gone);
            ctx.request_repaint();
        });
        Ok(Self {
            child,
            input,
            events,
            ready: false,
            previous: None,
        })
    }
    fn sync(&mut self, ru: bool, running: bool) {
        if self.previous != Some((ru, running)) {
            if writeln!(
                self.input,
                "{} {}",
                if ru { "RU" } else { "EN" },
                if running { 1 } else { 0 }
            )
            .is_ok()
            {
                self.previous = Some((ru, running))
            }
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
pub(super) struct Desktop {
    tray: Option<Tray>,
    attempted: bool,
    login_pending: bool, // login mode only, never on a manual launch
    entry: Option<Result<(PathBuf, String, bool), String>>,
}
impl Desktop {
    pub fn new() -> Self {
        Self {
            tray: None,
            attempted: false,
            login_pending: false,
            entry: None,
        }
    }
    fn entry(dir: &Path) -> Result<(PathBuf, String, bool), String> {
        let p = autostart::entry_path()?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cfg = std::path::absolute(dir).map_err(|e| e.to_string())?;
        let text = autostart::desktop(&exe, &cfg)?;
        let on = autostart::enabled(&p, &text)?;
        Ok((p, text, on))
    }
}
fn local(en: &'static str, ru: &'static str) -> &'static str {
    if i18n::is_russian() {
        ru
    } else {
        en
    }
}
impl Console {
    pub(super) fn session_start(&mut self) {
        self.desktop.login_pending = true;
    }
    pub(super) fn linux_tick(&mut self, ctx: &egui::Context) {
        if !self.desktop.attempted {
            self.desktop.attempted = true;
            self.desktop.tray = Tray::new(ctx.clone()).ok();
        }
        let mut start = std::mem::take(&mut self.desktop.login_pending);
        let mut stop = false;
        let mut gone = false;
        if let Some(t) = &mut self.desktop.tray {
            while let Ok(event) = t.events.try_recv() {
                match event {
                    Event::Ready => t.ready = true,
                    Event::NoHost => t.ready = false,
                    Event::Show => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    Event::Start => {
                        start = true;
                        stop = false;
                    }
                    Event::Stop => {
                        stop = true;
                        start = false;
                    }
                    Event::Quit => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                    Event::Gone => {
                        gone = true;
                        break;
                    }
                }
            }
        }
        if gone {
            self.desktop.tray = None;
        }
        if stop {
            if let Err(e) = self.wall.stop() {
                self.notice = Some(e.to_string());
            }
        }
        if start && !self.wall.running() && self.persist() {
            if let Err(e) = self.wall.start("--wallpaper", &self.dir) {
                self.notice = Some(e);
            }
        }
        if let Some(t) = &mut self.desktop.tray {
            t.sync(i18n::is_russian(), self.wall.running());
        }
    }
    pub(super) fn linux_session_panel(&mut self, ui: &mut egui::Ui) {
        ui.separator();
        ui.heading(local("Linux session", "Сеанс Linux"));
        let ready = self.desktop.tray.as_ref().is_some_and(|t| t.ready);
        if ready {
            if ui
                .button(local(
                    "Minimize settings (tray stays active)",
                    "Свернуть настройки (трей останется активен)",
                ))
                .clicked()
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
        } else {
            ui.small(local(
                "Tray unavailable. Settings and wallpaper controls still work.",
                "Трей недоступен. Настройки и управление обоями продолжают работать.",
            ));
        }
        let entry = self
            .desktop
            .entry
            .get_or_insert_with(|| Desktop::entry(&self.dir));
        match entry {
            Ok((p, text, current)) => {
                let mut selected = *current;
                if ui
                    .checkbox(
                        &mut selected,
                        local("Start wallpaper at login", "Запускать обои при входе"),
                    )
                    .changed()
                {
                    match autostart::set(p, text, selected) {
                        Ok(()) => *current = selected,
                        Err(e) => {
                            self.notice = Some(e);
                            self.desktop.entry = None;
                        }
                    }
                }
            }
            Err(e) => {
                ui.small(e.as_str());
            }
        }
        // Never hide/quit into an absent tray. Ordinary Close always stops owned children.
    }
}
