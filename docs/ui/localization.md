# UI localization (English / Russian)

VoidEye uses English when `VoidEye.json` is missing its `config.language` field or no settings file exists. In **System → Language / Язык**, choose **English** or **Русский**. It applies immediately, without restarting the wallpaper or pressing Apply, and persists as `"language": "en"` or `"language": "ru"` beside the executable. Unknown language codes fall back to English. A per-look reset, switching looks, loading profiles, or resetting app settings preserves the selected language. Existing unsaved UI edits remain unsaved when the language changes.

### Adding text

- `src/contracts.rs` defines `Language` and the serialized preference.
- `src/i18n.rs` holds the authored UI string catalog. For plain labels, use `tr("Russian key")` and add a corresponding English value to the catalog. For strings with values, use `lfmt!("English format", "Russian format", arguments...)`; both format strings are compiler checked.
- Keep profile names, eye pack names, IDs, numeric material modes, shader uniforms, filenames and registry keys unchanged regardless of locale. Only authored UI text is translated. Technical Windows/API error detail may retain its original text.
- The owner UI thread updates the active language, rebuilds native controls and updates the notification-area tooltip without stopping render or input. This avoids locale-dependent GPU behavior and makes preview/config changes independent from localization.
- CLI help and launch-argument errors are English; UI notification and pack/config errors use the selected language once app settings are loaded.
