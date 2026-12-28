//! Explicit one-click setup for the bundled user-owned GNOME bridge.
//! No global settings, sudo, session restart, downloads, or implicit login installation.
use std::path::Path;
const UUID: &str = "voideye@oulmat.github.io";
const BUNDLE: &str = "voideye@oulmat.github.io.shell-extension.zip";
const VERSION: u32 = 2;
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Ready,
    Relogin,
}
fn major(s: &str) -> Option<u32> {
    s.trim()
        .strip_prefix("GNOME Shell ")?
        .split('.')
        .next()?
        .parse()
        .ok()
}
fn version(s: &str) -> Option<u32> {
    s.lines()
        .find_map(|line| line.trim().strip_prefix("Version:")?.trim().parse().ok())
}
// CLI output uses LC_ALL=C. An absent extension is distinct from an unknown version.
fn plan_with<F>(shell: &str, bundle: &Path, mut call: F) -> Result<Outcome, String>
where
    F: FnMut(&[&std::ffi::OsStr]) -> Result<Option<String>, String>,
{
    use std::ffi::OsStr;
    if !matches!(major(shell), Some(46 | 48 | 51)) {
        return Err(format!(
            "Unsupported GNOME Shell: {}. Preview still works.",
            shell.trim()
        ));
    }
    let info = [OsStr::new("info"), OsStr::new(UUID)];
    let enable = [OsStr::new("enable"), OsStr::new(UUID)];
    let initial = call(&info)?;
    match initial.as_deref().map(version) {
        Some(Some(v)) if v == VERSION => {
            call(&enable)?;
            return Ok(Outcome::Ready);
        }
        Some(Some(v)) if v < VERSION => {
            // Only our old bridge, after an explicit user confirmation.
            call(&[OsStr::new("uninstall"), OsStr::new(UUID)])?;
        }
        Some(_) => {
            return Err(
                "Unrecognized or newer VoidEye extension version; refusing to overwrite it.".into(),
            )
        }
        None => {}
    }
    call(&[
        OsStr::new("install"),
        OsStr::new("--force"),
        bundle.as_os_str(),
    ])?;
    if call(&info)?.as_deref().and_then(version) == Some(VERSION) {
        call(&enable)?;
        Ok(Outcome::Ready)
    } else {
        Ok(Outcome::Relogin)
    }
}
#[cfg(target_os = "linux")]
fn run_cli(program: &str, args: &[&std::ffi::OsStr]) -> Result<std::process::Output, String> {
    std::process::Command::new("/usr/bin/timeout")
        .args(["--kill-after=2s", "15s", program])
        .args(args)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))
}
#[cfg(target_os = "linux")]
pub(super) fn setup() -> Result<Outcome, String> {
    if !crate::gnome::is_gnome_wayland() {
        return Err("Not a GNOME Wayland session.".into());
    }
    if crate::gnome::bridge_available()? {
        return Ok(Outcome::Ready);
    }
    let shell = run_cli("/usr/bin/gnome-shell", &[std::ffi::OsStr::new("--version")])?;
    if !shell.status.success() {
        return Err("Cannot determine GNOME Shell version.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let bundle = exe
        .parent()
        .ok_or("Missing executable directory")?
        .join(BUNDLE);
    // Never use a missing bundle, arbitrary path, or a downloaded extension.
    if !std::fs::symlink_metadata(&bundle).is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
    {
        return Err(
            "The bundled VoidEye Desktop Bridge ZIP is missing; re-extract the full Linux archive."
                .into(),
        );
    }
    let outcome = plan_with(&String::from_utf8_lossy(&shell.stdout), &bundle, |args| {
        let output = run_cli("/usr/bin/gnome-extensions", args)?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        let stderr = String::from_utf8_lossy(&output.stderr);
        if output.status.success() {
            return Ok(Some(stdout));
        }
        // GNOME CLI returns a nonzero error for an extension it has not discovered.
        if args
            .first()
            .is_some_and(|s| *s == std::ffi::OsStr::new("info"))
            && stderr.contains(UUID)
            && (stderr.contains("does not exist")
                || stderr.contains("doesn't exist")
                || stderr.contains("not found"))
        {
            return Ok(None);
        }
        Err(format!(
            "gnome-extensions: {} {}",
            output.status,
            stderr.trim()
        ))
    })?;
    if outcome == Outcome::Ready {
        for _ in 0..20 {
            if crate::gnome::bridge_available()? {
                return Ok(Outcome::Ready);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        return Err("GNOME did not create the VoidEye bridge socket after enable. Check Extensions for errors.".into());
    }
    Ok(outcome)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    fn simulated(
        shell: &str,
        responses: &[Option<&str>],
    ) -> (Result<Outcome, String>, Vec<Vec<String>>) {
        let mut responses: VecDeque<_> = responses.iter().copied().collect();
        let mut calls = Vec::new();
        let result = plan_with(shell, Path::new(BUNDLE), |args| {
            calls.push(
                args.iter()
                    .map(|s| s.to_string_lossy().into_owned())
                    .collect(),
            );
            Ok(responses
                .pop_front()
                .expect("unexpected CLI call")
                .map(str::to_owned))
        });
        assert!(responses.is_empty());
        (result, calls)
    }
    #[test]
    fn supported_majors_and_unknown() {
        for s in ["GNOME Shell 46.9", "GNOME Shell 48.7", "GNOME Shell 51.2"] {
            let (r, c) = simulated(s, &[Some("  Version: 2"), Some("")]);
            assert_eq!(r, Ok(Outcome::Ready));
            assert_eq!(c[1][0], "enable");
        }
        assert!(simulated("GNOME Shell 52.0", &[]).0.is_err());
    }
    #[test]
    fn old_is_replaced_and_relogin_is_reported() {
        let (r, c) = simulated(
            "GNOME Shell 51.2",
            &[Some("Version: 1"), Some(""), Some(""), None],
        );
        assert_eq!(r, Ok(Outcome::Relogin));
        assert_eq!(
            c.iter().map(|a| a[0].as_str()).collect::<Vec<_>>(),
            ["info", "uninstall", "install", "info"]
        );
        assert_eq!(c[2][1], "--force");
    }
    #[test]
    fn new_install_can_enable_without_relogin() {
        let (r, c) = simulated(
            "GNOME Shell 51.2",
            &[None, Some(""), Some("Version: 2"), Some("")],
        );
        assert_eq!(r, Ok(Outcome::Ready));
        assert_eq!(c[3][0], "enable");
    }
    #[test]
    fn no_downgrade_or_unknown_overwrite() {
        for info in ["Version: 3", "garbage"] {
            let (r, c) = simulated("GNOME Shell 51.2", &[Some(info)]);
            assert!(r.is_err());
            assert_eq!(c.len(), 1);
        }
    }
}
