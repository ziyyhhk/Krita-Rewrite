//! Normed float alpha-mask application to RGBA8 pixels (slice API).
//! Mirrors the mask helpers in KoColorSpaceTraits.h / KoAlphaMaskApplicator.h:
//! the mask only modulates the ALPHA channel; RGB is untouched (except the
//! fill variant, which writes the brush colour).
//!
//! Rounding: C++ mixes truncating scalar traits with nearbyint() in the
//! xsimd path; we use round-half-up ((x + 0.5) trunc) consistently and
//! document +-1 divergence from the truncating path.

#[inline]
fn scaled(a: u8, m: f32) -> u8 {
    let x = a as f32 * m.clamp(0.0, 1.0);
    (x + 0.5) as u8
}

/// Multiply each pixel's alpha by (1 - mask).
pub fn apply_inverse_alpha_f32_rgba8(pixels: &mut [u8], alpha: &[f32]) {
    let n = (pixels.len() / 4).min(alpha.len());
    for i in 0..n {
        let m = 1.0 - alpha[i];
        pixels[i * 4 + 3] = scaled(pixels[i * 4 + 3], m);
    }
}

/// Multiply each pixel's alpha by the mask.
pub fn apply_alpha_f32_rgba8(pixels: &mut [u8], alpha: &[f32]) {
    let n = (pixels.len() / 4).min(alpha.len());
    for i in 0..n {
        let m = alpha[i];
        pixels[i * 4 + 3] = scaled(pixels[i * 4 + 3], m);
    }
}

/// Write `brush_rgb` with alpha `brush_alpha * (1 - mask)`.
pub fn fill_inverse_alpha_f32_rgba8(pixels: &mut [u8], alpha: &[f32], brush_rgb: [u8; 3], brush_alpha: u8) {
    let n = (pixels.len() / 4).min(alpha.len());
    for i in 0..n {
        let o = i * 4;
        pixels[o] = brush_rgb[0];
        pixels[o + 1] = brush_rgb[1];
        pixels[o + 2] = brush_rgb[2];
        pixels[o + 3] = scaled(brush_alpha, 1.0 - alpha[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_mask_endpoints() {
        let mut px = [10u8, 20, 30, 200];
        apply_inverse_alpha_f32_rgba8(&mut px, &[0.0]);
        assert_eq!(px, [10, 20, 30, 200]);
        let mut px = [10u8, 20, 30, 200];
        apply_inverse_alpha_f32_rgba8(&mut px, &[1.0]);
        assert_eq!(px, [10, 20, 30, 0]);
        let mut px = [10u8, 20, 30, 200];
        apply_inverse_alpha_f32_rgba8(&mut px, &[0.5]);
        assert_eq!(px[3], 100);
        assert_eq!(&px[..3], &[10, 20, 30]);
    }

    #[test]
    fn fill_writes_colour() {
        let mut px = [0u8; 8];
        fill_inverse_alpha_f32_rgba8(&mut px, &[0.0, 1.0], [9, 8, 7], 255);
        assert_eq!(&px[..4], &[9, 8, 7, 255]);
        assert_eq!(&px[4..], &[9, 8, 7, 0]);
    }
}
