//! v0.1.1 schema, validation, profiles, and per-look checkpoint behavior.
//! Only the storage directory resolver differs from the native portable EXE.
//! No platform autostart writes or registry reads in the shared core.
use crate::contracts::i18n::{lfmt, tr, TextId};
use crate::contracts::{Config, Design, MaterialSettings, Preset};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn bound(v: f32, lo: f32, hi: f32, default: f32) -> f32 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        default
    }
}
pub fn validate(c: &mut Config) {
    let d = Config::default();
    for x in 0..3 {
        c.color[x] = bound(c.color[x], 0., 1., d.color[x]);
    }
    for x in 0..2 {
        c.position[x] = bound(c.position[x], 0., 1., 0.5);
    }
    c.size = bound(c.size, 0.12, 1.6, d.size);
    c.pupil_size = bound(c.pupil_size, 0.05, 0.95, d.pupil_size);
    c.tracking_speed = bound(c.tracking_speed, 0.1, 3., d.tracking_speed);
    c.inertia = bound(c.inertia, 0., 1., d.inertia);
    c.click_sensitivity = bound(c.click_sensitivity, 0.2, 2., d.click_sensitivity);
    c.click_contraction = bound(c.click_contraction, 0., 1., d.click_contraction);
    c.click_shake = bound(c.click_shake, 0., 1., d.click_shake);
    c.click_glitch = bound(c.click_glitch, 0., 1., d.click_glitch);
    c.click_recovery = bound(c.click_recovery, 0.3, 3., d.click_recovery);
    c.glow = bound(c.glow, 0., 1., d.glow);
    c.noise = bound(c.noise, 0., 1., d.noise);
    c.density = bound(c.density, 0., 1., d.density);
    c.glitch = bound(c.glitch, 0., 1., d.glitch);
    c.blink_frequency = bound(c.blink_frequency, 0.15, 3., d.blink_frequency);
    c.depth_strength = bound(c.depth_strength, 0., 1., d.depth_strength);
    c.depth_yaw = bound(c.depth_yaw, 0., 55., d.depth_yaw);
    c.depth_pitch = bound(c.depth_pitch, 0., 45., d.depth_pitch);
    c.idle_intensity = bound(c.idle_intensity, 0., 1., d.idle_intensity);
    c.idle_rate = bound(c.idle_rate, 0.25, 3., d.idle_rate);
    c.sleep_delay_s = bound(c.sleep_delay_s, 10., 3600., d.sleep_delay_s);
    let m = &mut c.material;
    let dm = &d.material;
    m.scale = bound(m.scale, 2., 64., dm.scale);
    m.density = bound(m.density, 0., 1., dm.density);
    m.stroke = bound(m.stroke, 0.05, 0.95, dm.stroke);
    m.angle = bound(m.angle, -180., 180., dm.angle);
    m.contrast = bound(m.contrast, 0., 2., dm.contrast);
    m.mix = bound(m.mix, 0., 1., dm.mix);
    m.tint_mix = bound(m.tint_mix, 0., 1., dm.tint_mix);
    m.animation = bound(m.animation, 0., 1., dm.animation);
    for (v, def) in m.tint.iter_mut().zip(dm.tint) {
        *v = bound(*v, 0., 1., def);
    }
    m.regions &= 31;
    c.quality = bound(c.quality, 0.25, 1., d.quality);
    c.fps_limit = c.fps_limit.clamp(1, 240);
    c.monitors
        .retain(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control));
    c.monitors.sort();
    c.monitors.dedup();
    c.monitors.truncate(64);
}
pub fn design(c: &mut Config, d: Design) {
    LookSettings::default().apply(c);
    preset(c, d.preset);
    c.eye_pack = d.id.map(str::to_owned);
}
pub fn preset(c: &mut Config, p: Preset) {
    // Applying a look doesn't unexpectedly change the current monitor(s), position, power or startup preferences.
    let (rgb, noise, density, glow, glitch, pupil, track, inertia, blink) = match p {
        Preset::Original => (
            [0.90, 0.12, 0.10],
            0.50,
            0.75,
            0.60,
            0.25,
            0.32,
            1.0,
            0.65,
            1.0,
        ),
        Preset::Crimson => (
            [1., 0.085, 0.095],
            0.48,
            0.87,
            0.64,
            0.18,
            0.26,
            1.12,
            0.67,
            0.74,
        ),
        Preset::Terminal => (
            [0.37, 0.95, 0.55],
            0.24,
            0.92,
            0.27,
            0.12,
            0.34,
            1.34,
            0.32,
            0.85,
        ),
        Preset::Void => (
            [0.89, 0.87, 0.83],
            0.78,
            0.65,
            0.18,
            0.08,
            0.43,
            0.7,
            0.81,
            0.7,
        ),
        Preset::Corrupted => (
            [0.97, 0.37, 0.42],
            0.69,
            0.91,
            0.5,
            0.7,
            0.30,
            1.43,
            0.48,
            1.20,
        ),
        Preset::Abyss => (
            [0.62, 0.41, 0.94],
            0.31,
            0.79,
            0.59,
            0.16,
            0.42,
            0.78,
            0.88,
            0.79,
        ),
    };
    c.preset = p;
    c.color = rgb;
    c.noise = noise;
    c.density = density;
    c.glow = glow;
    c.glitch = glitch;
    c.pupil_size = pupil;
    c.tracking_speed = track;
    c.inertia = inertia;
    c.blink_frequency = blink;
}
// An eye's appearance and behavior are independent of global placement and system
// preferences. Explicit fields keep future monitor/autostart options out of the map.
macro_rules! looks {
    ($($field:ident : $ty:ty),+ $(,)?) => {
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
        #[serde(default)]
        struct LookSettings {
            $($field: $ty,)+
            // Legacy local HLSL could use the behavior preset it was selected from.
            behavior: Preset,
        }
        impl Default for LookSettings {
            fn default() -> Self { Self::from_config(&Config::default()) }
        }
        impl LookSettings {
            fn from_config(c: &Config) -> Self {
                Self { $($field: c.$field.clone(),)+ behavior: c.preset }
            }
            fn apply(&self, c: &mut Config) {
                $(c.$field = self.$field.clone();)+
                if c.eye_pack.is_some() {
                    c.preset = self.behavior;
                }
            }
            fn validate(&mut self) {
                let mut c = Config::default();
                self.apply(&mut c);
                c.preset = self.behavior;
                validate(&mut c);
                *self = Self::from_config(&c);
            }
        }
    }
}
looks! {
    color: [f32;3], pupil_size:f32, tracking_speed:f32, inertia:f32,
    glow:f32, noise:f32, density:f32, glitch:f32, blink_frequency:f32,
    sleep_enabled:bool, cursor_reaction:bool, enable_blink:bool,
    enable_deformation:bool, enable_micro:bool, enable_glitch:bool,
    material:MaterialSettings, depth_strength:f32, depth_yaw:f32,
    depth_pitch:f32, idle_life:bool, idle_intensity:f32, idle_rate:f32,
    sleep_delay_s:f32,
    spontaneous_anger:bool,
}

/// Portable pack identifiers are also keys in saved visual profiles.
pub fn valid_pack_id(s: &str) -> bool {
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && !reserved
}

fn factory_for_key(c: &Config, key: &str) -> Option<Config> {
    let mut next = c.clone();
    if let Some(id) = key.strip_prefix("builtin:") {
        let d = Design::ALL
            .into_iter()
            .find(|d| d.id.unwrap_or(d.preset.name()).eq_ignore_ascii_case(id))?;
        design(&mut next, d);
    } else {
        let id = key.strip_prefix("pack:")?;
        if !valid_pack_id(id) || Design::from_id(id).is_some() {
            return None;
        }
        design(&mut next, Design::ALL[0]);
        next.eye_pack = Some(id.to_owned());
    }
    Some(next)
}

pub fn reset_look(c: &mut Config) {
    if let Some(mut defaults) = factory_for_key(c, &c.design_key()) {
        // A pre-existing local pack may use case-sensitive spelling on a
        // case-sensitive NTFS directory; the identity on disk is retained.
        defaults.eye_pack.clone_from(&c.eye_pack);
        *c = defaults;
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    config: Config,
    presets: BTreeMap<String, Config>,
    looks: BTreeMap<String, LookSettings>,
}
pub struct Store {
    dir: PathBuf,
    saved: Saved,
    pub warning: Option<String>,
    preserve_bad: bool,
}
impl Store {
    pub fn open(dir: PathBuf) -> Self {
        let path = dir.join("VoidEye.json");
        let read = (|| -> Result<Saved, String> {
            let raw = read_config(&path).map_err(|e| e.to_string())?;
            serde_json::from_slice(&raw).map_err(|e| e.to_string())
        })();
        let (mut saved, warning, preserve_bad) = match read {
            Ok(s) => (s, None, false),
            Err(_)
                if fs::symlink_metadata(&path)
                    .is_err_and(|e| e.kind() == io::ErrorKind::NotFound) =>
            {
                (Saved::default(), None, false)
            }
            Err(e) => (
                Saved::default(),
                Some(lfmt!(
                    "Could not read VoidEye.json: {e}. Default settings loaded.",
                    "Не удалось прочитать VoidEye.json: {e}. Загружены настройки по умолчанию."
                )),
                true,
            ),
        };
        validate(&mut saved.config);
        saved.presets.retain(|k, _| valid_name(k).is_ok());
        while saved.presets.len() > 64 {
            saved.presets.pop_last();
        }
        for c in saved.presets.values_mut() {
            validate(c)
        }
        saved
            .looks
            .retain(|k, _| factory_for_key(&saved.config, k).is_some_and(|c| c.design_key() == *k));
        for look in saved.looks.values_mut() {
            look.validate();
        }
        // The current legacy config is authoritative, so migration never
        // silently applies factory defaults to an existing customized eye.
        saved.looks.insert(
            saved.config.design_key(),
            LookSettings::from_config(&saved.config),
        );
        Self {
            dir,
            saved,
            warning,
            preserve_bad,
        }
    }
    pub fn config(&self) -> Config {
        self.saved.config.clone()
    }
    pub fn names(&self) -> Vec<String> {
        self.saved.presets.keys().cloned().collect()
    }
    pub fn remember(&mut self, c: &Config) -> bool {
        let mut look = LookSettings::from_config(c);
        look.validate();
        let key = c.design_key();
        if self.saved.looks.get(&key) == Some(&look) {
            return false;
        }
        self.saved.looks.insert(key, look);
        true
    }
    // Selection resolves from memory, not from disk. The app only remembers
    // the outgoing and incoming appearance after shader selection succeeds.
    pub fn switch(&self, c: &Config, preset: Preset, pack: Option<String>) -> Config {
        let mut next = c.clone();
        next.preset = preset;
        next.eye_pack = pack;
        let key = next.design_key();
        if key == c.design_key() {
            return c.clone();
        }
        reset_look(&mut next);
        if let Some(look) = self.saved.looks.get(&key) {
            look.apply(&mut next);
        }
        next
    }
    pub fn card_config(&self, c: &Config, d: Design) -> Config {
        if Design::selected(c) == Some(d) {
            return c.clone();
        }
        self.switch(c, d.preset, d.id.map(str::to_owned))
    }
    pub fn copy_material_to(&mut self, key: &str, c: &Config) -> Result<(), String> {
        if key == c.design_key() {
            return Ok(());
        }
        let next = factory_for_key(c, key).ok_or(tr(TextId::ErrUnknownLook))?;
        if next.design_key() != key {
            return Err(tr(TextId::ErrLookId).into());
        }
        self.saved
            .looks
            .entry(key.to_owned())
            .or_insert_with(|| LookSettings::from_config(&next))
            .material = c.material.clone();
        Ok(())
    }
    pub fn save(&mut self, c: &Config) -> Result<(), String> {
        self.remember(c);
        let mut s = self.saved.clone();
        s.config = c.clone();
        validate(&mut s.config);
        self.write(s)
    }
    pub fn save_preset(&mut self, name: &str, c: &Config) -> Result<(), String> {
        let name = valid_name(name)?;
        if self.saved.presets.len() >= 64 && !self.saved.presets.contains_key(name) {
            return Err(tr(TextId::ErrProfileLimit).into());
        }
        self.remember(c);
        let mut s = self.saved.clone();
        // Explicit profile save is also a checkpoint of the visible active
        // eye. Do not rely on the app's debounce timer if the user exits.
        s.config = c.clone();
        validate(&mut s.config);
        s.presets.insert(name.to_owned(), c.clone());
        self.write(s)
    }
    pub fn load_preset(&self, name: &str, current: &Config) -> Result<Config, String> {
        let mut c = self
            .saved
            .presets
            .get(name)
            .ok_or(tr(TextId::ErrProfileMissing))?
            .clone();
        c.language = current.language;
        c.autostart = current.autostart;
        c.monitors.clone_from(&current.monitors);
        c.performance_mode = current.performance_mode;
        c.fps_limit = current.fps_limit;
        c.gaming_mode = current.gaming_mode;
        c.quality = current.quality;
        validate(&mut c);
        Ok(c)
    }
    fn write(&mut self, s: Saved) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let path = self.dir.join("VoidEye.json");
        if self.preserve_bad {
            let tag = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            // Refuse to overwrite non-regular or excessively large config
            // files instead of blindly copying them (a FIFO could hang here).
            read_config(&path)
                .and_then(|bytes| {
                    atomic_write(
                        &self.dir.join(format!("VoidEye.invalid-{tag}.json")),
                        &bytes,
                    )
                })
                .map_err(|e| {
                    lfmt!(
                        "Could not back up the damaged file: {e}",
                        "Не удалось сохранить копию повреждённого файла: {e}"
                    )
                })?;
            self.preserve_bad = false;
        }
        let bytes = serde_json::to_vec_pretty(&s).map_err(|e| e.to_string())?;
        if bytes.len() > 2_000_000 {
            return Err(tr(TextId::ErrConfigSize).into());
        }
        atomic_write(&path, &bytes).map_err(|e| {
            lfmt!(
                "Could not save {path:?}: {e}",
                "Не удалось сохранить {path:?}: {e}"
            )
        })?;
        self.saved = s;
        Ok(())
    }
}
fn valid_name(s: &str) -> Result<&str, String> {
    let n = s.trim();
    if n.is_empty() || n.chars().count() > 40 || n.chars().any(char::is_control) {
        Err(tr(TextId::ErrProfileNameLength).into())
    } else {
        Ok(n)
    }
}
fn read_config(path: &Path) -> io::Result<Vec<u8>> {
    let f = crate::local_fs::open_regular(path)?;
    const MAX: u64 = 2_000_000;
    let too_large = || io::Error::new(io::ErrorKind::InvalidData, "file larger than 2 MB");
    if f.metadata()?.len() > MAX {
        return Err(too_large());
    }
    let mut raw = Vec::new();
    f.take(MAX + 1).read_to_end(&mut raw)?;
    if raw.len() as u64 > MAX {
        return Err(too_large());
    }
    Ok(raw)
}
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static N: AtomicU64 = AtomicU64::new(0);
    let d = path.parent().unwrap_or(Path::new("."));
    let tag = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp = d.join(format!(
        ".VoidEye-{}-{tag}-{}.tmp",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Preferences, custom names and calibrated monitor positions are local
        // user state, not world-readable files. Replaces use the new file mode.
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    let result = (|| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        // fsyncing the temporary file alone does not persist the directory
        // entry across power loss. Win32's std rename already replaces atomically;
        // normal directory handles cannot be flushed in the same way there.
        #[cfg(unix)]
        fs::File::open(if d.as_os_str().is_empty() {
            Path::new(".")
        } else {
            d
        })?
        .sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

/// Resolve only a per-user path. Opening a store or resolving the path creates
/// nothing. No silent import from a Windows portable install.
pub fn try_default_config_dir() -> Result<PathBuf, &'static str> {
    fn absolute(key: &str) -> Option<PathBuf> {
        std::env::var_os(key)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    }
    #[cfg(target_os = "macos")]
    let base = absolute("HOME").map(|p| p.join("Library").join("Application Support"));
    #[cfg(windows)]
    let base = absolute("LOCALAPPDATA").or_else(|| absolute("APPDATA"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|p| p.join(".config")));
    base.map(|p| p.join("VoidEye"))
        .ok_or("Cannot find a per-user config directory; set --config-dir explicitly.")
}

/// For callers that already supply an explicit fallback. If no home is known,
/// choose the local, visible ./VoidEye directory, not the shared temp folder.
pub fn default_config_dir() -> PathBuf {
    try_default_config_dir().unwrap_or_else(|_| PathBuf::from("VoidEye"))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn language_is_global_and_survives_reload() {
        use crate::contracts::Language;
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("locale-config-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("VoidEye.json");
        fs::write(&path, br#"{"config":{"preset":"Terminal","fps_limit":37}}"#).unwrap();
        let mut store = Store::open(dir.clone());
        let mut c = store.config();
        assert_eq!(c.language, Language::English);
        assert_eq!(c.fps_limit, 37);
        store.save_preset("мой глаз", &c).unwrap();
        c.language = Language::Russian;
        store.save(&c).unwrap();
        drop(store);
        let store = Store::open(dir.clone());
        assert_eq!(store.config().language, Language::Russian);
        assert_eq!(store.names(), ["мой глаз"]);
        let mut changed = store.switch(&c, Preset::Void, None);
        assert_eq!(changed.language, Language::Russian);
        reset_look(&mut changed);
        assert_eq!(changed.language, Language::Russian);
        assert_eq!(
            store.load_preset("мой глаз", &changed).unwrap().language,
            Language::Russian
        );
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn legacy_and_catalog_roundtrip() {
        let mut c: Config =
            serde_json::from_str(r#"{"preset":"Void","eye_pack":"Noctiluca","size":0.83}"#)
                .unwrap();
        assert_eq!(Design::selected(&c), Some(Design::ALL[7]));
        assert!(c.react_clicks);
        for d in Design::ALL {
            design(&mut c, d);
            let restored: Config =
                serde_json::from_slice(&serde_json::to_vec(&c).unwrap()).unwrap();
            assert_eq!(Design::selected(&restored), Some(d));
            assert_eq!(restored.size, 0.83);
        }
    }
    #[test]
    fn clamps_bad_numbers() {
        let mut c = Config {
            size: f32::NAN,
            quality: -4.,
            fps_limit: 1000,
            monitors: vec![String::new(), "x".into(), "x".into()],
            ..Default::default()
        };
        validate(&mut c);
        assert_eq!(c.size, Config::default().size);
        assert_eq!(c.fps_limit, 240);
        assert_eq!(c.monitors, ["x"]);
        assert_eq!(c.quality, 0.25);
    }
    #[test]
    fn presets_keep_preferences() {
        let mut c = Config {
            fps_limit: 37,
            position: [0.7, 0.2],
            autostart: true,
            ..Default::default()
        };
        preset(&mut c, Preset::Abyss);
        assert_eq!(c.position, [0.7, 0.2]);
        assert_eq!(c.fps_limit, 37);
        assert!(c.autostart);
    }
    #[test]
    fn invalid_or_oversized_names() {
        assert!(valid_name("  ").is_err());
        assert!(valid_name(&"a".repeat(41)).is_err());
        assert!(valid_name("мой глаз").is_ok());
    }
    #[test]
    fn spontaneous_anger_migrates_persists_per_look_and_resets() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("anger-config-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("VoidEye.json");
        fs::write(&path, br#"{"config":{"preset":"Original"}}"#).unwrap();
        let mut store = Store::open(dir.clone());
        let mut c = store.config();
        assert!(c.spontaneous_anger_enabled());
        c.spontaneous_anger = false;
        store.save(&c).unwrap();
        let b = store.switch(&c, Preset::Crimson, None);
        assert!(b.spontaneous_anger && !b.spontaneous_anger_enabled());
        store.save(&b).unwrap();
        let store = Store::open(dir.clone());
        let mut a = store.switch(&store.config(), Preset::Original, None);
        assert!(!a.spontaneous_anger);
        reset_look(&mut a);
        assert!(a.spontaneous_anger_enabled());
        fs::remove_file(path).unwrap();
        fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn roundtrip_atomic_and_presets() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("config-test-{}", std::process::id()));
        let mut s = Store::open(dir.clone());
        let mut c = Config::default();
        design(&mut c, Design::ALL[6]);
        c.click_sensitivity = 1.5;
        c.noise = 0.2;
        s.save(&c).unwrap();
        s.save_preset("A", &c).unwrap();
        c = s.switch(
            &c,
            Design::ALL[8].preset,
            Design::ALL[8].id.map(str::to_owned),
        );
        c.noise = 0.8;
        s.save(&c).unwrap();
        let s = Store::open(dir.clone());
        assert_eq!(s.config().noise, 0.8);
        assert_eq!(Design::selected(&s.config()), Some(Design::ALL[8]));
        assert_eq!(
            Design::selected(&s.load_preset("A", &c).unwrap()),
            Some(Design::ALL[6])
        );
        // Raw-input response remains a global interaction policy, while
        // Lacuna's appearance survives both switching and a restart.
        assert_eq!(s.config().click_sensitivity, 1.5);
        let a = s.load_preset("A", &c).unwrap();
        assert_eq!(a.noise, 0.2);
        assert_eq!(a.click_sensitivity, 1.5);
        let restored = s.switch(
            &s.config(),
            Design::ALL[6].preset,
            Design::ALL[6].id.map(str::to_owned),
        );
        assert_eq!(restored.noise, 0.2);
        assert_eq!(restored.click_sensitivity, 1.5);
        let mut reset = restored;
        reset.react_clicks = false;
        reset.click_contraction = 0.23;
        reset_look(&mut reset);
        assert_eq!(reset.click_sensitivity, 1.5);
        assert_eq!(reset.click_contraction, 0.23);
        assert!(!reset.react_clicks);
        assert_eq!(reset.noise, Config::default().noise);
        fs::remove_file(dir.join("VoidEye.json")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

#[cfg(test)]
mod portable_storage_tests {
    use super::*;
    fn dir(suffix: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "voideye-config-{}-{}-{suffix}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&d).unwrap();
        d
    }
    #[test]
    fn damaged_settings_are_preserved_byte_for_byte_before_replacement() {
        let d = dir("broken");
        let p = d.join("VoidEye.json");
        fs::write(&p, b"{oops").unwrap();
        let mut store = Store::open(d.clone());
        assert!(store.warning.is_some());
        assert_eq!(fs::read(&p).unwrap(), b"{oops");
        store.save(&Config::default()).unwrap();
        let mut backup_count = 0;
        for ent in fs::read_dir(&d).unwrap() {
            let path = ent.unwrap().path();
            if path != p {
                assert!(path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("VoidEye.invalid-"));
                assert_eq!(fs::read(&path).unwrap(), b"{oops");
                backup_count += 1;
                fs::remove_file(path).unwrap();
            }
        }
        assert_eq!(backup_count, 1);
        assert!(Store::open(d.clone()).warning.is_none());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&p).unwrap().permissions().mode() & 0o077, 0);
        }
        fs::remove_file(p).unwrap();
        fs::remove_dir(d).unwrap();
    }
    #[test]
    fn oversized_config_is_not_copied_or_overwritten() {
        let d = dir("oversize");
        let p = d.join("VoidEye.json");
        fs::File::create(&p).unwrap().set_len(2_000_001).unwrap();
        let mut s = Store::open(d.clone());
        assert!(s.warning.is_some());
        assert!(s.save(&Config::default()).is_err());
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        assert_eq!(fs::metadata(&p).unwrap().len(), 2_000_001);
        fs::remove_file(p).unwrap();
        fs::remove_dir(d).unwrap();
    }
}
