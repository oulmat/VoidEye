//! Presentation-only pixel buffer for an off-screen frame from the actual renderer.
//! No shaders, timers, or GPU ownership in the settings window.
use super::*;

pub(super) enum Preview {
    Waiting,
    Unavailable,
    Frame {
        width: i32,
        height: i32,
        bgra: Vec<u8>,
    },
}
impl Preview {
    // Limit malformed inputs to a modest 64 MiB upper bound; normal capture is < 1 MiB.
    pub fn from_rgba(width: u32, height: u32, mut bytes: Vec<u8>) -> Self {
        if width == 0
            || height == 0
            || width > 4096
            || height > 4096
            || (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
                != Some(bytes.len())
        {
            return Self::Unavailable;
        }
        // RGBQUAD / BI_RGB 32-bit DIB uses BGRA, not RGBA. Alpha isn't composited by SRCCOPY.
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        Self::Frame {
            width: width as i32,
            height: height as i32,
            bgra: bytes,
        }
    }
    pub unsafe fn paint(&self, dc: HDC, r: RECT, fonts: &Fonts, dpi: u32, title_text: &str) {
        let p = |v| pos(v, dpi);
        let width = (r.right - r.left).max(0);
        let height = (r.bottom - r.top).max(0);
        if width < 8 || height < 8 {
            return;
        }
        // Crisp 1px obsidian terminal frame
        fill(dc, r, LINE);
        let inner = rect(r.left + 1, r.top + 1, (width - 2).max(1), (height - 2).max(1));
        fill(dc, inner, 0x0b0e12);
        let title_h = p(22);
        let title = rect(r.left + p(8), r.top + 1, (width - p(16)).max(1), title_h);
        text_at(
            dc,
            title,
            title_text,
            fonts.mono,
            MUTED,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS,
        );
        fill(dc, rect(r.left + 1, r.top + title_h + 1, (width - 2).max(1), 1), LINE);
        let canvas = rect(
            r.left + 1,
            r.top + title_h + 2,
            (width - 2).max(1),
            (height - title_h - 3).max(1),
        );
        fill(dc, canvas, 0x000000);
        if let Preview::Frame {
            width,
            height,
            bgra,
        } = self
        {
            if blit(dc, canvas, *width, *height, bgra) {
                return;
            }
        }
        let message = match self {
            Preview::Waiting => tr("[ WAIT ]  Подготовка GPU-кадра…"),
            _ => tr("[ ERR  ]  Предпросмотр недоступен"),
        };
        text_at(
            dc,
            canvas,
            message,
            fonts.mono,
            MUTED,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_END_ELLIPSIS,
        );
    }
}
/// Aspect preserving, top-down 32-bit DIB; source pixel coordinates are not flipped or stretched.
pub(super) unsafe fn blit(dc: HDC, r: RECT, width: i32, height: i32, bgra: &[u8]) -> bool {
    let (dw, dh) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let fit = (dw as f64 / width as f64).min(dh as f64 / height as f64);
    let fw = (width as f64 * fit).round().clamp(1.0, dw as f64) as i32;
    let fh = (height as f64 * fit).round().clamp(1.0, dh as f64) as i32;
    let x = r.left + (dw - fw) / 2;
    let y = r.top + (dh - fh) / 2;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let old = SaveDC(dc);
    SetStretchBltMode(dc, HALFTONE);
    let _ = SetBrushOrgEx(dc, 0, 0, None);
    let rows = StretchDIBits(
        dc,
        x,
        y,
        fw,
        fh,
        0,
        0,
        width,
        height,
        Some(bgra.as_ptr().cast()),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
    let _ = RestoreDC(dc, old);
    rows > 0
}
