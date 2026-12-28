//! Per-user XDG autostart, explicitly enabled from Settings. No shell is involved.
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
const PREFIX: &str = "[Desktop Entry]\nType=Application\nName=VoidEye\nComment=Start VoidEye's wallpaper controller\nTerminal=false\nX-VoidEye-Managed=v1\nExec=";
const FILENAME: &str = "io.github.oulmat.VoidEye.desktop";
const LIMIT: u64 = 16384;

pub(super) fn entry_path() -> Result<PathBuf, String> {
    let dir = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .map(|p| p.join(".config"))
        })
        .ok_or("No absolute XDG_CONFIG_HOME or HOME")?;
    Ok(dir.join("autostart").join(FILENAME))
}
fn quote_arg(p: &Path) -> Result<String, String> {
    let s = p.to_str().ok_or("The desktop entry needs a UTF-8 path")?;
    if !p.is_absolute() || s.chars().any(|c| c.is_control()) {
        return Err("The desktop entry needs absolute paths without control characters".into());
    }
    let mut v = String::from("\"");
    for c in s.chars() {
        // Exec unquoting follows ordinary key-file backslash decoding. Escape
        // both levels, and double literal percents before field-code expansion.
        match c {
            '\\' => v.push_str("\\\\\\\\"),
            '"' | '$' => {
                v.push_str("\\\\");
                v.push(c);
            }
            '\u{60}' => {
                v.push_str("\\\\");
                v.push(c);
            }
            '%' => v.push_str("%%"),
            _ => v.push(c),
        }
    }
    v.push('"');
    Ok(v)
}
pub(super) fn desktop(exe: &Path, config: &Path) -> Result<String, String> {
    // Some launchers check existence before expanding %% in the executable name.
    if exe.to_string_lossy().contains(['=', '%']) {
        return Err("For login launch, use an executable path without '=' or '%'".into());
    }
    let body = format!(
        "{PREFIX}{} --session-start --config-dir {}\n",
        quote_arg(exe)?,
        quote_arg(config)?
    );
    if body.len() as u64 > LIMIT {
        return Err("Desktop entry too large".into());
    }
    Ok(body)
}
pub(super) fn enabled(p: &Path, expected: &str) -> Result<bool, String> {
    let m = match fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e.to_string()),
    };
    if m.is_file() && m.len() <= LIMIT {
        let mut s = Vec::new();
        fs::File::open(p)
            .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut s))
            .map_err(|e| e.to_string())?;
        if s == expected.as_bytes() {
            return Ok(true);
        }
    }
    Err(format!(
        "Existing desktop entry differs; left untouched: {}",
        p.display()
    ))
}
pub(super) fn set(p: &Path, expected: &str, on: bool) -> Result<(), String> {
    let current = enabled(p, expected)?;
    if current == on {
        return Ok(());
    }
    if !on {
        return fs::remove_file(p).map_err(|e| e.to_string());
    }
    let dir = p.parent().ok_or("No autostart directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // Publish a complete file exclusively. Never truncate/adopt someone else's entry.
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let (tmp, mut f) = loop {
        let tmp = dir.join(format!(
            ".voideye-{}-{}.tmp",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let mut o = fs::OpenOptions::new();
        o.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            o.mode(0o600);
        }
        match o.open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let written = f.write_all(expected.as_bytes()).and_then(|()| f.sync_all());
    drop(f);
    let r = written.and_then(|()| fs::hard_link(&tmp, p));
    let _ = fs::remove_file(&tmp);
    r.map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reversible_without_altering_foreign_entries() {
        let dir = env::temp_dir().join(format!(
            "ve-login-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join(FILENAME);
        let content = desktop(&dir.join("VoidEye app"), &dir.join("cfg")).unwrap();
        assert!(!enabled(&path, &content).unwrap());
        set(&path, &content, true).unwrap();
        assert!(enabled(&path, &content).unwrap());
        set(&path, &content, true).unwrap();
        set(&path, &content, false).unwrap();
        assert!(!path.exists());
        fs::write(&path, "[Desktop Entry]\nName=Other\n").unwrap();
        assert!(set(&path, &content, false).is_err());
        assert!(set(&path, &content, true).is_err());
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "[Desktop Entry]\nName=Other\n"
        );
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
    #[test]
    fn escape_exec_and_reject_invalid_entries() {
        let dir = env::temp_dir();
        assert!(quote_arg(&dir.join("x%$a\\b"))
            .unwrap()
            .ends_with("x%%\\\\$a\\\\\\\\b\""));
        assert!(desktop(&dir.join("x=y"), &dir).is_err());
        assert!(desktop(&dir.join("100%"), &dir).is_err());
        assert!(desktop(&dir, &dir.join("a\nb")).is_err());
        assert!(quote_arg(Path::new("relative")).is_err());
    }
    #[cfg(unix)]
    #[test]
    fn never_follow_foreign_autostart_symlink() {
        use std::os::unix::fs::symlink;
        let dir = env::temp_dir().join(format!("ve-login-link-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let other = dir.join("other");
        let link = dir.join(FILENAME);
        fs::write(&other, "foo").unwrap();
        symlink(&other, &link).unwrap();
        assert!(set(&link, "foo", false).is_err());
        assert_eq!(fs::read_to_string(&other).unwrap(), "foo");
        fs::remove_file(link).unwrap();
        fs::remove_file(other).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
