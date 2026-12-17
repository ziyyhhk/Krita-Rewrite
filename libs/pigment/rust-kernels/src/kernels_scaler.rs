//! RGBA8 image scaling (slice API, no FFI shell) - candidate replacement for
//! the per-dab QImage + QPainter SmoothPixmapTransform path in
//! libs/brush/kis_qimage_pyramid.cpp. Integer-only inner loops, no alloc.
//!
//! Coordinate convention (pixel-centre aligned):
//!   src_pos = (dst_pos + 0.5) * src_size / dst_size - 0.5
//! Qt's SmoothPixmapTransform uses a different filter/phase, so outputs are
//! NOT expected to be bit-identical - bench + visual check before wiring.

pub fn scale_rgba8_nearest(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_stride: usize,
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    dst_stride: usize,
) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    for y in 0..dst_h {
        let sy = y * src_h / dst_h;
        for x in 0..dst_w {
            let sx = x * src_w / dst_w;
            let si = sy * src_stride + sx * 4;
            let di = y * dst_stride + x * 4;
            if si + 4 <= src.len() && di + 4 <= dst.len() {
                dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn scale_rgba8_bilinear(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    src_stride: usize,
    dst: &mut [u8],
    dst_w: usize,
    dst_h: usize,
    dst_stride: usize,
) {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return;
    }
    for y in 0..dst_h {
        // 16.16 fixed point source position, clamped to valid range.
        let fy = ((2 * y + 1) as i64 * src_h as i64 * 32768 / dst_h as i64) - 32768;
        let (y0, wy) = split_pos(fy, src_h);
        let y1 = (y0 + 1).min(src_h - 1);
        for x in 0..dst_w {
            let fx = ((2 * x + 1) as i64 * src_w as i64 * 32768 / dst_w as i64) - 32768;
            let (x0, wx) = split_pos(fx, src_w);
            let x1 = (x0 + 1).min(src_w - 1);
            let di = y * dst_stride + x * 4;
            if di + 4 > dst.len() {
                continue;
            }
            for c in 0..4 {
                let p00 = px(src, src_stride, x0, y0, c) as u32;
                let p10 = px(src, src_stride, x1, y0, c) as u32;
                let p01 = px(src, src_stride, x0, y1, c) as u32;
                let p11 = px(src, src_stride, x1, y1, c) as u32;
                let h0 = (p00 * (255 - wx) + p10 * wx + 127) / 255;
                let h1 = (p01 * (255 - wx) + p11 * wx + 127) / 255;
                dst[di + c] = ((h0 * (255 - wy) + h1 * wy + 127) / 255) as u8;
            }
        }
    }
}

#[inline]
fn split_pos(f: i64, size: usize) -> (usize, u32) {
    if f <= 0 {
        (0, 0)
    } else {
        let i = (f >> 16) as usize;
        if i >= size - 1 {
            (size - 1, 0)
        } else {
            // 16-bit fraction -> 0..=255 weight (256 levels mapped onto 255)
            (i, ((f & 0xFFFF) as u32 * 255 / 65536) as u32)
        }
    }
}

#[inline]
fn px(src: &[u8], stride: usize, x: usize, y: usize, c: usize) -> u8 {
    let idx = y * stride + x * 4 + c;
    src.get(idx).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_scale() {
        let src: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        let mut dst = [0u8; 16];
        scale_rgba8_bilinear(&src, 2, 2, 8, &mut dst, 2, 2, 8);
        assert_eq!(dst, src);
    }

    #[test]
    fn upscale_2x1_to_4x1() {
        let src = [0u8, 0, 0, 255, 255, 255, 255, 255];
        let mut dst = [0u8; 16];
        scale_rgba8_bilinear(&src, 2, 1, 8, &mut dst, 4, 1, 16);
        let r: Vec<u8> = dst.chunks_exact(4).map(|p| p[0]).collect();
        assert_eq!(r[0], 0);
        assert_eq!(r[3], 255);
        assert!((r[1] as i32 - 64).abs() <= 1, "{r:?}");
        assert!((r[2] as i32 - 191).abs() <= 1, "{r:?}");
    }

    #[test]
    fn solid_1x1_fills_all() {
        let src = [7u8, 8, 9, 10];
        let mut dst = [0u8; 32];
        scale_rgba8_bilinear(&src, 1, 1, 4, &mut dst, 4, 2, 16);
        for p in dst.chunks_exact(4) {
            assert_eq!(p, &[7, 8, 9, 10]);
        }
    }

    #[test]
    fn nearest_downscale() {
        let src = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
        let mut dst = [0u8; 8];
        scale_rgba8_nearest(&src, 4, 1, 16, &mut dst, 2, 1, 8);
        assert_eq!(dst, [0, 1, 2, 3, 8, 9, 10, 11]);
    }
}
