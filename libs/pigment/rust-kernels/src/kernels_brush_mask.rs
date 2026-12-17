//! Brush mask row generators (slice API, no FFI shell).
//! Mirrors libs/image/kis_brush_mask_processor_factories.cpp:
//! - circle fade: `n * (normFade - 1) / (normFade - n)`, 0 inside (norm<1)
//! - gauss: `0.5 * (erf(dist + center) - erf(dist - center))`
//! The Gauss path here uses the Abramowitz & Stegun 7.1.26 erf approximation
//! (max abs error ~1.5e-7) instead of libm erf: document/bench before wiring.

/// A&S 7.1.26 approximation of erf(x).
pub fn erf_approx(x: f32) -> f32 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let poly = ((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
        + 0.254829592;
    sign * (1.0 - poly * t * (-x * x).exp())
}

/// Circle fade row. `norm_sq` is squared normalised distance per pixel.
pub fn circle_row_alpha(norm_sq: &[f32], fade_n: f32, out: &mut [f32]) {
    for (o, &m) in out.iter_mut().zip(norm_sq.iter()) {
        *o = if m < 1.0 {
            0.0
        } else if (m - fade_n).abs() < f32::EPSILON {
            1.0
        } else {
            let v = fade_n * (m - 1.0) / (m - fade_n);
            v.clamp(0.0, 1.0)
        };
    }
}

/// Gauss fade row: 0.5*(erf((d+c)/sigma) - erf((d-c)/sigma)).
pub fn gauss_row_alpha(dist: &[f32], center: f32, sigma: f32, out: &mut [f32]) {
    let s = if sigma > 0.0 { sigma } else { 1.0 };
    for (o, &d) in out.iter_mut().zip(dist.iter()) {
        *o = (0.5 * (erf_approx((d + center) / s) - erf_approx((d - center) / s))).clamp(0.0, 1.0);
    }
}

/// 1D radial profile for a round dab (centre = 1, edge = 0, smoothstep fade).
/// `fade` is the fraction of the radius that stays fully opaque (0..=1).
pub fn radial_dab_profile(diameter: usize, fade: f32, out: &mut [f32]) {
    if diameter == 0 {
        return;
    }
    let r = diameter as f32 / 2.0;
    let inner = (1.0 - fade.clamp(0.0, 1.0)).max(0.0);
    for (i, o) in out.iter_mut().enumerate().take(diameter) {
        let d = ((i as f32 + 0.5) - r).abs() / r;
        *o = if d <= inner {
            1.0
        } else if d >= 1.0 {
            0.0
        } else {
            let t = (1.0 - d) / (1.0 - inner).max(f32::EPSILON);
            t * t * (3.0 - 2.0 * t)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erf_matches_known_values() {
        assert!((erf_approx(0.0)).abs() < 1e-6);
        assert!((erf_approx(1.0) - 0.8427008).abs() < 2e-6);
        assert!((erf_approx(-2.0) + 0.9953223).abs() < 2e-6);
    }

    #[test]
    fn circle_inner_zero_outer_monotone() {
        let m = [0.5f32, 0.99, 1.0, 1.2, 1.5, 2.0];
        let mut out = [0f32; 6];
        circle_row_alpha(&m, 0.5, &mut out);
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], 0.0);
        for w in out.windows(2).skip(1) {
            assert!(w[0] <= w[1] + 1e-6, "{out:?}");
        }
        assert!(out.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn gauss_peak_centre_and_symmetric() {
        let d = [-2.0f32, -1.0, 0.0, 1.0, 2.0];
        let mut out = [0f32; 5];
        gauss_row_alpha(&d, 1.0, 1.0, &mut out);
        assert!(out[2] > out[1] && out[2] > out[3]);
        assert!((out[0] - out[4]).abs() < 1e-5);
        assert!((out[1] - out[3]).abs() < 1e-5);
    }

    #[test]
    fn profile_symmetric_and_monotone_to_edge() {
        let mut out = [0f32; 9];
        radial_dab_profile(9, 0.5, &mut out);
        for i in 0..4 {
            assert!((out[i] - out[8 - i]).abs() < 1e-6);
        }
        assert!(out[4] > out[0]);
        // outermost pixel centre is still inside the radius for odd diameters
        assert!(out[0] < 0.2, "edge alpha {}", out[0]);
    }
}
