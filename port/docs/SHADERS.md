# Portable shader pipeline

The portable app embeds the actual authored VoidEye HLSL, compiled offline to SPIR-V, as ten little-endian artifacts. Compiling or running the app does **not** require DXC, a network connection, or shader data from a user's Windows installation. The original source files are not changed.

| Shader key | Source in repo | Designs | Fragment uniforms (set 0) |
|---|---|---|---|
| Classic | `shaders/eye.hlsl` | Original, Crimson, Terminal, Void, Corrupted, Abyss (selected by b0) | 0,1,2 |
| Lacuna / Noctiluca / Rubric / Vesper | corresponding `eye-pack-examples/<key>/eye.hlsl` | 3 additional built-ins + the optional bundled Vesper example | 0,1 |

`port/app/src/shader.rs` maps `Config.eye_pack` via `for_pack`. Each selected program supplies the original `VSMain` and `PSMain` entry points. Unknown/empty/custom IDs return an error: arbitrary local HLSL is **not** compiled, loaded from an external path or silently replaced by Classic. Unsupported custom packs are a current port limitation, rather than a different appearance displayed under their name.

## ABI & orientation

- Every compiled VS needs only VertexIndex, no vertex buffer or uniform binding. Render 3 vertices as a full-screen triangle, no culling.
- The PS uses upper-left fragment coordinates in physical framebuffer pixels. WGPU uses a Y-up NDC and parses SPIR-V with `adjust_coordinate_space: false`; these files do not flip Y. Upload the real drawable size, not logical window size. Clear opaque black and draw into linear RGBA/BGRA 8-bit UNORM (HLSL already produces display-encoded color).
- Uniform block 0 is 112 bytes (7 float4); block 1 is 80 (5 float4). Classic block 2 is 64,544 bytes at offsets 0, 16, 32, 22560, 45088, 53280: 2 float4 + float4[1408] + float4[1408] + uint4[512] + uint4[704]. No padding changes, textures, samplers, storage blocks, or per-fragment atomics. Check device `max_uniform_buffer_binding_size` **and request it** before creating the device. Native backends without enough uniform capacity must report unsupported.
- The three mutable HLSL values `motion, clock, shape` are per-invocation inputs, not shared state. In the actual optimized Classic PS, before the first branch, DXC emits three loads from b0 indices 2, 3 and 6. The check inspects these instructions, rejects shared/long-lived storage, and verifies all descriptors, member offsets, unsigned particle indices, array lengths and strides. Terminal's authored birth-time replay and restore run inside the fragment; the converter does not substitute a current-frame approximation.

## Developer commands

Standard Python only for verification/generation; Rust/Cargo for the independent translator check. Run from repository root:

```text
python3 port/tools/shaders.py verify
cargo run --release --locked --manifest-path port/tools/shader-check/Cargo.toml
```

The first command checks source (normalized LF) and artifact SHA-256, entry stages and reflected layout against `port/app/shaders/manifest.json`. The second imports each module using Naga 24.0.0 (WGPU 24), strict capabilities, all WebGPU validation flags, no optional device features, and writes Vulkan SPIR-V and MSL 2.1 using explicit bindings. The MSL pass **does not** invoke Apple's Metal compiler or prove that a Mac driver can render the image.

To regenerate after an authored HLSL revision, use **Microsoft DirectX Shader Compiler v1.10.2611**, version 1.10.2611.19, commit b6a4228f9. [Official release](https://github.com/microsoft/DirectXShaderCompiler/releases/tag/v1.10.2611) · [DXC SPIR-V docs](https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/SPIR-V.rst). Verify the release asset before extraction, use a project-local tools folder, and pass an explicit executable path. The Windows ZIP SHA-256 is `c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113`; Linux x64 tar.gz is `71ee050836a94a9086dd8dfae37c7aa82e7bec55743f4601c3c38d6fb648f005`. No compiler binaries are distributed in the app.

```text
python3 port/tools/shaders.py build --dxc PATH/TO/dxc
python3 port/tools/shaders.py reproduce --dxc PATH/TO/dxc
```

The generator calls DXC for each full authored source, with HLSL 2018, `-O3`, `-spirv -fspv-target-env=vulkan1.1`, vs_6_0/ps_6_0 entry targets. The source remains valid for the original SM5 renderer. All five outputs and their entry pairs must pass reflection before replacing any artifact; `reproduce` uses temporary output and compares a full clean rebuild. Compiled artifacts are checked in as binary, never EOL-converted. If updating the compiler intentionally, review metadata, per-invocation check and before/after pixels; do not just bless changed hashes.

## Native comparison

For visual verification the independent Windows oracle uses the **original DirectX 11 compiler and renderer**, not the translated WGSL/SPIR-V output. The port’s `--self-test` supports an opt-in `VOIDEYE_GPU_WITNESS` environment variable pointing to a NEW directory with an existing parent. For all 10 looks × 3 poses (Native center, ASCII side, Braille stress) it records actual pixels, exact b0/b1/b2 bytes and scissor in its dedicated directory. No screenshot of the desktop is taken. With Python + Pillow on Windows:

```text
python port/tools/compare_d3d11.py WITNESS_DIRECTORY NEW_REPORT_DIRECTORY
```

The comparator replays identical buffers, dimensions and clip rectangle into D3D11 SM5; checks alpha; writes machine-readable foreground-color, low-frequency and coverage-overlap measurements with thresholds. Each output PNG shows baseline | portable | absolute RGB difference ×6. Slight high-frequency differences are expected across shader math optimizers. The default reference driver is hardware, or WARP if D3D11 cannot get hardware; the report records which. A native macOS build/run, real desktop interaction, and animation timing still need separate checks; the offscreen pipeline test is not a substitute.

### Observed parity for v0.1.1 source baseline

The Windows RTX 3050 Ti Vulkan witness set passed all 30 comparisons against separately compiled Direct3D 11 hardware renders (256 × 144, ten designs, three poses). Worst eye-region mean absolute RGB error was **3.2300/255** (Crimson stress); worst 4:1 downsampled mean error **2.1016/255**; minimum foreground mask intersection/union **0.96384** (Corrupted stress). The stress inputs contained **699** active Terminal and **59** Corrupted particle slots. All images were fully opaque. This is measured parity with normal small numeric differences, not byte-identical images or a Mac/Wayland desktop certification.

The local evidence set is under `qa-artifacts/cross-platform/d3d11-vs-vulkan-30/` in the main project: `comparison.json`, `comparison-overview.jpg` (ten native-frame pairs) and 30 D3D11 / Vulkan / 6× difference PNGs. The shader validator's five focused corruption tests run with `python3 port/tools/test_shaders.py` and require no compiler or device.
