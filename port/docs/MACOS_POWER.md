# macOS wallpaper power policy (experimental)

Only the desktop wallpaper child uses this policy, not the editor or standalone preview. Settings → System has the optional extra full-occlusion pause (the existing gaming_mode setting). It never captures the display, reads other applications' windows, uses Accessibility, installs hooks, or requests Screen Recording.

- Apple's own NSWindow occlusion state is the per-display hint that **the wallpaper is wholly covered**. A fully covering game or fullscreen Space normally yields this hint; partially covered windows and other monitors remain independent. This is not a game classifier or an inspection of another app's fullscreen state. Ordinary winit surface-occlusion protection still applies when the extra check is disabled.
- Positive public session-switch notifications and logged-out/off-console or loginwindow state suppress author rendering. Sleep/wake notifications and CGDisplayIsAsleep likewise suspend drawing where applicable. These are not a guaranteed OS-wide lock/unlock notification on every macOS version. Some lock implementations are only visible through occlusion. No private distributed notification or private CGSession lock dictionary key is used.
- IOKit power-source status automatically caps the wallpaper to 15 FPS on battery. Apple's Low Power Mode applies the same cap even when on mains. A configured lower FPS stays lower. The runtime clamp does not overwrite the saved profile. When power returns to normal, the configured rate resumes.
- Paused outputs do not acquire, submit or present new GPU frames. A bounded timer still services the lease, display topology, in-flight device health, configuration, and the same independent WindowServer safety proof. Pointer history and transient animations clear on transitions, avoiding an artificial click from an already-held mouse button.
- Rendering resumes only on an attachment that still satisfies the original nonactivation, click-through, display, geometry and independent layer/alpha proof. If a lock, switched session, display detach or an OS transition invalidates that proof, VoidEye stops safely; the settings console can start the wallpaper again when the session is available. There is deliberately **no** automatic full-size reordering or weakening of the safety guard, and no claim that every OS lock survives as a resumable pause.

## Test on macOS
Pure Rust tests: cargo test --manifest-path port/app/Cargo.toml --locked macos_power::tests

Native notification/API smoke (uses only in-process test notifications; does not lock or sleep the actual host, and no window is activated):

    xcrun clang -DVOIDEYE_MAC_POWER_TEST -fobjc-arc -fobjc-exceptions port/tools/macos_power_smoke.m port/app/src/platform/macos_power.m -framework AppKit -framework Foundation -framework CoreGraphics -framework IOKit -o /tmp/voideye-mac-power-smoke
    /tmp/voideye-mac-power-smoke

The native attachment and Metal smoke tests remain separate and must still pass. Verify the following on a physical supported Mac (ARM64 and separately Intel):
1. Start wallpaper, keep normal application focused, confirm eye tracks desktop mouse and other apps receive clicks. Confirm no permission prompt.
2. Enter/leave genuine fullscreen and another Space repeatedly on one display; check affected output pauses and resumes (or stops safely). Ensure unaffected visible output still animates and original focus/topology remain intact. Use logs and frame counts, not a static screenshot alone.
3. Lock/unlock, sleep/wake, and optionally switch user session; verify no new rendering while paused and no click replay on resume. If native safety proof is absent, verify stop and manual Start after unlock.
4. Unplug/reconnect AC without disconnecting the display. Confirm 15 FPS runtime FPS cap on battery/Low Power Mode and restored cap on normal AC, via frame deltas/logs. Check that the saved FPS remains unchanged. Test a configured 8 FPS as well as a 60 FPS profile.
5. Stop from the originating console/tray while paused. Existing controller lease and Intel Metal teardown guards must still stop the process cleanly. Test normal preview independently.

Platform reference APIs: [NSWindow occlusion](https://developer.apple.com/documentation/appkit/nswindow/occlusionstate-swift.property), [NSWorkspace session transitions](https://developer.apple.com/documentation/appkit/nsworkspace/sessiondidresignactivenotification), [CGDisplayIsAsleep](https://developer.apple.com/documentation/coregraphics/cgdisplayisasleep(_:)), [IOPSGetProvidingPowerSourceType](https://developer.apple.com/documentation/iokit/iopowersources_h/1810316-iopsgetprovidingpowersourcetype).
