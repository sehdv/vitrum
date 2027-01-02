//! Perceptual OKLab color space conversions for vivid, mud-free glass tint interpolation.

/// Perceptual OKLab color (`L` in `0..=1`, `a`/`b` chromaticity axes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

/// Converts an sRGB triple (`0.0..=1.0`) to perceptual [`Oklab`].
#[must_use]
pub fn srgb_to_oklab(rgb: [f32; 3]) -> Oklab {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);

    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();

    Oklab {
        l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    }
}

/// Converts an [`Oklab`] color back to clamped sRGB (`0.0..=1.0`).
#[must_use]
pub fn oklab_to_srgb(c: Oklab) -> [f32; 3] {
    let l_ = c.l + 0.396_337_78 * c.a + 0.215_803_76 * c.b;
    let m_ = c.l - 0.105_561_346 * c.a - 0.063_854_17 * c.b;
    let s_ = c.l - 0.089_484_18 * c.a - 1.291_485_5 * c.b;

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s;
    let g = -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s;

    [linear_to_srgb(r), linear_to_srgb(g), linear_to_srgb(b)]
}

/// Interpolates two sRGB colors smoothly in perceptual OKLab space (avoids muddy gray midpoints).
#[must_use]
pub fn mix_srgb_oklab(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let oa = srgb_to_oklab(a);
    let ob = srgb_to_oklab(b);
    oklab_to_srgb(Oklab {
        l: oa.l + (ob.l - oa.l) * t,
        a: oa.a + (ob.a - oa.a) * t,
        b: oa.b + (ob.b - oa.b) * t,
    })
}

#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = if c.is_finite() {
        c.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub(crate) fn linear_to_srgb(c: f32) -> f32 {
    let c = if c.is_finite() {
        c.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklab_round_trips_primary_srgb_colors() {
        for rgb in [
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.9, 0.2, 0.15],
            [0.1, 0.75, 0.4],
            [0.15, 0.35, 0.95],
        ] {
            let rt = oklab_to_srgb(srgb_to_oklab(rgb));
            for i in 0..3 {
                assert!(
                    (rt[i] - rgb[i]).abs() < 0.005,
                    "round trip mismatch for {rgb:?}: got {rt:?}"
                );
            }
        }
    }

    #[test]
    fn mix_srgb_oklab_preserves_endpoints_and_handles_nan() {
        let a = [0.1, 0.2, 0.9];
        let b = [0.9, 0.3, 0.1];
        let m0 = mix_srgb_oklab(a, b, 0.0);
        let m1 = mix_srgb_oklab(a, b, 1.0);
        let m_nan = mix_srgb_oklab(a, b, f32::NAN);
        assert!((m0[2] - 0.9).abs() < 0.01);
        assert!((m1[0] - 0.9).abs() < 0.01);
        assert!((m_nan[2] - 0.9).abs() < 0.01);
    }
}
