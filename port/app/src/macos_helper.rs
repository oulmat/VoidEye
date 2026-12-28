//! Resolve the dedicated packaged macOS wallpaper agent without touching user
//! paths, permissions, or any running process. Development binaries remain
//! self-contained; a damaged packaged app must not fall back to the settings
//! executable (which has foreground LaunchServices identity).
use std::path::{Path, PathBuf};

const HELPER: &str = "VoidEyeWallpaper.app";
const EXECUTABLE: &str = "voideye-port";

fn app_directory(exe: &Path) -> Option<&Path> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    if exe.file_name()? != EXECUTABLE || macos.file_name()? != "MacOS"
        || contents.file_name()? != "Contents" || bundle.extension()? != "app" {
        return None;
    }
    Some(bundle)
}

pub fn is_wallpaper_helper(exe: &Path) -> bool {
    app_directory(exe).and_then(Path::file_name).is_some_and(|name| name == HELPER)
}

pub fn wallpaper_helper_candidate(exe: &Path) -> Option<PathBuf> {
    let bundle = app_directory(exe)?;
    if is_wallpaper_helper(exe) {
        return None;
    }
    Some(bundle.join("Contents").join("Helpers").join(HELPER)
        .join("Contents").join("MacOS").join(EXECUTABLE))
}

pub fn wallpaper_program(exe: &Path) -> Result<PathBuf, String> {
    match wallpaper_helper_candidate(exe) {
        Some(helper) if helper.is_file() => Ok(helper),
        Some(_) => Err("The packaged wallpaper helper is missing. Re-extract the full signed VoidEye.app from its original ZIP.".into()),
        None => Ok(exe.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn outer_app_routes_to_distinct_helper_even_if_renamed() {
        let outer=Path::new("/test/renamed.app/Contents/MacOS/voideye-port");
        let candidate=wallpaper_helper_candidate(outer).unwrap();
        assert_eq!(candidate,Path::new("/test/renamed.app/Contents/Helpers/VoidEyeWallpaper.app/Contents/MacOS/voideye-port"));
        assert!(is_wallpaper_helper(&candidate));
        assert!(wallpaper_helper_candidate(&candidate).is_none());
    }
    #[test]
    fn unbundled_development_and_missing_helper_behavior() {
        let dev=Path::new("target/release/voideye-port");
        assert_eq!(wallpaper_program(dev).unwrap(),dev);
        let missing=Path::new("nonexistent-test-voideye.app/Contents/MacOS/voideye-port");
        assert!(wallpaper_program(missing).is_err());
    }
}
