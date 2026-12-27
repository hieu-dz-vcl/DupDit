//! EXIF Orientation applied to the already-resampled 256×256 matrix (ADR-013).

use super::{GRAY_PIXELS, GRAY_SIDE};

/// Orientation tag value meaning "no transform".
pub const ORIENTATION_NORMAL: u8 = 1;

/// Returns true when the orientation swaps width and height (values 5..=8).
pub const fn swaps_dimensions(orientation: u8) -> bool {
    matches!(orientation, 5..=8)
}

/// Clamps an EXIF Orientation value to the valid range 1..=8.
pub fn sanitize(orientation: u32) -> u8 {
    match u8::try_from(orientation) {
        Ok(v @ 1..=8) => v,
        _ => ORIENTATION_NORMAL,
    }
}

/// Maps a stored pixel `(x, y)` to its displayed position for `orientation`.
const fn displayed_position(orientation: u8, x: usize, y: usize) -> (usize, usize) {
    displayed_position_in(GRAY_SIDE, orientation, x, y)
}

/// Same mapping for a square grid of `side` cells.
pub(crate) const fn displayed_position_in(
    side: usize,
    orientation: u8,
    x: usize,
    y: usize,
) -> (usize, usize) {
    let last = side - 1;
    match orientation {
        2 => (last - x, y),
        3 => (last - x, last - y),
        4 => (x, last - y),
        5 => (y, x),
        6 => (last - y, x),
        7 => (last - y, last - x),
        8 => (y, last - x),
        _ => (x, y),
    }
}

/// Returns the 256×256 matrix as it would look after applying `orientation`.
///
/// Area averaging commutes with flips and transposition, so this equals
/// rotating the source first and resampling afterwards, at a fraction of the cost.
pub fn apply(orientation: u8, gray: &[u8; GRAY_PIXELS]) -> Box<[u8; GRAY_PIXELS]> {
    let mut out = Box::new([0u8; GRAY_PIXELS]);
    if !(2..=8).contains(&orientation) {
        out.copy_from_slice(gray);
        return out;
    }
    for y in 0..GRAY_SIDE {
        for x in 0..GRAY_SIDE {
            let (nx, ny) = displayed_position(orientation, x, y);
            out[ny * GRAY_SIDE + nx] = gray[y * GRAY_SIDE + x];
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> [u8; GRAY_PIXELS] {
        let mut m = [0u8; GRAY_PIXELS];
        for y in 0..GRAY_SIDE {
            for x in 0..GRAY_SIDE {
                m[y * GRAY_SIDE + x] = ((x * 7 + y * 13) % 251) as u8;
            }
        }
        m
    }

    #[test]
    fn identity_for_orientation_one_and_invalid_values() {
        let m = ramp();
        assert_eq!(*apply(1, &m), m);
        assert_eq!(*apply(0, &m), m);
        assert_eq!(*apply(9, &m), m);
    }

    #[test]
    fn every_orientation_is_a_permutation() {
        let m = ramp();
        let mut sorted_in: Vec<u8> = m.to_vec();
        sorted_in.sort_unstable();
        for o in 2..=8u8 {
            let mut sorted_out: Vec<u8> = apply(o, &m).to_vec();
            sorted_out.sort_unstable();
            assert_eq!(sorted_in, sorted_out, "orientation {o}");
        }
    }

    #[test]
    fn corners_move_as_the_exif_spec_describes() {
        let mut m = [0u8; GRAY_PIXELS];
        m[0] = 1; // stored top-left
        let last = GRAY_SIDE - 1;
        let at = |img: &[u8; GRAY_PIXELS], x: usize, y: usize| img[y * GRAY_SIDE + x];

        assert_eq!(at(&apply(2, &m), last, 0), 1, "mirror horizontal");
        assert_eq!(at(&apply(3, &m), last, last), 1, "rotate 180");
        assert_eq!(at(&apply(4, &m), 0, last), 1, "mirror vertical");
        assert_eq!(at(&apply(5, &m), 0, 0), 1, "transpose");
        assert_eq!(at(&apply(6, &m), last, 0), 1, "rotate 90 cw");
        assert_eq!(at(&apply(7, &m), last, last), 1, "transverse");
        assert_eq!(at(&apply(8, &m), 0, last), 1, "rotate 90 ccw");
    }

    #[test]
    fn rotations_compose() {
        let m = ramp();
        let once = apply(6, &m);
        let twice = apply(6, &once);
        let thrice = apply(6, &twice);
        let four = apply(6, &thrice);
        assert_eq!(*twice, *apply(3, &m));
        assert_eq!(*thrice, *apply(8, &m));
        assert_eq!(*four, m);
    }

    #[test]
    fn dimension_swap_and_sanitize() {
        assert!(!swaps_dimensions(1));
        assert!(!swaps_dimensions(4));
        assert!(swaps_dimensions(5));
        assert!(swaps_dimensions(8));
        assert_eq!(sanitize(0), 1);
        assert_eq!(sanitize(6), 6);
        assert_eq!(sanitize(9), 1);
        assert_eq!(sanitize(70_000), 1);
    }
}
