//! Simple per-pixel alpha operations on RGBA8 (slice API, no FFI shell).
//! - erase: dst alpha *= (1 - src alpha), RGB kept (KoCompositeOpErase).
//! - copy: plain byte copy (memcpy-equivalent; kept for API symmetry only -
//!   the C++ path should stay memcpy, Rust cannot beat libc).
//! AlphaDarken is intentionally NOT implemented here: its exact RGB/alpha
//! merge semantics must be read from KoCompositeOpAlphaDarkenParamsWrapper
//! first instead of guessed.

pub fn copy_rgba8(dst: &mut [u8], src: &[u8]) {
    let n = dst.len().min(src.len());
    dst[..n].copy_from_slice(&src[..n]);
}

pub fn erase_rgba8(dst: &mut [u8], src_alpha: &[u8]) {
    let n = (dst.len() / 4).min(src_alpha.len());
    for i in 0..n {
        let a = dst[i * 4 + 3] as u32 * (255 - src_alpha[i] as u32);
        dst[i * 4 + 3] = ((a + 127) / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_exact() {
        let src = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let mut dst = [0u8; 8];
        copy_rgba8(&mut dst, &src);
        assert_eq!(dst, src);
    }

    #[test]
    fn erase_endpoints_and_mid() {
        let mut px = [9u8, 8, 7, 200];
        erase_rgba8(&mut px, &[0]);
        assert_eq!(px[3], 200);
        let mut px = [9u8, 8, 7, 200];
        erase_rgba8(&mut px, &[255]);
        assert_eq!(px[3], 0);
        assert_eq!(&px[..3], &[9, 8, 7]);
        let mut px = [9u8, 8, 7, 200];
        erase_rgba8(&mut px, &[128]);
        assert_eq!(px[3], 100); // 200*127/255 ~= 99.6 -> 100
    }
}
