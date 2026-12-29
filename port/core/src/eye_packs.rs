//! Opt-in local HLSL packs. Discovery only parses bounded manifests; no shader compilation
//! or filesystem polling in the render loop. No includes, plug-in DLLs, scripts or network.
use crate::contracts::i18n::{lfmt, tr, TextId};
use crate::contracts::{Design, EyePackInfo};
use serde::Deserialize;
use std::fs;
use std::io::Read;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
const MAX_SOURCE: usize = 256 * 1024;
const MAX_JSON: usize = 4096;
#[cfg(windows)]
const REPARSE: u32 = 0x400;

pub use crate::config::valid_pack_id as valid_id;
fn valid_shader(s: &str) -> bool {
    let Some((stem, ext)) = s.rsplit_once('.') else {
        return false;
    };
    ext.eq_ignore_ascii_case("hlsl") && valid_id(stem)
}
#[derive(Deserialize)]
struct Manifest {
    version: u32,
    name: String,
    shader: String,
    #[serde(default = "legacy_material_abi")]
    material_abi: u32,
}
fn legacy_material_abi() -> u32 {
    1
}
#[derive(Clone)]
pub struct Packs {
    base: PathBuf,
}
impl Packs {
    pub fn new(base: PathBuf) -> Self {
        Self { base }
    }
    fn root(&self, create: bool) -> Result<PathBuf, String> {
        if create {
            fs::create_dir_all(&self.base).map_err(|e| e.to_string())?;
        }
        let base = fs::canonicalize(&self.base).map_err(|e| e.to_string())?;
        // Never follow a network share or redirect the pack root through a junction.
        if base
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with(r"\\?\UNC\")
        {
            return Err(tr(TextId::ErrPackNonlocal).into());
        }
        let root = base.join("eyes");
        if create {
            match fs::create_dir(&root) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        dir_under(&base, &root)
    }
    pub fn list(&self) -> Result<(Vec<EyePackInfo>, usize), String> {
        let root = self.root(true)?;
        let mut result = Vec::new();
        let mut skipped = 0;
        for entry in fs::read_dir(&root).map_err(|e| e.to_string())?.take(256) {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name();
            let Some(id) = name.to_str() else { continue };
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            if Design::from_id(id).is_some() {
                continue;
            }
            match self.metadata(&root, id) {
                Ok((_dir, m)) => result.push(EyePackInfo {
                    id: id.into(),
                    name: m.name,
                    material_abi: m.material_abi,
                }),
                Err(_) => skipped += 1,
            }
        }
        result.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        Ok((result, skipped))
    }
    fn metadata(&self, root: &Path, id: &str) -> Result<(PathBuf, Manifest), String> {
        if !valid_id(id) || Design::from_id(id).is_some() {
            return Err(tr(TextId::ErrPackId).into());
        }
        let dir = dir_under(root, &root.join(id))?;
        let bytes = read_under(&dir, "manifest.json", MAX_JSON)?;
        let m: Manifest =
            serde_json::from_slice(&bytes).map_err(|e| format!("manifest.json: {e}"))?;
        if m.version != 1 {
            return Err(tr(TextId::ErrPackVersion).into());
        }
        if !(1..=2).contains(&m.material_abi) {
            return Err(tr(TextId::ErrPackAbi).into());
        }
        if m.name.trim().is_empty()
            || m.name.chars().count() > 64
            || m.name.chars().any(|c| {
                c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            })
        {
            return Err(tr(TextId::ErrPackName).into());
        }
        if !valid_shader(&m.shader) {
            return Err(tr(TextId::ErrPackShaderName).into());
        }
        Ok((dir, m))
    }
    pub fn source(&self, id: &str) -> Result<Vec<u8>, String> {
        self.source_with_abi(id).map(|(bytes, _)| bytes)
    }
    pub fn source_with_abi(&self, id: &str) -> Result<(Vec<u8>, u32), String> {
        let root = self.root(false)?;
        let (dir, m) = self.metadata(&root, id)?;
        let mut bytes = read_under(&dir, &m.shader, MAX_SOURCE)?;
        if bytes.starts_with(&[0xef, 0xbb, 0xbf]) {
            bytes.drain(..3);
        }
        let txt = std::str::from_utf8(&bytes).map_err(|_| tr(TextId::ErrShaderEncoding))?;
        if txt.trim().is_empty() || txt.contains('\0') {
            return Err(tr(TextId::ErrShaderBinary).into());
        }
        if txt.lines().any(|l| {
            l.trim_start()
                .strip_prefix('#')
                .is_some_and(|s| s.trim_start().starts_with("include"))
        }) {
            return Err(tr(TextId::ErrPackIncludes).into());
        }
        // Validation supplies local source only. The caller must not enable an include handler or execute manifest commands.
        Ok((bytes, m.material_abi))
    }
    /// A fixed file name, never a path taken from a manifest. Use exactly the same
    /// containment, no-redirection, regular-file and size checks as the HLSL.
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    pub fn prepared_portable_payload(&self, id: &str) -> Result<Vec<u8>, String> {
        let root = self.root(false)?;
        let (dir, _) = self.metadata(&root, id)?;
        // New neutral file is authoritative. A broken link, malformed file,
        // access error or bad payload must not silently select stale Linux data.
        let name = match fs::symlink_metadata(dir.join("portable.vpack")) {
            Ok(_) => "portable.vpack",
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => "linux.vpack",
            Err(e) => return Err(format!("portable.vpack: {e}")),
        };
        read_under(&dir, name, 24 + 3 * 256 * 1024)
    }
    pub fn material_abi(&self, id: &str) -> Result<u32, String> {
        if Design::from_id(id).is_some() {
            return Ok(2);
        }
        let root = self.root(false)?;
        Ok(self.metadata(&root, id)?.1.material_abi)
    }
    pub fn folder(&self) -> Result<PathBuf, String> {
        self.root(true)
    }
}
fn redirected(md: &fs::Metadata) -> bool {
    #[cfg(windows)]
    if md.file_attributes() & REPARSE != 0 {
        return true;
    }
    md.file_type().is_symlink()
}
fn dir_under(parent: &Path, path: &Path) -> Result<PathBuf, String> {
    let md = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !md.is_dir() || redirected(&md) {
        return Err(tr(TextId::ErrPackReparse).into());
    }
    let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
    if path.parent() != Some(parent) {
        return Err(tr(TextId::ErrPackEscapes).into());
    }
    Ok(path)
}
fn read_under(dir: &Path, name: &str, limit: usize) -> Result<Vec<u8>, String> {
    let path = dir.join(name);
    let canonical = fs::canonicalize(&path).map_err(|e| format!("{name}: {e}"))?;
    if canonical.parent() != Some(dir) {
        return Err(tr(TextId::ErrPackFileOutside).into());
    }
    let disk_md = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
    if redirected(&disk_md) || !disk_md.is_file() {
        return Err(tr(TextId::ErrPackFileOutside).into());
    }
    let file = crate::local_fs::open_regular(&path).map_err(|e| e.to_string())?;
    let md = file.metadata().map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if md.dev() != disk_md.dev()
            || md.ino() != disk_md.ino()
            || md.nlink() != 1
            || fs::canonicalize(&path).ok().as_deref() != Some(canonical.as_path())
        {
            return Err(tr(TextId::ErrPackFileOutside).into());
        }
    }
    if !md.is_file() || redirected(&md) || md.len() > limit as u64 {
        return Err(lfmt!(
            "{name}: invalid file or file exceeds {limit} bytes.",
            "{name}: недопустимый файл или размер выше {limit} байт."
        ));
    }
    let mut bytes = Vec::with_capacity(md.len() as usize);
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(tr(TextId::ErrFileSize).into());
    }
    Ok(bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_paths_and_devices() {
        for s in [
            "../other",
            "C:\\bad",
            "C:evil",
            "\\\\server",
            "a/b",
            "a:b",
            "CON",
            "com1",
            "LPT9",
            "x ",
            ".",
        ] {
            assert!(!valid_id(s), "{s}")
        }
        for s in [
            "..\\bad.hlsl",
            "a.hlsl:stream",
            "CON.hlsl",
            "a.exe",
            "file/try.hlsl",
        ] {
            assert!(!valid_shader(s), "{s}")
        }
        assert!(valid_shader("eye_v2.hlsl"));
    }
    #[test]
    fn scan_load_validate_and_reload() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("packs-test-{}", std::process::id()));
        let packs = Packs::new(dir.clone());
        let root = packs.root(true).unwrap();
        let pack = root.join("sample");
        fs::create_dir_all(&pack).unwrap();
        let m = pack.join("manifest.json");
        let src = pack.join("eye.hlsl");
        fs::write(&m, br#"{"version":1,"name":"Sample","shader":"eye.hlsl"}"#).unwrap();
        fs::write(&src, "// first").unwrap();
        let builtin = root.join("LaCUnA");
        fs::create_dir_all(&builtin).unwrap();
        fs::copy(&m, builtin.join("manifest.json")).unwrap();
        assert_eq!(packs.list().unwrap().0.len(), 1);
        assert_eq!(packs.list().unwrap().0[0].material_abi, 1);
        fs::remove_file(builtin.join("manifest.json")).unwrap();
        fs::remove_dir(builtin).unwrap();
        assert_eq!(packs.source("sample").unwrap(), b"// first");
        fs::write(
            &m,
            br#"{"version":1,"material_abi":2,"name":"Sample","shader":"eye.hlsl"}"#,
        )
        .unwrap();
        assert_eq!(
            packs.source_with_abi("sample").unwrap(),
            (b"// first".to_vec(), 2)
        );
        assert_eq!(packs.list().unwrap().0[0].material_abi, 2);
        fs::write(&src, "// revised").unwrap();
        assert_eq!(packs.source("sample").unwrap(), b"// revised");
        fs::write(&src, "# include \"other.hlsl\"").unwrap();
        assert!(packs.source("sample").is_err());
        fs::write(&src, vec![b'a'; MAX_SOURCE + 1]).unwrap();
        assert!(packs.source("sample").is_err());
        fs::write(
            &m,
            br#"{"version":1,"name":"Sample","shader":"../other.hlsl"}"#,
        )
        .unwrap();
        assert!(packs.source("sample").is_err());
        assert!(packs.list().unwrap().0.is_empty());
        fs::remove_file(src).unwrap();
        fs::remove_file(m).unwrap();
        fs::remove_dir(pack).unwrap();
        fs::remove_dir(root).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[cfg(all(unix, test))]
mod unix_path_tests {
    use super::*;
    use std::os::unix::fs::symlink;
    #[test]
    fn rejects_symlinks_and_hardlinks_to_unrelated_files() {
        let d = std::env::temp_dir().join(format!("voideye-pack-links-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        let packs = Packs::new(d.clone());
        let root = packs.root(true).unwrap();
        let p = root.join("custom");
        fs::create_dir(&p).unwrap();
        let m = p.join("manifest.json");
        let shader = p.join("eye.hlsl");
        fs::write(&m, br#"{"version":1,"name":"Custom","shader":"eye.hlsl"}"#).unwrap();
        let outside = d.join("outside.hlsl");
        fs::write(&outside, "// unrelated").unwrap();
        symlink(&outside, &shader).unwrap();
        assert!(packs.source("custom").is_err());
        fs::remove_file(&shader).unwrap();
        fs::hard_link(&outside, &shader).unwrap();
        assert!(packs.source("custom").is_err());
        fs::remove_file(&shader).unwrap();
        fs::write(&shader, "// fine").unwrap();
        let alias = root.join("other");
        symlink(&p, &alias).unwrap();
        assert!(packs.source("other").is_err());
        assert_eq!(packs.source("custom").unwrap(), b"// fine");
        fs::remove_file(alias).unwrap();
        fs::remove_file(shader).unwrap();
        fs::remove_file(m).unwrap();
        fs::remove_dir(p).unwrap();
        fs::remove_dir(root).unwrap();
        fs::remove_file(outside).unwrap();
        fs::remove_dir(d).unwrap();
    }
}
