use std::{env, fs, path::Path};

fn check(
    key: &str,
    stage: &str,
    entry: &str,
    bytes: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    eprint!("{key}.{stage}: ");
    let opts = naga::front::spv::Options {
        adjust_coordinate_space: false,
        strict_capabilities: true,
        ..Default::default()
    };
    let module = naga::front::spv::parse_u8_slice(bytes, &opts)
        .map_err(|e| format!("SPIR-V import: {e:?}"))?;
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    let info = validator
        .validate(&module)
        .map_err(|e| format!("WebGPU validation: {e:?}"))?;
    assert!(module.entry_points.iter().any(|ep| ep.name == entry));
    let mut resources = naga::back::msl::EntryPointResources::default();
    for binding in 0..3 {
        resources.resources.insert(
            naga::ResourceBinding { group: 0, binding },
            naga::back::msl::BindTarget {
                buffer: Some(binding as u8),
                ..Default::default()
            },
        );
    }
    let mut options = naga::back::msl::Options {
        fake_missing_bindings: false,
        lang_version: (2, 1),
        ..Default::default()
    };
    options.per_entry_point_map.insert(entry.into(), resources);
    let (msl, translation) =
        naga::back::msl::write_string(&module, &info, &options, &Default::default())
            .map_err(|e| format!("MSL writer: {e:?}"))?;
    assert!(translation.entry_point_names[0].is_ok());
    let spv = naga::back::spv::write_vec(&module, &info, &Default::default(), None)
        .map_err(|e| format!("SPIR-V output: {e:?}"))?;
    eprintln!(
        "validated; MSL {} bytes, SPIR-V roundtrip {} words",
        msl.len(),
        spv.len()
    );
    Ok(())
}

fn prepared_neon() -> Result<(), Box<dyn std::error::Error>> {
    // The sample is a small trusted, checked-in build witness. The production
    // loader independently validates pack limits, file ownership and exact ABI.
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/neon-seam/portable.vpack");
    let bytes = fs::read(p)?;
    if bytes.len() < 24 || &bytes[..8] != b"VEYEPAK1" {
        return Err("bad sample header".into());
    }
    let u = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
    let (sn, vn, pn) = (u(12), u(16), u(20));
    if u(8) != 1
        || [sn, vn, pn].iter().any(|&v| v == 0 || v > 256 * 1024)
        || 24 + sn + vn + pn != bytes.len()
    {
        return Err("bad sample lengths or ABI".into());
    }
    check("neon-seam", "vs", "VSMain", &bytes[24 + sn..24 + sn + vn])?;
    check("neon-seam", "ps", "PSMain", &bytes[24 + sn + vn..])?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = env::args()
        .nth(1)
        .unwrap_or_else(|| format!("{}/../../app/shaders", env!("CARGO_MANIFEST_DIR")));
    for key in ["lacuna", "noctiluca", "rubric", "vesper", "classic"] {
        for (stage, entry) in [("vs", "VSMain"), ("ps", "PSMain")] {
            let path = Path::new(&dir).join(format!("{key}.{stage}.spv"));
            check(key, stage, entry, &fs::read(path)?)?;
        }
    }
    prepared_neon()?;
    Ok(())
}
