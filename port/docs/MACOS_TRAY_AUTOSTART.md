# macOS menu bar and login

In **Signal Studio → System → macOS session**, minimize settings while the app stays open. The eye item in the macOS menu bar has Show Settings, Start/Stop Wallpaper and Quit. Closing the main settings window still stops its own wallpaper and preview. The item belongs to the controller, not the non-activating wallpaper helper.

**Start wallpaper at login** is off by default. It requires the complete packaged app on macOS 13+ and the normal configuration directory (`~/Library/Application Support/VoidEye`). Enable/disable it in the System tab. The system may require approval in **System Settings → General → Login Items & Extensions**; the UI reports that state and provides a button to open the corresponding system screen. If you have enabled the experimental build, disable login startup before moving, replacing or uninstalling it. On older macOS, development binaries, or an incomplete bundle, the option is disabled; manual wallpaper use is unchanged. Apple's approval rules apply to ad-hoc-signed experimental builds: an enabled-looking option is not a guarantee of OS approval or successful launch, and the app never bypasses Gatekeeper.

At registration time Apple may launch the dedicated Login Item immediately; seeing an existing settings process makes it a no-op. On a subsequent sign-in, that helper opens the regular controller with its login-start mode; the controller starts the normal guarded wallpaper child and minimizes only if its menu bar item is available. If desktop attachment fails, settings remains accessible. The wallpaper helper's independent LaunchServices identity and focus checks are unchanged.

The actual autostart approval and logout/login are **physical desktop tests**, never performed implicitly in CI.

## Native read-only smoke

```sh
xcrun clang -fobjc-arc -fobjc-exceptions port/tools/macos_session_smoke.m -framework AppKit -framework Foundation -framework ServiceManagement -o /tmp/voideye-session-smoke
/tmp/voideye-session-smoke
```

The smoke checks the real status item's localized menu, disabled actions, callback and cleanup, and confirms an unbundled process reports no login capability. Exit 77 means no usable GUI environment; it does not count as a pass. Packaging tests separately verify all three identities, signed resource seals, and ZIP extraction/tamper rejection. Use a disposable user account on physical macOS: launch the full app from a stable location, test menu actions, enable login start and inspect the OS approval state, sign out/in and verify the controller + wallpaper, then disable it and confirm no launch at the next login. No helper is registered by the package installer.

[Apple ServiceManagement API](https://developer.apple.com/documentation/servicemanagement/smappservice) · [Apple migration and bundle structure](https://developer.apple.com/documentation/servicemanagement/updating-helper-executables-from-earlier-versions-of-macos)
