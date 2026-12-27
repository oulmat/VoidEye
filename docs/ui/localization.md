# UI localization (English / Russian)

VoidEye uses English when `VoidEye.json` is missing its `config.language` field or no settings file exists. In **System → Language / Язык**, choose **English** or **Русский**. It applies immediately, without restarting the wallpaper or pressing Apply, and persists as `"language": "en"` or `"language": "ru"` beside the executable. Unknown language codes fall back to English. A per-look reset, switching looks, loading profiles, or resetting app settings preserves the selected language. Existing unsaved UI edits remain unsaved when the language changes.

### Adding text

- `src/contracts.rs` defines `Language` and the serialized preference.
- `src/i18n.rs` defines `TextId` and the bilingual catalog. For plain labels add a descriptive stable ID and **both** translations in one row, for example `ButtonResetLook => ("[ RESET LOOK ]", "[ СБРОСИТЬ ОБРАЗ ]"),`. In UI code call `tr(TextId::ButtonResetLook)`. Keep the ID unchanged when correcting copy, including punctuation. A missing locale, typo in an ID or a string literal passed to `tr` fails at compile time. No language falls back to the other.
- Static navigation, slider and material metadata stores IDs and resolves them when building or painting the controls; do not cache the resolved text before a language switch.
- For interpolated messages use `lfmt!("English format", "Russian format", arguments...)`; Rust checks both format strings even though just one is displayed.
- Keep profile names, eye pack names, IDs, numeric material modes, shader uniforms, filenames and registry keys unchanged regardless of locale. Only authored UI text is translated. Technical Windows/API error detail may retain its original text.
- The owner UI thread updates the active language, rebuilds native controls and updates the notification-area tooltip without stopping render or input. This avoids locale-dependent GPU behavior and makes preview/config changes independent from localization.
- CLI help and launch-argument errors are English; UI notification and pack/config errors use the selected language once app settings are loaded.

### Verification

`cargo test --release --locked --offline` checks every text ID for nonempty EN/RU values and checks that English labels contain no untranslated Cyrillic. It also covers legacy config migration, language-code roundtrips and persistence across look/profile operations. `cargo run --release --locked --offline --example ui_probe -- qa-artifacts/localization` verifies the actual native HWND switch EN→RU→EN, same main window, unsaved FPS draft retained, material names, untranslated user profile names and editor reset labels, and captures both languages on an isolated unswitched Win32 desktop.
