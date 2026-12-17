//! Cheap separable blend modes for RGBA8 (slice API, no FFI shell).
//! Functor math follows the mathematical definition of each mode
//! (KoCompositeOpFunctions.h: cfMultiply/cfScreen/cfDarkenOnly/...).
//! Integer-space C++ arithmetic may differ by +-1: golden-test against the
//! C++ path before wiring.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CheapOp {
    Multiply,
    Screen,
    Darken,
    Lighten,
    Difference,
    Addition,
    Subtract,
    LinearBurn,
    GrainMerge,
    GrainExtract,
    Overlay,
    HardLight,
    Xor,
    And,
    Or,
}

#[inline]
fn functor(op: CheapOp, s: u8, d: u8) -> u8 {
    let s = s as i32;
    let d = d as i32;
    let v = match op {
        CheapOp::Multiply => s * d / 255,
        CheapOp::Screen => 255 - (255 - s) * (255 - d) / 255,
        CheapOp::Darken => s.min(d),
        CheapOp::Lighten => s.max(d),
        CheapOp::Difference => (s - d).abs(),
        CheapOp::Addition => s + d,
        CheapOp::Subtract => d - s,
        CheapOp::LinearBurn => d + s - 255,
        CheapOp::GrainMerge => d + s - 128,
        CheapOp::GrainExtract => d - s + 128,
        CheapOp::Overlay => {
            if d <= 127 {
                2 * s * d / 255
            } else {
                255 - 2 * (255 - s) * (255 - d) / 255
            }
        }
        CheapOp::HardLight => {
            if s <= 127 {
                2 * s * d / 255
            } else {
                255 - 2 * (255 - s) * (255 - d) / 255
            }
        }
        CheapOp::Xor => s ^ d,
        CheapOp::And => s & d,
        CheapOp::Or => s | d,
    };
    v.clamp(0, 255) as u8
}

/// Composite `src` over `dst` using a cheap blend mode.
/// `opacity_x255` is 0..=255; alpha merge follows the Over math.
pub fn composite_cheap_u8(op: CheapOp, src: &[u8], dst: &mut [u8], n_pixels: usize, opacity_x255: u16) {
    let n = n_pixels.min(src.len() / 4).min(dst.len() / 4);
    let op255 = opacity_x255.min(255) as u32;
    for i in 0..n {
        let o = i * 4;
        let sa = src[o + 3] as u32 * op255 / 255;
        if sa == 0 {
            continue;
        }
        let da = dst[o + 3] as u32;
        let na = da + (255 - da) * sa / 255;
        if na == 0 {
            continue;
        }
        let blend = sa * 255 / na;
        for c in 0..3 {
            let f = functor(op, src[o + c], dst[o + c]) as u32;
            let d = dst[o + c] as u32;
            dst[o + c] = ((f * blend + d * (255 - blend) + 127) / 255) as u8;
        }
        dst[o + 3] = na as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(op: CheapOp, src: [u8; 4], mut dst: [u8; 4]) -> [u8; 4] {
        composite_cheap_u8(op, &src, &mut dst, 1, 255);
        dst
    }

    #[test]
    fn opacity_zero_noop() {
        let src = [200, 100, 50, 255];
        let mut dst = [1, 2, 3, 255];
        composite_cheap_u8(CheapOp::Multiply, &src, &mut dst, 1, 0);
        assert_eq!(dst, [1, 2, 3, 255]);
    }

    #[test]
    fn transparent_src_noop() {
        assert_eq!(one(CheapOp::Screen, [200, 100, 50, 0], [1, 2, 3, 200]), [1, 2, 3, 200]);
    }

    #[test]
    fn multiply_and_screen_opaque() {
        assert_eq!(one(CheapOp::Multiply, [128, 0, 255, 255], [128, 255, 0, 255]), [64, 0, 0, 255]);
        assert_eq!(one(CheapOp::Screen, [128, 0, 255, 255], [128, 0, 0, 255]), [192, 0, 255, 255]);
    }

    #[test]
    fn min_max_modes() {
        assert_eq!(one(CheapOp::Darken, [10, 200, 50, 255], [100, 20, 60, 255]), [10, 20, 50, 255]);
        assert_eq!(one(CheapOp::Lighten, [10, 200, 50, 255], [100, 20, 60, 255]), [100, 200, 60, 255]);
    }
}
