//! Same D3DCompiler flags and no include handler at build time and for local packs.
use std::slice;
use windows::{
    core::{s, PCSTR},
    Win32::Graphics::Direct3D::{Fxc::*, *},
};
pub fn compile_stages(src: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
    unsafe {
        let vs = compile(src, s!("VSMain"), s!("vs_5_0"))?;
        let ps = compile(src, s!("PSMain"), s!("ps_5_0"))?;
        Ok((bytes(&vs).to_vec(), bytes(&ps).to_vec()))
    }
}
unsafe fn compile(src: &[u8], entry: PCSTR, profile: PCSTR) -> Result<ID3DBlob, String> {
    let (mut code, mut log) = (None, None);
    if let Err(e) = D3DCompile(
        src.as_ptr().cast(),
        src.len(),
        s!("eye.hlsl"),
        None,
        None,
        entry,
        profile,
        D3DCOMPILE_ENABLE_STRICTNESS | D3DCOMPILE_OPTIMIZATION_LEVEL3,
        0,
        &mut code,
        Some(&mut log),
    ) {
        let txt = log
            .map(|b: ID3DBlob| {
                String::from_utf8_lossy(slice::from_raw_parts(
                    b.GetBufferPointer().cast::<u8>(),
                    b.GetBufferSize(),
                ))
                .trim_end_matches('\0')
                .to_owned()
            })
            .unwrap_or_default();
        return Err(format!("HLSL {e}: {txt}"));
    }
    code.ok_or_else(|| "D3D returned null shader bytecode".into())
}
unsafe fn bytes(b: &ID3DBlob) -> &[u8] {
    slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize())
}
