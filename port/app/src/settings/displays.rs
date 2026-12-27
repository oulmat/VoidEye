use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};
use voideye_core::contracts::Config;

/// The GUI never creates a second EventLoop in this process. Query on explicit
/// refresh, always bound wait time and reap even when the console closes.
pub(super) struct Query {
    child: Child,
    receiver: Receiver<Result<String, String>>,
    started: Instant,
}
impl Query {
    pub fn start() -> Result<Self, String> {
        let mut cmd = Command::new(std::env::current_exe().map_err(|e| e.to_string())?);
        cmd.arg("--list-monitors")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.spawn().map_err(|e| e.to_string())?;
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut s = String::new();
            let result = stdout
                .take(64 * 1024)
                .read_to_string(&mut s)
                .map(|_| s)
                .map_err(|e| e.to_string());
            let _ = tx.send(result);
        });
        Ok(Self {
            child,
            receiver: rx,
            started: Instant::now(),
        })
    }
    pub fn poll(&mut self) -> Option<Result<Vec<String>, String>> {
        if self.started.elapsed() > Duration::from_secs(8) {
            return Some(Err("Display query timed out".into()));
        }
        match self.child.try_wait() {
            Ok(None) => None,
            Err(e) => Some(Err(e.to_string())),
            Ok(Some(s)) if !s.success() => Some(Err(format!("--list-monitors: {s}"))),
            Ok(Some(_)) => match self.receiver.try_recv() {
                Err(TryRecvError::Empty) => None,
                Err(e) => Some(Err(e.to_string())),
                Ok(s) => Some(s.map(|s| {
                    let mut ids = Vec::new();
                    for row in s.lines().take(64) {
                        let id = row.trim();
                        if !id.is_empty()
                            && id.len() <= 256
                            && !id.chars().any(char::is_control)
                            && !ids.iter().any(|v| v == id)
                        {
                            ids.push(id.to_owned());
                        }
                    }
                    ids
                })),
            },
        }
    }
}
impl Drop for Query {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Empty means every monitor. Never translate deselecting the last *visible*
/// monitor into "all": keep that selection until the explicit All button.
pub(super) fn select(c: &mut Config, available: &[String], toggle: &str, on: bool) {
    if c.monitors.is_empty() {
        c.monitors = available.to_vec();
    }
    if on {
        if !c.monitors.iter().any(|s| s == toggle) {
            c.monitors.push(toggle.into());
        }
    } else if c.monitors.len() > 1 {
        c.monitors.retain(|s| s != toggle);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn last_monitor_is_not_implicit_all() {
        let mut c = Config::default();
        let list = vec!["left".into(), "right".into()];
        select(&mut c, &list, "right", false);
        assert_eq!(c.monitors, &["left"]);
        select(&mut c, &list, "left", false);
        assert_eq!(c.monitors, &["left"]);
        select(&mut c, &list, "right", true);
        assert_eq!(c.monitors.len(), 2);
    }
}
