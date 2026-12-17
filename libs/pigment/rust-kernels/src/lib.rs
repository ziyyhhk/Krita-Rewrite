//! Optional Rust kernels for Krita's pigment library.
//!
//! Design rules (see README.md): no allocation, raw pointer+length FFI,
//! no Qt types across the boundary, `panic = "abort"` in release, and the
//! C++ implementations remain as the always-available fallback. Scalar
//! loops are written so LLVM auto-vectorizes them; explicit intrinsics are
//! a follow-up gated on benchmarks on the target machine (i3-5005U).

// Kernel modules (slice APIs; FFI shells live above).
pub mod kernels_alpha;
pub mod kernels_brush_mask;
pub mod kernels_composite_cheap;
pub mod kernels_dabfx;
pub mod kernels_mask;
pub mod kernels_mix_dither;
pub mod kernels_over;
pub mod kernels_scale;
pub mod kernels_scaler;
pub mod kernels_tile;

// ---------------------------------------------------------------------------
// F32 -> U8 / U16 depth conversion
// Bit-exact replica of KoColorSpaceMaths<float, quint8/quint16>::scaleToA:
// clamp(v * MAX, 0, MAX), then trunc(x + 0.5). One documented divergence:
// NaN input maps to 0 here (Rust saturating `as` cast); the C++ behaviour
// for NaN is effectively undefined.
// ---------------------------------------------------------------------------

#[inline]
fn conv_f32_to_u8_elem(v: f32) -> u8 {
    let x = v * 255.0;
    if !(x > 0.0) {
        0
    } else if x >= 255.0 {
        255
    } else {
        (x + 0.5) as u8
    }
}

#[inline]
fn conv_f32_to_u16_elem(v: f32) -> u16 {
    let x = v * 65535.0;
    if !(x > 0.0) {
        0
    } else if x >= 65535.0 {
        65535
    } else {
        (x + 0.5) as u16
    }
}

fn conv_f32_to_u8(src: &[f32], dst: &mut [u8]) {
    debug_assert_eq!(src.len(), dst.len());
    for (d, &v) in dst.iter_mut().zip(src.iter()) {
        *d = conv_f32_to_u8_elem(v);
    }
}

fn conv_f32_to_u16(src: &[f32], dst: &mut [u16]) {
    debug_assert_eq!(src.len(), dst.len());
    for (d, &v) in dst.iter_mut().zip(src.iter()) {
        *d = conv_f32_to_u16_elem(v);
    }
}

/// # Safety
/// `src` must be readable for `n` f32 elements and `dst` writable for `n`
/// u8 elements; the buffers must not overlap.
#[no_mangle]
pub unsafe extern "C" fn krita_px_f32_to_u8(src: *const f32, dst: *mut u8, n: usize) {
    if src.is_null() || dst.is_null() || n == 0 {
        return;
    }
    let s = &*std::slice::from_raw_parts(src, n);
    let d = &mut *std::slice::from_raw_parts_mut(dst, n);
    conv_f32_to_u8(s, d);
}

/// # Safety
/// `src` must be readable for `n` f32 elements and `dst` writable for `n`
/// u16 elements; the buffers must not overlap.
#[no_mangle]
pub unsafe extern "C" fn krita_px_f32_to_u16(src: *const f32, dst: *mut u16, n: usize) {
    if src.is_null() || dst.is_null() || n == 0 {
        return;
    }
    let s = &*std::slice::from_raw_parts(src, n);
    let d = &mut *std::slice::from_raw_parts_mut(dst, n);
    conv_f32_to_u16(s, d);
}

// ---------------------------------------------------------------------------
// Composite "Over", RGBA8
// Replicates the semantics of KoOptimizedCompositeOpOver32 (scalar form):
//   sa = srcA * opacity * (mask / 255)          (mask optional)
//   blend = sa/255            if dstA == 255
//         = 1                 if dstA == 0
//         = sa / newA         otherwise, newA = dstA + (255-dstA)*sa/255
//   dstRGB = blend*(srcRGB-dstRGB) + dstRGB
//   dstA   = sa if dstA == 0 else newA
// Rounding is to-nearest (the C++ xsimd path uses nearbyint).
// channel_mask bit i (R=1,G=2,B=4,A=8) enables that channel; the C++
// wrapper only calls this kernel for channel_mask == 0xF initially.
// ---------------------------------------------------------------------------

#[inline]
fn over_pixel(src: &[u8], dst: &mut [u8], mask: Option<u8>, opacity: f32, channel_mask: u8) {
    let mask_factor = match mask {
        Some(m) => m as f32 / 255.0,
        None => 1.0,
    };
    let sa = src[3] as f32 * opacity * mask_factor;
    if !(sa > 0.0) {
        return;
    }
    let dst_a = dst[3] as f32;
    let (blend, new_a) = if dst_a >= 255.0 {
        (sa / 255.0, 255.0)
    } else if dst_a <= 0.0 {
        (1.0, sa)
    } else {
        let na = dst_a + (255.0 - dst_a) * sa / 255.0;
        (sa / na, na)
    };
    for c in 0..3 {
        if channel_mask & (1u8 << c) != 0 {
            let s = src[c] as f32;
            let d = dst[c] as f32;
            let v = blend * (s - d) + d;
            dst[c] = v.round().clamp(0.0, 255.0) as u8;
        }
    }
    if channel_mask & 8 != 0 {
        dst[3] = new_a.round().clamp(0.0, 255.0) as u8;
    }
}

fn over_rgba8(
    src: &[u8],
    dst: &mut [u8],
    mask: Option<&[u8]>,
    cols: usize,
    rows: usize,
    src_stride: usize,
    dst_stride: usize,
    mask_stride: usize,
    opacity: f32,
    channel_mask: u8,
) {
    let opacity = opacity.clamp(0.0, 1.0);
    for row in 0..rows {
        let s_row = &src[row * src_stride..row * src_stride + cols * 4];
        let d_row = &mut dst[row * dst_stride..row * dst_stride + cols * 4];
        let m_row: Option<&[u8]> = mask.map(|m| &m[row * mask_stride..row * mask_stride + cols]);
        for col in 0..cols {
            let m = m_row.map(|r| r[col]);
            over_pixel(
                &s_row[col * 4..col * 4 + 4],
                &mut d_row[col * 4..col * 4 + 4],
                m,
                opacity,
                channel_mask,
            );
        }
    }
}

/// # Safety
/// `src`/`dst` must be readable/writable for `rows` rows of `cols` RGBA8
/// pixels at the given byte strides; `mask` (if non-null) for `rows` rows of
/// `cols` bytes at `mask_stride`. `src` and `dst` must not overlap.
#[no_mangle]
pub unsafe extern "C" fn krita_px_over_rgba8(
    src: *const u8,
    dst: *mut u8,
    mask: *const u8,
    cols: u32,
    rows: u32,
    src_stride: i32,
    dst_stride: i32,
    mask_stride: i32,
    opacity: f32,
    channel_mask: u8,
) {
    if src.is_null() || dst.is_null() || cols == 0 || rows == 0 {
        return;
    }
    let (cols, rows) = (cols as usize, rows as usize);
    let src_stride = src_stride as usize;
    let dst_stride = dst_stride as usize;
    let s_len = src_stride * (rows - 1) + cols * 4;
    let d_len = dst_stride * (rows - 1) + cols * 4;
    let s = &*std::slice::from_raw_parts(src, s_len);
    let d = &mut *std::slice::from_raw_parts_mut(dst, d_len);
    let m: Option<&[u8]> = if mask.is_null() {
        None
    } else {
        let m_len = (mask_stride as usize) * (rows - 1) + cols;
        Some(&*std::slice::from_raw_parts(mask, m_len))
    };
    over_rgba8(s, d, m, cols, rows, src_stride, dst_stride, mask_stride as usize, opacity, channel_mask);
}

// ---------------------------------------------------------------------------
// Two-array weighted mix, RGBA8 (KoMixColorsOpImpl::mixTwoColorArrays)
// C++ precomputes wB = round(clamp(weight,0,1)*255), wA = 255 - wB.
// Per pixel: tC = aC*(aA*wA) + bC*(bA*wB); tA = aA*wA + bA*wB;
// dstC = clamp((tC + tA/2) / tA); dstA = (tA + 127) / 255; tA==0 -> zeros.
// ---------------------------------------------------------------------------

fn mix_two_rgba8(a: &[u8], b: &[u8], dst: &mut [u8], weight_b_x255: u16) {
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

/// # Safety
/// All three buffers must hold at least `n_pixels * 4` bytes; `dst` must not
/// overlap `a` or `b`.
#[no_mangle]
pub unsafe extern "C" fn krita_px_mix_two_rgba8(
    a: *const u8,
    b: *const u8,
    dst: *mut u8,
    n_pixels: usize,
    weight_b_x255: u16,
) {
    if a.is_null() || b.is_null() || dst.is_null() || n_pixels == 0 {
        return;
    }
    let n = n_pixels * 4;
    let sa = &*std::slice::from_raw_parts(a, n);
    let sb = &*std::slice::from_raw_parts(b, n);
    let sd = &mut *std::slice::from_raw_parts_mut(dst, n);
    mix_two_rgba8(sa, sb, sd, weight_b_x255);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f32_to_u8_values() {
        let src = [0.0f32, 0.5, 1.0, -1.0, 2.0, f32::NAN];
        let mut dst = [0u8; 6];
        conv_f32_to_u8(&src, &mut dst);
        assert_eq!(dst, [0, 128, 255, 0, 255, 0]);
    }

    #[test]
    fn f32_to_u16_values() {
        let src = [0.0f32, 0.5, 1.0, 2.0];
        let mut dst = [0u16; 4];
        conv_f32_to_u16(&src, &mut dst);
        assert_eq!(dst, [0, 32768, 65535, 65535]);
    }

    #[test]
    fn over_opaque_src_wins() {
        let src = [255u8, 0, 0, 255];
        let mut dst = [0u8, 0, 255, 255];
        over_rgba8(&src, &mut dst, None, 1, 1, 4, 4, 0, 1.0, 0xF);
        assert_eq!(dst, [255, 0, 0, 255]);
    }

    #[test]
    fn over_half_opacity_on_opaque() {
        let src = [255u8, 0, 0, 255];
        let mut dst = [0u8, 0, 255, 255];
        over_rgba8(&src, &mut dst, None, 1, 1, 4, 4, 0, 0.5, 0xF);
        assert_eq!(dst, [128, 0, 128, 255]);
    }

    #[test]
    fn over_transparent_dst() {
        let src = [10u8, 20, 30, 128];
        let mut dst = [0u8, 0, 0, 0];
        over_rgba8(&src, &mut dst, None, 1, 1, 4, 4, 0, 1.0, 0xF);
        assert_eq!(dst, [10, 20, 30, 128]);
    }

    #[test]
    fn mix_two_endpoints() {
        let a = [200u8, 100, 50, 255];
        let b = [0u8, 0, 255, 255];
        let mut dst = [0u8; 4];
        mix_two_rgba8(&a, &b, &mut dst, 0);
        assert_eq!(dst, a);
        mix_two_rgba8(&a, &b, &mut dst, 255);
        assert_eq!(dst, b);
    }

    #[test]
    fn mix_two_zero_alpha() {
        let a = [9u8, 9, 9, 0];
        let b = [7u8, 7, 7, 0];
        let mut dst = [5u8; 4];
        mix_two_rgba8(&a, &b, &mut dst, 128);
        assert_eq!(dst, [0, 0, 0, 0]);
    }

    #[test]
    fn ffi_null_is_noop() {
        unsafe {
            krita_px_f32_to_u8(std::ptr::null(), std::ptr::null_mut(), 0);
            krita_px_over_rgba8(
                std::ptr::null(), std::ptr::null_mut(), std::ptr::null(),
                0, 0, 0, 0, 0, 1.0, 0xF,
            );
        }
    }
}
