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
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    intel_wallpaper: bool,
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
        self.start_prepared(cmd)?;
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        { self.intel_wallpaper = mode == "--wallpaper"; }
        Ok(())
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
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        if self.intel_wallpaper {
            return self.stop_intel_wallpaper();
        }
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

    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    fn stop_intel_wallpaper(&mut self) -> io::Result<()> {
        use crate::wallpaper::intel_metal_policy::{CONTROLLER_STOP, CONTROLLER_KILL_REAP};
        let Some(child) = self.child.as_mut() else { return Ok(()); };
        // Same private EOF lease, but let the real tail fence and active native
        // run loop retire (the child has its own 4.2s EOF watchdog). The 750ms
        // generic grace period used to kill this still-draining Intel child.
        drop(child.stdin.take());
        let deadline = Instant::now()+CONTROLLER_STOP;
        let mut forced = false;
        let status = 'await_exit: loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                // A race with normal exit is fine, never kill another PID.
                if let Err(e) = child.kill() {
                    if let Some(status) = child.try_wait()? { break status; }
                    return Err(e);
                }
                forced = true;
                let reap = Instant::now()+CONTROLLER_KILL_REAP;
                loop {
                    if let Some(status) = child.try_wait()? { break 'await_exit status; }
                    if Instant::now() >= reap {
                        // Retain the owned child handle for later poll/reap;
                        // don't block the console indefinitely or claim Stop.
                        return Err(io::Error::new(io::ErrorKind::TimedOut,
                            "Intel Metal wallpaper did not exit after bounded Stop and forced termination."));
                    }
                    thread::sleep(Duration::from_millis(12));
                }
            }
            thread::sleep(Duration::from_millis(12));
        };
        self.child = None;
        self.drain_deadline = None;
        self.intel_wallpaper = false;
        if let Some(reader) = self.stderr_reader.take() {
            if reader.is_finished() {
                let _ = reader.join();
            }
        }
        if forced || !status.success() {
            let tail = self.errors.lock()
                .map(|messages| messages.iter().cloned().collect::<Vec<_>>().join("\n"))
                .unwrap_or_default();
            return Err(io::Error::other(format!(
                "Intel Metal wallpaper did not stop cleanly ({status}{}).\n{tail}",
                if forced { ", forced termination" } else { "" })));
        }
        Ok(())
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
