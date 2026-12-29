# Downstream patch (VoidEye experimental port)

This is the crates.io distribution of **winit 0.30.13**, Apache-2.0. Upstream archive SHA-256:
`a6755fa58a9f8350bd1e472d4c3fcc25f824ec358933bba33306d0b63df5978d`.

Source: pinned crate already present in the Cargo cache. Upstream license and source notices are unchanged; see LICENSE. No dependency or network source was added.

Downstream changes are confined to:
- `src/platform/macos.rs`: explicit `with_activation_on_launch(bool)` builder option, default true.
- `src/platform_impl/macos/event_loop.rs`: carry this option, default true.
- `src/platform_impl/macos/app_state.rs`: when false, skip both the launch window activation helper and `activateIgnoringOtherApps` entirely.

Apple documents that even `activateIgnoringOtherApps(false)` requests cooperative activation and may take effect later. The background wallpaper agent must not make that request. This patch is opt-in and does not change default behavior for existing callers, or any Linux/Windows backend. Cargo's lock differs only by using this exact local crate instead of the registry source. Keep upstream source identical except these changes when maintaining this port.
