//! Physically-based optical building blocks for Vitrum's Liquid Glass shader:
//! Schlick Fresnel grazing reflectance and Beer-Lambert volumetric absorption.

#[inline]
fn finite_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() { v } else { fallback }
}

/// Computes normal-incidence dielectric reflectance `F0 = ((ior - 1) / (ior + 1))^2`.
///
/// Typical glass (`ior = 1.5`) yields `F0 = 0.04`; water (`ior = 1.333`) yields `F0 ~ 0.02`.
#[must_use]
pub fn ior_to_f0(ior: f32) -> f32 {
    let ior = finite_or(ior, 1.5).clamp(1.0, 4.0);
    let ratio = (ior - 1.0) / (ior + 1.0);
    ratio * ratio
}

/// Computes Schlick's Fresnel reflectance approximation `F0 + (1 - F0) * (1 - cos_theta)^5`.
#[must_use]
pub fn fresnel_schlick(cos_theta: f32, ior: f32) -> f32 {
    let f0 = ior_to_f0(ior);
    let c = finite_or(cos_theta, 1.0).clamp(0.0, 1.0);
    f0 + (1.0 - f0) * (1.0 - c).powi(5)
}

/// Computes per-channel Beer-Lambert volumetric transmittance `exp(-absorption * thickness)`.
#[must_use]
pub fn beer_lambert_transmittance(absorption: [f32; 3], thickness: f32) -> [f32; 3] {
    let t = finite_or(thickness, 0.0).clamp(0.0, 32.0);
    [
        (-finite_or(absorption[0], 0.0).clamp(0.0, 16.0) * t).exp(),
        (-finite_or(absorption[1], 0.0).clamp(0.0, 16.0) * t).exp(),
        (-finite_or(absorption[2], 0.0).clamp(0.0, 16.0) * t).exp(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ior_and_schlick_fresnel_match_physical_bounds() {
        assert!((ior_to_f0(1.5) - 0.04).abs() < 1e-5);
        assert!((fresnel_schlick(1.0, 1.5) - 0.04).abs() < 1e-5);
        assert!((fresnel_schlick(0.0, 1.5) - 1.0).abs() < 1e-5);
        // Non-finite inputs clamp cleanly without NaN.
        assert!(fresnel_schlick(f32::NAN, f32::INFINITY).is_finite());
    }

    #[test]
    fn beer_lambert_attenuates_monotonically_with_thickness() {
        let thin = beer_lambert_transmittance([0.2, 0.5, 1.0], 0.2);
        let thick = beer_lambert_transmittance([0.2, 0.5, 1.0], 2.0);
        assert_eq!(beer_lambert_transmittance([0.5; 3], 0.0), [1.0, 1.0, 1.0]);
        for i in 0..3 {
            assert!(thick[i] < thin[i]);
            assert!(thick[i] > 0.0);
        }
        assert!(beer_lambert_transmittance([f32::NAN, -1.0, 0.5], f32::NAN)[0].is_finite());
    }
}
