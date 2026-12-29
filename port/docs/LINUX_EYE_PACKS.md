# User shader packs on Linux and macOS (experimental)

The same prepared eye works on Vulkan/Linux and Metal/macOS. Its folder still uses the Windows-style manifest and HLSL. A prepared pack needs no Python, DXC, network, root access or global installation on the viewer's machine.

## Try the included eye

1. Open **Looks → Local shader packs → Scan packs**. This creates the pack directory, and the panel shows its full path. The default locations are:
   - Linux: `${XDG_CONFIG_HOME:-$HOME/.config}/VoidEye/eyes/`
   - macOS: `~/Library/Application Support/VoidEye/eyes/` (Finder → Go → Go to Folder).
   - Explicit `--config-dir`: its `eyes/` subdirectory, not the application bundle.
2. Copy the entire `neon-seam` directory into your pack directory. The Linux archive has it in `pack-tools`; on macOS, use Finder → Show Package Contents on VoidEye.app, then `Contents/Resources/pack-tools/neon-seam`. Source checkout: `port/examples/neon-seam`. Do not modify the files within the signed macOS app.
3. Scan again and click **Neon Seam**. The first click validates both shader stages and the preview GPU pipeline before selecting/saving. Click the same entry again to reload changes. To remove an eye, select a built-in first and then remove its pack directory.

An invalid edit is not selected; a running renderer keeps its last working pipeline. If a previously selected pack was removed while the app was closed, choose a built-in in settings. Changes to unopened pack folders are not polled every frame. A successful preview tests the adapter it uses; a different wallpaper GPU can still reject the pack independently.

## Authoring

1. Give the folder a new ASCII ID (letters, digits, -, _; 1–64). Do not use built-in or device names. Copy a trusted Windows-style `manifest.json` and UTF-8 `eye.hlsl` there; the exact file name comes from the manifest.
2. Keep the [Windows HLSL interface](../../docs/graphics/EYE_PACKS.md): fullscreen VSMain, fragment PSMain; fragment b0 = seven float4, b1 = five float4 if material ABI 2. B2, external resources and includes are not available. The included sample demonstrates ABI 1.
3. On your own authoring computer run Python 3.9+ and a trusted local [DirectX Shader Compiler](https://github.com/microsoft/DirectXShaderCompiler) with SPIR-V support. Example:
   ```sh
   python3 prepare_linux_pack.py "./my-eye" --dxc /absolute/path/to/dxc
   ```
   The historical helper name is retained for existing scripts. It compiles both entry points with `-spirv -fspv-target-env=vulkan1.1 -HV 2018 -O3` and writes `portable.vpack` only after both succeed. It does not install compilers. It rejects preprocessor directives (including macros), arrays, residual GPU loops, helper calls left after optimization, nonstandard resources, and excessive output sizes. Fixed unrolled patterns or inlined helpers are fine. Only use shaders from authors you trust: even bounded valid shaders can be expensive.
4. Distribute the **three files together**. Linux and macOS compare normalized HLSL source and material ABI with the prepared data, check available bindings and validate both stages with Naga and the rendering device. Modifying the HLSL requires rerunning step 3. A source comparison detects stale builds, **not** authorship or safety.
5. Existing Linux packs named `linux.vpack` work unchanged on both platforms. If both files exist, `portable.vpack` takes precedence: an invalid neutral file never falls back to stale legacy data. Old Linux releases understand only `linux.vpack`; if targeting such a release, give it a copy of the exact `portable.vpack` bytes using the legacy filename.
6. The app does not fetch files, follow pack symlinks, accept shader plugins, or run `.sh`/compiler executables from packs. On macOS WGPU translates validated SPIR-V into Metal Shading Language; no AppKit attachment policy is modified by packs. Final shader acceptance still depends on the device/driver.

On Windows the authoring command uses the same script and an absolute path to `dxc.exe`. The Windows app itself continues to load HLSL using its own original mechanism.
