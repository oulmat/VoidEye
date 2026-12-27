//! Called only by the standalone hidden verification example; never by the wallpaper.
use super::*;
// WM_PRINT on legacy EDIT controls may ignore fully hidden ancestors. Use a temporary,
// unswitched, process-owned desktop for optional proof images; never show on input desktop.
#[link(name = "user32")]
unsafe extern "system" {
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        devmode: *mut std::ffi::c_void,
        flags: u32,
        access: u32,
        sa: *mut std::ffi::c_void,
    ) -> isize;
    fn SetThreadDesktop(h: isize) -> i32;
    fn GetThreadDesktop(id: u32) -> isize;
    fn CloseDesktop(h: isize) -> i32;
}
pub(crate) struct Isolated {
    own: isize,
    original: isize,
}
impl Isolated {
    pub(crate) unsafe fn new() -> Result<Self, String> {
        let original = GetThreadDesktop(windows::Win32::System::Threading::GetCurrentThreadId());
        let label = wide(&format!("VoidEye.HiddenProbe.{}", std::process::id()));
        let own = CreateDesktopW(
            label.as_ptr(),
            std::ptr::null(),
            std::ptr::null_mut(),
            0,
            0x87,
            std::ptr::null_mut(),
        );
        if own == 0 {
            return Err(format!(
                "isolated desktop: {}",
                std::io::Error::last_os_error()
            ));
        }
        if SetThreadDesktop(own) == 0 {
            let e = std::io::Error::last_os_error();
            CloseDesktop(own);
            return Err(e.to_string());
        }
        Ok(Self { own, original })
    }
}
impl Drop for Isolated {
    fn drop(&mut self) {
        unsafe {
            SetThreadDesktop(self.original);
            CloseDesktop(self.own);
        }
    }
}
fn demand(ok: bool, what: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(what.into())
    }
}
unsafe fn capture(u: &Ui, dir: &std::path::Path, page: usize) -> Result<(), String> {
    capture_as(u, dir, &format!("settings-{:02}.bmp", page + 1))
}
unsafe fn capture_as(u: &Ui, dir: &std::path::Path, filename: &str) -> Result<(), String> {
    let mut client = RECT::default();
    GetClientRect(u.hwnd, &mut client).map_err(|e| e.to_string())?;
    let (w, h) = (client.right, client.bottom);
    let src = GetDC(None);
    if src.is_invalid() {
        return Err("no display DC".into());
    }
    let mem = CreateCompatibleDC(Some(src));
    let bm = CreateCompatibleBitmap(src, w, h);
    let old = SelectObject(mem, HGDIOBJ(bm.0));
    // Compose the actual native HWNDs into an off-screen DC. No desktop capture and no ShowWindow.
    let _ = send(u.hwnd, WM_PRINTCLIENT, mem.0 as usize, PRF_CLIENT as isize);
    let paint_child = |hwnd: HWND, clip: Option<RECT>| {
        let saved = SaveDC(mem);
        if let Some(c) = clip {
            IntersectClipRect(mem, c.left, c.top, c.right, c.bottom);
        }
        let mut pt = [POINT::default()];
        MapWindowPoints(Some(hwnd), Some(u.hwnd), &mut pt);
        let mut cr = RECT::default();
        let _ = GetClientRect(hwnd, &mut cr);
        let _ = SetViewportOrgEx(mem, pt[0].x, pt[0].y, None);
        IntersectClipRect(mem, 0, 0, cr.right, cr.bottom);
        let _ = send(
            hwnd,
            WM_PRINT,
            mem.0 as usize,
            (PRF_NONCLIENT | PRF_CLIENT | PRF_ERASEBKGND | PRF_CHILDREN) as isize,
        );
        let _ = RestoreDC(mem, saved);
    };
    for hw in u.nav.iter().chain([&u.apply, &u.cancel]) {
        if IsWindowVisible(*hw).as_bool() {
            paint_child(*hw, None)
        }
    }
    if IsWindowVisible(u.pinned).as_bool() {
        let mut pp = [POINT::default()];
        MapWindowPoints(Some(u.pinned), Some(u.hwnd), &mut pp);
        let mut pc = RECT::default();
        let _ = GetClientRect(u.pinned, &mut pc);
        let pr = rect(pp[0].x, pp[0].y, pc.right, pc.bottom);
        paint_child(u.pinned, Some(pr));
        for child in &u.form.controls {
            if child.pinned {
                paint_child(child.h, Some(pr))
            }
        }
    }
    let mut bp = [POINT::default()];
    MapWindowPoints(Some(u.body), Some(u.hwnd), &mut bp);
    let mut bc = RECT::default();
    let _ = GetClientRect(u.body, &mut bc);
    let br = rect(bp[0].x, bp[0].y, bc.right, bc.bottom);
    for child in &u.form.controls {
        if !child.pinned {
            paint_child(child.h, Some(br))
        }
    }
    SelectObject(mem, old);
    let n = (w * h * 4) as usize;
    let mut pixels = vec![0u8; n];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: 40,
            biWidth: w,
            biHeight: h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let rows = GetDIBits(
        src,
        bm,
        0,
        h as u32,
        Some(pixels.as_mut_ptr().cast()),
        &mut info,
        DIB_RGB_COLORS,
    );
    let _ = DeleteObject(HGDIOBJ(bm.0));
    let _ = DeleteDC(mem);
    ReleaseDC(None, src);
    demand(rows == h, "incomplete capture")?;
    let mut out = Vec::with_capacity(n + 54);
    out.extend(b"BM");
    out.extend(((n + 54) as u32).to_le_bytes());
    out.extend([0; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(w.to_le_bytes());
    out.extend(h.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((n as u32).to_le_bytes());
    out.extend([0; 16]);
    out.extend(pixels);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(filename), out).map_err(|e| e.to_string())?;
    Ok(())
}
// Test the PE resource directory, the actual HWND queries used by Shell/DWM, and
// icon extraction from the current executable as File Explorer sees it.
unsafe fn verify_app_icon(u: &Ui) -> Result<(), String> {
    use windows::Win32::System::LibraryLoader::*;
    let module = GetModuleHandleW(None).map_err(|e| e.to_string())?;
    let group = FindResourceW(Some(module), tray::ICON_RESOURCE, RT_GROUP_ICON);
    demand(!group.is_invalid(), "missing EXE RT_GROUP_ICON")?;
    let len = SizeofResource(Some(module), group) as usize;
    let data = LoadResource(Some(module), group).map_err(|e| e.to_string())?;
    let ptr = LockResource(data);
    demand(!ptr.is_null() && len >= 6, "invalid group icon resource")?;
    let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), len);
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    demand(
        bytes[..4] == [0, 0, 1, 0] && len >= 6 + 14 * count,
        "invalid group icon header",
    )?;
    let mut sizes = Vec::new();
    for entry in bytes[6..6 + 14 * count].chunks_exact(14) {
        let size = if entry[0] == 0 { 256 } else { entry[0] as u32 };
        demand(entry[0] == entry[1], "non-square taskbar icon")?;
        let id = u16::from_le_bytes([entry[12], entry[13]]);
        demand(
            !FindResourceW(Some(module), PCWSTR(id as _), RT_ICON).is_invalid(),
            "missing group member",
        )?;
        sizes.push(size);
    }
    demand(
        sizes == [16, 24, 32, 48, 64, 128, 256],
        "wrong multi-resolution EXE icon group",
    )?;
    let check = |icon: HICON, w: i32, h: i32| -> Result<(), String> {
        demand(!icon.is_invalid(), "invalid HICON")?;
        let mut i = ICONINFO::default();
        GetIconInfo(icon, &mut i).map_err(|e| e.to_string())?;
        let mut bm = BITMAP::default();
        let size = GetObjectW(
            HGDIOBJ(i.hbmColor.0),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bm as *mut BITMAP).cast()),
        );
        let _ = DeleteObject(HGDIOBJ(i.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(i.hbmMask.0));
        demand(
            size > 0 && bm.bmWidth == w && bm.bmHeight == h && bm.bmBitsPixel >= 24,
            "not an actual color icon at requested size",
        )
    };
    for (icon, query, class, w, h) in [
        (
            u.classes.big,
            ICON_BIG,
            GCLP_HICON,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
        ),
        (
            u.classes.small,
            ICON_SMALL,
            GCLP_HICONSM,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
        ),
    ] {
        demand(
            send(u.hwnd, WM_GETICON, query as usize, 0) as usize == icon.0 as usize,
            "WM_GETICON missing or wrong",
        )?;
        demand(
            GetClassLongPtrW(u.hwnd, class) == icon.0 as usize,
            "class icon missing or wrong",
        )?;
        check(icon, w, h)?;
    }
    demand(
        GetWindowLongPtrW(u.hwnd, GWL_EXSTYLE) as u32 & WS_EX_APPWINDOW.0 != 0,
        "main window not advertised to taskbar",
    )?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let path = wide(&exe.to_string_lossy());
    let mut large = HICON::default();
    let mut small = HICON::default();
    let got = windows::Win32::UI::Shell::ExtractIconExW(
        PCWSTR(path.as_ptr()),
        0,
        Some(&mut large),
        Some(&mut small),
        1,
    );
    let result = (|| {
        demand(
            got>0 && got!=u32::MAX && !large.is_invalid() && !small.is_invalid(),
            &format!("File Explorer icon extraction failed (count={got}, large={large:?}, small={small:?})")
        )?;
        check(
            large,
            GetSystemMetrics(SM_CXICON),
            GetSystemMetrics(SM_CYICON),
        )?;
        check(
            small,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
        )
    })();
    for icon in [large, small] {
        if !icon.is_invalid() {
            let _ = DestroyIcon(icon);
        }
    }
    result?;
    // Additionally request every resource size from User32. The shell's legacy
    // tray icon was an AND/XOR bitmap; compare the old and new RGB compositing.
    for n in sizes {
        let icon = tray::resource_icon(HINSTANCE(module.0), n as i32, n as i32)?;
        let result = check(icon, n as i32, n as i32)
            .and_then(|_| verify_legacy_icon(HINSTANCE(module.0), icon, n as i32));
        let _ = DestroyIcon(icon);
        result?;
    }
    println!("App icon: PE 7 resolutions, WM_GETICON, class large/small, taskbar style, Explorer extraction and exact legacy tray pixel comparison all passed.");
    Ok(())
}
// Exact old make_icon() as recorded in afdd59a:src/ui/tray.rs. Test the original
// monochrome HICON drawn at target size against the embedded Win32 color frame.
unsafe fn verify_legacy_icon(ins: HINSTANCE, new_icon: HICON, n: i32) -> Result<(), String> {
    let mut and = [255u8; 128];
    let mut xor = [0u8; 128];
    for y in 0..32 {
        for x in 0..32 {
            let dx = (x as f32 - 15.5) / 15.;
            let dy = (y as f32 - 15.5) / 7.6;
            let edge = (1. - dx * dx).max(0.);
            if dy.abs() > edge {
                continue;
            }
            let ix = y * 4 + x / 8;
            let mask = 128 >> (x % 8);
            and[ix] &= !mask;
            if dy.abs() > edge - 0.23
                || (dx * dx * 4. + dy * dy < 0.7 && (x < 14 || x > 17 || dy.abs() > 0.58))
            {
                xor[ix] |= mask;
            }
        }
    }
    let old_icon = CreateIcon(Some(ins), 32, 32, 1, 1, and.as_ptr(), xor.as_ptr())
        .map_err(|e| e.to_string())?;
    let dc = CreateCompatibleDC(None);
    let mut bits = std::ptr::null_mut();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: 40,
            biWidth: n,
            biHeight: -n,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let bm = match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
        Ok(bm) => bm,
        Err(e) => {
            let _ = DeleteDC(dc);
            let _ = DestroyIcon(old_icon);
            return Err(e.to_string());
        }
    };
    let previous = SelectObject(dc, HGDIOBJ(bm.0));
    let buffer = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (n * n) as usize);
    let result = (|| -> Result<(), String> {
        for bg in [0x181818, 0xfbfbfb, 0x366291] {
            buffer.fill(bg);
            DrawIconEx(dc, 0, 0, old_icon, n, n, 0, None, DI_NORMAL).map_err(|e| e.to_string())?;
            let _ = GdiFlush();
            let old = buffer.iter().map(|p| p & 0xffffff).collect::<Vec<_>>();
            buffer.fill(bg);
            DrawIconEx(dc, 0, 0, new_icon, n, n, 0, None, DI_NORMAL).map_err(|e| e.to_string())?;
            let _ = GdiFlush();
            let mismatch = old
                .iter()
                .zip(buffer.iter())
                .filter(|(a, b)| **a != (**b & 0xffffff))
                .count();
            demand(
                mismatch == 0,
                &format!("legacy icon {n}px background {bg:06x}: {mismatch} differing pixels"),
            )?;
        }
        Ok(())
    })();
    SelectObject(dc, previous);
    let _ = DeleteObject(HGDIOBJ(bm.0));
    let _ = DeleteDC(dc);
    let _ = DestroyIcon(old_icon);
    result
}
// Verify byte order, orientation and aspect-fit against actual GDI pixels, never the desktop.
unsafe fn test_dib(u: &mut Ui) -> Result<(), String> {
    let rgba = vec![
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
    ];
    u.set_preview_rgba(2, 2, rgba);
    let ok = {
        let p = u.state.preview.borrow();
        let preview::Preview::Frame {
            width,
            height,
            bgra,
        } = &*p
        else {
            return Err("valid preview rejected".into());
        };
        let dc0 = GetDC(None);
        let dc = CreateCompatibleDC(Some(dc0));
        let bm = CreateCompatibleBitmap(dc0, 4, 2);
        let old = SelectObject(dc, HGDIOBJ(bm.0));
        fill(dc, rect(0, 0, 4, 2), 0x000000);
        let ok = preview::blit(dc, rect(0, 0, 4, 2), *width, *height, bgra)
            && GetPixel(dc, 1, 0) == win::rgb(0xff0000)
            && GetPixel(dc, 2, 0) == win::rgb(0x00ff00)
            && GetPixel(dc, 1, 1) == win::rgb(0x0000ff)
            && GetPixel(dc, 2, 1) == win::rgb(0xffffff)
            && GetPixel(dc, 0, 0) == win::rgb(0x000000)
            && GetPixel(dc, 3, 1) == win::rgb(0x000000);
        SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bm.0));
        let _ = DeleteDC(dc);
        ReleaseDC(None, dc0);
        ok
    };
    demand(
        ok,
        "RGBA->RGB DIB channels, orientation or aspect-fit corrupted",
    )?;
    u.set_preview_rgba(512, 288, vec![0; 4]);
    demand(
        matches!(&*u.state.preview.borrow(), preview::Preview::Unavailable),
        "bad buffer should be unavailable",
    )?;
    u.set_preview_rgba(0, 0, vec![]);
    demand(
        matches!(&*u.state.preview.borrow(), preview::Preview::Unavailable),
        "failed render should be unavailable",
    )?;
    Ok(())
}
unsafe fn verify_localization(u: &mut Ui, c: &Config, m: &[MonitorInfo], output: Option<&std::path::Path>) -> Result<(), String> {
    // Deliberately use the Russian copy for an authored label as a user name.
    let profiles = ["Радужка".to_owned()];
    let window = u.hwnd;
    demand(c.language == Language::English && get_text(u.nav[0]) == "[01] LOOKS", "English default navigation")?;
    u.go(SYSTEM);
    let picker = u.get(LANGUAGE).ok_or("missing locale selector")?;
    demand(send(picker, CB_GETCURSEL, 0, 0) == 0, "English default selector")?;
    if let Some(dir) = output { capture_as(u, dir, "locale-en-system.bmp")?; }

    // Unsaved (even invalid) input must not be applied or discarded by switching the language.
    put(u.get(FPS).unwrap(), "");
    u.take_commands();
    demand(u.state.dirty.get() && u.fps_input.is_empty(), "pending input failed")?;
    send(picker, CB_SETCURSEL, 1, 0);
    send(u.body, WM_COMMAND, LANGUAGE as usize | ((CBN_SELCHANGE as usize) << 16), picker.0 as isize);
    demand(matches!(u.take_commands().as_slice(), [UiCommand::SetLanguage(Language::Russian)]), "Russian selection command")?;
    let mut ru = c.clone();
    ru.language = Language::Russian;
    u.sync(&ru, m, false, &profiles);
    demand(u.hwnd == window && get_text(u.nav[0]) == "[01] ОБРАЗЫ", "live Russian without replacing window")?;
    demand(get_text(u.apply) == "ПРИМЕНИТЬ" && u.state.dirty.get() && u.fps_input.is_empty(), "language switch lost draft")?;
    demand(send(u.get(LANGUAGE).unwrap(), CB_GETCURSEL, 0, 0) == 1, "Russian selector")?;
    if let Some(dir) = output { capture_as(u, dir, "locale-ru-system.bmp")?; }
    u.revert_draft();
    u.take_commands();
    u.go(STUDIO);
    demand(get_text(u.get(RESET_LOOK).unwrap()) == "[ СБРОСИТЬ ОБРАЗ ]", "Russian editor label")?;
    demand(MaterialMode::Braille.name() == "Брайль 2×4", "Russian material label")?;
    if let Some(dir) = output { capture_as(u, dir, "locale-ru-editor.bmp")?; }

    u.go(SYSTEM);
    let picker = u.get(LANGUAGE).unwrap();
    send(picker, CB_SETCURSEL, 0, 0);
    send(u.body, WM_COMMAND, LANGUAGE as usize | ((CBN_SELCHANGE as usize) << 16), picker.0 as isize);
    demand(matches!(u.take_commands().as_slice(), [UiCommand::SetLanguage(Language::English)]), "English selection command")?;
    u.sync(c, m, false, &profiles);
    demand(u.hwnd == window && get_text(u.nav[0]) == "[01] LOOKS" && MaterialMode::Braille.name() == "Braille 2×4", "live switch back to English")?;
    u.go(STUDIO);
    demand(get_text(u.get(RESET_LOOK).unwrap()) == "[ RESET LOOK ]", "English editor label")?;
    if let Some(dir) = output { capture_as(u, dir, "locale-en-editor.bmp")?; }
    u.go(PROFILES);
    let profile_combo = u.get(LOAD).ok_or("missing profile picker")?;
    let literal_name = wide(&profiles[0]);
    demand(send(profile_combo, CB_FINDSTRINGEXACT, usize::MAX, literal_name.as_ptr() as isize) == 0,
           "English UI translated a user profile name")?;
    u.go(CATALOG);
    u.sync(c, m, false, &[]);
    u.take_commands();
    println!("Localization: EN default, RU live switch, pending drafts retained, EN restored; same HWND.");
    Ok(())
}

pub fn hidden_probe(
    output: Option<std::path::PathBuf>,
    rgba_path: Option<std::path::PathBuf>,
) -> Result<(), String> {
    unsafe {
        let isolated = if output.is_some() {
            Some(Isolated::new()?)
        } else {
            None
        };
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        let c = Config::default();
        let m = (0..2)
            .map(|i| MonitorInfo {
                id: format!("DISPLAY{}", i + 1),
                left: i * 1920,
                top: 0,
                width: 1920,
                height: 1080,
                refresh_hz: if i == 0 { 144 } else { 60 },
                dpi: 96,
                primary: i == 0,
            })
            .collect::<Vec<_>>();
        let mut u = Ui::new_inner(&c, &m, false)?;
        verify_app_icon(&u)?;
        demand(
            !IsWindowVisible(u.hwnd).as_bool(),
            "probe window unexpectedly visible",
        )?;
        demand(
            !u.preview_visible() && u.take_preview_request().is_none(),
            "hidden preview started rendering",
        )?;
        demand(u.state.page.get() == CATALOG, "catalog must be first")?;
        if isolated.is_some() { let _ = ShowWindow(u.hwnd, SW_SHOWNOACTIVATE); }
        verify_localization(&mut u, &c, &m, output.as_deref())?;
        if isolated.is_some() { let _ = ShowWindow(u.hwnd, SW_HIDE); }
        // Original-only spontaneous aggression has a real native checkbox and
        // is propagated through the normal Apply command without changing clicks.
        u.go(STUDIO);
        send(u.get(SECTION + 2).unwrap(), BM_CLICK, 0, 0);
        u.take_commands();
        let anger = u.get(FEATURE + 11).ok_or("missing spontaneous anger control")?;
        demand(send(anger, BM_GETCHECK, 0, 0) == 1, "anger factory default")?;
        send(anger, BM_CLICK, 0, 0);
        demand(u.take_commands().is_empty() && !u.draft.spontaneous_anger, "anger draft toggle")?;
        send(u.apply, BM_CLICK, 0, 0);
        let mut no_anger = c.clone();
        no_anger.spontaneous_anger = false;
        demand(matches!(u.take_commands().as_slice(), [UiCommand::Apply(v)] if v==&no_anger), "anger toggle Apply contract")?;
        u.sync(&no_anger, &m, false, &[]);
        let mut other = c.clone();
        crate::config::design(&mut other, Design::ALL[1]);
        u.sync(&other, &m, false, &[]);
        demand(u.get(FEATURE + 11).is_none(), "anger checkbox leaked to another design")?;
        u.sync(&c, &m, false, &[]);
        demand(u.get(FEATURE + 11).is_some(), "anger checkbox not restored on Original")?;
        test_dib(&mut u)?;
        u.go(STUDIO);
        send(u.get(SECTION).unwrap(), BM_CLICK, 0, 0);
        u.take_commands();
        if isolated.is_some() {
            let _ = ShowWindow(u.hwnd, SW_SHOWNOACTIVATE);
            demand(
                u.preview_visible()
                    && u.take_preview_request() == Some((c.clone(), PreviewPose::Center)),
                "first visible preview request missing/wrong",
            )?;
            demand(u.take_preview_request().is_none(), "idle preview repeats")?;
            let sh = u.get(MOTION).unwrap();
            send(sh, TBM_SETPOS, 1, 1000);
            send(u.body, WM_HSCROLL, 0, sh.0 as isize);
            u.take_commands();
            demand(
                u.take_preview_request().map(|(cfg, _)| cfg.size) == Some(1.6),
                "changed slider not sent to preview",
            )?;
            demand(
                u.take_preview_request().is_none(),
                "preview repeats after edit",
            )?;
            put(u.get(HEX).unwrap(), "#336699");
            u.take_commands();
            demand(
                u.take_preview_request()
                    .is_some_and(|(cfg, _)| hex(cfg.color) == "#336699"),
                "draft color not sent to preview",
            )?;
            u.go(CATALOG);
            demand(
                !u.preview_visible() && u.take_preview_request().is_none(),
                "preview rendered on other page",
            )?;
            // Restore original test configuration for screenshot and old control tests.
            u.draft = c.clone();
            u.hex_input = hex(c.color);
            u.state.dirty.set(false);
            u.go(STUDIO);
            demand(
                u.take_preview_request() == Some((c.clone(), PreviewPose::Center)),
                "return to optics didn't refresh",
            )?;
            let _ = ShowWindow(u.hwnd, SW_HIDE);
            demand(u.take_preview_request().is_none(), "hidden preview started")?;
            let _ = ShowWindow(u.hwnd, SW_SHOWNOACTIVATE);
            demand(
                u.take_preview_request() == Some((c.clone(), PreviewPose::Center)),
                "reopened optics didn't refresh",
            )?;
            u.go(CATALOG);
        }
        if let Some(path) = rgba_path {
            // Optional explicit raw input from real offscreen renderer: u32 LE width, height, RGBA8.
            let raw = std::fs::read(path).map_err(|e| e.to_string())?;
            demand(raw.len() >= 8, "missing RGBA header")?;
            let w = u32::from_le_bytes(raw[..4].try_into().unwrap());
            let h = u32::from_le_bytes(raw[4..8].try_into().unwrap());
            u.set_preview_rgba(w, h, raw[8..].to_vec());
            demand(
                matches!(&*u.state.preview.borrow(), preview::Preview::Frame { .. }),
                "invalid actual D3D frame input",
            )?;
        }
        if !matches!(&*u.state.preview.borrow(), preview::Preview::Frame { .. }) {
            let d = Design::ALL[0];
            let mut gpu = crate::renderer::Gpu::new()?;
            let frame = crate::animation::card_frame(d);
            u.set_preview_rgba(384, 192, gpu.thumbnail(d, &frame)?);
        }
        u.sync(&c, &m, false, &["Мой профиль".into()]);
        u.set_eye_packs(&[EyePackInfo {
            id: "test-eye".into(),
            name: "Test eye".into(),
            material_abi: 1,
        }]);
        for page in 0..NAV.len() {
            if page > 0 {
                send(u.nav[page], BM_CLICK, 0, 0);
                u.take_commands();
            }
            demand(u.state.page.get() == page, "navigation failed")?;
            demand(!u.form.controls.is_empty(), "empty page")?;
            if page == CATALOG {
                let mut gpu = crate::renderer::Gpu::new()?;
                let mut seen = Vec::new();
                for (i, d) in Design::ALL.into_iter().enumerate() {
                    let mut cfg = c.clone();
                    crate::config::design(&mut cfg, d);
                    let frame = crate::animation::card_frame(d);
                    let pixels = gpu.thumbnail(d, &frame)?;
                    demand(
                        !seen.contains(&pixels) && pixels.chunks_exact(4).any(|p| p[0] > 50),
                        "empty or duplicate card",
                    )?;
                    seen.push(pixels.clone());
                    demand(u.next_card() == Some(i), "cache order")?;
                    u.cache_card(i, pixels);
                    let card = u.get(CARD + i as i32).ok_or("missing card")?;
                    send(card, BM_CLICK, 0, 0);
                    demand(
                        matches!(u.take_commands().as_slice(),[UiCommand::SelectDesign(x)] if *x==d),
                        "single click",
                    )?;
                    u.sync(&cfg, &m, false, &["Мой профиль".into()]);
                    demand(
                        u.state.selected.get() == Some(d) && u.get(CARD + i as i32) == Some(card),
                        "lost selected HWND",
                    )?;
                }
                u.sync(&c, &m, false, &["Мой профиль".into()]);
                demand(u.next_card().is_none(), "idle catalog re-rendered")?;
            }
            if let Some(dir) = output.as_ref() {
                if page == STUDIO {
                    let mut gpu = crate::renderer::Gpu::new()?;
                    render_study(&mut u, &mut gpu, None, 2, false)?;
                }
                capture(&u, dir, page)?
            }
        }
        studio_probe(&mut u, &c, &m, isolated.is_some())?;
        appearance_reset_probe(&mut u, &c, &m)?;
        u.go(STUDIO);
        send(u.get(SECTION + 2).unwrap(), BM_CLICK, 0, 0);
        u.take_commands();
        send(u.get(COLLAPSE + 3).unwrap(), BM_CLICK, 0, 0);
        u.take_commands();
        send(u.get(FEATURE + 8).unwrap(), BM_CLICK, 0, 0);
        for i in 12..17 {
            let slider = u.get(MOTION + i).unwrap();
            send(slider, TBM_SETPOS, 1, 700);
            send(u.body, WM_HSCROLL, 0, slider.0 as isize);
        }
        u.take_commands();
        demand(
            !u.draft.react_clicks
                && (u.draft.click_recovery - 2.19).abs() < 0.001
                && (u.draft.click_shake - 0.7).abs() < 0.001,
            "click controls",
        )?;
        // Verify sticky/pinned preview stays FIXED when body scrolls down!
        let mut preview_before = RECT::default();
        GetWindowRect(u.get(PREVIEW).unwrap(), &mut preview_before).map_err(|e| e.to_string())?;
        send(u.body, WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
        u.take_commands();
        let mut preview_after = RECT::default();
        GetWindowRect(u.get(PREVIEW).unwrap(), &mut preview_after).map_err(|e| e.to_string())?;
        demand(
            u.form.scroll > 0 && preview_before.top == preview_after.top && preview_before.bottom == preview_after.bottom,
            "sticky preview scrolled away",
        )?;
        if isolated.is_some() {
            let _ = ShowWindow(u.hwnd, SW_HIDE);
        }
        u.go(STUDIO);
        let dpi = u.state.dpi.get();
        let _ = SetWindowPos(
            u.hwnd,
            None,
            0,
            0,
            pos(660, dpi),
            pos(480, dpi),
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
        u.take_commands();
        send(u.body, WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
        u.take_commands();
        demand(u.form.scroll > 0, "small settings cannot scroll")?;
        let mut window = RECT::default();
        GetWindowRect(u.hwnd, &mut window).map_err(|e| e.to_string())?;
        // Deliver the normal DPI rebuild path to the owner HWND without touching monitor settings.
        send(
            u.hwnd,
            WM_DPICHANGED,
            (dpi | (dpi << 16)) as usize,
            (&window as *const RECT) as isize,
        );
        u.take_commands();
        demand(
            u.state.page.get() == STUDIO && u.get(EYE_SELECTOR).is_some(),
            "lost editor widgets on DPI rebuild",
        )?;
        let mut client = RECT::default();
        GetClientRect(u.hwnd, &mut client).map_err(|e| e.to_string())?;
        for (i, n) in u.nav.iter().enumerate() {
            let mut r = RECT::default();
            GetWindowRect(*n, &mut r).map_err(|e| e.to_string())?;
            let mut pts = [
                POINT {
                    x: r.left,
                    y: r.top,
                },
                POINT {
                    x: r.right,
                    y: r.bottom,
                },
            ];
            MapWindowPoints(None, Some(u.hwnd), &mut pts);
            demand(
                pts[0].y >= 0 && pts[1].y <= client.bottom - pos(45, dpi),
                &format!("compact rail clipped: nav {i}"),
            )?;
        }
        for d in [96, 120, 144, 192] {
            let dp_h = dp(pos(440, d), d);
            let (top, gap, row) = nav_geometry(dp_h);
            demand(
                top + (NAV.len() as i32 - 1) * gap + row < dp_h - 50,
                "logical rail at scaled DPI",
            )?;
        }
        send(u.body, WM_VSCROLL, SB_TOP.0 as usize, 0);
        u.take_commands();
        demand(u.form.scroll == 0, "scroll origin not restored")?;
        u.go(STUDIO);
        send(u.get(SECTION).unwrap(), BM_CLICK, 0, 0);
        u.take_commands();
        put(u.get(HEX).unwrap(), "#GGGGGG");
        u.take_commands();
        send(u.apply, BM_CLICK, 0, 0);
        demand(u.take_commands().is_empty(), "invalid HEX accepted")?;
        put(u.get(HEX).unwrap(), "#336699");
        u.take_commands();
        let slider = u.get(MOTION).unwrap();
        send(slider, TBM_SETPOS, 1, 1000);
        send(u.body, WM_HSCROLL, 0, slider.0 as isize);
        u.take_commands();
        send(u.apply, BM_CLICK, 0, 0);
        let commands = u.take_commands();
        demand(
            matches!(commands.as_slice(),[UiCommand::Apply(v)] if (v.size-1.6).abs()<0.0001 && hex(v.color)=="#336699"&&!v.autostart),
            "wrong apply contract",
        )?;
        u.go(SYSTEM);
        put(u.get(FPS).unwrap(), "241");
        u.take_commands();
        send(u.apply, BM_CLICK, 0, 0);
        demand(u.take_commands().is_empty(), "invalid FPS accepted")?;
        put(u.get(FPS).unwrap(), "30");
        u.take_commands();
        let list = u.get(MON).unwrap();
        send(list, LB_SETSEL, 0, 1);
        u.cmd(MON, LBN_SELCHANGE as u16);
        send(u.apply, BM_CLICK, 0, 0);
        let cmds = u.take_commands();
        demand(
            matches!(cmds.as_slice(),[UiCommand::Apply(v)] if v.fps_limit==30&&v.monitors==["DISPLAY1"]&&!v.autostart),
            "monitor or FPS change missing",
        )?;
        u.go(PROFILES);
        let pack = u.get(PACK).unwrap();
        send(pack, CB_SETCURSEL, 1, 0);
        u.cmd(PACK, CBN_SELCHANGE as u16);
        demand(
            matches!(u.take_commands().as_slice(),[UiCommand::SelectEyePack(Some(id))] if id=="test-eye"),
            "eye pack selection missing",
        )?;
        send(pack, CB_SETCURSEL, 0, 0);
        u.cmd(PACK, CBN_SELCHANGE as u16);
        demand(
            matches!(
                u.take_commands().as_slice(),
                [UiCommand::SelectEyePack(None)]
            ),
            "builtin pack selection missing",
        )?;
        send(u.get(RELOAD_PACK).unwrap(), BM_CLICK, 0, 0);
        send(u.get(OPEN_PACK).unwrap(), BM_CLICK, 0, 0);
        demand(
            matches!(
                u.take_commands().as_slice(),
                [UiCommand::ReloadEyePacks, UiCommand::OpenEyeFolder]
            ),
            "pack folder/reload actions missing",
        )?;
        send(u.get(COLLAPSE + 4).unwrap(), BM_CLICK, 0, 0);
        u.take_commands();
        send(u.get(RESET).unwrap(), BM_CLICK, 0, 0);
        demand(u.take_commands().is_empty(), "reset missing confirmation")?;
        send(u.get(RESET).unwrap(), BM_CLICK, 0, 0);
        demand(
            matches!(u.take_commands().as_slice(), [UiCommand::Reset]),
            "reset confirmation failed",
        )?;
        put(u.get(NAME).unwrap(), "Probe");
        u.take_commands();
        send(u.get(SAVE).unwrap(), BM_CLICK, 0, 0);
        demand(
            matches!(u.take_commands().as_slice(),[UiCommand::Apply(_),UiCommand::SavePreset(s)] if s=="Probe"),
            "profile save event missing",
        )?;
        send(u.get(212).unwrap(), BM_CLICK, 0, 0);
        demand(
            matches!(u.take_commands().as_slice(),[UiCommand::LoadPreset(s)] if s=="Мой профиль"),
            "load event missing",
        )?;
        send(u.hwnd, u.state.showmsg, 0, 0);
        demand(
            matches!(u.take_commands().as_slice(), [UiCommand::ShowSettings]),
            "relaunch event missing",
        )?;
        send(u.hwnd, TRAY_MSG, 0, WM_LBUTTONUP as isize);
        demand(
            matches!(u.take_commands().as_slice(), [UiCommand::ShowSettings]),
            "tray event missing",
        )?;
        send(u.hwnd, WM_CLOSE, 0, 0);
        demand(
            IsWindow(Some(u.hwnd)).as_bool() && !IsWindowVisible(u.hwnd).as_bool(),
            "close did not keep hidden HWND alive",
        )?;
        if let Some(dir) = output.as_ref() {
            // The input desktop is NEVER switched. Representative settings are held in memory only.
            let _ = ShowWindow(u.hwnd, SW_SHOWNOACTIVATE);
            u.take_commands();
            study_gallery(&mut u, &m, dir)?;
        }
        Ok(())
    }
}

fn render_study(
    u: &mut Ui,
    g: &mut crate::renderer::Gpu,
    local: Option<&[u8]>,
    abi: u32,
    check_pattern: bool,
) -> Result<(), String> {
    u.request_preview();
    let (cfg, pose) = u
        .take_preview_request()
        .ok_or("visible studio has no pending preview")?;
    let (w, h) = (512u32, 288u32);
    let (frame, look) = crate::animation::settings_frame_for(&cfg, pose, w, h, abi);
    g.select(Design::selected(&cfg), local)?;
    let pixels = g.offscreen_rgba_with_look(&frame, &look)?;
    demand(
        pixels.len() == (w * h * 4) as usize
            && pixels
                .chunks_exact(4)
                .any(|p| p[..3].iter().any(|b| *b > 64)),
        "empty native preview framebuffer",
    )?;
    if check_pattern {
        let mut native = look;
        native.material0[0] = 0.;
        native.material0[1] = 0.;
        let original = g.offscreen_rgba_with_look(&frame, &native)?;
        demand(
            original
                .chunks_exact(4)
                .zip(pixels.chunks_exact(4))
                .filter(|(a, b)| a[..3] != b[..3])
                .count()
                > 100,
            "pattern preview unchanged against Native",
        )?;
    }
    u.set_preview_rgba(w, h, pixels);
    Ok(())
}
unsafe fn study_gallery(
    u: &mut Ui,
    m: &[MonitorInfo],
    dir: &std::path::Path,
) -> Result<(), String> {
    let mut g = crate::renderer::Gpu::new()?;
    let mut c = Config::default();
    crate::config::design(&mut c, Design::ALL[8]);
    c.material.mode = MaterialMode::Braille;
    c.material.accent = MaterialMode::Native;
    c.material.scale = 10.;
    c.material.tint = [1., 0.67, 0.42];
    c.material.tint_mix = 0.16;
    let d = u.state.dpi.get();
    SetWindowPos(
        u.hwnd,
        None,
        0,
        0,
        pos(930, d),
        pos(850, d),
        SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
    )
    .map_err(|e| e.to_string())?;
    u.go(STUDIO);
    u.status("");
    u.set_eye_packs(&[EyePackInfo {
        id: "vesper".into(),
        name: "Vesper / Orrery · v1".into(),
        material_abi: 1,
    }]);
    u.sync(&c, m, false, &["Мой вариант".into()]);
    let tabs = |u: &mut Ui, section: i32, pose: i32| -> Result<(), String> {
        for id in [SECTION + section, POSE + pose] {
            let hwnd = u.get(id).ok_or("studio snapshot control")?;
            send(hwnd, BM_CLICK, 0, 0);
            u.take_commands();
        }
        Ok(())
    };
    // Sub-tab 0: Optics
    tabs(u, 0, 0)?;
    render_study(u, &mut g, None, 2, false)?;
    capture_as(u, dir, "studio-optics.bmp")?;
    // Sub-tab 1: Texture (Braille + scrolled sticky preview check!)
    tabs(u, 1, 0)?;
    render_study(u, &mut g, None, 2, true)?;
    capture_as(u, dir, "studio-braille.bmp")?;
    send(u.body, WM_VSCROLL, SB_BOTTOM.0 as usize, 0);
    u.take_commands();
    capture_as(u, dir, "studio-scrolled-sticky.bmp")?;
    send(u.body, WM_VSCROLL, SB_TOP.0 as usize, 0);
    u.take_commands();
    // Sub-tab 2: Motion + deterministically open both collapsibles
    c.material.mode = MaterialMode::Native;
    u.sync(&c, m, false, &["Мой вариант".into()]);
    u.studio.persp_open = true;
    u.studio.clicks_open = true;
    tabs(u, 2, 1)?;
    u.rebuild()?;
    render_study(u, &mut g, None, 2, false)?;
    capture_as(u, dir, "studio-dynamics.bmp")?;
    // Sub-tab 3: Transfer & Reset
    tabs(u, 3, 2)?;
    render_study(u, &mut g, None, 2, false)?;
    capture_as(u, dir, "studio-variants.bmp")?;
    // v1 LOCKED pack banner check
    c.eye_pack = Some("vesper".into());
    u.sync(&c, m, false, &["Мой вариант".into()]);
    tabs(u, 1, 0)?;
    let src = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/ui/depth-vesper-v1.hlsl"),
    )
    .map_err(|e| e.to_string())?;
    demand(u.get(MATERIAL).is_none(), "legacy Vesper exposes b1")?;
    render_study(u, &mut g, Some(&src), 1, false)?;
    capture_as(u, dir, "studio-legacy.bmp")?;
    // 144 DPI (150%) scaled render check
    u.state.dpi.set(144);
    let old_f = u.state.fonts.replace(Fonts::new(144));
    let _ = SetWindowPos(u.hwnd, None, 0, 0, pos(920, 144), pos(680, 144), SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER);
    u.rebuild()?;
    u.take_commands();
    drop(old_f);
    capture_as(u, dir, "studio-dpi150.bmp")
}
unsafe fn appearance_reset_probe(u: &mut Ui, c: &Config, m: &[MonitorInfo]) -> Result<(), String> {
    let click = |u: &mut Ui, id| {
        let h = u.get(id).unwrap();
        send(h, BM_CLICK, 0, 0);
        u.take_commands()
    };
    let mut edited = c.clone();
    crate::config::design(&mut edited, Design::ALL[3]);
    edited.material.mode = MaterialMode::Ascii;
    edited.color = [0.1, 0.2, 0.3];
    edited.idle_rate = 2.2;
    edited.glitch = 0.9;
    edited.fps_limit = 47;
    edited.size = 1.23;
    edited.position = [0.38, 0.57];
    edited.monitors = vec!["DISPLAY1".into()];
    edited.autostart = false;
    u.sync(&edited, m, false, &["Мой профиль".into()]);
    u.go(CATALOG);
    demand(
        get_text(u.get(RESET_LOOK).ok_or("missing catalog reset")?) == tr(TextId::ButtonResetLook),
        "catalog reset label",
    )?;
    demand(
        click(u, RESET_LOOK).is_empty(),
        "catalog reset lacks confirmation",
    )?;
    // Even selecting the already active card cancels confirmation immediately.
    demand(
        matches!(click(u,CARD+3).as_slice(),[UiCommand::SelectDesign(d)] if *d==Design::ALL[3]),
        "catalog selection lost",
    )?;
    demand(
        get_text(u.get(RESET_LOOK).unwrap()) == tr(TextId::ButtonResetLook),
        "catalog selection left stale confirmation",
    )?;
    demand(click(u, RESET_LOOK).is_empty(), "catalog rearm failed")?;
    // Navigation also cancels it, without forwarding a reset to the runtime.
    u.go(STUDIO);
    send(u.get(POSE).unwrap(), BM_CLICK, 0, 0);
    send(u.get(SECTION).unwrap(), BM_CLICK, 0, 0);
    u.take_commands();
    demand(
        get_text(u.get(RESET_LOOK).ok_or("missing optics reset")?) == tr(TextId::ButtonResetLook),
        "optics reset label",
    )?;
    demand(
        click(u, RESET_LOOK).is_empty(),
        "stale confirmation carried to optics",
    )?;
    put(u.get(HEX).unwrap(), "#ZZ0000");
    u.take_commands();
    demand(
        click(u, RESET_LOOK).is_empty(),
        "editing a field left confirmation armed",
    )?;
    u.go(SYSTEM);
    put(u.get(FPS).unwrap(), "999");
    click(u, FEATURE + 7);
    demand(u.draft.autostart, "failed to set pending global checkbox")?;
    u.go(STUDIO);
    send(u.get(SECTION).unwrap(), BM_CLICK, 0, 0);
    u.take_commands();
    demand(
        click(u, RESET_LOOK).is_empty(),
        "appearance reset first click",
    )?;
    demand(
        matches!(
            click(u, RESET_LOOK).as_slice(),
            [UiCommand::ResetCurrentLook]
        ),
        "reset applied unrelated draft or failed on invalid fields",
    )?;
    let mut restored = edited.clone();
    crate::config::reset_look(&mut restored);
    u.sync(&restored, m, false, &["Мой профиль".into()]);
    demand(
        u.saved == restored
            && u.draft.material == restored.material
            && u.draft.color == restored.color,
        "factory controls did not refresh",
    )?;
    if u.preview_visible() {
        demand(
            u.take_preview_request().is_some_and(|(cfg, p)| {
                cfg.design_key() == restored.design_key()
                    && cfg.material == restored.material
                    && cfg.color == restored.color
                    && p == PreviewPose::Center
            }),
            "restored appearance wasn't requested for live shader preview",
        )?;
    }
    demand(
        u.hex_input == hex(restored.color) && u.studio.tint == hex(restored.material.tint),
        "stale invalid HEX blocked reset",
    )?;
    demand(
        !u.saved.autostart && u.draft.autostart && u.fps_input == "999" && u.state.dirty.get(),
        "unapplied global text or checkbox discarded/committed",
    )?;
    demand(
        u.saved.fps_limit == 47
            && u.saved.position == edited.position
            && u.saved.size == edited.size
            && u.saved.monitors == edited.monitors,
        "reset changed saved global values",
    )?;
    // Saved look is already at factory defaults; an additional dirty local
    // visual draft still has to reset and rebuild (even with unchanged backend).
    let h = u.get(MOTION + 3).unwrap();
    send(h, TBM_SETPOS, 1, 950);
    send(u.body, WM_HSCROLL, 0, h.0 as _);
    u.take_commands();
    demand(
        u.draft.pupil_size != restored.pupil_size,
        "test did not modify pupil draft",
    )?;
    u.go(CATALOG);
    demand(
        click(u, RESET_LOOK).is_empty()
            && matches!(
                click(u, RESET_LOOK).as_slice(),
                [UiCommand::ResetCurrentLook]
            ),
        "catalog reset not connected",
    )?;
    u.sync(&restored, m, false, &["Мой профиль".into()]);
    demand(
        u.draft.pupil_size == restored.pupil_size && u.fps_input == "999",
        "unchanged backend failed to clear draft only",
    )?;
    // Local shader identity and its author-defined fallback stay intact.
    let mut local = restored.clone();
    local.eye_pack = Some("test-eye".into());
    local.color = [0.7, 0.1, 0.2];
    local.material.mode = MaterialMode::Braille;
    u.sync(&local, m, false, &["Мой профиль".into()]);
    u.go(STUDIO);
    demand(
        click(u, RESET_LOOK).is_empty()
            && matches!(
                click(u, RESET_LOOK).as_slice(),
                [UiCommand::ResetCurrentLook]
            ),
        "local pack reset not connected",
    )?;
    crate::config::reset_look(&mut local);
    u.sync(&local, m, false, &["Мой профиль".into()]);
    demand(
        u.saved.eye_pack.as_deref() == Some("test-eye")
            && u.saved.material.mode == MaterialMode::Native,
        "local shader identity lost on reset",
    )?;
    u.sync(c, m, false, &["Мой профиль".into()]);
    Ok(())
}
unsafe fn studio_probe(
    u: &mut Ui,
    c: &Config,
    m: &[MonitorInfo],
    visible: bool,
) -> Result<(), String> {
    let baseline = i32::from(c.material.regions as u8);
    let select = |u: &mut Ui, id, i| {
        let h = u.get(id).unwrap();
        send(h, CB_SETCURSEL, i, 0);
        send(
            u.body,
            WM_COMMAND,
            id as usize | ((CBN_SELCHANGE as usize) << 16),
            h.0 as _,
        );
        u.take_commands()
    };
    let press = |u: &mut Ui, id| {
        let h = if id == APPLY {
            u.apply
        } else {
            u.get(id).unwrap()
        };
        send(h, BM_CLICK, 0, 0);
        u.take_commands()
    };
    u.go(CATALOG);
    press(u, OPEN_STUDIO);
    demand(
        u.state.page.get() == STUDIO && u.get(PREVIEW).is_some(),
        "catalog to selected editor",
    )?;
    press(u, SECTION + 1);
    demand(u.get(MATERIAL).is_some(), "texture tab material")?;
    let selected = select(u, EYE_SELECTOR, 6);
    demand(
        matches!(selected.as_slice(),[UiCommand::SelectDesign(d)] if *d==Design::ALL[6]),
        "direct editor switching",
    )?;
    u.restore_selection();
    demand(
        send(u.get(EYE_SELECTOR).unwrap(), CB_GETCURSEL, 0, 0) == 0,
        "failed selection not restored in editor",
    )?;
    for (i, p) in [
        PreviewPose::Center,
        PreviewPose::Side,
        PreviewPose::Idle,
        PreviewPose::Stress,
    ]
    .into_iter()
    .enumerate()
    {
        press(u, POSE + i as i32);
        if visible {
            demand(
                u.take_preview_request()
                    .is_some_and(|(cfg, pose)| pose == p && cfg.design_key() == c.design_key()),
                "wrong studio preview pose or identity",
            )?;
            demand(
                u.take_preview_request().is_none(),
                "pose rendered continuously",
            )?;
        }
    }
    for (i, mode) in MaterialMode::ALL.into_iter().enumerate() {
        select(u, MATERIAL, i);
        demand(u.draft.material.mode == mode, "mode drop-down mismatch")?;
        demand(
            u.get(ACCENT).is_some()
                && u.get(MOTION + 17).is_some() == (mode != MaterialMode::Native),
            "irrelevant native detail controls",
        )?;
    }
    select(u, MATERIAL, 0);
    select(u, ACCENT, 2);
    demand(
        u.get(MOTION + 17).is_some(),
        "authored surface plus independent accent inaccessible",
    )?;
    select(u, ACCENT, 0);
    demand(
        u.get(MOTION + 17).is_none(),
        "unused pattern controls not collapsed",
    )?;
    select(u, MATERIAL, 2);
    select(u, ACCENT, 4);
    let row = u.get(MOTION + 17).unwrap();
    send(row, TBM_SETPOS, 1, 1000);
    send(u.body, WM_HSCROLL, 0, row.0 as _);
    u.take_commands();
    press(u, REGION + 3);
    put(u.get(TINT_HEX).unwrap(), "#ZZ0000");
    u.take_commands();
    demand(press(u, APPLY).is_empty(), "invalid tint applied")?;
    demand(
        select(u, EYE_SELECTOR, 3).is_empty()
            && send(u.get(EYE_SELECTOR).unwrap(), CB_GETCURSEL, 0, 0) == 0,
        "invalid active draft silently discarded by selection",
    )?;
    put(u.get(TINT_HEX).unwrap(), "#4080FF");
    u.take_commands();
    if visible {
        demand(
            u.take_preview_request().is_some_and(|(cfg, p)| {
                p == PreviewPose::Stress && hex(cfg.material.tint) == "#4080FF"
            }),
            "draft tint not in probe",
        )?;
    }
    press(u, SECTION + 2);
    press(u, COLLAPSE + 2);
    demand(
        u.get(MOTION + 25).is_some() && u.get(MOTION + 27).is_some(),
        "depth controls absent",
    )?;
    press(u, FEATURE + 10);
    demand(
        !u.draft.idle_life && u.get(MOTION + 28).is_none(),
        "idle controls not conditional",
    )?;
    press(u, FEATURE + 10);
    if !u.draft.sleep_enabled {
        press(u, FEATURE + 1);
    }
    let sleep = u.get(MOTION + 30).unwrap();
    send(sleep, TBM_SETPOS, 1, 500);
    send(u.body, WM_HSCROLL, 0, sleep.0 as _);
    u.take_commands();
    demand(
        u.draft.sleep_delay_s == 190. && u.draft.tracking_speed == 1.0,
        "sleep curve/default tracking",
    )?;
    press(u, SECTION + 3);
    let key = u.copy_targets()[1].0.clone();
    select(u, TARGET, 1);
    let copy = press(u, COPY);
    demand(
        matches!(copy.as_slice(),[UiCommand::Apply(a),UiCommand::CopyMaterialTo(dest)] if a.design_key()==c.design_key() && dest==&key && a.material.regions as i32==baseline|8 && a.material.scale==64. && a.material.accent==MaterialMode::Stripes && hex(a.material.tint)=="#4080FF"),
        "copy wrong target/pending material",
    )?;
    demand(
        press(u, RESET_M).is_empty()
            && matches!(press(u, RESET_M).as_slice(), [UiCommand::ResetMaterial]),
        "surface reset confirmation",
    )?;
    demand(
        press(u, RESET_LOOK).is_empty()
            && matches!(
                press(u, RESET_LOOK).as_slice(),
                [UiCommand::ResetCurrentLook]
            ),
        "look reset confirmation",
    )?;
    let mut legacy = c.clone();
    legacy.eye_pack = Some("test-eye".into());
    u.set_active_material_abi(Some("test-eye"), 1);
    u.sync(&legacy, m, false, &["Мой профиль".into()]);
    press(u, SECTION + 1);
    demand(
        u.get(MATERIAL).is_none() && u.get(TINT_HEX).is_none(),
        "legacy pack exposes inoperative material",
    )?;
    press(u, SECTION + 2);
    demand(
        u.get(MOTION + 25).is_none(),
        "legacy pack exposes inoperative depth",
    )?;
    let mut v2 = u.packs.clone();
    v2[0].material_abi = 2;
    u.set_eye_packs(&v2);
    press(u, SECTION + 1);
    demand(
        u.get(MATERIAL).is_none(),
        "rejected new shader advertised unsupported b1",
    )?;
    u.set_active_material_abi(Some("TEST-EYE"), 2);
    demand(
        u.get(MATERIAL).is_some(),
        "accepted local b1 material not detected",
    )?;
    u.sync(c, m, false, &["Мой профиль".into()]);
    u.invalidate_card(2);
    demand(u.next_card() == Some(2), "targeted card invalidation")?;
    Ok(())
}
#[cfg(test)]
impl Ui {
    pub(crate) fn isolated(c: &Config, m: &[MonitorInfo]) -> Self {
        let u = Self::new_inner(c, m, false).unwrap();
        unsafe {
            let _ = ShowWindow(u.hwnd, SW_SHOWNOACTIVATE);
        }
        u
    }
    pub(crate) fn press_card(&mut self, i: usize) -> HWND {
        let card = self.get(CARD + i as i32).unwrap();
        unsafe {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(Some(card));
            send(card, BM_CLICK, 0, 0);
        }
        card
    }
}
