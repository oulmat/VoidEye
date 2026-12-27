//! Authored UI text only. Locale belongs to the UI thread, not to the renderer
//! or to names supplied by a user, an eye pack or a profile.
use super::Language;
use std::cell::Cell;

thread_local! { static ACTIVE: Cell<Language> = const { Cell::new(Language::English) }; }

pub fn set(language: Language) { ACTIVE.with(|v| v.set(language)); }
pub fn is_russian() -> bool { ACTIVE.with(|v| v.get() == Language::Russian) }

// IDs are source-level API, never derived from wording or serialized into settings.
// Each row requires both languages; neither locale has a fallback to the other.
macro_rules! catalog {
    ($( $id:ident => ($en:literal, $ru:literal), )+) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
        pub enum TextId { $( $id, )+ }

        impl TextId {
            #[cfg(test)]
            const ALL: &'static [Self] = &[$(Self::$id,)+];

            pub const fn resolve(self, language: Language) -> &'static str {
                match (self, language) {
                    $( (Self::$id, Language::English) => $en,
                       (Self::$id, Language::Russian) => $ru, )+
                }
            }
        }
    };
}

pub fn tr(id: TextId) -> &'static str { ACTIVE.with(|v| id.resolve(v.get())) }

catalog! {
    AccentLayer => ("Accent layer", "Второй слой"),
    AccentLayerDirty => ("Accent layer *", "Второй слой *"),
    ActivePack => ("Active pack", "Активный пакет"),
    Angle => ("Angle", "Угол"),
    Autostart => ("Start with Windows", "Запускать при входе в Windows"),
    BadgeActive => ("[●] ACTIVE", "[●] АКТИВНО"),
    BadgeEyePack => ("EYE PACK", "ПАКЕТ ГЛАЗА"),
    BadgePaused => ("[ ] PAUSED", "[ ] ПАУЗА"),
    Blend => ("Blend", "Смешивание"),
    BlinkRate => ("Blink rate", "Частота моргания"),
    Blinking => ("Blinking", "Моргание"),
    BuiltinLook => ("Built-in look", "Встроенный образ"),
    ButtonApply => ("APPLY", "ПРИМЕНИТЬ"),
    ButtonCancel => ("[ CANCEL ]", "[ ОТМЕНА ]"),
    ButtonConfirm => ("[ ! ] CONFIRM", "[ ! ] ПОДТВЕРДИТЬ"),
    ButtonConfirmReset => ("[ ! ] CONFIRM APP RESET", "[ ! ] ПОДТВЕРДИТЬ ОБЩИЙ СБРОС"),
    ButtonCopyTexture => ("[ COPY TEXTURE ONLY ]", "[ СКОПИРОВАТЬ ТОЛЬКО ФАКТУРУ ]"),
    ButtonDisplaysSelected => ("[ ALL DISPLAYS SELECTED ]", "[ ВСЕ ЭКРАНЫ ВЫБРАНЫ ]"),
    ButtonFolder => ("[ FOLDER ]", "[ ПАПКА ]"),
    ButtonLoadProfile => ("[ LOAD PROFILE ]", "[ ОТКРЫТЬ ПРОФИЛЬ ]"),
    ButtonOpenFolder => ("[ OPEN FOLDER ]", "[ ОТКРЫТЬ ПАПКУ ]"),
    ButtonOpenProfilesAndPacks => ("[ > ]  OPEN PROFILES AND EYE PACKS", "[ > ]  ОТКРЫТЬ ПРОФИЛИ И EYE PACKS"),
    ButtonPause => ("[ PAUSE ]", "[ ПРИОСТАНОВИТЬ ]"),
    ButtonProfiles => ("[ > PROFILES ]", "[ > ПРОФИЛИ ]"),
    ButtonProfilesAndPacks => ("[ PROFILES AND PACKS ]", "[ ПРОФИЛИ И ПАКЕТЫ ]"),
    ButtonReload => ("[ RELOAD ]", "[ ОБНОВИТЬ ]"),
    ButtonReloadPacks => ("[ RELOAD PACKS ]", "[ ОБНОВИТЬ ПАКЕТЫ ]"),
    ButtonResetApp => ("[ RESET ALL APP SETTINGS ]", "[ СБРОСИТЬ ВСЕ НАСТРОЙКИ ПРИЛОЖЕНИЯ ]"),
    ButtonResetLook => ("[ RESET LOOK ]", "[ СБРОСИТЬ ОБРАЗ ]"),
    ButtonResetTexture => ("[ RESET TEXTURE ]", "[ СБРОСИТЬ ФАКТУРУ ]"),
    ButtonResume => ("[ RESUME ]", "[ ПРОДОЛЖИТЬ ]"),
    ButtonSaveProfile => ("[ SAVE PROFILE ]", "[ СОХРАНИТЬ ПРОФИЛЬ ]"),
    ButtonSelectDisplays => ("[ SELECT ALL DISPLAYS ]", "[ ВЫБРАТЬ ВСЕ ЭКРАНЫ ]"),
    ClickGlitch => ("Click glitch", "Глитч при клике"),
    ClickRecovery => ("Recovery", "Восстановление"),
    ColorHex => ("Color · HEX", "Цвет · HEX"),
    ColorHexDirty => ("Color · HEX *", "Цвет · HEX *"),
    ConfirmAppReset => ("Confirm app reset", "Подтвердить общий сброс"),
    ConfirmResetAppearance => ("Click again to confirm. Other looks will not change.", "Ещё раз для подтверждения. Другие образы не изменятся."),
    ConfirmResetSelected => ("Click again to reset only the selected look.", "Ещё раз: только настройки выбранного глаза."),
    ConfirmResetSettings => ("Click again to reset app settings", "Ещё раз для сброса настроек приложения"),
    ConsoleVersion => ("CTRL CONSOLE v2", "КОНСОЛЬ v2"),
    Contrast => ("Contrast", "Контраст"),
    CopyTarget => ("Copy to", "Куда перенести"),
    Deformation => ("Deformation", "Деформация"),
    Density => ("Density", "Плотность"),
    Depth => ("Depth", "Глубина"),
    DisplayPrimary => ("  ·  [PRIMARY]", "  ·  [ОСНОВНОЙ]"),
    DisplaysSelected => ("All displays selected", "Все экраны выбраны"),
    EmptyFrame => ("[ NO FRAME ]", "[ НЕТ КАДРА ]"),
    EmptyProfiles => ("No saved profiles yet", "Пока нет сохранённых профилей"),
    ErrArgument => ("Invalid argument", "Недопустимый аргумент"),
    ErrAuthoredMaterialOnly => ("This pack supports only the authored material.", "Этот набор поддерживает только авторский материал."),
    ErrConfigSize => ("Settings exceed 2 MB; the previous file was kept.", "Настройки превысили 2 МБ; предыдущий файл сохранён."),
    ErrFileSize => ("File is too large.", "Файл слишком большой."),
    ErrFpsLimit => ("FPS limit: 1 to 240", "Лимит FPS: от 1 до 240"),
    ErrHexColor => ("Color must use #RRGGBB format", "Цвет должен иметь вид #RRGGBB"),
    ErrLaunchModes => ("Select only one launch mode", "Выберите только один режим запуска"),
    ErrLookId => ("Invalid look identifier.", "Некорректный идентификатор образа."),
    ErrOpenPackFolder => ("Could not open the eyes folder in Explorer.", "Не удалось открыть папку eyes в Проводнике."),
    ErrPackAbi => ("Only material_abi 1 or 2 is supported.", "Поддерживается material_abi 1 или 2."),
    ErrPackEscapes => ("The path escapes the eye pack folder.", "Путь выходит за пределы папки набора."),
    ErrPackFileOutside => ("The file is outside the eye pack folder.", "Файл находится вне папки набора."),
    ErrPackId => ("Invalid eye pack identifier.", "Недопустимый идентификатор набора."),
    ErrPackIncludes => ("External #include directives are not supported in eye packs.", "Внешние #include в наборах не поддерживаются."),
    ErrPackMaterialLocked => ("This pack does not support custom materials or textures.", "Этот пакет не поддерживает замену материала / фактуры."),
    ErrPackName => ("Invalid eye pack name.", "Некорректное имя набора."),
    ErrPackNonlocal => ("The eye pack folder must be on a local drive.", "Папка наборов должна быть на локальном диске."),
    ErrPackReparse => ("Links and reparse points are not allowed in eye packs.", "Ссылки и точки повторной обработки в наборах запрещены."),
    ErrPackShaderName => ("The shader field must reference one local file, such as eye.hlsl.", "Поле shader должно указывать на один локальный файл, например eye.hlsl."),
    ErrPackVersion => ("Only eye pack version 1 is supported.", "Поддерживается только версия набора 1."),
    ErrProfileLimit => ("The 64-profile limit has been reached.", "Достигнут лимит в 64 пресета."),
    ErrProfileMissing => ("Profile not found", "Пресет не найден"),
    ErrProfileNameLength => ("Profile name: 1 to 40 visible characters.", "Имя пресета: от 1 до 40 видимых символов."),
    ErrProfileNameRequired => ("Enter a profile name", "Введи название профиля"),
    ErrShaderBinary => ("The HLSL file is empty or contains binary data.", "Файл HLSL пуст или содержит двоичные данные."),
    ErrShaderEncoding => ("HLSL must be UTF-8 text", "HLSL должен быть текстом UTF-8"),
    ErrStartupMode => ("Startup is only available in wallpaper mode.", "Автозапуск доступен только в режиме обоев."),
    ErrStartupPath => ("Startup requires an absolute path", "Для автозапуска нужен абсолютный путь"),
    ErrTargetMaterial => ("The target pack does not support custom textures.", "Целевой набор не поддерживает настройку структуры."),
    ErrTextureTint => ("Pattern tint: enter #RRGGBB in the Texture tab", "Оттенок узора: введи #RRGGBB на вкладке Структура"),
    ErrTrayIcon => ("Could not add the Windows notification area icon.", "Не удалось добавить значок в область уведомлений Windows."),
    ErrUnknownLook => ("Unknown look.", "Неизвестный образ."),
    Eye => ("Eye", "Глаз"),
    EyePack => ("Eye pack", "Пакет глаза"),
    EyeSize => ("Eye size", "Размер глаза"),
    FoldClicksClosed => ("[▸]  CLICK RESPONSE (strength, shake, recovery)", "[▸]  РЕАКЦИЯ НА КЛИКИ (сила, дрожь, сброс)"),
    FoldClicksOpen => ("[▾]  CLICK RESPONSE (strength, shake, recovery)", "[▾]  РЕАКЦИЯ НА КЛИКИ (сила, дрожь, сброс)"),
    FoldGeometryClosed => ("[▸]  PATTERN GEOMETRY (grid, density, angle)", "[▸]  ГЕОМЕТРИЯ УЗОРА (сетка, плотность, угол)"),
    FoldGeometryOpen => ("[▾]  PATTERN GEOMETRY (grid, density, angle)", "[▾]  ГЕОМЕТРИЯ УЗОРА (сетка, плотность, угол)"),
    FoldPacksClosed => ("[▸]  LOCAL EYE PACKS AND PROFILES", "[▸]  ЛОКАЛЬНЫЕ EYE PACKS И ПРОФИЛИ"),
    FoldPacksOpen => ("[▾]  LOCAL EYE PACKS AND PROFILES", "[▾]  ЛОКАЛЬНЫЕ EYE PACKS И ПРОФИЛИ"),
    FoldPerspectiveClosed => ("[▸]  PERSPECTIVE, IDLE AND SLEEP", "[▸]  ПЕРСПЕКТИВА, ЖИВОЙ ПОКОЙ И СОН"),
    FoldPerspectiveOpen => ("[▾]  PERSPECTIVE, IDLE AND SLEEP", "[▾]  ПЕРСПЕКТИВА, ЖИВОЙ ПОКОЙ И СОН"),
    FoldResetClosed => ("[▸]  DANGER ZONE  ::  APP RESET", "[▸]  ОПАСНАЯ ЗОНА  ::  СБРОС ПРИЛОЖЕНИЯ"),
    FoldResetOpen => ("[▾]  DANGER ZONE  ::  APP RESET", "[▾]  ОПАСНАЯ ЗОНА  ::  СБРОС ПРИЛОЖЕНИЯ"),
    FollowCursor => ("Follow the cursor", "Следить за курсором"),
    FpsLimit => ("FPS limit · 1–240", "Лимит FPS · 1–240"),
    GamingMode => ("Gaming mode", "Игровой режим"),
    Glitch => ("Glitch", "Глитч"),
    GlitchStrength => ("Glitch strength", "Сила глитча"),
    Glow => ("Glow", "Свечение"),
    GpuMode => ("GPU mode", "Режим GPU"),
    GridSpacing => ("Grid spacing", "Шаг сетки"),
    HintLegacyPackGeometry => ("[v1 LOCKED]  Geometry is defined by the pack.", "[v1 LOCKED]  Геометрия задана пакетом."),
    HintLegacyPackShader => ("[v1 LOCKED]  Eye Pack v1 — authored shader only.", "[v1 LOCKED]  Eye Pack v1 — только авторский шейдер."),
    HintLiveColorScale => ("Color and scale changes appear instantly in the preview.", "Изменения цвета и масштаба сразу видны в превью выше."),
    HintResetLook => ("The reset button above restores only the current look.", "Кнопка сброса в закреплённой шапке сбрасывает только текущий образ."),
    HintSampleTexture => ("Choose a texture or preview a sample on the authored look.", "Выберите фактуру или быструю пробу поверх авторской графики."),
    IdleAggression => ("Rare idle aggression", "Редкая агрессия в покое"),
    IdleAnimation => ("Idle animation", "Живой покой"),
    Inertia => ("Inertia", "Инерция"),
    IntroEditor => ("Pinned preview. Live settings updates.", "Закреплённое превью. Живое обновление настроек."),
    IntroLooks => ("GPU previews. Click a look to apply it instantly.", "Каталог GPU-превью. Клик сразу применяет образ."),
    IntroProfiles => ("Local Eye Packs and saved profiles.", "Локальные Eye Packs и сохранённые пресеты."),
    IntroSystem => ("GPU mode, FPS limit, displays and Windows integration.", "Режим GPU, лимит FPS, экраны и интеграция Windows."),
    IntroTelemetry => ("Live render, memory and display metrics.", "Живые показатели рендера, памяти и экранов."),
    Load => ("Load", "Загрузить"),
    Look => ("Look", "Образ"),
    MaterialAscii => ("ASCII", "ASCII"),
    MaterialBraille => ("Braille 2×4", "Брайль 2×4"),
    MaterialContour => ("Contours", "Контуры"),
    MaterialDotMatrix => ("Dot matrix", "Точечная матрица"),
    MaterialHalftone => ("Halftone", "Полутоновая печать"),
    MaterialHatch => ("Hatching", "Штриховка"),
    MaterialNative => ("Native", "Авторский"),
    MaterialPixel => ("Pixel raster", "Пиксельный растр"),
    MaterialScanlines => ("Scanlines", "Скан-строки"),
    MaterialStripes => ("Stripes", "Полосы"),
    MetricActiveDisplays => ("Active displays", "Активные экраны"),
    MetricCpuFrame => ("CPU time per frame", "Время CPU на кадр"),
    MetricCpuUsage => ("CPU usage", "Загрузка CPU"),
    MetricFrames => ("Frames across displays", "Кадры на всех экранах"),
    MetricMemory => ("Process memory", "Память процесса"),
    MetricPausedDisplays => ("Paused displays", "Экраны на паузе"),
    MicroMovements => ("Micro movements", "Микродвижения"),
    NavEditor => ("[02] EDITOR", "[02] РЕДАКТОР"),
    NavLooks => ("[01] LOOKS", "[01] ОБРАЗЫ"),
    NavMonitor => ("[05] MONITOR", "[05] МОНИТОР"),
    NavProfiles => ("[03] PROFILES", "[03] ПРОФИЛИ"),
    NavSystem => ("[04] SYSTEM", "[04] СИСТЕМА"),
    NoAccent => ("No accent", "Без акцента"),
    NoCustomPack => ("No custom pack", "Без пользовательского пакета"),
    Noise => ("Noise", "Шум"),
    OpenSettings => ("Open settings", "Открыть настройки"),
    Pattern => ("Pattern", "Рисунок"),
    PatternAnimation => ("Pattern animation", "Анимация узора"),
    PatternDirty => ("Pattern *", "Рисунок *"),
    PatternFollowsEye => ("Pattern follows the eye", "Узор движется с глазом"),
    Pause => ("Pause", "Приостановить"),
    PauseBehindGames => ("Gaming mode: pause behind games", "Игровой режим: пауза за игрой"),
    PerformanceMetrics => ("Performance metrics", "Показатели производительности"),
    PinnedPanel => ("Pinned panel", "Закреплённая панель"),
    PoseFront => ("FRONT", "АНФАС"),
    PoseIdle => ("IDLE", "ПОКОЙ"),
    PoseSide => ("SIDE", "ПОВОРОТ"),
    PoseStress => ("STRESS", "СТРЕСС"),
    PositionX => ("Position X", "Положение X"),
    PositionY => ("Position Y", "Положение Y"),
    PreviewFront => ("GPU PREVIEW  ::  [ FRONT ]", "GPU-ПРЕВЬЮ  ::  [ АНФАС ]"),
    PreviewIdle => ("GPU PREVIEW  ::  [ IDLE ]", "GPU-ПРЕВЬЮ  ::  [ ПОКОЙ ]"),
    PreviewPreparing => ("[ WAIT ]  Preparing GPU frame…", "[ WAIT ]  Подготовка GPU-кадра…"),
    PreviewShader => ("GPU PREVIEW  ::  [ SHADER ]", "GPU-ПРЕВЬЮ  ::  [ ШЕЙДЕР ]"),
    PreviewSide => ("GPU PREVIEW  ::  [ SIDE ]", "GPU-ПРЕВЬЮ  ::  [ ПОВОРОТ ]"),
    PreviewStress => ("GPU PREVIEW  ::  [ STRESS ]", "GPU-ПРЕВЬЮ  ::  [ СТРЕСС ]"),
    PreviewUnavailable => ("[ ERR  ]  Preview unavailable", "[ ERR  ]  Предпросмотр недоступен"),
    ProfileName => ("Name", "Название"),
    PulseRate => ("Rate", "Темп"),
    PulseStrength => ("Pulse strength", "Сила пульса"),
    Pupil => ("Pupil", "Зрачок"),
    PupilContraction => ("Pupil contraction", "Сужение зрачка"),
    QualityAdaptive => ("Adaptive", "Адаптивный"),
    QualityBalanced => ("Balanced", "Сбалансированный"),
    QualityEco => ("Eco", "Экономичный"),
    QualityHigh => ("High", "Высокий"),
    ReactLeftClick => ("React to left click", "Реагировать на левый клик"),
    RegionEyelids => ("Eyelids", "Веки"),
    RegionHighlights => ("Highlights", "Блики"),
    RegionIris => ("Iris", "Радужка"),
    RegionPupilRim => ("Pupil rim", "Край зрачка"),
    RegionSclera => ("Sclera", "Склера"),
    RenderQuality => ("Render quality", "Качество рендера"),
    ResetApp => ("Reset app settings", "Сбросить настройки приложения"),
    RestoringLook => ("Restoring the original look…", "Восстановление исходного образа…"),
    Resume => ("Resume", "Продолжить"),
    SectionDisplays => ("-- 03 // DISPLAYS ---------------------------", "-- 03 // МОНИТОРЫ ---------------------------"),
    SectionEyePacks => ("-- 01 // EYE PACKS  (LOCAL SHADERS) ----", "-- 01 // EYE PACKS  (ЛОКАЛЬНЫЕ ШЕЙДЕРЫ) ----"),
    SectionLanguage => ("-- 01 // LANGUAGE ----------------------------", "-- 01 // ЯЗЫК --------------------------------"),
    SectionModules => ("-- MODULES --------", "-- МОДУЛИ --------"),
    SectionMotion => ("-- 01 // MOTION AND SIGNAL ----------------", "-- 01 // КИНЕМАТИКА И СИГНАЛ ----------------"),
    SectionOptics => ("-- 01 // OPTICS AND GEOMETRY ----------------", "-- 01 // ОПТИКА И ГЕОМЕТРИЯ ----------------"),
    SectionPatternTone => ("-- PATTERN TONE AND ANIMATION ---------------------", "-- ТОН И АНИМАЦИЯ УЗОРА ---------------------"),
    SectionPerformance => ("-- 02 // PERFORMANCE -----------------", "-- 02 // ПРОИЗВОДИТЕЛЬНОСТЬ -----------------"),
    SectionProfiles => ("-- 02 // MY PROFILES ------------------------", "-- 02 // МОИ ПРОФИЛИ ------------------------"),
    SectionQuickSamples => ("-- QUICK SAMPLES ----------------------------", "-- БЫСТРЫЕ ПРОБЫ ----------------------------"),
    SectionRegions => ("-- MATERIAL REGIONS ------------------------", "-- ОБЛАСТИ НАНЕСЕНИЯ ------------------------"),
    SectionRestoreLook => ("-- 02 // RESTORE LOOK --------------", "-- 02 // ВОССТАНОВЛЕНИЕ ОБРАЗА --------------"),
    SectionTelemetry => ("-- 01 // PROCESS TELEMETRY ----------------", "-- 01 // ТЕЛЕМЕТРИЯ ПРОЦЕССА ----------------"),
    SectionTransfer => ("-- 01 // TEXTURE TRANSFER AND PROFILES ----------", "-- 01 // ПЕРЕНОС ФАКТУРЫ И ПРОФИЛИ ----------"),
    SelectAllDisplays => ("Select all displays", "Выбрать все экраны"),
    SelectedPreview => ("Selected eye preview", "Кадр выбранного глаза"),
    Sensitivity => ("Sensitivity", "Чувствительность"),
    Settings => ("Settings", "Параметры"),
    Shake => ("Shake", "Дрожь"),
    SleepDelay => ("Sleep delay", "Задержка сна"),
    SleepWhenIdle => ("Sleep when idle", "Засыпать в покое"),
    StatusCancelled => ("Edits cancelled.", "Правки отменены."),
    StatusLookApplied => ("Look changes are applied instantly.", "Смена образа применяется мгновенно."),
    StatusOriginalRestored => ("Original look restored.", "Исходный образ восстановлен."),
    StatusProfileQueued => ("Profile queued for saving", "Профиль передан на сохранение"),
    StatusProfileSaved => ("Profile saved.", "Пресет сохранён."),
    StatusRestoredUnapplied => ("Look restored. Other edits are not applied.", "Образ восстановлен. Другие правки не применены."),
    StatusSynced => ("Settings are synced with the renderer.", "Состояние синхронизировано с рендерером."),
    StatusTextureCopied => ("Texture copied.", "Структура скопирована."),
    StatusUnsaved => ("Unsaved edits (*)", "Есть несохранённые правки (*)"),
    StatusWallpaperPaused => ("Selection saved. Wallpaper updates when resumed.", "Выбор сохранён. Обои обновятся после паузы."),
    StrokeWidth => ("Stroke width", "Толщина"),
    TabLook => ("LOOK", "ОБРАЗ"),
    TabMotion => ("MOTION", "ДВИЖЕНИЕ"),
    TabOptics => ("OPTICS", "ОПТИКА"),
    TabTexture => ("TEXTURE", "ФАКТУРА"),
    TabTransfer => ("TRANSFER", "ПЕРЕНОС"),
    TiltHorizontal => ("Horizontal tilt", "По горизонтали"),
    TiltVertical => ("Vertical tilt", "По вертикали"),
    TintHex => ("Tint · HEX", "Оттенок · HEX"),
    TintHexDirty => ("Tint · HEX *", "Оттенок · HEX *"),
    TintMix => ("Tint mix", "Доля оттенка"),
    TitleEditor => ("LOOK EDITOR", "РЕДАКТОР ОБРАЗА"),
    TitleLooks => ("LOOKS", "ОБРАЗЫ"),
    TitleProfiles => ("PROFILES AND PACKS", "ПРОФИЛИ И ПАКЕТЫ"),
    TitleSystem => ("SYSTEM AND DISPLAY", "СИСТЕМА И ВЫВОД"),
    TitleTelemetry => ("PROCESS TELEMETRY", "ТЕЛЕМЕТРИЯ ПРОЦЕССА"),
    TrackingSpeed => ("Tracking speed", "Скорость слежения"),
    TrayExit => ("Exit VoidEye", "Выйти из VoidEye"),
    TrayPauseAnimation => ("Pause animation", "Приостановить анимацию"),
    TrayResumeAnimation => ("Resume animation", "Продолжить анимацию"),
    TrayTooltip => ("VoidEye · Wallpaper and settings", "VoidEye · Обои и настройки"),
    WindowTitle => ("VOID // EYE  ·  Control Console", "VOID // EYE  ·  Панель управления"),
}

/// Keep compiler-checked format strings in both languages.
#[allow(unused_macros)]
macro_rules! lfmt {
    ($en:literal, $ru:literal $(, $args:expr)* $(,)?) => {
        if $crate::contracts::i18n::is_russian() {
            format!($ru $(, $args)*)
        } else {
            format!($en $(, $args)*)
        }
    };
}
#[allow(unused_imports)]
pub(crate) use lfmt;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn catalog_has_unique_ids_and_complete_language_pairs() {
        let mut ids = HashSet::new();
        for &id in TextId::ALL {
            assert!(ids.insert(id), "duplicate ID: {id:?}");
            for lang in [Language::English, Language::Russian] {
                let text = id.resolve(lang);
                assert!(!text.trim().is_empty(), "{id:?}: empty {lang:?}");
                assert!(!text.contains('\0'), "{id:?}: NUL would truncate the native label");
            }
        }
    }

    #[test]
    fn english_does_not_leak_russian_ui_copy() {
        for &id in TextId::ALL {
            let en = id.resolve(Language::English);
            assert!(!en.chars().any(|c| ('\u{0400}'..='\u{052f}').contains(&c)), "{id:?}: {en}");
        }
    }

    #[test]
    fn switching_locale_preserves_identity_and_uses_both_formats() {
        // Fresh UI thread: independent from parallel tests, default is English.
        std::thread::spawn(|| {
            let id = TextId::ButtonResetLook;
            let number = 7;
            let sample = || lfmt!("value: {number}", "значение: {number}");
            assert_eq!(tr(id), "[ RESET LOOK ]");
            assert_eq!(sample(), "value: 7");
            set(Language::Russian);
            assert_eq!(tr(id), "[ СБРОСИТЬ ОБРАЗ ]");
            assert_eq!(sample(), "значение: 7");
            set(Language::English);
            assert_eq!(tr(id), "[ RESET LOOK ]");
        }).join().unwrap();
    }
}
