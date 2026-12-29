//! Plasma v1 framing and shared validation of local pixel coordinates.
pub const MAX_EDGE: u16 = 768;
pub const MAX_PIXELS: u32 = 360_000;
pub const MAX_GEOM: u16 = 16384;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Request {
    pub width: u16,
    pub height: u16,
    pub xy: Option<[i32; 2]>,
    pub down: bool,
    pub fullscreen: bool,
}
impl Request {
    pub fn parse(b: &[u8; 16]) -> Result<Self, String> {
        if &b[..4] != b"VEQ1" || b[13..] != [0; 3] {
            return Err("Invalid VoidEye frame request".into());
        }
        Self::from_fields(&b[4..13])
    }
    pub fn from_fields(b: &[u8]) -> Result<Self, String> {
        let u = |i| u16::from_le_bytes([b[i], b[i + 1]]);
        let w = u(0);
        let h = u(2);
        let x = u(4) as i16;
        let y = u(6) as i16;
        if b[8] & !3 != 0 || !(1..=MAX_GEOM).contains(&w) || !(1..=MAX_GEOM).contains(&h) {
            return Err("Invalid VoidEye frame request".into());
        }
        let xy = match (x, y) {
            (-1, -1) if b[8] & 1 == 0 => None,
            (x, y) if x >= 0 && y >= 0 && (x as u16) < w && (y as u16) < h => {
                Some([x as i32, y as i32])
            }
            _ => return Err("Invalid desktop-local pointer".into()),
        };
        Ok(Self {
            width: w,
            height: h,
            xy,
            down: b[8] & 1 != 0,
            fullscreen: b[8] & 2 != 0,
        })
    }
}
pub fn fit(w: u16, h: u16) -> [u32; 2] {
    let (w, h) = (w as f64, h as f64);
    let s = (MAX_EDGE as f64 / w.max(h))
        .min((MAX_PIXELS as f64 / (w * h)).sqrt())
        .min(1.0);
    [
        (w * s).floor().max(1.0) as u32,
        (h * s).floor().max(1.0) as u32,
    ]
}
pub fn reply(size: Option<[u32; 2]>, delay: u16) -> [u8; 16] {
    let [w, h] = size.unwrap_or([0, 0]);
    let state = if size.is_some() { 0u16 } else { 1 };
    let mut b = [0u8; 16];
    b[..4].copy_from_slice(b"VER1");
    b[4..6].copy_from_slice(&(w as u16).to_le_bytes());
    b[6..8].copy_from_slice(&(h as u16).to_le_bytes());
    b[8..12].copy_from_slice(&(4 * w * h).to_le_bytes());
    b[12..14].copy_from_slice(&delay.clamp(40, 1000).to_le_bytes());
    b[14..].copy_from_slice(&state.to_le_bytes());
    b
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parse_samples() {
        let mut b = *b"VEQ1\x80\x07\x38\x04\xff\xff\xff\xff\0\0\0\0";
        let r = Request::parse(&b).unwrap();
        assert_eq!((r.width, r.height, r.xy), (1920, 1080, None));
        for i in [0, 5, 12, 15] {
            let mut c = b;
            c[i] = 255;
            assert!(Request::parse(&c).is_err());
        }
        b[8..12].copy_from_slice(&[0x7f, 7, 0x37, 4]);
        b[12] = 1;
        assert!(Request::parse(&b).unwrap().down);
        b[8] = 0x80;
        assert!(Request::parse(&b).is_err());
    }
    #[test]
    fn bounded() {
        for w in [1, 720, 1080, 1920, 3840, 16384] {
            for h in [1, 720, 1080, 1920, 3840, 16384] {
                let [a, b] = fit(w, h);
                assert!(a * b <= MAX_PIXELS && a.max(b) <= MAX_EDGE as u32 && a * b > 0);
            }
        }
    }
    #[test]
    fn headers() {
        assert_eq!(
            reply(Some([768, 432]), 50),
            *b"VER1\x00\x03\xb0\x01\x00\x40\x14\x00\x32\x00\x00\x00"
        );
        assert_eq!(&reply(None, 500)[14..], &[1, 0]);
    }
}
