//! Slice kernels for RGBA8 tiles.
//!
//! Format: tightly packed row-major RGBA8 pixels (4 bytes per pixel), the
//! common Krita tile format (`pixelSize() == 4`, 64x64 tiles in
//! `kis_tile_data_interface.h`, i.e. a 256-byte stride for a full tile).
//! Strided variants take a byte stride per row, so padded rows also work.
//! All functions operate on whole pixels only: a trailing partial pixel
//! (slice length or stride not a multiple of 4) is never read or written.
//!
//! These are plain safe slice kernels: no allocation and no FFI. Callers
//! remain responsible for the tile protocol around them — in particular
//! `KisTile::lockForWrite` (copy-on-write clone when the tile data is
//! shared) must happen before a mutable tile slice is handed to a kernel
//! here that writes, exactly as in `kis_tile.cc`. The `src` and `dst`
//! slices of [`copy_rect_rgba8`] must not overlap.
//!
//! Fill semantics mirror the two paths in `KisPainter`/`KisFillPainter`:
//! [`fill_rgba8`] is the no-compose solid fill, and
//! [`blend_tile_solid_rgba8`] is the composed (Over) solid fill at a
//! given opacity. [`copy_rect_rgba8`] is the per-row `memcpy` of
//! `KoCopyColorConversionTransformation::transform`, reduced to one
//! rectangle of one tile-sized buffer pair.

/// Fill every whole RGBA8 pixel in `dst` with `px`.
///
/// Trailing bytes that do not form a complete pixel are left untouched.
pub fn fill_rgba8(dst: &mut [u8], px: [u8; 4]) {
    for chunk in dst.chunks_exact_mut(4) {
        chunk.copy_from_slice(&px);
    }
}

/// Copy a rectangle of RGBA8 pixels from `src` to `dst`.
///
/// `cols`/`rows` is the requested rectangle size in pixels. Pixel
/// `(src_x + i, src_y + j)` is copied to `(dst_x + i, dst_y + j)` for
/// `i in 0..cols`, `j in 0..rows`, subject to clipping (below). Strides
/// are byte strides; the buffer width in pixels is `stride / 4` (floor)
/// and the buffer height is derived from the slice length as
/// `ceil(len / stride)` rows, so a slice whose last row holds only the
/// pixels present still counts its last row — that row is then clipped
/// per-row to the bytes actually present.
///
/// Clipping semantics (never panics, never reads/writes out of bounds):
/// offsets are unsigned, so clipping only truncates at the right/bottom
/// edges. The effective size is
/// `min(cols, src_width - src_x, dst_width - dst_x)` by
/// `min(rows, src_height - src_y, dst_height - dst_y)` with saturating
/// subtraction, so an origin at or past the right/bottom edge (including
/// `usize::MAX`) makes the copy empty. Each row is additionally clipped
/// to whole pixels actually present in both slices. A stride below 4,
/// zero size, or overflowing coordinates make the affected part (or the
/// whole copy) a no-op. Padding bytes inside a stride are never copied.
pub fn copy_rect_rgba8(
    src: &[u8],
    src_stride: usize,
    dst: &mut [u8],
    dst_stride: usize,
    cols: usize,
    rows: usize,
    src_x: usize,
    src_y: usize,
    dst_x: usize,
    dst_y: usize,
) {
    if cols == 0 || rows == 0 || src_stride < 4 || dst_stride < 4 {
        return;
    }
    let src_w = src_stride / 4;
    let dst_w = dst_stride / 4;
    let copy_cols = cols
        .min(src_w.saturating_sub(src_x))
        .min(dst_w.saturating_sub(dst_x));
    if copy_cols == 0 {
        return;
    }
    let copy_rows = rows
        .min(rows_present(src.len(), src_stride).saturating_sub(src_y))
        .min(rows_present(dst.len(), dst_stride).saturating_sub(dst_y));
    if copy_rows == 0 {
        return;
    }
    // copy_cols <= stride/4 for both strides, so this cannot overflow for
    // any slice that fits in memory; checked anyway to stay panic-free.
    let Some(byte_len) = copy_cols.checked_mul(4) else {
        return;
    };
    for r in 0..copy_rows {
        let (Some(sy), Some(dy)) = (src_y.checked_add(r), dst_y.checked_add(r)) else {
            break;
        };
        let (Some(s_off), Some(d_off)) =
            (sy.checked_mul(src_stride), dy.checked_mul(dst_stride))
        else {
            break;
        };
        let (Some(sx), Some(dx)) = (src_x.checked_mul(4), dst_x.checked_mul(4)) else {
            break;
        };
        let (Some(s_start), Some(d_start)) = (s_off.checked_add(sx), d_off.checked_add(dx))
        else {
            break;
        };
        // Clip this row to whole pixels present in both slices and to the
        // row's stride boundary (never into stride padding or past the
        // end of a slice whose last row is truncated).
        let src_avail = src
            .len()
            .saturating_sub(s_start)
            .min(src_stride.saturating_sub(sx));
        let dst_avail = dst
            .len()
            .saturating_sub(d_start)
            .min(dst_stride.saturating_sub(dx));
        let row_bytes = byte_len.min(src_avail).min(dst_avail) & !3;
        if row_bytes == 0 {
            continue;
        }
        // s_start + row_bytes <= src.len() (likewise for dst), so these
        // ranges are in bounds and of equal length.
        let (Some(s_row), Some(d_row)) = (
            src.get(s_start..s_start + row_bytes),
            dst.get_mut(d_start..d_start + row_bytes),
        ) else {
            continue;
        };
        d_row.copy_from_slice(s_row);
    }
}

/// Rows present in a slice of `len` bytes at byte `stride` (>= 4):
/// `ceil(len / stride)`, so a truncated final row still counts.
fn rows_present(len: usize, stride: usize) -> usize {
    if len == 0 || stride < 4 {
        0
    } else {
        (len - 1) / stride + 1
    }
}

/// Set the alpha byte of every whole RGBA8 pixel in `dst` to 0.
pub fn clear_alpha_rgba8(dst: &mut [u8]) {
    set_alpha_rgba8(dst, 0);
}

/// Set the alpha byte of every whole RGBA8 pixel in `dst` to `a`.
///
/// Trailing bytes that do not form a complete pixel are left untouched.
pub fn set_alpha_rgba8(dst: &mut [u8], a: u8) {
    for chunk in dst.chunks_exact_mut(4) {
        chunk[3] = a;
    }
}

/// Over-blend one solid colour over every whole RGBA8 pixel in `dst`.
///
/// `opacity_x255` is opacity on a 0..=255 scale (values above 255 are
/// clamped). All arithmetic is integer: the effective source alpha
/// `src_a * opacity_x255 / 255` is kept as an exact rational
/// (`src_a * opacity_x255`, i.e. alpha x255) and each output channel is
/// rounded to nearest exactly once, mirroring the float Over semantics
/// in `lib.rs` (`blend = sa / new_a`, `new_a = dst_a + (255 - dst_a) *
/// sa / 255`, `dst_rgb = dst_rgb + blend * (src_rgb - dst_rgb)`).
///
/// Endpoints are exact: opacity 0 (or a fully transparent `px`) leaves
/// `dst` unchanged; opacity 255 with an opaque `px` replaces every pixel
/// with `px`; over a fully transparent destination pixel the result is
/// `[px.rgb, effective_alpha]`. Trailing bytes that do not form a
/// complete pixel are left untouched.
pub fn blend_tile_solid_rgba8(dst: &mut [u8], px: [u8; 4], opacity_x255: u16) {
    let opacity = u32::from(opacity_x255.min(255));
    // Effective source alpha x255: sa_real = sa_x255 / 255.
    let sa_x255 = u32::from(px[3]) * opacity;
    if sa_x255 == 0 {
        return;
    }
    let (sr, sg, sb) = (u64::from(px[0]), u64::from(px[1]), u64::from(px[2]));
    // With N = dst_a*65025 + (255-dst_a)*sa_x255 (= new_a * 65025):
    //   dst_c = ((255*sa_x255)*src_c + dst_a*(65025-sa_x255)*dst_c) / N
    //   dst_a = N / 65025
    // N > 0 here: sa_x255 > 0, and if dst_a == 0 then N = 255*sa_x255.
    let src_coeff = 255u64 * u64::from(sa_x255);
    let dst_coeff_base = 65025u64 - u64::from(sa_x255);
    for chunk in dst.chunks_exact_mut(4) {
        let da = u64::from(chunk[3]);
        let denom = da * 65025 + (255 - da) * u64::from(sa_x255);
        let dst_coeff = da * dst_coeff_base;
        let half = denom / 2;
        chunk[0] = ((src_coeff * sr + dst_coeff * u64::from(chunk[0]) + half) / denom) as u8;
        chunk[1] = ((src_coeff * sg + dst_coeff * u64::from(chunk[1]) + half) / denom) as u8;
        chunk[2] = ((src_coeff * sb + dst_coeff * u64::from(chunk[2]) + half) / denom) as u8;
        chunk[3] = ((denom + 65025 / 2) / 65025) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(buf: &[u8], stride: usize, x: usize, y: usize) -> [u8; 4] {
        let o = y * stride + x * 4;
        [buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]
    }

    /// 4x3 RGBA8 image, pixel (x, y) = [n, n+10, n+20, 255], n = y*4+x.
    fn gradient_4x3() -> [u8; 48] {
        let mut buf = [0u8; 48];
        for y in 0..3usize {
            for x in 0..4usize {
                let n = (y * 4 + x) as u8;
                buf[(y * 4 + x) * 4..(y * 4 + x) * 4 + 4]
                    .copy_from_slice(&[n, n + 10, n + 20, 255]);
            }
        }
        buf
    }

    #[test]
    fn fill_pattern() {
        let mut dst = [0u8; 16];
        fill_rgba8(&mut dst, [10, 20, 30, 40]);
        assert_eq!(
            dst,
            [10, 20, 30, 40, 10, 20, 30, 40, 10, 20, 30, 40, 10, 20, 30, 40]
        );

        // Trailing partial pixel is left untouched.
        let mut odd = [1u8, 2, 3, 4, 5, 6];
        fill_rgba8(&mut odd, [9, 9, 9, 9]);
        assert_eq!(odd, [9, 9, 9, 9, 5, 6]);

        // Empty slice is a no-op.
        fill_rgba8(&mut [0u8; 0], [1, 2, 3, 4]);
    }

    #[test]
    fn alpha_set_and_clear() {
        let mut dst = [10u8, 20, 30, 40, 50, 60, 70, 80];
        set_alpha_rgba8(&mut dst, 7);
        assert_eq!(dst, [10, 20, 30, 7, 50, 60, 70, 7]);
        clear_alpha_rgba8(&mut dst);
        assert_eq!(dst, [10, 20, 30, 0, 50, 60, 70, 0]);

        let mut odd = [1u8, 2, 3, 4, 5, 6];
        set_alpha_rgba8(&mut odd, 9);
        assert_eq!(odd, [1, 2, 3, 9, 5, 6]);
    }

    #[test]
    fn copy_rect_subrect_exact_bytes() {
        let src = gradient_4x3();
        let mut dst = [0u8; 48];
        // 2x2 at src (1,1) -> dst (2,0).
        copy_rect_rgba8(&src, 16, &mut dst, 16, 2, 2, 1, 1, 2, 0);
        assert_eq!(pixel(&dst, 16, 2, 0), [5, 15, 25, 255]);
        assert_eq!(pixel(&dst, 16, 3, 0), [6, 16, 26, 255]);
        assert_eq!(pixel(&dst, 16, 2, 1), [9, 19, 29, 255]);
        assert_eq!(pixel(&dst, 16, 3, 1), [10, 20, 30, 255]);
        // Everything outside the copied rect stays zero.
        for y in 0..3usize {
            for x in 0..4usize {
                let inside = (x == 2 || x == 3) && y < 2;
                if !inside {
                    assert_eq!(pixel(&dst, 16, x, y), [0, 0, 0, 0], "at ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn copy_rect_clips_at_edges() {
        let src = gradient_4x3(); // 4x3
        let mut dst = [0u8; 48];

        // Requested 10x10 from src (2,2) to dst (3,1): only the single
        // pixel src(2,2) -> dst(3,1) fits in both buffers.
        copy_rect_rgba8(&src, 16, &mut dst, 16, 10, 10, 2, 2, 3, 1);
        assert_eq!(pixel(&dst, 16, 3, 1), [10, 20, 30, 255]);
        let copied = dst.chunks_exact(4).filter(|p| p.iter().any(|&b| b != 0)).count();
        assert_eq!(copied, 1);

        // Right-edge clip on dst only: src has room, dst does not.
        let mut dst2 = [0u8; 48];
        copy_rect_rgba8(&src, 16, &mut dst2, 16, 4, 1, 0, 0, 3, 2);
        assert_eq!(pixel(&dst2, 16, 3, 2), [0, 10, 20, 255]); // src(0,0)
        assert_eq!(
            dst2.chunks_exact(4).filter(|p| p.iter().any(|&b| b != 0)).count(),
            1
        );

        // Origins past the edge, huge coordinates, zero/tiny strides and
        // zero size: no panic, dst untouched.
        let before = dst2;
        copy_rect_rgba8(&src, 16, &mut dst2, 16, 2, 2, 4, 0, 0, 0);
        copy_rect_rgba8(&src, 16, &mut dst2, 16, 2, 2, 0, 0, 0, 3);
        copy_rect_rgba8(&src, 16, &mut dst2, 16, 2, 2, usize::MAX, usize::MAX, 0, 0);
        copy_rect_rgba8(&src, 16, &mut dst2, 16, 2, 2, 0, 0, usize::MAX, 0);
        copy_rect_rgba8(&src, 0, &mut dst2, 16, 2, 2, 0, 0, 0, 0);
        copy_rect_rgba8(&src, 16, &mut dst2, 3, 2, 2, 0, 0, 0, 0);
        copy_rect_rgba8(&src, 16, &mut dst2, 16, 0, 0, 0, 0, 0, 0);
        assert_eq!(dst2, before);
    }

    #[test]
    fn copy_rect_respects_stride_padding() {
        // 2x2 pixels in 20-byte rows (padding bytes of 0xEE after each row).
        let mut dst = [0xDDu8; 40];
        let src = [
            0, 1, 2, 255, 1, 1, 2, 255, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE,
            0xEE, 0xEE, 2, 1, 2, 255, 3, 1, 2, 255, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE,
            0xEE, 0xEE, 0xEE, 0xEE,
        ];
        copy_rect_rgba8(&src, 20, &mut dst, 20, 2, 2, 0, 0, 0, 0);
        assert_eq!(pixel(&dst, 20, 0, 0), [0, 1, 2, 255]);
        assert_eq!(pixel(&dst, 20, 1, 1), [3, 1, 2, 255]);
        // Padding in dst is untouched, no 0xEE leaked in.
        assert_eq!(pixel(&dst, 20, 2, 0), [0xDD, 0xDD, 0xDD, 0xDD]);
        assert_eq!(pixel(&dst, 20, 2, 1), [0xDD, 0xDD, 0xDD, 0xDD]);
    }

    #[test]
    fn blend_solid_opacity_zero_is_noop() {
        let mut dst = [0u8, 0, 255, 255, 9, 8, 7, 0, 1, 2, 3, 128];
        let before = dst;
        blend_tile_solid_rgba8(&mut dst, [255, 0, 0, 255], 0);
        assert_eq!(dst, before);
        // Fully transparent source is also a no-op at full opacity.
        blend_tile_solid_rgba8(&mut dst, [255, 0, 0, 0], 255);
        assert_eq!(dst, before);
    }

    #[test]
    fn blend_solid_opacity_255_opaque_src_wins() {
        let mut dst = [0u8, 0, 255, 255, 9, 8, 7, 0, 1, 2, 3, 128];
        blend_tile_solid_rgba8(&mut dst, [255, 0, 0, 255], 255);
        assert_eq!(dst, [255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255]);

        // Opacity above 255 clamps to 255.
        let mut dst = [0u8, 0, 255, 255];
        blend_tile_solid_rgba8(&mut dst, [255, 0, 0, 255], 1000);
        assert_eq!(dst, [255, 0, 0, 255]);
    }

    #[test]
    fn blend_solid_dst_alpha_aware() {
        // Semi-transparent source over transparent dst: src RGB wins,
        // alpha = effective alpha (128 * 255 / 255), dst RGB discarded.
        let mut dst = [99u8, 99, 99, 0];
        blend_tile_solid_rgba8(&mut dst, [10, 20, 30, 128], 255);
        assert_eq!(dst, [10, 20, 30, 128]);

        // Half-ish opacity (128/255) of opaque source over transparent
        // dst: alpha 128, RGB = source.
        let mut dst = [99u8, 99, 99, 0];
        blend_tile_solid_rgba8(&mut dst, [10, 20, 30, 255], 128);
        assert_eq!(dst, [10, 20, 30, 128]);

        // Opaque dst at opacity 128/255: dst_c = src_c*128/255 +
        // dst_c*127/255, rounded to nearest.
        let mut dst = [0u8, 0, 0, 255];
        blend_tile_solid_rgba8(&mut dst, [200, 100, 50, 255], 128);
        assert_eq!(dst, [100, 50, 25, 255]);

        // Partial dst alpha, opaque source at opacity 255: src wins and
        // alpha saturates to 255.
        let mut dst = [0u8, 0, 255, 128];
        blend_tile_solid_rgba8(&mut dst, [255, 0, 0, 255], 255);
        assert_eq!(dst, [255, 0, 0, 255]);
    }
}
