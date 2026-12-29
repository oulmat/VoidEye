# GPU backend and repeatable readback

The portable renderer uses wgpu, not an OpenGL mock of the D3D shader. The bundled
SPIR-V is imported through validated shader modules. Vulkan (Linux) and Metal
(macOS) run the same five pairs; the classic fragment shader selects six looks,
three built-in design packs have their own fragments, and Vesper is a fourth pack.

**Native rendering contract**

- Group 0 binds the unmodified b0 (112 B), b1 (80 B) and b2 (64,544 B) as
  uniforms. Request the device with the limits returned by `gpu::required_limits`.
  A 16 KiB adapter is unsupported, with an explicit diagnostic rather than
  disappearing particles. There is no storage-buffer repack or CPU substitute.
- The target is RGBA8/BGRA8 **UNORM**, not an sRGB attachment. HLSL returns
  display-encoded RGB, like the original UNORM render target. Use an UNORM view
  of an sRGB swapchain if necessary. For an egui preview, render to UNORM and
  sample its sRGB view (egui-wgpu performs its own gamma composition).
- Begin a dedicated render pass with a full opaque-black clear. Pass its exact
  physical size in `FrameUniforms.screen`. Positions use a top-left origin, not
  Retina points or the global coordinates of another display.
- `EyeRenderer` retains one pipeline per visited shader key for a fixed format.
  Shader compilation/validation errors leave the last active pipeline intact.
  Multiple output surfaces must not share per-frame uniform writes in the same
  queue submission. The application uses a renderer per output.
- All offscreen results below are device readbacks; they do not prove frame
  pacing, GPU/driver performance, compositor stacking or permissions.

**Run** from the project root (or use the built binary):
```sh
cargo run --manifest-path port/app/Cargo.toml --locked --release -- --self-test
```

The test prints adapter/backend/type/driver, dimensions, and per-case visible
pixel count and frame fingerprint. It requests no window and no desktop access.
The 30 readbacks cover 10 designs at three deterministic combinations:
center/native, side/ASCII and stress/Braille. It checks every alpha byte, nonempty
ink and different native images between designs. Pixel fingerprints are *not*
portable byte-perfect goldens: hardware trigonometry and procedural grain differ.
This is a fixed-pose smoke test, not a timing benchmark or a test of every frame
of an animation. Software Vulkan (e.g. lavapipe) is a useful separate functional
run; record the adapter as CPU, not hardware. Set `WGPU_BACKEND=vulkan`,
`metal` or `dx12` to constrain the headless backend explicitly. For a strict software-only run, set `VOIDEYE_GPU_SOFTWARE=1`; the probe requests a fallback and rejects adapters not identified as CPU. A software render is not evidence that the program ran inside a VM.

**Optional D3D11-vs-port parity evidence**
Set `VOIDEYE_GPU_WITNESS` to a **new directory below an existing parent** and run
the same self-test. It refuses to overwrite an existing folder. For each pose
the directory contains plain 256×144, tightly packed 8-bit `.rgba`, exact
`.b0`/`.b1`/`.b2` binary uniforms and a text `.rect` (x, y, width, height in
physical pixels). These are synthetic test-eye images, not monitor screenshots.
The opt-in directory is the only output; ordinary self-test writes no user files.
Reload these exact bytes with the original D3D11 HLSL to inspect silhouette,
gaze orientation, color and materials. Do not mask failures with an unvalidated
fallback image. Do not label cross-compilation or shader translation alone as
successful native display testing.
