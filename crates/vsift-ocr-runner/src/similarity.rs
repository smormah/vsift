//! Whether a line looks unchanged: the rule `--reuse similar` takes a reading
//! by (ADR 0030, note of 2026-12-18).
//!
//! It is the no-change test of the screen-change module's comparison (ADR
//! 0034, profile `RegionsV1`), applied to two crops of one size: a pixel
//! changed when any colour channel differs by at least [`PIXEL_LEVEL`], and a
//! [`TILE`]-pixel tile changed when it holds at least [`TILE_PIXELS`] changed
//! pixels. Two crops are unchanged when no tile changed. The runner depends on
//! no `VSift` crate, so the test is written here again with the same constants;
//! its tests pin each bound. Story Q22 measured this rule on the crops of four
//! recordings before it was chosen.
//!
//! Unlike `identical`, this reuse can be wrong: a small change that stays under
//! the bounds keeps the earlier reading. It is applied only when asked.

use crate::image::{Rect, RgbImage};

/// Edge of a square comparison tile, in pixels (ADR 0034's `SCREEN_CHANGE_TILE`).
pub const TILE: usize = 16;
/// Smallest difference of one colour channel, in levels, that changes a pixel
/// (ADR 0034's `SCREEN_CHANGE_PIXEL_LEVEL`).
pub const PIXEL_LEVEL: u8 = 32;
/// Fewest changed pixels that change a tile (ADR 0034's `SCREEN_CHANGE_TILE_PIXELS`).
pub const TILE_PIXELS: u16 = 4;
/// How far, in pixels along either axis, a line's box may lie from the box of
/// the earlier line it is compared with. Both boxes must have the same size.
pub const LINE_SHIFT: usize = 4;

/// True when `after` is the same size as `before` and no tile of it changed.
#[must_use]
pub fn unchanged(before: &RgbImage, after: &RgbImage) -> bool {
    if before.width() != after.width() || before.height() != after.height() {
        return false;
    }
    let width = before.width();
    let columns = width.div_ceil(TILE);
    let rows = before.height().div_ceil(TILE);
    let mut counts = vec![0_u16; columns.saturating_mul(rows)];
    let pixels = before
        .pixels()
        .as_chunks::<3>()
        .0
        .iter()
        .zip(after.pixels().as_chunks::<3>().0);
    for (index, (left, right)) in pixels.enumerate() {
        if !pixel_changed(*left, *right) {
            continue;
        }
        let (Some(x), Some(y)) = (index.checked_rem(width), index.checked_div(width)) else {
            return false;
        };
        let tile = (y / TILE).saturating_mul(columns).saturating_add(x / TILE);
        let Some(count) = counts.get_mut(tile) else {
            return false;
        };
        *count = count.saturating_add(1);
        if *count >= TILE_PIXELS {
            return false;
        }
    }
    true
}

/// How far apart two boxes lie: the larger of the two axes' distances.
#[must_use]
pub const fn shift(left: Rect, right: Rect) -> usize {
    let across = left.x.abs_diff(right.x);
    let down = left.y.abs_diff(right.y);
    if across > down { across } else { down }
}

fn pixel_changed(before: [u8; 3], after: [u8; 3]) -> bool {
    before
        .iter()
        .zip(after)
        .any(|(left, right)| left.abs_diff(right) >= PIXEL_LEVEL)
}

#[cfg(test)]
mod tests {
    use super::{LINE_SHIFT, PIXEL_LEVEL, TILE, TILE_PIXELS, shift, unchanged};
    use crate::image::{Rect, RgbImage};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// A grey crop of `width` x `height` with `changed` pixels (x, y) raised by `by` levels in red.
    fn crop(
        width: usize,
        height: usize,
        changed: &[(usize, usize)],
        by: u8,
    ) -> Result<RgbImage, Box<dyn std::error::Error>> {
        let mut pixels = vec![100_u8; width * height * 3];
        for &(x, y) in changed {
            if let Some(red) = pixels.get_mut((y * width + x) * 3) {
                *red = red.saturating_add(by);
            }
        }
        Ok(RgbImage::new(width, height, pixels)?)
    }

    #[test]
    fn the_bounds_are_the_screen_change_modules() {
        // ADR 0034, profile RegionsV1: a 16-pixel tile, 32 levels, 4 pixels.
        assert_eq!((TILE, PIXEL_LEVEL, TILE_PIXELS, LINE_SHIFT), (16, 32, 4, 4));
    }

    #[test]
    fn a_change_under_either_bound_is_no_change() -> TestResult {
        let before = crop(40, 20, &[], 0)?;
        let three_in_a_tile = [(0, 0), (5, 5), (15, 15)];
        assert!(unchanged(&before, &crop(40, 20, &three_in_a_tile, 200)?));
        let four_too_faint = [(0, 0), (1, 0), (2, 0), (3, 0)];
        assert!(unchanged(
            &before,
            &crop(40, 20, &four_too_faint, PIXEL_LEVEL - 1)?
        ));
        // Four changed pixels spread over two tiles change neither.
        let spread = [(14, 0), (15, 0), (16, 0), (17, 0)];
        assert!(unchanged(&before, &crop(40, 20, &spread, PIXEL_LEVEL)?));
        Ok(())
    }

    #[test]
    fn four_changed_pixels_in_one_tile_are_a_change() -> TestResult {
        let before = crop(40, 20, &[], 0)?;
        let four = [(16, 16), (17, 16), (31, 19), (20, 18)];
        assert!(!unchanged(&before, &crop(40, 20, &four, PIXEL_LEVEL)?));
        Ok(())
    }

    #[test]
    fn crops_of_another_size_are_never_unchanged() -> TestResult {
        assert!(!unchanged(&crop(40, 20, &[], 0)?, &crop(41, 20, &[], 0)?));
        assert!(!unchanged(&crop(40, 20, &[], 0)?, &crop(40, 21, &[], 0)?));
        Ok(())
    }

    #[test]
    fn a_shift_is_the_larger_axis_distance() {
        let at = |x, y| Rect {
            x,
            y,
            width: 10,
            height: 5,
        };
        assert_eq!(shift(at(10, 10), at(13, 6)), 4);
        assert_eq!(shift(at(10, 10), at(10, 10)), 0);
        assert_eq!(shift(at(0, 9), at(5, 9)), 5);
    }
}
