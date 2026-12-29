# VoidEye portable core

This is a repository-only crate. Build at the v0.1.1 source layout, not after copying port/core alone. src/lib.rs compiles the original Rust animation modules, localization catalog, and GPU contracts **from the repository**. It has no graphics, window-server, or platform startup dependencies.

    cargo test --locked --manifest-path port/core/Cargo.toml

## Host conventions

- input::Pointer accepts physical desktop coordinates (MonitorInfo.left/top in the same coordinate system), monotonic Instant, and a sampled left-button state. None means unavailable; no input is invented. Supply down/up transitions, not only one sample per slow render if your platform provides events. suppress_click consumes the edge without charging the eye. On switch/resume, call Pointer::reset(now) and Animation::reset_transient_effects(); while fully suspended, run no simulated catch-up. Do not monitor arbitrary desktop keys.
- Use config::try_default_config_dir() or an explicit test/portable directory; settings reads never modify autostart. Store::open reads and validates the v0.1.1 VoidEye.json schema. Saves use bounded JSON, a same-directory, create-new temporary file, fsync and atomic replacement (plus parent fsync on Unix). A malformed existing settings file is backed up before overwriting. eye_packs::Packs validates bounded local manifests and UTF-8 HLSL. It **does not compile shaders** or run commands. Untrusted packs must not be sent to a compiler with file/network include access.
- renderer is the CPU-side ABI mirror, not a graphics backend. All buffers align to 16. b0 is 112 bytes; b1 80 bytes; b2 64544 bytes. In b2 meta, bounds, slots, birth, heads, links begin at bytes 0, 16, 32, 22560, 45088, 53280. b2 holds 704 available slots; Corrupted uses the original 96 budget.

## Regression evidence

The ten CSV fixtures in tests/data come from native Windows runs, not from this port. In 0.2.1 only Void and Terminal were regenerated using the native design_review dry-run after deliberate changes to buildup and emission. trace_tests.rs reproduces the repository's examples/design_review.rs scenario: 12 s, seed 1989, size 1.05, 120 Hz simulation, 24 samples/s, click edges + cardinal/diagonal gaze + recovery. Each of the nine built-ins and the optional Vesper has 288 reference frames. These are **CPU control values, not rendered pixel comparisons or proof of wallpaper support**. On the baseline Windows GNU x64 target the exported trace must match byte-for-byte; other targets compare every column with a bounded 0.0002 absolute tolerance to allow platform math differences. The tests also exercise live pointer suppression, config migration, and pack file validation.

Presets, config shapes or renderer buffer changes should be mirrored here when the upstream source changes; do not overwrite goldens merely to turn a test green.
