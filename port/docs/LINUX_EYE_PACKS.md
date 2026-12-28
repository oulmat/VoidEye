# User shader packs on Linux (experimental)

Start with **Neon Seam**: copy the entire `neon-seam` directory from the archive's `pack-tools` (source: `port/examples/neon-seam`) into `${XDG_CONFIG_HOME:-$HOME/.config}/VoidEye/eyes/`. For a custom `--config-dir`, use its `eyes/` instead. A prepared pack needs no Python, DXC, network, root access or global installation on the viewer's machine.

Open **Looks → Local shader packs (Linux) → Scan packs** and click **Neon Seam**. The first click validates both shader stages and the GPU pipeline before selecting/saving. Click the same entry again to reload changes. To remove an eye, select a built-in first and then remove that pack directory. An invalid edit is not selected; a running renderer keeps its last working pipeline. If a previously selected pack was removed while the app was closed, choose a built-in in settings. Changes to unopened pack folders are not polled every frame.

## Authoring

1. Give the folder a new ASCII ID (letters, digits, -, _; 1–64). Do not use built-in or device names. Copy a trusted Windows-style `manifest.json` and UTF-8 `eye.hlsl` there; the exact file name comes from the manifest.
2. Keep the [Windows HLSL interface](../../docs/graphics/EYE_PACKS.md): fullscreen VSMain, fragment PSMain; fragment b0 = seven float4, b1 = five float4 if material ABI 2. B2, external resources and includes are not available. The included sample demonstrates ABI 1.
3. On your own authoring computer run Python 3.9+ and a trusted local [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler) with SPIR-V support. Example:
   ```sh
   python3 prepare_linux_pack.py "./my-eye" --dxc /absolute/path/to/dxc
   ```
   The helper compiles both entry points with `-spirv -fspv-target-env=vulkan1.1 -HV 2018 -O3` and writes `linux.vpack` only after both succeed. It does not install compilers. It rejects preprocessor directives (including macros), arrays, residual GPU loops, helper calls left after optimization, nonstandard resources, and excessive output sizes. Fixed unrolled patterns or inlined helpers are fine. Only use shaders from authors you trust: even bounded valid shaders can be expensive.
4. Distribute the **three files together**. Linux compares the normalized HLSL source and material ABI with the prepared data, checks available bindings and validates both stages with Naga and the rendering device. Modifying the HLSL requires rerunning step 3. A source comparison detects stale builds, **not** authorship or safety.
5. The app does not fetch files, follow pack symlinks, accept shader plugins, or run `.sh`/compiler executables from packs. This feature is Linux-only; it does not change the built-in Metal shaders or grant macOS custom shader support.

On Windows the authoring command uses the same script and an absolute path to `dxc.exe`. The Windows app itself continues to load HLSL using its own original mechanism.
