//! Only portable-specific labels. Existing settings reuse the native typed catalog.
use voideye_core::contracts::i18n::is_russian;
macro_rules! labels {
    ($($id:ident: $en:literal, $ru:literal;)+) => {
        #[derive(Copy, Clone)] pub(super) enum Label { $($id),+ }
        impl Label {pub(super) fn t(self)->&'static str { match (self,is_russian()) {
            $((Self::$id,false)=>$en,(Self::$id,true)=>$ru,)+
        }}}
    }
}
labels! {
    Start: "[ START WALLPAPER ]", "[ ЗАПУСТИТЬ ОБОИ ]";
    Stop: "[ STOP WALLPAPER ]", "[ ОСТАНОВИТЬ ОБОИ ]";
    Preview: "[ OPEN PREVIEW ]", "[ ОКНО ПРОСМОТРА ]";
    EndPreview: "[ CLOSE PREVIEW ]", "[ ЗАКРЫТЬ ПРОСМОТР ]";
    Live: "LIVE SIGNAL", "ЖИВОЙ СИГНАЛ";
    Hint: "Move or click inside the monitor.", "Двигай мышь и нажимай внутри монитора.";
    Limited: "Only this app's wallpaper is controlled here. No login launch or global input hooks.", "Здесь можно остановить только запущенные этим окном обои. Автозапуска и перехвата ввода нет.";
    StopHint: "Closing this console also stops its wallpaper and separate preview.", "Закрытие панели также остановит запущенные ею обои и окно просмотра.";
    Retry: "[ RETRY ]", "[ ПОВТОРИТЬ ]";
    ProcessExit: "Process exited", "Процесс завершился";
    Saved: "SAVED", "СОХРАНЕНО";
    Pending: "SAVING...", "СОХРАНЕНИЕ...";


    BuiltinVesper: "Vesper / Orrery", "Vesper / Orrery";
    Backend: "Desktop backend", "Режим рабочего стола";
    WindowsPreview: "Preview only here. Use the native Windows build for live wallpaper.", "Здесь доступен предпросмотр. Для обоев Windows используй нативную сборку.";
    Linux: "X11 desktop mode requires a compatible window manager. Wayland support depends on the compositor.", "Для X11 нужен совместимый оконный менеджер. Поддержка Wayland зависит от композитора.";
    Mac: "Experimental macOS desktop integration.", "Экспериментальная интеграция macOS.";
    MacPauseCovered: "Extra pause when wallpaper is fully covered", "Доп. пауза, когда обои полностью закрыты";
    MacPowerHint: "Battery / Low Power Mode: max 15 FPS. Sleep and session hints pause rendering; detection of every game or lock screen is not guaranteed.", "Батарея / энергосбережение: не более 15 FPS. Сон и состояние сеанса приостанавливают рендеринг; распознавание всех игр и экранов блокировки не гарантируется.";

    ProfileReplace: "Replace this saved profile?", "Заменить существующий профиль?";

    Idle: "IDLE", "ПОКОЙ";
    Running: "RUNNING", "ЗАПУЩЕНО";
    Strip: "SIGNAL STUDIO", "СТУДИЯ СИГНАЛА";

}
