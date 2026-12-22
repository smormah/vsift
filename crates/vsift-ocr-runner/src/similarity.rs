//! Whether a line looks unchanged: the rule `--reuse similar` takes a reading
//! by (ADR 0030, note of 2026-12-18).
//!
//! It is the no-change test of the screen-change module's comparison (ADR
//! 0034, profile `RegionsV1`), applied to two crops of one size: a pixel
//! changed when any colour channel differs by at least [`PIXEL_LEVEL`], and a
//! [`TILE`]-pixel tile changed when it holds at least [`TILE_PIXELS`] changed
//! pixels. Two crops are unchanged when no tile changed. The runner depends on
//! no `VSift` crate, so the test is written here again with the same constants.
//! Its tests feed this copy and `vsift_domain::compare_frames` the same crops
//! at every bound and require the same answer, so the two cannot drift apart
//! (`vsift-domain` is a development dependency only). Story Q22 measured this
//! rule on the crops of four recordings before it was chosen.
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

    /// Pixels (x, y) raised by a number of levels, and whether the crop is then unchanged.
    type Case<'a> = (&'a [(usize, usize)], u8, bool);

    /// The domain's answer for the same crops: unchanged when the comparison
    /// finds no changed area.
    fn domain_unchanged(
        before: &RgbImage,
        after: &RgbImage,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let dimensions = |image: &RgbImage| -> Result<_, Box<dyn std::error::Error>> {
            Ok(vsift_domain::FrameDimensions::new(
                u32::try_from(image.width())?,
                u32::try_from(image.height())?,
            )?)
        };
        let left = vsift_domain::RgbPixels::new(dimensions(before)?, before.pixels())?;
        let right = vsift_domain::RgbPixels::new(dimensions(after)?, after.pixels())?;
        Ok(match vsift_domain::compare_frames(left, right) {
            vsift_domain::FrameComparison::Compared(found) => found.changed_area.is_none(),
            vsift_domain::FrameComparison::DimensionsDiffer => false,
        })
    }

    /// The runner's copy and the screen-change module's comparison (ADR 0034,
    /// `RegionsV1`) give the same answer at each bound: 3 and 4 changed pixels
    /// in a tile, 31 and 32 levels, pixels split across tiles, and the narrow
    /// tile at a crop's clipped edge. The domain's own tests are in
    /// `vsift_domain::screen_change`.
    #[test]
    fn the_copy_agrees_with_the_screen_change_module_at_every_bound() -> TestResult {
        let in_one_tile = [(1, 1), (2, 1), (3, 1), (4, 1)];
        let three_in_one_tile = [(1, 1), (2, 1), (3, 1)];
        let across_two_tiles = [(14, 3), (15, 3), (16, 3), (17, 3)];
        let in_the_edge_tile = [(32, 1), (33, 1), (34, 2), (35, 3)];
        let cases: [Case<'_>; 7] = [
            (&[], 0, true),
            (&three_in_one_tile, PIXEL_LEVEL, true),
            (&in_one_tile, PIXEL_LEVEL, false),
            (&in_one_tile, PIXEL_LEVEL - 1, true),
            (&in_one_tile, u8::MAX, false),
            (&across_two_tiles, PIXEL_LEVEL, true),
            (&in_the_edge_tile, PIXEL_LEVEL, false),
        ];
        let before = crop(36, 20, &[], 0)?;
        for (changed, by, expected) in cases {
            let after = crop(36, 20, changed, by)?;
            assert_eq!(unchanged(&before, &after), expected, "{changed:?} by {by}");
            assert_eq!(
                domain_unchanged(&before, &after)?,
                expected,
                "the domain, {changed:?} by {by}"
            );
        }
        let other_size = crop(37, 20, &[], 0)?;
        assert!(!unchanged(&before, &other_size));
        assert!(!domain_unchanged(&before, &other_size)?);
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
