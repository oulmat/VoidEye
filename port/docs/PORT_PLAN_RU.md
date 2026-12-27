# VoidEye: план нативного порта Linux / macOS

База: Windows v0.1.1, commit 24291ce. Windows остаётся рабочей и не меняет ни один исходный шейдер, GPU-ABI, пользовательские настройки, релиз или автозапуск. Работа в отдельном worktree port/linux-macos. Новые crates port/core и port/app; интеграция через общие исходники или явно проверенные адаптеры. Не выдавать cross-compile за фактический запуск, не публиковать экспериментальные пакеты без проверки.

## Этап 0. Проверка исходников и границ
- Снимок v0.1.1: 81 тест, 10 идентичных трасс, 9 встроенных образов плюс Vesper. Модули src/animation/ уже разделены.
- Общие контракты: Config, Design, MaterialMode, TextId, FrameUniforms b0 = 112 байт, LookUniforms b1 = 80 байт, ParticleUniforms b2 = 64544 байта (704 Terminal / 96 Corrupted). Сохранить размеры, выравнивание, байты и семантику RGB.
- Отделить Windows Win32, D3D11, WorkerW, Raw Input, registry, GDI, tray, Power/Gaming API. Не переносить Windows-хендлы в общую crate.
- На имеющемся Windows ПК WSL не установлен, Rust target только x86_64-pc-windows-gnu. Linux проверяем на доступном изолированном окружении, не устанавливаем гипервизор в основную Windows без отдельного согласия. macOS проверяется на настоящем macOS/CI, не эмулируется неофициальной VM.

## Этап 1. Общее ядро (агент 1)
- Переиспользовать src/contracts.rs, src/i18n.rs и все src/animation/* через Rust path modules, без копирования художественной логики. Стабильные TextId, аналог Restore/Store, сохранение языка/пресетов. Динамика использует точный dt, сглаживание, time-based click edges.
- Портативные input::Sample/target/Pointer, тот же Response envelope. Адаптеры дают координаты физических пикселей локального монитора и левую кнопку; на неизвестном источнике не симулировать клики, не слушать клавиатуру. Уход мыши/пауза/смена look не запускают ложную агрессию.
- Настройки храним в выделенном каталоге Linux XDG/macOS Application Support, CLI --config-dir для теста, атомарно; Windows VoidEye.json импортируется только вручную. Бэкапы, безопасные пути Eye Packs, доверенные локальные файлы, без сетевого доступа. Сохранить привычные поля JSON, по умолчанию EN. Cargo test ядра на Windows и Linux, фиксированные трассы/ABI.

## Этап 2. Графический исходник (агент 2)
- HLSL исходники и fragments не менять. Сначала попробовать стандартный DXC SPIR-V, target Vulkan 1.1, проверка descriptor set 0 binding 0/1/2, ориентации clip-space, p.xy физические пиксели и Naga validation. Документировать версию, SHA исходников/выходов; артефакты только собственные. Если нужно, минимальная portable adaptation в отдельной копии, особенно static per-invocation motion/clock/shape и packed arrays.
- Пять пар shader artifacts: classic (6), lacuna, noctiluca, rubric, vesper. Для всех одинаковые геометрия, цвета, материалы, idle, blink, реакция, lensing/particles. Не подменять неподдержанный эффект статичной картинкой. Проверить реальные фрагменты, ABI и эквивалентность изображений; при проблеме честно сообщать gating.
- Локальные HLSL packs компилировать только явно доверенным локальным компилятором и валидировать; не запускать внешний исполняемый файл из манифеста. Встроенные не требуют DXC у пользователя.

## Этап 3. GPU backend (агент 3)
- wgpu 24 / Vulkan (Linux), Metal (macOS). Общий рендерер fullscreen triangle, wgpu validation, без CPU-рендеринга. b2 близок к 64 KiB, явно проверить max_uniform_buffer_binding_size >= 64544 или адаптировать к read-only storage с эквивалентными данными. Не урезать количество частиц молча. Проверить sRGB vs UNORM, ориентацию Y, физические DPI, clipping и чёрный фон. При отсутствии устройства понятный error без busy loop.
- GPU-пайплайны кешируются по дизайну/формату. Не создавать каждый кадр. Подготовка uniform, scissor/чистый pass, device/surface loss, resize/zero dimensions, frame pacing, лимит FPS и пауза. Offscreen render для UI и --self-test.

## Этап 4. UI и управление (агент 4)
- eframe/egui 0.31.1, соответствующий wgpu 24 (проверено по manifest). Сохранить ASCII console, каталог, редактор из 10 материалов, motion/optics, monitor/performance, profiles, reset; EN/RU переключается сразу, никаких строковых русских ключей. Реальный GPU preview без поддельного изображения, локальная поверхность с координатами (не viewport offset).
- Отдельный управляющий процесс с явными Start/Stop wallpaper, Preview и ошибками. Дочерний wallpaper не читает пользовательские файлы кроме выбранного config, не активирует окно и не перехватывает ввод. Изменения передаются сохранённым config; debounce, наследование пер-образов. Нет autostart по умолчанию, feature, отсутствующая на целевой ОС, отмечается явно.

## Этап 5. Linux desktop (агент 5)
- X11: отдельное невидимое до проверки окно рабочего стола, EWMH desktop/skip taskbar/skip pager, under normal apps, click-through and no focus. XInput/query_pointer или системный pointer state без hooks/evdev root; edge detection, координаты активного output, multi-monitor. Не менять существующие обои, X server, compositor или настройки.
- Wayland: обычное preview работает; layer-shell background только если compositor поддерживает и можно создать реальную input-empty layer surface. Глобальный pointer/click на Wayland не общедоступны: не обходить это screen capture, libinput/raw evdev, привилегиями. На неподдержанном compositor fail-safe, не рисовать поверх приложений. KDE/GNOME требуют отдельного native wallpaper integration, отмечать support matrix.
- На disposable Linux проверка Xvfb/X11 или доступной VM, CPU Vulkan lavapipe, fallback and fail-closed. Нельзя считать Xvfb полноценным GNOME/KDE/Wayland Desktop.

## Этап 6. macOS desktop (агент 6)
- AppKit/NSWindow + Metal; системный desktop-level (проверка относительно desktop icons), no activation/ignoresMouseEvents, spaces/retina/display conversion, monitor hotplug. Мышь через NSEvent mouseLocation / разрешённый CoreGraphics button state, не читать экран и не перехватывать клавиатуру, разрешения только при необходимости и с ясным fallback. Неподдержанная среда — preview.
- Apple Silicon aarch64 и Intel x86_64: separate build on macOS, bundle .app, no ad-hoc platform bypasses, packaging docs. Подпись/нотаризация только если у пользователя есть соответствующая учётная запись/ключи; неподписанный тест помечать.

## Этап 7. Интеграция (root)
- Общий workspace разделён: core test не требует GPU пакетов, app Cargo зависимостей. Скоординировать интерфейсы до правок. Пинованные cargo deps, lock, проверенные загрузки official release; никаких глобальных установок. Windows исходный Cargo.toml и dist не меняются.
- CLI: по умолчанию settings; --wallpaper и --preview; --self-test offscreen; --config-dir; --duration-ms для smoke-test; explicit unsupported platform diagnosis. Загрузки/пакеты не публикуются автоматически.
- Иерархия окон/ресурсов, shutdown, no focus steal, safe fallback. Per monitor rendering, config changes update promptly, generation reset on design change, pause/minimize/sleep and reduce GPU usage if visibility unsupported. Проверить no crash on lost surface, invalid/missing shader, corrupted JSON, denied permission.
- Собрать drafts CI Linux x64 и macOS arm64/x64 с check/test/smoke; GitHub workflow не пушить без разрешения. Документация установки и точных ограничений.

## Этап 8. QA и критерии приемки
1. Windows v0.1.1 не регрессирует: no changes in original src/shaders, compare hash of dist.
2. Core unit tests и детерминированные кадры 10 дизайнов; размер GPU ABI, отсутствие ложных кликов, switch/reset, сохранение языка.
3. Shader compilation + validated SPIR-V/Naga; GPU render каждого 9+Vesper: calm, cursor extrema, material Native/ASCII/Braille, click burst/recovery, blink, idle/sleep, Terminal/Corrupted detachment, Void gravity, Rubric.
4. На Linux software Vulkan в ограниченном окружении: 720p и 1080p, 60s timeout, отсутствие hung/NaN, память/RSS и FPS реальные (не обещать 60fps на CPU). Xvfb preview/desktop under WM если доступен, smoke start/stop.
5. Native macOS build/run на реальном runner; не объявлять готовый .app до сборки. On-device: Spaces, fullscreen, icons, Retina, permissions, both architectures.
6. Cross-platform support matrix: компиляция / GPU offscreen / native preview / real desktop / input / hotplug. Помечать PASS, FAIL, BLOCKED или NOT RUN, не подменять неподтверждённое графическим макетом. Итоговый release candidate только после реально прошедшего desktop smoke на целевой ОС.

## Сверено до запуска
- DXC SPIR-V options: https://github.com/microsoft/DirectXShaderCompiler/blob/main/docs/SPIR-V.rst ; wgpu limits 24.0.5: https://docs.rs/wgpu/24.0.5/wgpu/struct.Limits.html ; egui-wgpu 0.31.1 depends on wgpu 24: https://docs.rs/crate/egui-wgpu/0.31.1.
- EWMH desktop: https://specifications.freedesktop.org/wm/latest/ar01s05.html ; wlroots background/input empty protocol: https://wayland.app/protocols/wlr-layer-shell-unstable-v1 ; Apple pointer: https://developer.apple.com/documentation/appkit/nsevent/mouselocation ; AppKit window levels.
- Проверены реальные модули, base commit, 64544-byte b2, физические координаты, отсутствие WSL, существование desktop/cloud selection. Главный риск — shader translation/validation и контролируемая интеграция с desktop compositor, а не только компилятор Rust.
