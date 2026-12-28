//! Owned subprocesses only: another app instance is never killed by name or PID.
#[cfg(test)]
#[path = "lease_probe.rs"]
mod lease_probe;
use std::{
    collections::VecDeque,
    io::{self, BufRead, BufReader},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct Process {
    child: Option<Child>,
    errors: Arc<Mutex<VecDeque<String>>>,
    stderr_reader: Option<thread::JoinHandle<()>>,
    drain_deadline: Option<Instant>,
}
impl Process {
    pub fn running(&self) -> bool {
        self.child.is_some()
    }
    pub fn start(&mut self, mode: &str, dir: &Path) -> Result<(), String> {
        if self.running() {
            return Ok(());
        }
        let exe=std::env::current_exe().map_err(|e| e.to_string())?;
        #[cfg(target_os = "macos")]
        let exe=if mode=="--wallpaper" {crate::macos_helper::wallpaper_program(&exe)?} else {exe};
        let mut cmd = Command::new(exe);
        cmd.arg(mode)
            .arg("--config-dir")
            .arg(dir)
            .env("VOIDEYE_CONTROL_PIPE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        self.start_prepared(cmd)
    }
    fn start_prepared(&mut self, mut cmd: Command) -> Result<(), String> {
        if self.running() {
            return Ok(());
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        // Keep the native reason as well as Rust's final summary; bounded
        // storage and no pipe blockage. A new Start forgets old diagnostics.
        self.errors = Arc::new(Mutex::new(VecDeque::new()));
        self.drain_deadline = None;
        self.stderr_reader = None;
        if let Some(stream) = child.stderr.take() {
            let last = self.errors.clone();
            self.stderr_reader = Some(thread::spawn(move || {
                let mut stream = BufReader::new(stream);
                let mut buf = Vec::with_capacity(4096);
                loop {
                    use std::io::Read;
                    buf.clear();
                    match (&mut stream).take(4096).read_until(b'\n', &mut buf) {
                        Ok(0) | Err(_) => break,
                        _ => {}
                    }
                    if let Ok(mut message) = last.lock() {
                        let s = String::from_utf8_lossy(&buf);
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            if message.len() == 6 {
                                message.pop_front();
                            }
                            message.push_back(trimmed.chars().take(512).collect());
                        }
                    }
                }
            }));
        }
        self.child = Some(child);
        Ok(())
    }
    pub fn poll(&mut self) -> Option<String> {
        let c = self.child.as_mut()?;
        match c.try_wait() {
            Ok(None) => None,
            Ok(Some(s)) => {
                // try_wait can finish just before the reader sees the last
                // bytes. Give it a short bounded drain without blocking the UI.
                if self
                    .stderr_reader
                    .as_ref()
                    .is_some_and(|r| !r.is_finished())
                {
                    let deadline = self
                        .drain_deadline
                        .get_or_insert_with(|| Instant::now() + Duration::from_millis(250));
                    if Instant::now() < *deadline {
                        return None;
                    }
                }
                if let Some(reader) = self.stderr_reader.take() {
                    if reader.is_finished() {
                        let _ = reader.join();
                    }
                }
                self.drain_deadline = None;
                self.child.take();
                if s.success() {
                    None
                } else {
                    let msg = self
                        .errors
                        .lock()
                        .map(|m| m.iter().cloned().collect::<Vec<_>>().join("\n"))
                        .unwrap_or_default();
                    Some(format!(
                        "{} ({s}): {msg}",
                        super::strings::Label::ProcessExit.t()
                    ))
                }
            }
            Err(e) => Some(e.to_string()),
        }
    }
    pub fn stop(&mut self) -> io::Result<()> {
        if let Some(child) = self.child.as_mut() {
            // EOF is a private, one-way lease: a crash of this controller also
            // closes the writer. Allow normal winit teardown before fallback.
            drop(child.stdin.take());
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(750);
            loop {
                if child.try_wait()?.is_some() {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    // Child may have finished between try_wait() and kill().
                    if let Err(e) = child.kill() {
                        if child.try_wait()?.is_none() {
                            return Err(e);
                        }
                    }
                    child.wait()?;
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(12));
            }
            self.child = None;
            self.stderr_reader = None;
            self.drain_deadline = None;
        }
        Ok(())
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
