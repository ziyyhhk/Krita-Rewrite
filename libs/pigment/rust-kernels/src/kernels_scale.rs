//! Depth scaling kernels mirroring `KoColorSpaceMaths::scaleToA`.
//! C++: libs/pigment/KoColorSpaceMaths.h
//! - generic integer: `_Tdst(dst_compositetype(a) * unit_dst / unit_src)`
//!   -> quint16->quint8:  a * 255 / 65535 (== truncating a / 257)
//!   -> quint8->quint16:  a * 65535 / 255 (== a * 257, exact)
//! - float -> integer: `float2int(CLAMP(a * MAX, 0, MAX))`, float2int = trunc(x + 0.5)
//! - integer -> float: `KoLuts::Uint8ToFloat/Uint16ToFloat` (a / MAX)
//! NaN input maps to 0 here (saturating cast); the C++ result is undefined.

#[inline]
pub fn u16_to_u8(v: u16) -> u8 {
    (v as u32 * 255 / 65535) as u8
}

#[inline]
pub fn u8_to_u16(v: u8) -> u16 {
    (v as u32 * 65535 / 255) as u16
}

#[inline]
pub fn u8_to_f32(v: u8) -> f32 {
    v as f32 / 255.0
}

#[inline]
pub fn u16_to_f32(v: u16) -> f32 {
    v as f32 / 65535.0
}

#[inline]
fn float2int(x: f32) -> u32 {
    // x >= 0 after clamp; trunc(x + 0.5). NaN casts to 0 (saturating).
    (x + 0.5) as u32
}

#[inline]
pub fn f32_to_u8(v: f32) -> u8 {
    float2int((v * 255.0).clamp(0.0, 255.0)) as u8
}

#[inline]
pub fn f32_to_u16(v: f32) -> u16 {
    float2int((v * 65535.0).clamp(0.0, 65535.0)) as u16
}

pub fn u16_to_u8_slice(src: &[u16], dst: &mut [u8]) {
    for (d, &s) in dst.iter_mut().zip(src.iter()) {
        *d = u16_to_u8(s);
    }
}

pub fn u8_to_u16_slice(src: &[u8], dst: &mut [u16]) {
    for (d, &s) in dst.iter_mut().zip(src.iter()) {
        *d = u8_to_u16(s);
    }
}

pub fn f32_to_u8_slice(src: &[f32], dst: &mut [u8]) {
    let n = src.len().min(dst.len());
    let mut i = 0;
    while i + 8 <= n {
        for k in 0..8 {
            dst[i + k] = f32_to_u8(src[i + k]);
        }
        i += 8;
    }
    for k in i..n {
        dst[k] = f32_to_u8(src[k]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn u8_u16_roundtrip_identity() {
        for v in 0..=255u8 {
            assert_eq!(u16_to_u8(u8_to_u16(v)), v, "v={v}");
        }
    }

    #[test]
    fn u16_to_u8_known() {
        assert_eq!(u16_to_u8(0), 0);
        assert_eq!(u16_to_u8(65535), 255);
        assert_eq!(u16_to_u8(257), 1);
        assert_eq!(u16_to_u8(514), 2);
    }

    #[test]
    fn f32_boundaries() {
        assert_eq!(f32_to_u8(0.0), 0);
        assert_eq!(f32_to_u8(1.0), 255);
        assert_eq!(f32_to_u8(2.0), 255);
        assert_eq!(f32_to_u8(-1.0), 0);
        assert_eq!(f32_to_u8(f32::NAN), 0);
        assert_eq!(f32_to_u16(0.0), 0);
        assert_eq!(f32_to_u16(1.0), 65535);
        assert_eq!(f32_to_u16(f32::NAN), 0);
    }
}
