//! Explicit one-click setup for the bundled user-owned GNOME bridge.
//! No global settings, sudo, session restart, downloads, or implicit login installation.
use std::path::Path;
const UUID: &str = "voideye@oulmat.github.io";
const BUNDLE: &str = "voideye@oulmat.github.io.shell-extension.zip";
const VERSION: u32 = 4;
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
fn plan_with<F>(
    shell: &str,
    bundle: &Path,
    disk: Option<u32>,
    mut call: F,
) -> Result<Outcome, String>
where
    F: FnMut(&[&std::ffi::OsStr]) -> Result<Option<String>, String>,
{
    use std::ffi::OsStr;
    if !matches!(major(shell), Some(45..=51)) {
        return Err(format!(
            "Unsupported GNOME Shell: {}. Preview still works.",
            shell.trim()
        ));
    }
    let info = [OsStr::new("info"), OsStr::new(UUID)];
    let enable = [OsStr::new("enable"), OsStr::new(UUID)];
    let mut info_text = call(&info)?;
    let loaded = info_text
        .as_deref()
        .map(|s| version(s).ok_or("Unknown extension version"))
        .transpose()?;
    if [disk, loaded]
        .into_iter()
        .flatten()
        .any(|v| v == 0 || v > VERSION)
    {
        return Err("Refusing to overwrite an unknown or newer VoidEye extension.".into());
    }
    if disk != Some(VERSION) && loaded != Some(VERSION) {
        // Never uninstall first or force-overwrite a path unknown to us.
        // On Wayland the session may keep reporting the old module until login.
        if disk.is_some() {
            call(&[
                OsStr::new("install"),
                OsStr::new("--force"),
                bundle.as_os_str(),
            ])?;
        } else {
            call(&[OsStr::new("install"), bundle.as_os_str()])?;
        }
        info_text = call(&info)?;
    }
    if info_text.as_deref().and_then(version) != Some(VERSION) {
        return Ok(Outcome::Relogin);
    }
    // Setup is called only when the expected endpoint is unavailable.
    // Recover a known current extension left active/ERROR without a listener.
    if info_text
        .as_deref()
        .is_some_and(|s| active(s) || s.lines().any(|l| l.trim() == "State: ERROR"))
    {
        call(&[OsStr::new("disable"), OsStr::new(UUID)])?;
    }
    call(&enable)?;
    Ok(Outcome::Ready)
}

fn active(info: &str) -> bool {
    version(info) == Some(VERSION)
        && info.lines().any(|line| {
            matches!(
                line.trim().strip_prefix("State:").map(str::trim),
                Some("ACTIVE" | "ENABLED")
            )
        })
}

// During login, Shell can briefly drop a read-only info call even
// after creating the socket. Retry inspection only, never installation.
fn inspect_with<F>(mut query: F) -> Result<Option<String>, String>
where
    F: FnMut() -> Result<Option<String>, String>,
{
    match query() {
        Err(e) if e.contains("Failed to connect to GNOME Shell") => {
            std::thread::sleep(std::time::Duration::from_millis(300));
            query()
        }
        result => result,
    }
}

#[cfg(target_os = "linux")]
fn installed() -> Result<Option<u32>, String> {
    use std::os::unix::fs::MetadataExt;
    use std::{env, fs, path::PathBuf};
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .ok_or("Missing user data directory")?;
    let path = data.join("gnome-shell/extensions").join(UUID);
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        x => x.map_err(|e| e.to_string())?,
    };
    let uid = fs::metadata("/proc/self").map_err(|e| e.to_string())?.uid();
    let file = path.join("metadata.json");
    if !meta.is_dir()
        || meta.uid() != uid
        || !fs::symlink_metadata(&file)
            .is_ok_and(|m| m.is_file() && m.uid() == uid && m.len() <= 65536)
    {
        return Err("Refusing to replace an unrecognized local extension path.".into());
    }
    let obj: serde_json::Value =
        serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    if obj["uuid"] != UUID {
        return Err("Unexpected installed extension UUID.".into());
    }
    obj["version"]
        .as_u64()
        .and_then(|v| u32::try_from(v).ok())
        .map(Some)
        .ok_or_else(|| "Unknown installed extension version.".into())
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
    let command = |args: &[&std::ffi::OsStr]| -> Result<Option<String>, String> {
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
    };
    let cli = |args: &[&std::ffi::OsStr]| {
        if args
            .first()
            .is_some_and(|s| *s == std::ffi::OsStr::new("info"))
        {
            inspect_with(|| command(args))
        } else {
            command(args)
        }
    };
    let outcome = plan_with(
        &String::from_utf8_lossy(&shell.stdout),
        &bundle,
        installed()?,
        cli,
    )?;
    if outcome == Outcome::Ready {
        let mut last = String::new();
        for attempt in 0..20 {
            if attempt == 0 || attempt == 19 || crate::gnome::bridge_available()? {
                last = cli(&["info".as_ref(), UUID.as_ref()])?.unwrap_or_default();
                if active(&last) && crate::gnome::bridge_available()? {
                    return Ok(Outcome::Ready);
                }
                if last.contains("log out") {
                    return Ok(Outcome::Relogin);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let state = last
            .lines()
            .find(|line| line.trim().starts_with("State:"))
            .unwrap_or("unknown state");
        return Err(format!("VoidEye bridge did not start ({state}). Check Extensions for errors and ensure user extensions are enabled."));
    }
    Ok(outcome)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    fn simulated(
        shell: &str,
        disk: Option<u32>,
        responses: &[Option<&str>],
    ) -> (Result<Outcome, String>, Vec<Vec<String>>) {
        let mut responses: VecDeque<_> = responses.iter().copied().collect();
        let mut calls = Vec::new();
        let result = plan_with(shell, Path::new(BUNDLE), disk, |args| {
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
    fn transient_shell_inspection_retries_but_other_errors_propagate() {
        let mut calls = 0;
        assert_eq!(
            inspect_with(|| {
                calls += 1;
                if calls == 1 {
                    Err("Failed to connect to GNOME Shell".into())
                } else {
                    Ok(Some("Version: 4".into()))
                }
            }),
            Ok(Some("Version: 4".into()))
        );
        assert_eq!(calls, 2);
        let _ = inspect_with(|| {
            calls += 1;
            Err("permission denied".into())
        });
        assert_eq!(calls, 3);
    }
    #[test]
    fn supported_majors_and_unknown() {
        for v in 45..=51 {
            let (r, c) = simulated(
                &format!("GNOME Shell {v}.2"),
                Some(4),
                &[Some("Version: 4"), Some("")],
            );
            assert_eq!(r, Ok(Outcome::Ready));
            assert_eq!(c[1][0], "enable");
        }
        assert!(simulated("GNOME Shell 52.0", None, &[]).0.is_err());
        assert!(active("Version: 4\n State: ACTIVE"));
        assert!(active("Version: 4\n State: ENABLED"));
        for state in ["DISABLED", "INACTIVE", "OUT OF DATE", "ERROR"] {
            assert!(!active(&format!("Version: 4\n State: {state}")));
        }
    }
    #[test]
    fn upgrade_once_even_if_shell_caches_v3() {
        let (r, c) = simulated(
            "GNOME Shell 51.2",
            Some(3),
            &[Some("Version: 3"), Some(""), Some("Version: 3")],
        );
        assert_eq!(r, Ok(Outcome::Relogin));
        assert_eq!(c[1][..2], ["install", "--force"]);
        let (r, c) = simulated("GNOME Shell 51.2", Some(4), &[Some("Version: 3")]);
        assert_eq!(r, Ok(Outcome::Relogin));
        assert_eq!(c.len(), 1);
    }
    #[test]
    fn new_install_can_enable_without_relogin() {
        let (r, c) = simulated(
            "GNOME Shell 51.2",
            None,
            &[None, Some(""), Some("Version: 4"), Some("")],
        );
        assert_eq!(r, Ok(Outcome::Ready));
        assert_eq!(c[1], ["install", BUNDLE]);
        assert_eq!(c[3][0], "enable");
        assert_eq!(
            simulated("GNOME Shell 51.0", None, &[None, Some(""), None]).0,
            Ok(Outcome::Relogin)
        );
    }
    #[test]
    fn stale_current_extension_is_reenabled() {
        let (r, c) = simulated(
            "GNOME Shell 51.2",
            Some(4),
            &[Some("Version: 4\nState: ERROR"), Some(""), Some("")],
        );
        assert_eq!(r, Ok(Outcome::Ready));
        assert_eq!(c[1][0], "disable");
        assert_eq!(c[2][0], "enable");
    }
    #[test]
    fn no_downgrade_or_unknown_overwrite() {
        for info in ["Version: 5", "garbage"] {
            assert!(simulated("GNOME Shell 51.2", Some(3), &[Some(info)])
                .0
                .is_err());
        }
        assert!(simulated("GNOME Shell 51.2", Some(5), &[None]).0.is_err());
    }
}
