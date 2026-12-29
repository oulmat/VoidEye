//! Pure coordinate conversion, testable even without an Apple SDK.
pub(crate) fn normalized_pixel(
    u: f64,
    v: f64,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
) -> Option<[i32; 2]> {
    fn axis(f: f64, origin: i32, size: u32) -> Option<i32> {
        if size == 0 || !(0.0..1.0).contains(&f) {
            return None;
        }
        let offset = (f * f64::from(size)).floor() as i64;
        i32::try_from(i64::from(origin) + offset.min(i64::from(size - 1))).ok()
    }
    Some([axis(u, left, width)?, axis(v, top, height)?])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retina_and_negative_origins() {
        assert_eq!(
            normalized_pixel(0.5, 0.25, -3024, -1440, 3024, 1964),
            Some([-1512, -949])
        );
        assert_eq!(
            normalized_pixel(0.5, 0.25, 1920, 0, 1920, 1080),
            Some([2880, 270])
        );
    }
    #[test]
    fn half_open_screen_and_invalid_data() {
        assert_eq!(
            normalized_pixel(0., 0., -1920, 13, 1920, 1000),
            Some([-1920, 13])
        );
        assert_eq!(
            normalized_pixel(0.99999, 0.99999, 0, 0, 1920, 1080),
            Some([1919, 1079])
        );
        for f in [-0.001, 1.0, 1.001, f64::NAN, f64::INFINITY] {
            assert_eq!(normalized_pixel(f, 0., 0, 0, 3, 2), None);
        }
        assert_eq!(normalized_pixel(0., 0., 0, 0, 0, 200), None);
        assert_eq!(normalized_pixel(0.9, 0., i32::MAX, 0, 10, 200), None);
    }
}
