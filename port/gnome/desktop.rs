//! GNOME v3. Only control records use the socket. Plasma keeps its v1 wire.
use super::wire::{Request, MAX_GEOM};

pub const OUTPUTS: usize = 16;
pub const RECORD: usize = 80;
pub const REQUEST: usize = 8 + RECORD * OUTPUTS;
pub const RESPONSE: usize = 12 + 8 * OUTPUTS;
pub const CAPACITY: usize = 64 * 1024 * 1024;
pub const EDGE: u32 = 8192;
pub const PAUSE: u8 = 1;
pub const REMOVE: u8 = 2;

#[derive(Debug)]
pub struct Output {
    pub id: String,
    pub sample: Request,
}

impl Output {
    pub fn selected(&self, monitors: &[String]) -> bool {
        monitors.is_empty() || monitors.contains(&self.id)
    }
}

pub struct Batch {
    pub serial: u16,
    pub outputs: Vec<Output>,
    pub locked: bool,
}

impl Batch {
    pub fn parse(b: &[u8; REQUEST]) -> Result<Self, String> {
        let count = b[6] as usize;
        let bad = "Invalid VoidEye frame request";
        if &b[..4] != b"VEQ3"
            || count > OUTPUTS
            || b[7] > 1
            || b[8 + RECORD * count..].iter().any(|&v| v != 0)
        {
            return Err(bad.into());
        }
        let mut outputs = Vec::<Output>::with_capacity(count);
        for row in b[8..].chunks_exact(RECORD).take(count) {
            let n = row[9] as usize;
            if n > 63
                || row[10 + n..].iter().any(|&v| v != 0)
                || !row[10..10 + n].iter().all(u8::is_ascii_graphic)
                || (row[8] & 2 != 0 || b[7] != 0) && row[4..8] != [255; 4]
            {
                return Err(bad.into());
            }
            let id = String::from_utf8(row[10..10 + n].to_vec()).unwrap();
            if !id.is_empty() && outputs.iter().any(|o| o.id == id) {
                return Err(bad.into());
            }
            let sample = Request::from_fields(&row[..9])?;
            outputs.push(Output { id, sample });
        }
        Ok(Self {
            serial: u16::from_le_bytes([b[4], b[5]]),
            outputs,
            locked: b[7] != 0,
        })
    }

    pub fn header(&self, period_us: u32) -> [u8; RESPONSE] {
        let mut b = [0; RESPONSE];
        b[..4].copy_from_slice(b"VER3");
        b[4..6].copy_from_slice(&self.serial.to_le_bytes());
        b[6] = self.outputs.len() as u8;
        b[8..12].copy_from_slice(&period_us.to_le_bytes());
        b
    }
}

// One slot per output in a single acknowledged batch. Include row padding
// in the budget even for narrow, rotated or pathological aspect ratios.
pub fn size(r: Request, count: usize, scale: f64, limit: u32) -> [u32; 2] {
    let (w, h) = (u32::from(r.width), u32::from(r.height));
    debug_assert!(w <= MAX_GEOM as u32 && h <= MAX_GEOM as u32);
    let pixels = (CAPACITY / 4 / count) as u32;
    let fit = scale
        .min(EDGE.min(limit) as f64 / w.max(h) as f64)
        .min((pixels as f64 / (w * h) as f64).sqrt());
    let width = ((w as f64 * fit).round() as u32).max(1);
    let height = ((h as f64 * fit).round() as u32).max(1);
    let pitch = width.next_multiple_of(64);
    if pitch * height <= pixels {
        return [width, height];
    }
    // Reserve up to one alignment unit per row; do not distort the aspect ratio.
    let mut lo = 0.0;
    let mut hi = fit;
    for _ in 0..20 {
        let f = (hi + lo) / 2.0;
        let stride = ((w as f64 * f).round() as u32).max(1).next_multiple_of(64);
        if stride * ((h as f64 * f).round() as u32).max(1) <= pixels {
            lo = f;
        } else {
            hi = f;
        }
    }
    [
        ((w as f64 * lo).round() as u32).max(1),
        ((h as f64 * lo).round() as u32).max(1),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_native() {
        for count in 1..=OUTPUTS {
            for width in [1, 257, 1920, 3840, 4095, 8192, MAX_GEOM] {
                for height in [1, 1080, 2160, MAX_GEOM] {
                    let r = Request {
                        width,
                        height,
                        xy: None,
                        down: false,
                        fullscreen: false,
                    };
                    let [w, h] = size(r, count, 1., EDGE);
                    assert!(w.min(h) > 0 && w.max(h) <= EDGE);
                    assert!(w.next_multiple_of(64) * 4 * h <= (CAPACITY / count) as u32);
                    if count <= 2 && width <= 3840 && height <= 2160 {
                        assert_eq!([w, h], [width as u32, height as u32]);
                    }
                }
            }
        }
    }
    #[test]
    fn identity_input_and_privacy() {
        let mut b = [0; REQUEST];
        b[..8].copy_from_slice(b"VEQ3\x01\0\x02\0");
        for (i, id) in [b"DP-1", b"DP-2"].into_iter().enumerate() {
            let p = 8 + i * RECORD;
            b[p..p + 10].copy_from_slice(b"\x80\x07\x38\x04\x7f\x07\x37\x04\x01\x04");
            b[p + 10..p + 14].copy_from_slice(id);
        }
        let q = Batch::parse(&b).unwrap();
        assert_eq!(q.outputs[1].sample.xy, Some([1919, 1079]));
        assert!(!q.outputs[0].selected(&["DP-2".into()]));
        assert!(q.outputs[1].selected(&["DP-2".into()]));
        for i in [0, 6, 7, 12, 16, 17, REQUEST - 1] {
            let mut bad = b;
            bad[i] = 255;
            assert!(Batch::parse(&bad).is_err());
        }
        b[7] = 1;
        assert!(Batch::parse(&b).is_err());
        b[7] = 0;
        b[8 + RECORD + 13] = b'1';
        assert!(Batch::parse(&b).is_err());
    }
}
