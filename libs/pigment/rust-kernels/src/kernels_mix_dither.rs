//! Bayer-8 dithering (f32 -> U8) and weighted two-array RGBA8 mixing.
//!
//! Standalone module, not yet declared in `lib.rs` (main agent wires it in).
//! No allocation and no FFI symbols here. The dither path replicates
//! `KisDitherMaths::dither_factor_bayer_8` / `apply_dither` and the rect
//! path of `KisDitherOpImpl` for a U8 destination, where
//! `KisDitherOpImpl::scale()` is `1.0 / (1 << 8) = 1/256`.
//!
//! `mix_array_weighted` intentionally duplicates the semantics (and the
//! arithmetic) of `lib.rs::mix_two_rgba8`, i.e.
//! `KoMixColorsOpImpl::mixTwoColorArrays` for RGBA8. Dedupe on integration.

/// Bayer-8 matrix entry `m` in `[0, 63]`, exact port of
/// `dither_factor_bayer_8_normalized` in `KisDitherMaths.h`:
///
/// ```text
/// y ^= x;
/// m = ((y & 0x1) << 5) | ((x & 0x1) << 4) | ((y & 0x2) << 2)
///   | ((x & 0x2) << 1) | ((y & 0x4) >> 1) | ((x & 0x4) >> 2);
/// ```
const fn bayer8_m(x: i32, y: i32) -> u32 {
    let mut yy = y;
    yy ^= x;
    let (xu, yu) = (x as u32, yy as u32);
    ((yu & 0x1) << 5)
        | ((xu & 0x1) << 4)
        | ((yu & 0x2) << 2)
        | ((xu & 0x2) << 1)
        | ((yu & 0x4) >> 1)
        | ((xu & 0x4) >> 2)
}

/// `BAYER8_M[by][bx]` for `bx = x & 7`, `by = y & 7`. The C++ formula only
/// reads the low 3 bits of `x`/`y`, so masking the coordinates first is
/// exact (including for negative coordinates).
const BAYER8_M: [[u32; 8]; 8] = {
    let mut table = [[0u32; 8]; 8];
    let mut by = 0usize;
    while by < 8 {
        let mut bx = 0usize;
        while bx < 8 {
            table[by][bx] = bayer8_m(bx as i32, by as i32);
            bx += 1;
        }
        by += 1;
    }
    table
};

/// Port of `KisDitherMaths::dither_factor_bayer_8(x, y)`:
/// `dither_factor_bayer_8_normalized(x, y) + (1.0 / 128.0)`, i.e.
/// `m * (1.0 / 64.0) + (1.0 / 128.0)` with `m` from the `BAYER8_M` table.
/// Result is in `[1/128, 127/128]`.
#[inline]
pub fn dither_factor_bayer_8(x: i32, y: i32) -> f32 {
    let m = BAYER8_M[(y & 7) as usize][(x & 7) as usize];
    m as f32 * (1.0 / 64.0) + (1.0 / 128.0)
}

/// `KoColorSpaceMaths<float, quint8>::scaleToA`: clamp `v * 255` to
/// `[0, 255]`, then truncate `x + 0.5` (`float2int`). Same helper as
/// `lib.rs::conv_f32_to_u8_elem`; NaN maps to 0.
#[inline]
fn scale_to_a_u8(v: f32) -> u8 {
    let x = v * 255.0;
    if !(x > 0.0) {
        0
    } else if x >= 255.0 {
        255
    } else {
        (x + 0.5) as u8
    }
}

/// Bayer-8 dither a `rows` x `cols` f32 rect into U8, replicating the
/// rect path of `KisDitherOpImpl<DITHER_BAYER>`:
///
/// ```text
/// f = dither_factor_bayer_8(x0 + b, y0 + a)   // factor at (x & 7, y & 7)
/// c = apply_dither(src, f, scale)             // c + (f - c) * scale
/// dst = scaleToA(c)                           // *255, clamp, trunc(+0.5)
/// ```
///
/// `src`/`dst` are row-major with the given strides in elements (`dst`
/// elements are bytes). For a U8 destination the C++ `scale()` is
/// `1.0 / 256.0`. `x0`/`y0` are the absolute coordinates of element
/// `(0, 0)` and select the Bayer phase. The caller must size the buffers
/// for the strided rect; out-of-bounds access panics (bounds-checked).
pub fn dither_bayer8_f32_to_u8_rect(
    src: &[f32],
    dst: &mut [u8],
    cols: usize,
    rows: usize,
    src_stride_elems: usize,
    dst_stride_elems: usize,
    x0: i32,
    y0: i32,
    scale: f32,
) {
    if cols == 0 || rows == 0 {
        return;
    }
    for a in 0..rows {
        let by = (y0.wrapping_add(a as i32) & 7) as usize;
        let src_row = a * src_stride_elems;
        let dst_row = a * dst_stride_elems;
        for b in 0..cols {
            let bx = (x0.wrapping_add(b as i32) & 7) as usize;
            let f = BAYER8_M[by][bx] as f32 * (1.0 / 64.0) + (1.0 / 128.0);
            let c = src[src_row + b];
            let dithered = c + (f - c) * scale;
            dst[dst_row + b] = scale_to_a_u8(dithered);
        }
    }
}

/// Weighted mix of two RGBA8 arrays, `KoMixColorsOpImpl::mixTwoColorArrays`
/// specialised as in `lib.rs::mix_two_rgba8` (kept here for module
/// completeness; dedupe against `lib.rs` when wiring in).
///
/// `weight_b_x255` is clamped to 255; `wa = 255 - wb`. Per pixel, with
/// `ta = aA*wa + bA*wb`: `ta == 0` writes zeros, otherwise
/// `dstC = clamp((aC*(aA*wa) + bC*(bA*wb) + ta/2) / ta)` for RGB and
/// `dstA = clamp((ta + 127) / 255)` (integer `safeDivideWithRound`).
/// Buffers are RGBA8 byte arrays walking in steps of 4.
pub fn mix_array_weighted(a: &[u8], b: &[u8], dst: &mut [u8], weight_b_x255: u16) {
    debug_assert_eq!(a.len(), dst.len());
    debug_assert_eq!(b.len(), dst.len());
    let wb = weight_b_x255.min(255) as u32;
    let wa = 255 - wb;
    for i in (0..a.len()).step_by(4) {
        let (aa, ba) = (a[i + 3] as u32, b[i + 3] as u32);
        let ta = aa * wa + ba * wb;
        if ta == 0 {
            dst[i] = 0;
            dst[i + 1] = 0;
            dst[i + 2] = 0;
            dst[i + 3] = 0;
            continue;
        }
        for c in 0..3 {
            let tc = a[i + c] as u32 * (aa * wa) + b[i + c] as u32 * (ba * wb);
            dst[i + c] = ((tc + ta / 2) / ta).min(255) as u8;
        }
        dst[i + 3] = ((ta + 127) / 255).min(255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `KisDitherOpImpl::scale()` for a U8 destination: `1 / (1 << 8)`.
    const SCALE_U8: f32 = 1.0 / 256.0;

    #[test]
    fn bayer8_factor_values() {
        // m(0,0)=0, m(1,0)=48, m(7,0)=63, m(0,1)=32, m(1,1)=16.
        assert_eq!(dither_factor_bayer_8(0, 0), 1.0 / 128.0);
        assert_eq!(dither_factor_bayer_8(1, 0), 97.0 / 128.0);
        assert_eq!(dither_factor_bayer_8(7, 0), 127.0 / 128.0);
        assert_eq!(dither_factor_bayer_8(0, 1), 65.0 / 128.0);
        assert_eq!(dither_factor_bayer_8(1, 1), 33.0 / 128.0);
        // Period 8 in both axes, also for negative coordinates.
        assert_eq!(dither_factor_bayer_8(8, 0), dither_factor_bayer_8(0, 0));
        assert_eq!(dither_factor_bayer_8(-1, 0), dither_factor_bayer_8(7, 0));
        assert_eq!(dither_factor_bayer_8(0, -1), dither_factor_bayer_8(0, 7));
    }

    #[test]
    fn dither_constant_half_alternates_127_128() {
        // c = 0.5: shift is (f - 0.5)/256, |shift*255| <= 0.492 < 0.5, so
        // the output is 128 iff f > 0.5 iff m >= 32, else 127. For this
        // matrix m >= 32 iff (x ^ y) is odd: a checkerboard.
        let src = [0.5f32; 64];
        let mut dst = [0u8; 64];
        dither_bayer8_f32_to_u8_rect(&src, &mut dst, 8, 8, 8, 8, 0, 0, SCALE_U8);
        let expected: [u8; 64] = [
            127, 128, 127, 128, 127, 128, 127, 128, //
            128, 127, 128, 127, 128, 127, 128, 127, //
            127, 128, 127, 128, 127, 128, 127, 128, //
            128, 127, 128, 127, 128, 127, 128, 127, //
            127, 128, 127, 128, 127, 128, 127, 128, //
            128, 127, 128, 127, 128, 127, 128, 127, //
            127, 128, 127, 128, 127, 128, 127, 128, //
            128, 127, 128, 127, 128, 127, 128, 127,
        ];
        assert_eq!(dst, expected);
        // Specific pixels tied to individual matrix entries.
        assert_eq!(dst[0], 127); // (0,0) m=0
        assert_eq!(dst[1], 128); // (1,0) m=48
        assert_eq!(dst[7], 128); // (7,0) m=63
        assert_eq!(dst[8], 128); // (0,1) m=32
        assert_eq!(dst[9], 127); // (1,1) m=16
        assert_eq!(dst.iter().filter(|&&v| v == 128).count(), 32);
    }

    #[test]
    fn dither_constant_extremes_shift_by_one_lsb() {
        // NOTE: NOT "unchanged" at scale 1/256. The header comment assumes
        // a /256 quantizer interval, but scaleToA multiplies by 255, so
        // half the pixels cross the +0.5 rounding boundary: 0 -> 1 when
        // m >= 32 (f > 128/255), and 1 -> 254 when m < 32.
        let src0 = [0.0f32; 64];
        let mut dst0 = [u8::MAX; 64];
        dither_bayer8_f32_to_u8_rect(&src0, &mut dst0, 8, 8, 8, 8, 0, 0, SCALE_U8);
        assert_eq!(dst0[0], 0); // (0,0) m=0
        assert_eq!(dst0[1], 1); // (1,0) m=48
        assert_eq!(dst0[8], 1); // (0,1) m=32
        assert_eq!(dst0[9], 0); // (1,1) m=16
        assert_eq!(dst0.iter().filter(|&&v| v == 1).count(), 32);

        let src1 = [1.0f32; 64];
        let mut dst1 = [0u8; 64];
        dither_bayer8_f32_to_u8_rect(&src1, &mut dst1, 8, 8, 8, 8, 0, 0, SCALE_U8);
        assert_eq!(dst1[0], 254); // (0,0) m=0
        assert_eq!(dst1[1], 255); // (1,0) m=48
        assert_eq!(dst1[8], 255); // (0,1) m=32
        assert_eq!(dst1[9], 254); // (1,1) m=16
        assert_eq!(dst1.iter().filter(|&&v| v == 255).count(), 32);

        // An exactly representable mid-range value IS unchanged: the
        // shift stays within half an output step for every factor.
        let src128 = [128.0f32 / 255.0; 64];
        let mut dst128 = [0u8; 64];
        dither_bayer8_f32_to_u8_rect(&src128, &mut dst128, 8, 8, 8, 8, 0, 0, SCALE_U8);
        assert_eq!(dst128, [128u8; 64]);
    }

    #[test]
    fn dither_rect_strides_and_offset_phase() {
        // 4x3 rect of 0.5 inside stride-6 src (9.0 padding) / stride-5 dst.
        let src: [f32; 18] = [
            0.5, 0.5, 0.5, 0.5, 9.0, 9.0, //
            0.5, 0.5, 0.5, 0.5, 9.0, 9.0, //
            0.5, 0.5, 0.5, 0.5, 9.0, 9.0,
        ];
        let mut dst = [0xEEu8; 15];
        dither_bayer8_f32_to_u8_rect(&src, &mut dst, 4, 3, 6, 5, 1, 0, SCALE_U8);
        // x0=1: row y=0 uses x=1..5 (m=48,12,60,3), y=1 (m=16,44,28,35),
        // y=2 (m=56,4,52,11); padding bytes keep the sentinel.
        let expected: [u8; 15] = [
            128, 127, 128, 127, 0xEE, //
            127, 128, 127, 128, 0xEE, //
            128, 127, 128, 127, 0xEE,
        ];
        assert_eq!(dst, expected);

        // Shifting x0 by 1 flips the phase of the first row.
        let mut dst0 = [0xEEu8; 15];
        dither_bayer8_f32_to_u8_rect(&src, &mut dst0, 4, 3, 6, 5, 0, 0, SCALE_U8);
        assert_eq!(dst0[0], 127);
        assert_eq!(dst[0], 128);
        assert_ne!(dst0, dst);

        // Negative x0 wraps via & 7: (-1, 0) == (7, 0) has m=63 -> 128.
        let mut dst_neg = [0xEEu8; 15];
        dither_bayer8_f32_to_u8_rect(&src, &mut dst_neg, 4, 3, 6, 5, -1, 0, SCALE_U8);
        assert_eq!(dst_neg[0], 128);
    }

    #[test]
    fn mix_weighted_endpoints() {
        let a = [200u8, 100, 50, 255];
        let b = [0u8, 0, 255, 255];
        let mut dst = [0u8; 4];
        mix_array_weighted(&a, &b, &mut dst, 0);
        assert_eq!(dst, a);
        mix_array_weighted(&a, &b, &mut dst, 255);
        assert_eq!(dst, b);
        // Weights above 255 clamp like lib.rs (`min(255)`).
        mix_array_weighted(&a, &b, &mut dst, 512);
        assert_eq!(dst, b);
    }

    #[test]
    fn mix_weighted_premultiplied_midpoint_and_zero_alpha() {
        let a = [200u8, 100, 50, 255];
        let b = [0u8, 0, 255, 255];
        let mut dst = [0u8; 4];
        mix_array_weighted(&a, &b, &mut dst, 128);
        assert_eq!(dst, [100, 50, 153, 255]);

        // Alpha premultiplying matters: not a plain channel lerp.
        let a2 = [255u8, 0, 0, 128];
        let b2 = [0u8, 0, 255, 255];
        mix_array_weighted(&a2, &b2, &mut dst, 128);
        assert_eq!(dst, [85, 0, 170, 192]);

        // Both alphas zero -> ta == 0 -> all channels zeroed.
        let za = [9u8, 9, 9, 0];
        let zb = [7u8, 7, 7, 0];
        let mut zdst = [5u8; 4];
        mix_array_weighted(&za, &zb, &mut zdst, 128);
        assert_eq!(zdst, [0, 0, 0, 0]);
    }
}
