//! Per-dab effect kernels (slice API, no FFI shell).
//! - sharpness: exact port of KisSharpnessOption::applyThreshold
//!   (plugins/paintops/libpaintop/KisSharpnessOption.cpp); caller passes
//!   `tolerance = 255 - round(threshold * 255)`.
//! - texture normal mode: inferred semantics (alpha *= pattern scaled by
//!   strength) - golden-test against kis_texture_option.cpp before wiring.
//! - Halton indices: low-discrepancy sample positions for smudge dabs,
//!   written into a caller buffer (no allocation).

/// Exact port: threshold the alpha channel (soft range kept).
pub fn sharpness_threshold_rgba8(pixels: &mut [u8], tolerance: u8, softness: u8) {
    let soft = softness.min(100) as u32;
    let cut = (100 - soft) * tolerance as u32 / 100;
    for px in pixels.chunks_exact_mut(4) {
        let a = px[3];
        if a > tolerance {
            px[3] = 255;
        } else if a as u32 <= cut {
            px[3] = 0;
        }
    }
}

/// Multiply pixel alpha by (pattern alpha scaled by strength). RGB unchanged.
pub fn texture_mask_composite_rgba8(pixels: &mut [u8], pattern_alpha: &[u8], strength: u8) {
    let n = (pixels.len() / 4).min(pattern_alpha.len());
    let s = strength as u32;
    for i in 0..n {
        let factor = 255 - (255 - pattern_alpha[i] as u32) * s / 255;
        let a = pixels[i * 4 + 3] as u32;
        pixels[i * 4 + 3] = ((a * factor + 127) / 255) as u8;
    }
}

#[inline]
fn halton(mut k: u32, base: u32) -> f64 {
    let mut f = 1.0;
    let mut r = 0.0;
    while k > 0 {
        f /= base as f64;
        r += f * (k % base) as f64;
        k /= base;
    }
    r
}

/// Map the first `count` Halton(base) samples into pixel indices `0..n`.
/// Returns the number of indices written (0 if `n == 0`).
pub fn halton_sample_indices(n: usize, count: usize, base: u32, out: &mut [usize]) -> usize {
    if n == 0 || base < 2 {
        return 0;
    }
    let written = count.min(out.len());
    for (i, o) in out.iter_mut().enumerate().take(written) {
        let h = halton(i as u32 + 1, base);
        *o = ((h * n as f64) as usize).min(n - 1);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sharpness_boundaries() {
        // softness 0: cut == tolerance, so everything <= tolerance is cleared
        let mut px = [0u8, 0, 0, 200, 0, 0, 0, 100, 0, 0, 0, 10];
        sharpness_threshold_rgba8(&mut px, 128, 0);
        assert_eq!(px[3], 255); // above tolerance -> opaque
        assert_eq!(px[7], 0); // <= (100-0)*128/100 -> transparent
        assert_eq!(px[11], 0);
        // softness 100: cut == 0, the soft range is kept unchanged
        let mut px = [0u8, 0, 0, 200, 0, 0, 0, 100, 0, 0, 0, 10];
        sharpness_threshold_rgba8(&mut px, 128, 100);
        assert_eq!(px[3], 255);
        assert_eq!(px[7], 100);
        assert_eq!(px[11], 10);
    }

    #[test]
    fn texture_strength_endpoints() {
        let mut px = [1u8, 2, 3, 200];
        texture_mask_composite_rgba8(&mut px, &[128], 0);
        assert_eq!(px[3], 200);
        let mut px = [1u8, 2, 3, 200];
        texture_mask_composite_rgba8(&mut px, &[128], 255);
        assert_eq!(px[3], 100); // 200*128/255 rounded
        assert_eq!(&px[..3], &[1, 2, 3]);
    }

    #[test]
    fn halton_base2_first_values() {
        let mut out = [0usize; 4];
        let w = halton_sample_indices(8, 4, 2, &mut out);
        assert_eq!(w, 4);
        assert_eq!(out, [4, 2, 6, 1]); // 0.5, 0.25, 0.75, 0.125 of 8
        assert!(out.iter().all(|&v| v < 8));
    }
}
