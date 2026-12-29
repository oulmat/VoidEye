//! Prepared, trusted, user-selected HLSL eye packs. Never executes compilers or pack files.
//! Only reads on explicit selection/reload, startup of a selected pack, and config reload.
use super::{ShaderKey, ShaderPair};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};
use voideye_core::{
    contracts::Design,
    eye_packs::{valid_id, Packs},
};
use wgpu::naga;

pub fn is_local(id: &str) -> bool {
    valid_id(id) && Design::from_id(id).is_none() && !id.eq_ignore_ascii_case("vesper")
}
static BASE: OnceLock<PathBuf> = OnceLock::new();
pub fn init(dir: PathBuf) -> Result<(), String> {
    BASE.set(dir)
        .map_err(|_| "Pack directory already initialized".into())
}
fn files() -> Result<Packs, String> {
    BASE.get()
        .cloned()
        .map(Packs::new)
        .ok_or("Pack directory not initialized".into())
}
#[derive(Default)]
struct Registry {
    rev: u64,
    entries: VecDeque<(String, u64, ShaderPair)>,
}
static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
fn reg() -> std::sync::MutexGuard<'static, Registry> {
    REG.get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
pub fn pair(rev: u64) -> Result<ShaderPair, String> {
    reg()
        .entries
        .iter()
        .find(|e| e.1 == rev)
        .map(|e| e.2.clone())
        .ok_or("Local shader generation expired; select the pack again".into())
}
pub fn resolve(id: &str) -> Result<ShaderKey, String> {
    if !is_local(id) {
        return Err("Invalid or reserved local pack ID".into());
    }
    if let Some((_, rev, _)) = reg().entries.iter().rev().find(|e| e.0 == id) {
        return Ok(ShaderKey::Local(*rev));
    }
    checked(id, |_| Ok(()))
}
pub fn checked(
    id: &str,
    validate: impl FnOnce(ShaderKey) -> Result<(), String>,
) -> Result<ShaderKey, String> {
    if !is_local(id) {
        return Err("Invalid or reserved local pack ID".into());
    }
    checked_in(&files()?, id, validate)
}
fn checked_in(
    p: &Packs,
    id: &str,
    validate: impl FnOnce(ShaderKey) -> Result<(), String>,
) -> Result<ShaderKey, String> {
    if !is_local(id) {
        return Err("Invalid or reserved local pack ID".into());
    }
    let (src, abi) = p.source_with_abi(id)?;
    let blob = p.prepared_portable_payload(id).map_err(|e|format!("Missing or invalid prepared pack {id}/portable.vpack: {e}. Prepare it with prepare_linux_pack.py (legacy filename)."))?;
    let pair = decode(&blob, &src, abi)?;
    let (rev, added) = {
        let mut r = reg();
        if let Some(e) = r.entries.iter().rev().find(|e| e.0 == id && e.2 == pair) {
            (e.1, false)
        } else {
            r.rev = r.rev.checked_add(1).ok_or("Too many shader revisions")?;
            let rev = r.rev;
            r.entries.push_back((id.to_owned(), rev, pair));
            (rev, true)
        }
    };
    let key = ShaderKey::Local(rev);
    if let Err(e) = validate(key) {
        if added {
            reg().entries.retain(|entry| entry.1 != rev);
        }
        return Err(e);
    }
    let mut r = reg();
    r.entries.retain(|e| e.0 != id || e.1 == rev);
    while r.entries.len() > 4 {
        r.entries.pop_front();
    }
    Ok(key)
}
fn decode(blob: &[u8], src: &[u8], abi: u32) -> Result<ShaderPair, String> {
    if blob.len() < 24 || &blob[..8] != b"VEYEPAK1" {
        return Err("Expected VEYEPAK1 prepared shader file".into());
    }
    let u = |i: usize| u32::from_le_bytes(blob[i..i + 4].try_into().unwrap());
    let (sn, vn, pn) = (u(12) as usize, u(16) as usize, u(20) as usize);
    if !matches!(abi, 1 | 2)
        || u(8) != abi
        || [sn, vn, pn].iter().any(|&v| v == 0 || v > 256 * 1024)
        || 24 + sn + vn + pn != blob.len()
    {
        return Err("Malformed prepared pack or material ABI mismatch".into());
    }
    let normalized = std::str::from_utf8(src)
        .map_err(|_| "Invalid HLSL encoding")?
        .replace("\r\n", "\n");
    if &blob[24..24 + sn] != normalized.as_bytes() {
        return Err(
            "HLSL changed since preparation. Re-run prepare_linux_pack.py; previous eye kept."
                .into(),
        );
    }
    let vs = &blob[24 + sn..24 + sn + vn];
    let ps = &blob[24 + sn + vn..];
    Ok(ShaderPair {
        vertex: stage(vs, naga::ShaderStage::Vertex, "VSMain", abi)?,
        fragment: stage(ps, naga::ShaderStage::Fragment, "PSMain", abi)?,
    })
}

fn stage(
    bytes: &[u8],
    shader_stage: naga::ShaderStage,
    name: &str,
    abi: u32,
) -> Result<Vec<u32>, String> {
    let words = super::words(bytes)?;
    if words[1] != 0x00010300 || words[3] > 32768 {
        return Err("Expected bounded SPIR-V 1.3".into());
    }
    // DXC -O3 may unroll author loops. Never submit residual loops/calls or
    // unbounded arrays from a local pack. This is a conservative compatibility
    // limit, not a guarantee against expensive shaders; only install trusted art.
    let mut pos = 5;
    while pos < words.len() {
        let n = (words[pos] >> 16) as usize;
        let op = words[pos] & 65535;
        if n == 0 || n > words.len() - pos {
            return Err("Invalid SPIR-V instruction length".into());
        }
        if matches!(op, 28 | 29 | 57 | 246) || (op == 17 && (n != 2 || words[pos + 1] != 1)) {
            return Err("Unsupported user shader: requires loops, helper calls, arrays or extra GPU capabilities after optimization".into());
        }
        pos += n;
    }
    let opts = naga::front::spv::Options {
        adjust_coordinate_space: false,
        strict_capabilities: true,
        block_ctx_dump_prefix: None,
    };
    let module = naga::front::spv::parse_u8_slice(bytes, &opts)
        .map_err(|e| format!("{name}: SPIR-V parse: {e}"))?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|e| format!("{name}: shader validation: {e}"))?;
    if module.entry_points.len() != 1
        || module.entry_points[0].name != name
        || module.entry_points[0].stage != shader_stage
    {
        return Err(format!("Expected one {name} entry point"));
    }
    let mut seen = [false; 2];
    for (_, v) in module.global_variables.iter() {
        let Some(b) = v.binding.as_ref() else {
            if v.space != naga::AddressSpace::Private {
                return Err("Unexpected shader global".into());
            }
            continue;
        };
        let binding = b.binding as usize;
        if shader_stage != naga::ShaderStage::Fragment
            || v.space != naga::AddressSpace::Uniform
            || b.group != 0
            || binding >= abi as usize
            || seen[binding]
        {
            return Err("Only declared fragment b0/b1 uniform blocks are allowed".into());
        }
        seen[binding] = true;
        let naga::TypeInner::Struct { members, span } = &module.types[v.ty].inner else {
            return Err("Expected uniform structure".into());
        };
        let count = [7, 5][binding];
        if members.len() != count
            || *span != 16 * count as u32
            || !members.iter().enumerate().all(|(i, m)| {
                m.offset == 16 * i as u32
                    && matches!(
                        module.types[m.ty].inner,
                        naga::TypeInner::Vector {
                            size: naga::VectorSize::Quad,
                            scalar: naga::Scalar {
                                kind: naga::ScalarKind::Float,
                                width: 4
                            }
                        }
                    )
            })
        {
            return Err(format!("Invalid b{binding} uniform layout"));
        }
    }
    if shader_stage == naga::ShaderStage::Fragment && !seen[0] {
        return Err("Fragment shader must use the 112-byte Frame at b0".into());
    }
    Ok(words)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn blob(src: &[u8], vs: &[u8], ps: &[u8], abi: u32) -> Vec<u8> {
        let mut out = b"VEYEPAK1".to_vec();
        for n in [abi, src.len() as u32, vs.len() as u32, ps.len() as u32] {
            out.extend(n.to_le_bytes());
        }
        out.extend(src);
        out.extend(vs);
        out.extend(ps);
        out
    }
    const VS: &[u8] = include_bytes!("../shaders/vesper.vs.spv");
    const PS: &[u8] = include_bytes!("../shaders/vesper.ps.spv");
    #[test]
    fn prepared_example_and_failed_reload_keep_old_revision() {
        let dir = std::env::temp_dir().join(format!(
            "ve-pack-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let packs = Packs::new(dir.clone());
        let d = packs.folder().unwrap().join("neon-seam-test");
        std::fs::create_dir(&d).unwrap();
        let hlsl = include_bytes!("../../examples/neon-seam/eye.hlsl");
        std::fs::write(
            d.join("manifest.json"),
            include_bytes!("../../examples/neon-seam/manifest.json"),
        )
        .unwrap();
        std::fs::write(d.join("eye.hlsl"), hlsl).unwrap();
        std::fs::write(
            d.join("linux.vpack"),
            include_bytes!("../../examples/neon-seam/portable.vpack"),
        )
        .unwrap();
        assert_eq!(packs.list().unwrap().0.len(), 1);
        let id = "neon-seam-test";
        let key = checked_in(&packs, id, |_| Ok(())).unwrap();
        assert_eq!(resolve(id).unwrap(), key);
        // Legacy filename stays usable. An authoritative neutral file,
        // however, must never be silently replaced by the legacy contents.
        let neutral = d.join("portable.vpack");
        std::fs::write(&neutral, b"broken neutral file").unwrap();
        assert!(checked_in(&packs, id, |_| panic!("malformed neutral pack reached GPU")).is_err());
        assert_eq!(resolve(id).unwrap(), key);
        #[cfg(unix)]
        {
            std::fs::remove_file(&neutral).unwrap();
            std::os::unix::fs::symlink(d.join("missing.spv"), &neutral).unwrap();
            assert!(checked_in(&packs, id, |_| panic!("symlink reached GPU")).is_err());
            std::fs::remove_file(&neutral).unwrap();
        }
        #[cfg(not(unix))]
        std::fs::remove_file(&neutral).unwrap();
        let same = checked_in(&packs, id, |_| Ok(())).unwrap();
        assert_eq!(same, key);
        std::fs::write(d.join("eye.hlsl"), "// changed").unwrap();
        assert!(checked_in(&packs, id, |_| panic!("stale pack must not reach GPU")).is_err());
        let sample = blob(b"// changed", VS, PS, 2);
        std::fs::write(
            d.join("manifest.json"),
            br#"{"version":1,"name":"ABI 2","shader":"eye.hlsl","material_abi":2}"#,
        )
        .unwrap();
        std::fs::write(&neutral, sample).unwrap();
        assert!(checked_in(&packs, id, |_| Err("GPU rejected test candidate".into())).is_err());
        assert_eq!(resolve(id).unwrap(), key);
        let next = checked_in(&packs, id, |_| Ok(())).unwrap();
        assert_ne!(key, next);
        assert_eq!(resolve(id).unwrap(), next);
        for f in ["eye.hlsl", "manifest.json", "linux.vpack", "portable.vpack"] {
            std::fs::remove_file(d.join(f)).unwrap();
        }
        std::fs::remove_dir(&d).unwrap();
        std::fs::remove_dir(dir.join("eyes")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn matches_src_and_shader_contract() {
        let b = blob(b"line\n", VS, PS, 2);
        assert!(decode(&b, b"line\r\n", 2).is_ok());
        assert!(decode(&b, b"other", 2).is_err());
        assert!(decode(&b, b"line\n", 1).is_err());
        assert!(decode(&blob(b"x", VS, PS, 1), b"x", 1).is_err());
        assert!(decode(&blob(b"x", PS, VS, 2), b"x", 2).is_err());
        assert!(decode(&b[..b.len() - 1], b"line\n", 2).is_err());
        let mut bad = PS.to_vec();
        bad[20..24].fill(0);
        assert!(decode(&blob(b"x", VS, &bad, 2), b"x", 2).is_err());
        let mut bad = PS.to_vec();
        bad[20..24].copy_from_slice(&((3u32 << 16) | 246).to_le_bytes());
        assert!(decode(&blob(b"x", VS, &bad, 2), b"x", 2).is_err());
        assert!(!is_local("vEspEr") && !is_local("../x") && is_local("my-eye"));
    }
}
