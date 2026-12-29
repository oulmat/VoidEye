//! Built-ins are immutable. Linux and macOS can opt into prepared local packs (no runtime compiler).
#[cfg(any(target_os = "linux", target_os = "macos", all(test, windows)))]
#[path = "linux_packs.rs"]
pub mod linux_packs;
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ShaderKey {
    Classic,
    Lacuna,
    Noctiluca,
    Rubric,
    Vesper,
    #[cfg(any(target_os = "linux", target_os = "macos", all(test, windows)))]
    Local(u64),
}

/// Map the app's Config::eye_pack; None means the six native looks dispatched by b0.
pub fn for_pack(id: Option<&str>) -> Result<ShaderKey, String> {
    match id {
        None => Ok(ShaderKey::Classic),
        Some(s) if s.eq_ignore_ascii_case("lacuna") => Ok(ShaderKey::Lacuna),
        Some(s) if s.eq_ignore_ascii_case("noctiluca") => Ok(ShaderKey::Noctiluca),
        Some(s) if s.eq_ignore_ascii_case("rubric") => Ok(ShaderKey::Rubric),
        Some(s) if s.eq_ignore_ascii_case("vesper") => Ok(ShaderKey::Vesper),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        Some(id) => linux_packs::resolve(id),
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Some(_) => Err("Custom HLSL eye pack is not compiled for this port. Select a bundled eye; no external compiler or script was run.".into()),
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct ShaderPair {
    pub vertex: Vec<u32>,
    pub fragment: Vec<u32>,
}

/// Decode little-endian SPIR-V without casting unaligned include_bytes storage.
fn words(bytes: &[u8]) -> Result<Vec<u32>, String> {
    if bytes.len() < 20 || bytes.len() % 4 != 0 {
        return Err("Truncated embedded shader".into());
    }
    let out: Vec<_> = bytes
        .chunks_exact(4)
        .map(|p| u32::from_le_bytes([p[0], p[1], p[2], p[3]]))
        .collect();
    if out[0] != 0x07230203 || out[1] > 0x00010300 || out[3] == 0 || out[4] != 0 {
        return Err("Invalid embedded SPIR-V header".into());
    }
    Ok(out)
}

macro_rules! pair {
    ($name:literal) => {
        (
            include_bytes!(concat!("../shaders/", $name, ".vs.spv")).as_slice(),
            include_bytes!(concat!("../shaders/", $name, ".ps.spv")).as_slice(),
        )
    };
}

pub fn load_builtin(key: ShaderKey) -> Result<ShaderPair, String> {
    let (vs, ps) = match key {
        ShaderKey::Classic => pair!("classic"),
        ShaderKey::Lacuna => pair!("lacuna"),
        ShaderKey::Noctiluca => pair!("noctiluca"),
        ShaderKey::Rubric => pair!("rubric"),
        ShaderKey::Vesper => pair!("vesper"),
        #[cfg(any(target_os = "linux", target_os = "macos", all(test, windows)))]
        ShaderKey::Local(rev) => return linux_packs::pair(rev),
    };
    Ok(ShaderPair {
        vertex: words(vs)?,
        fragment: words(ps)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_pairs_are_valid_containers() {
        for key in [
            ShaderKey::Classic,
            ShaderKey::Lacuna,
            ShaderKey::Noctiluca,
            ShaderKey::Rubric,
            ShaderKey::Vesper,
        ] {
            let pair = load_builtin(key).unwrap();
            assert!(pair.vertex.len() > 20 && pair.fragment.len() > 1000);
        }
    }
    #[test]
    fn local_or_empty_ids_are_not_silently_rendered_as_a_builtin() {
        assert_eq!(for_pack(None).unwrap(), ShaderKey::Classic);
        assert_eq!(for_pack(Some("VesPer")).unwrap(), ShaderKey::Vesper);
        for id in ["", "unknown", "../lacuna", "lacuna/eye.hlsl"] {
            assert!(for_pack(Some(id)).is_err())
        }
    }
    #[test]
    fn malformed_headers_do_not_panic() {
        for size in [0, 3, 19, 20, 23, 24] {
            assert!(words(&vec![0; size]).is_err());
        }
    }
}
