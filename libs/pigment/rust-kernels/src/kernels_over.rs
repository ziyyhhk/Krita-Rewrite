//! RGBA8 "Over" composite (slice API, no FFI shell).
//! Semantics mirror lib.rs::over_pixel / KoOptimizedCompositeOpOver32.h.
//! Integer fast path for the dominant case (opaque destination): exact
//! integer formulation of the float path; rounding may differ by +-1
//! (round-half-up vs round-half-away-from-zero) - document/verify before
//! wiring.

/// Per-pixel Over with u8 opacity (0..=255) and optional mask byte.
#[inline]
fn over_pixel(src: &[u8], dst: &mut [u8], mask: Option<u8>, opacity_x255: u8, channel_mask: u8) {
    let m = mask.map(|v| v as u32).unwrap_or(255);
    let sa = (src[3] as u32 * opacity_x255 as u32 * m + 127) / 255 / 255;
    if sa == 0 {
        return;
    }
    let da = dst[3] as u32;
    let (blend, na): (u32, u32) = if da >= 255 {
        (sa, 255)
    } else if da == 0 {
        (255, sa)
    } else {
        let na = da + (255 - da) * sa / 255;
        (sa * 255 / na, na)
    };
    for c in 0..3 {
        if channel_mask & (1u8 << c) != 0 {
            let s = src[c] as i64;
            let d = dst[c] as i64;
            let b = blend as i64;
            dst[c] = ((b * (s - d) + d * 255 + 127) / 255) as u8;
        }
    }
    if channel_mask & 8 != 0 {
        dst[3] = na as u8;
    }
}

/// Strided rect Over. Buffers must cover `rows` rows of `cols` RGBA pixels
/// at the given byte strides; `mask` rows are `cols` bytes each.
#[allow(clippy::too_many_arguments)]
pub fn over_rgba8(
    src: &[u8],
    dst: &mut [u8],
    mask: Option<&[u8]>,
    cols: usize,
    rows: usize,
    src_stride: usize,
    dst_stride: usize,
    mask_stride: usize,
    opacity_x255: u8,
    channel_mask: u8,
) {
    for row in 0..rows {
        let s0 = row * src_stride;
        let d0 = row * dst_stride;
        if s0 + cols * 4 > src.len() || d0 + cols * 4 > dst.len() {
            break;
        }
        for col in 0..cols {
            let m = mask.and_then(|m| {
                let idx = row * mask_stride + col;
                m.get(idx).copied()
            });
            let so = s0 + col * 4;
            let do_ = d0 + col * 4;
            over_pixel(&src[so..so + 4], &mut dst[do_..do_ + 4], m, opacity_x255, channel_mask);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(src: [u8; 4], mut dst: [u8; 4], opacity: u8) -> [u8; 4] {
        over_rgba8(&src, &mut dst, None, 1, 1, 4, 4, 0, opacity, 0xF);
        dst
    }

    #[test]
    fn opaque_src_wins() {
        assert_eq!(run([255, 0, 0, 255], [0, 0, 255, 255], 255), [255, 0, 0, 255]);
    }

    #[test]
    fn transparent_src_noop() {
        assert_eq!(run([9, 9, 9, 0], [1, 2, 3, 255], 255), [1, 2, 3, 255]);
    }

    #[test]
    fn opacity_zero_noop() {
        assert_eq!(run([255, 0, 0, 255], [0, 0, 255, 255], 0), [0, 0, 255, 255]);
    }

    #[test]
    fn half_opacity_on_opaque() {
        // blend = 128/255: r = 128, b = 127 (+-1 of float path's 128)
        let out = run([255, 0, 0, 255], [0, 0, 255, 255], 128);
        assert!(out[0] == 128, "r={}", out[0]);
        assert!(out[2] == 127, "b={}", out[2]);
        assert_eq!(out[3], 255);
    }

    #[test]
    fn transparent_dst_takes_src() {
        assert_eq!(run([10, 20, 30, 128], [0, 0, 0, 0], 255), [10, 20, 30, 128]);
    }
}
