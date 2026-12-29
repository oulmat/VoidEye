# macOS: build, package, verify

The macOS host is experimental. A successful cross-compile or GPU-offscreen test alone does **not** certify Finder wallpaper behavior. This port uses AppKit and Metal rather than Explorer/DirectX. Nothing writes the system wallpaper, installs a login item, modifies Finder, or requests Accessibility, Screen Recording, or Input Monitoring access.

## Build on a Mac with Rust, Xcode Command Line Tools, and Python 3

From the repository root, choose the intended target. Prefer building and running on each native architecture. Building Intel on Apple Silicon produces an Intel binary, not an Intel hardware test. A VM without a Metal-capable adapter cannot validate rendering.

```sh
# Apple Silicon:
target=aarch64-apple-darwin; arch=arm64
# On an Intel Mac, use instead:
# target=x86_64-apple-darwin; arch=x86_64

xcrun --find clang
xcrun --show-sdk-path
rustup target list --installed    # if missing, install the chosen target first
export CARGO_TARGET_DIR="$PWD/port/app/target"
cargo test --locked --manifest-path port/core/Cargo.toml --target "$target"
cargo test --locked --manifest-path port/app/Cargo.toml --target "$target"
cargo build --locked --release --manifest-path port/app/Cargo.toml --target "$target"
python3 -B port/tools/test_package_macos.py

exe="$CARGO_TARGET_DIR/$target/release/voideye-port"
out="$CARGO_TARGET_DIR/package-$arch"
mkdir -p "$out"
python3 -B port/tools/package_macos.py "$exe" "$out/VoidEye.app" \
  --arch "$arch" --zip "$out/VoidEye-$arch-test.zip"
```

The packager rejects a mismatched CPU, non-macOS or malformed Mach-O and refuses to overwrite an existing .app or ZIP. It embeds the executable and project notices. The deployment target in Info.plist is derived from the Mach-O: it is **not** a tested minimum OS. Make a separate bundle per architecture.

Packaging now contains two distinct application identities: the foreground `VoidEye.app` (`io.github.oulmat.voideye`) and `Contents/Helpers/VoidEyeWallpaper.app` (`io.github.oulmat.voideye.wallpaper`, LSUIElement accessory agent). The helper is an ordinary executable capable of AppKit windows, not an LSBackgroundOnly process or installed login item. Start launches this executable directly through its private stdin lease. The outer `--wallpaper` CLI delegates to the same agent; the packaged foreground binary does not become the desktop renderer. Keep the entire bundle together.

Packaging signs the completed helper first, then the **whole completed outer bundle** with ad-hoc `codesign`. Both require nonempty `Contents/_CodeSignature/CodeResources`, correct identities, architectures and executable permissions, and strict recursive signature verification before archiving. The ZIP is extracted into a fresh temporary directory; helper and parent signatures, bundle identities, Mach-O, and every file hash/mode are checked against the signed source. The final archive is only published after this round-trip check passes. The native regression fixture additionally demonstrates that modifying a sealed resource or deleting `CodeResources` fails verification.

**Why:** an earlier GitHub ZIP had the expected SHA-256 but failed on a physical Apple Silicon Mac with `code has no resources but signature indicates they must be present`. This confirms a missing/mismatched app resource seal, separate from the desktop-window and Metal tests. A valid ZIP hash alone doesn't verify an Apple code signature. Both signing and archive verification must pass on macOS before distributing an updated test package.

### Gatekeeper and distribution

Ad-hoc signing makes the bundle's own seal internally consistent. It does **not** establish publisher identity, a Developer ID signature, Apple notarization, or acceptance of a quarantined internet download. Gatekeeper may still reject a structurally valid ad-hoc app. The packager records the read-only local `spctl` assessment separately; even a successful local assessment is not a successful downloaded-app test. Do not remove quarantine, disable Gatekeeper, or override security protections to make a test appear green.

For diagnosis on the downloaded app, use these **read-only** commands with the actual extracted app path:

```sh
codesign --verify --deep --strict --verbose=4 "/path/to/VoidEye.app"
codesign --display --verbose=4 "/path/to/VoidEye.app"
spctl --assess --type execute --verbose=4 "/path/to/VoidEye.app"
```

The first tests signature integrity; the second displays signing identity; the third assesses the local execution policy. If the signature verifies but policy rejects the downloaded app, a trusted release still requires a genuine Developer ID Application certificate, hardened runtime, secure signing timestamp, and Apple's notarization process. Use a developer's own native source build for development testing. Before public distribution, review additional port dependency licenses, sign the completed app with the authorized Developer ID, submit it to Apple's notary service, staple the ticket to the app, and verify a freshly archived and downloaded copy. Never commit signing keys. Official Apple documentation: [macOS code signing](https://developer.apple.com/library/archive/technotes/tn2206/_index.html), [notarizing macOS software](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

## Native smoke, in a logged-in test desktop

Use a fresh config so tests do not alter your live preferences. Adjacent runs can use the same test directory to verify persistence. The duration limit exits the preview or wallpaper child cleanly without terminating other processes.

```sh
bin="$out/VoidEye.app/Contents/MacOS/voideye-port"
cfg=$(mktemp -d)
"$bin" --help
"$bin" --self-test --config-dir "$cfg"
"$bin" --list-monitors --config-dir "$cfg"
"$bin" --preview --duration-ms 12000 --config-dir "$cfg"
"$bin" --wallpaper --duration-ms 45000 --config-dir "$cfg"
```

Run the interactive parts one at a time; it is normal for an unattended runner without a logged-in console to fail the wallpaper check. Report **BLOCKED** in that case, not PASS. A preview is an ordinary window with local events. It works independently of desktop attachment but still requires a graphical session and a compatible GPU.

The actual bundled-app Start/Stop path now has a separate CI smoke beyond the independent AppKit fixture and offscreen Metal test. On an isolated logged-in test Mac, run:

```sh
python3 -B port/tools/macos_wallpaper_start_smoke.py "$bin"
```

It launches a real settings peer with a disposable config, waits for its first UI update, launches `--wallpaper` with the same private stdin lease as Start, requires independent verification of every selected output and a further second of live health checks, closes the owned lease, and repeats the cycle. The lease-only test intentionally has no timed-render argument; it requires observed EOF, main-loop stop, event-loop return, output teardown and exit 0 within five seconds. Timeout reports the native tail and fails; forced cleanup of owned processes is never a PASS. GPU submission is recorded when observed, not inferred when a desktop is occluded. A runtime failure leaves the signed test archive available with failed/unverified QA status; it never becomes a native-Start PASS based on packaging alone.

An Intel runner previously reached actual packaged native readiness, then timed out waiting for lease closure. The pinned wgpu-hal 24 Metal backend disables `CAMetalLayer.allowsNextDrawableTimeout` in surface configure, causing `nextDrawable` to wait indefinitely when no drawable is available. The port verifies and restores the [documented bounded timeout](https://developer.apple.com/documentation/quartzcore/cametallayer/allowsnextdrawabletimeout) on its own Metal layer before acquisition. EOF now also wakes the Winit event loop explicitly and orders out only our owned wallpaper windows before exit. These changes do not alter desktop focus/visibility proof or turn a forced stop into success.

If Start stops with an attachment error, inspect the detailed reason shown in settings or run the bounded `--wallpaper` command above and capture its stderr. WindowServer layer/alpha evidence, both AppKit and NSRunningApplication foreground/activation status, frame/display identity, content visibility and click-through checks remain mandatory. A physical Mac reproduced `phase=1 wallpaper child acquired focus (key=0 active=1)` even after the earlier CI passed. The pinned upstream winit launch callback had explicitly called `activateIgnoringOtherApps(false)`: Apple's [activation documentation](https://developer.apple.com/documentation/appkit/nsapplication/activate(ignoringotherapps:)) notes even that form can activate asynchronously. The port now vendors exact winit 0.30.13 with one opt-in macOS launch option (see `port/vendor/winit/PORT_PATCH.md`). The wallpaper agent starts directly as Accessory and disables the launch activation request entirely, rather than relying on a temporary Prohibited policy. The distinct LSUIElement helper also separates LaunchServices identity from settings. Normal settings/preview retain their normal activation policy; Linux and Windows winit behavior is unchanged. Staging's 1-point resize events do not reconfigure the Metal surface until verification completes. No deactivation, foreground guessing, or focus-guard bypass is used.

An independent native host smoke can also be run on an **isolated logged-in test Mac**, even if no compatible Metal device is available. The runtime orders an alpha-zero, click-through window **one point square with its drawable view hidden**. It waits at least 200 ms on the real main event loop before querying its candidate WindowServer ID, verifying returned ID and owner PID without pixel reads or other-window enumeration. Two independent samples must confirm both zero alpha and the exact desktop layer before expanding the still-contentless, transparent window. The full-screen frame then waits at least 200 ms and must pass both checks twice again, all within the original three-second staging deadline. A wrong layer may be retried once at independently confirmed zero alpha by reapplying two low window levels; persistent wrong layer or any observed nonzero alpha during hidden staging fails. Only after both size stages pass may opacity change; actual independent layer/alpha are checked again before unhiding the drawable, immediately after unhiding, and during operation. Unknown or wrong layer causes withdrawal, and no GPU content/input effects run until the safe opacity commit. The standalone fixture observes focus and visible server metadata for a further bounded second. Finally it injects a lower, invalid window level and the guard must hide the test window.

The actual bundled-app runtime regression on Intel previously reported the transparent phase-1 window ordered out, before opacity commit. A later logged CI failure identified the entire wallpaper child as hidden (`app hidden=1 minimized=0`) after the former Prohibited-to-Accessory launch transition. These observations remain failed runs; that transition has now been removed entirely. The intentionally nonactivating agent retains one bounded, app-specific startup unhide permission if hidden initially: prefer the public [unhideWithoutActivation](https://developer.apple.com/documentation/appkit/nsapplication/unhidewithoutactivation()) call before any windows; if application hide state arrives later, every own AppKit window must already be known, one point square, content hidden, alpha-zero, click-through, non-key, at its pinned safe level/frame/display. No unknown app windows are restored. An asynchronous unhide acknowledgement gets a single bounded wait on the real event loop; it cannot lead to opacity commit until normal staging proofs pass. Any later hide, opacity commit, or recreate disarms startup unhide permanently.

During ordinary **hidden window staging only**, ordering loss can trigger up to two bounded non-key retries of the one-point, contentless window, without extending the original deadline. Before retry, the native window must still be transparent, click-through, non-key, at the exact safe AppKit level and pinned frame/display in a valid session; the app must not be hidden or minimized. Any available own WindowServer evidence of incorrect layer or nonzero alpha rejects the retry. If the ordered-out window lacks a server record, this permits only tiny hidden restaging, not verification. Both size proofs must be repeated after an actual retry, and any order-out/order-in transition clears the previous matching sample. An ordered-out window during opacity commit or after verification, exhausted retries, wrong layer, or focus acquisition still stops the app. The separate real runtime CI test must pass before declaring the regression fixed on macOS.

- Exit 0: native guards, two final matching onscreen WindowServer-layer observations, an unchanged known external foreground compared to the pre-launch baseline, and fail-closed withdrawal all verified.
- Exit 1: actual failed guard, observed activation/key/foreground of the test process, persistent wrong staging layer, or any observed incorrect layer of its confirmed WindowServer window after beginning opacity commit. Later good samples cannot erase a witnessed visible failure.
- Exit 77: no suitable GUI session or independent evidence incomplete (e.g. unmatched window ID, unavailable layer/onscreen metadata, missing or changing foreground baseline). **BLOCKED, not PASS.** This is not sufficient to certify desktop mode. Report any packaged binary as experimental and use preview only until tested.

```sh
scratch=$(mktemp -d)
xcrun clang -fobjc-arc -fobjc-exceptions port/tools/macos_host_smoke.m \
  port/app/src/platform/macos_native.m -framework AppKit -framework CoreGraphics \
  -framework Foundation -framework CoreFoundation -o "$scratch/host-smoke"
"$scratch/host-smoke"
```

The evidence decision policy has a separate platform-independent regression fixture. It covers late/missing observations, stale last samples, real unsafe observations, activation/key transitions and changed/missing baseline:

```sh
cc -std=c17 -Wall -Wextra -Werror port/tools/test_macos_host_smoke_policy.c -o "$scratch/host-policy-test"
"$scratch/host-policy-test"
cc -std=c17 -Wall -Wextra -Werror port/tools/test_macos_reveal_gate.c -o "$scratch/reveal-gate-test"
"$scratch/reveal-gate-test"
```

Why the metadata probe uses a specific ID: Apple's [IncludingWindow option](https://developer.apple.com/documentation/coregraphics/cgwindowlistoption/optionincludingwindow) is not meaningful in isolation, and [NSWindow.windowNumber](https://developer.apple.com/documentation/appkit/nswindow/windownumber) is a local window-device number, not a guaranteed WindowServer ID. The fixture therefore uses [CGWindowListCreateDescriptionFromArray](https://developer.apple.com/documentation/coregraphics/cgwindowlistcreatedescriptionfromarray(_:)) and confirms identity. It makes no claim when correspondence cannot be established.

| Check on target Mac | Expected result |
|---|---|
| Finder icons, text selection and app switching | Startup does not change the active application. Desktop stays *under* icons and normal windows. Click, drag-select and scrolling go to Finder/apps. No wallpaper entry in Cmd-Tab, Dock or window cycling. |
| Mission Control, multiple Spaces and full-screen app | Wallpaper stays on Desktop Spaces below content; it does not float above full-screen apps, the Dock, menus or Mission Control thumbnails. Test Stage Manager separately. |
| Mixed Retina/non-Retina, external display left/above primary | Per-output eye tracks all four corners without mirroring/jump; clicks off the output and in VoidEye settings don't trigger an effect. Choose/unplug a monitor; original monitor shouldn't migrate to cover another display. Verify release after reconnect; restart wallpaper if output rebuild is unavailable. |
| Settings/preview, launch by Finder and CLI | EN/RU controls remain usable in their normal window. An input read that is blocked by system privacy must not request elevation or generate spurious clicks. |
| Lock/unlock, sleep/wake, close/relaunch, lost surface | No input interception, focus stealing or orphan overlay; native wallpaper reappears after exit. Record any restart needed. |
| Metal output, both native CPUs | Confirm actual adapter, nine built-ins including ASCII/Braille, corner tracking, click, recovery, sleep and GPU failures; compare to the Windows reference before public release. |

### Why these checks matter

The host creates a hidden borderless window, maps a selected **CGDirectDisplayID** to an **NSScreen**, and uses the screen's complete frame (not the work area). It derives a level strictly between Apple's desktop and desktop-icon levels and verifies it, the frame and click-through state **before** ordering transparently. `orderFrontRegardless` changes ordering without making a window key; never replace it with a normal window `set_visible(true)` or a native full-screen Space. Actual WindowServer layer and alpha must be independently verified before rendering normal wallpaper content, and during operation. The settings process retains normal activation; only the wallpaper child uses accessory policy/no activation/no menu. Display or ordering ambiguity means refuse attachment instead of showing an ordinary overlay.

Earlier Intel and ARM64 macOS CI runs observed the wrong WindowServer layer before the deferred transparent staging fix; those historical results remain **FAIL**. After that fix, native GitHub Actions run [52174806547](https://github.com/oulmat/VoidEye/actions/runs/52174806547) reported AppKit and Metal smoke PASS on both architectures. This is native runner evidence, not physical hardware validation. A physical Apple Silicon Mac was then blocked before launch by the missing resource seal in its downloaded app; this is a separate package integrity issue. The new signing/ZIP regression gate and a real downloaded-app test must be checked before declaring distribution or physical desktop compatibility.

The input path uses AppKit's current mouse location and button mask, not a stream of keyboard/mouse events. Top-left normalization is per NSScreen, then scaled to the output's actual physical resolution; no single global Retina scaling factor is assumed. The foreground application checks are only for filtering our own UI/unknown state and loginwindow. Background clicks from other applications on the same display can affect the eye but are never intercepted. No global click monitors, screen capture, synthetic input, accessibility permission or prompts. If a target system filters global state, tracking/clicks can be limited; use the local preview rather than raising privileges. A sampled state can miss a click shorter than one rendered frame, especially at capped frame rates.

Official references: [window levels](https://developer.apple.com/documentation/coregraphics/cgwindowlevelforkey(_:)), [Spaces and Mission Control flags](https://developer.apple.com/documentation/appkit/nswindow/collectionbehavior-swift.struct), [non-key ordering](https://developer.apple.com/documentation/appkit/nswindow/orderfrontregardless()), [mouse location](https://developer.apple.com/documentation/appkit/nsevent/mouselocation), [current mouse buttons](https://developer.apple.com/documentation/appkit/nsevent/pressedmousebuttons), [notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).
