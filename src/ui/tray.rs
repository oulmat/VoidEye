use super::*;
use windows::Win32::UI::Shell::*;
// Match the single icon group embedded in the EXE. This is intentionally a loaded
// color resource, not a cursor-like monochrome mask or a borrowed Shell handle.
pub(super) const ICON_RESOURCE: PCWSTR = PCWSTR(101u16 as _);
pub(super) unsafe fn resource_icon(ins: HINSTANCE, w: i32, h: i32) -> Result<HICON, String> {
    let image = LoadImageW(Some(ins), ICON_RESOURCE, IMAGE_ICON, w, h, LR_DEFAULTCOLOR)
        .map_err(|e| format!("VoidEye icon resource: {e}"))?;
    Ok(HICON(image.0))
}
fn data(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: 1,
        ..Default::default()
    }
}
fn copy<const N: usize>(dst: &mut [u16; N], s: &str) {
    for (i, ch) in s.encode_utf16().take(N - 1).enumerate() {
        dst[i] = ch
    }
}
pub(super) unsafe fn set_icon(h: HWND, icon: HICON, add: bool) -> bool {
    let mut n = data(h);
    if !add {
        return Shell_NotifyIconW(NIM_DELETE, &n).as_bool();
    }
    n.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    n.uCallbackMessage = TRAY_MSG;
    n.hIcon = icon;
    copy(&mut n.szTip, tr("VoidEye · Обои и настройки"));
    if !Shell_NotifyIconW(NIM_ADD, &n).as_bool() {
        return false;
    }
    n.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    let _ = Shell_NotifyIconW(NIM_SETVERSION, &n);
    true
}
pub(super) unsafe fn update_tip(h: HWND) {
    let mut n = data(h);
    n.uFlags = NIF_TIP | NIF_SHOWTIP;
    copy(&mut n.szTip, tr("VoidEye · Обои и настройки"));
    let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
}
pub(super) unsafe fn message(h: HWND, s: &str) {
    let mut n = data(h);
    n.uFlags = NIF_INFO;
    n.dwInfoFlags = NIIF_INFO;
    copy(&mut n.szInfoTitle, "VoidEye");
    copy(&mut n.szInfo, s);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &n);
}
pub(super) unsafe fn popup(h: HWND, paused: bool, c: &Config) -> Option<UiCommand> {
    let menu = CreatePopupMenu().ok()?;
    let sub = match CreatePopupMenu() {
        Ok(m) => m,
        Err(_) => {
            let _ = DestroyMenu(menu);
            return None;
        }
    };
    let item = |menu, flags, id, name: &str| {
        let v = wide(name);
        let _ = AppendMenuW(menu, flags, id, PCWSTR(v.as_ptr()));
    };
    item(menu, MF_STRING, 1, tr("Открыть настройки"));
    let _ = SetMenuDefaultItem(menu, 1, 0);
    item(
        menu,
        MF_STRING,
        2,
        if paused {
            tr("Продолжить анимацию")
        } else {
            tr("Приостановить анимацию")
        },
    );
    for (i, p) in Design::ALL.iter().enumerate() {
        item(
            sub,
            MF_STRING
                | if Some(*p) == Design::selected(c) {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                },
            10 + i,
            p.name,
        );
    }
    item(menu, MF_POPUP, sub.0 as usize, tr("Образ"));
    item(menu, MF_SEPARATOR, 0, "");
    item(
        menu,
        MF_STRING
            | if c.gaming_mode {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            },
        3,
        tr("Игровой режим"),
    );
    item(menu, MF_STRING, 4, tr("Показатели производительности"));
    item(menu, MF_SEPARATOR, 0, "");
    item(menu, MF_STRING, 5, tr("Выйти из VoidEye"));
    let mut point = POINT::default();
    let _ = GetCursorPos(&mut point);
    let _ = SetForegroundWindow(h);
    let id = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON,
        point.x,
        point.y,
        None,
        h,
        None,
    )
    .0;
    let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
    match id {
        1 => Some(UiCommand::ShowSettings),
        2 => Some(UiCommand::PauseToggle),
        3 => Some(UiCommand::ToggleGaming),
        4 => Some(UiCommand::ShowPerformance),
        5 => Some(UiCommand::Exit),
        10..=18 => Some(UiCommand::SelectDesign(Design::ALL[(id - 10) as usize])),
        _ => None,
    }
}
