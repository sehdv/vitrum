use vitrum::{FrostFade, GpuLiquid, LiquidParams};

const NAN: f32 = f32::NAN;
const INF: f32 = f32::INFINITY;

fn fade(start: [f32; 2], end: [f32; 2]) -> FrostFade {
    FrostFade { start, end }
}

fn with_fade(start: [f32; 2], end: [f32; 2]) -> LiquidParams {
    LiquidParams {
        frost_fade: Some(fade(start, end)),
        ..Default::default()
    }
}

fn all_finite(g: GpuLiquid) -> bool {
    (g.params.iter())
        .chain(&g.corner_radii)
        .chain(&g.fade)
        .all(|v| v.is_finite())
}

#[test]
fn defaults_and_their_packing() {
    let d = LiquidParams::default();
    assert_eq!(d.merge_px, 0.0);
    assert_eq!(d.merge_slots, u16::MAX);
    assert_eq!(d.lens_corner_power, 2.0);
    assert_eq!(d.corner_radii, None);
    assert_eq!(d.frost_fade, None);
    assert_eq!(d.presence, 1.0);
    assert_eq!(d.sanitized(), d);
    let g = d.to_gpu(0);
    assert_eq!(g.params, [0.0, 0.0, 2.0, 1.0]);
    assert_eq!(g.corner_radii, [-1.0; 4]);
    assert_eq!(g.fade, [0.0; 4]);
    assert_eq!(GpuLiquid::default(), g);
    assert_eq!(size_of::<GpuLiquid>(), 48);
}

#[test]
fn scalars_are_bounded_or_defaulted() {
    // input, merge_px, lens_corner_power, presence
    let table = [
        (NAN, 0.0, 2.0, 1.0),
        (INF, 0.0, 2.0, 1.0),
        (-INF, 0.0, 2.0, 1.0),
        (f32::MIN, 0.0, 2.0, 0.0),
        (-1.0, 0.0, 2.0, 0.0),
        (0.0, 0.0, 2.0, 0.0),
        (0.5, 0.5, 2.0, 0.5),
        (1.0, 1.0, 2.0, 1.0),
        (2.0, 2.0, 2.0, 1.0),
        (5.0, 5.0, 5.0, 1.0),
        (8.0, 8.0, 8.0, 1.0),
        (9.0, 9.0, 8.0, 1.0),
        (64.0, 64.0, 8.0, 1.0),
        (65.0, 64.0, 8.0, 1.0),
        (f32::MAX, 64.0, 8.0, 1.0),
    ];
    for (v, merge, power, presence) in table {
        let p = LiquidParams {
            merge_px: v,
            lens_corner_power: v,
            presence: v,
            merge_slots: 0x1234,
            ..Default::default()
        };
        let s = p.sanitized();
        assert_eq!(s.merge_px, merge, "merge {v}");
        assert_eq!(s.lens_corner_power, power, "power {v}");
        assert_eq!(s.presence, presence, "presence {v}");
        assert_eq!(s.merge_slots, 0x1234);
        assert_eq!(p.to_gpu(3).params, [merge, 3.0, power, presence], "{v}");
    }
}

#[test]
fn radii_are_bounded_per_corner_and_keep_order() {
    let table = [
        ([24.0, 24.0, 0.0, 24.0], [24.0, 24.0, 0.0, 24.0]),
        ([1.0, 2.0, 3.0, 4.0], [1.0, 2.0, 3.0, 4.0]),
        ([NAN, -1.0, INF, -INF], [0.0; 4]),
        (
            [4096.0, 4097.0, f32::MAX, 7.0],
            [4096.0, 4096.0, 4096.0, 7.0],
        ),
    ];
    for (input, want) in table {
        let p = LiquidParams {
            corner_radii: Some(input),
            ..Default::default()
        };
        assert_eq!(p.sanitized().corner_radii, Some(want), "{input:?}");
        assert_eq!(p.to_gpu(0).corner_radii, want, "{input:?}");
    }
}

#[test]
fn bad_fades_are_dropped_and_coordinates_clamped() {
    for bad in [NAN, INF, -INF] {
        for i in 0..4 {
            let mut c = [0.0, 0.0, 1.0, 1.0];
            c[i] = bad;
            let p = with_fade([c[0], c[1]], [c[2], c[3]]);
            assert_eq!(p.sanitized().frost_fade, None, "{c:?}");
            assert_eq!(p.to_gpu(0).fade, [0.0; 4], "{c:?}");
        }
    }
    // Too short, also when only the clamp makes the ends meet.
    for (start, end) in [
        ([0.3, 0.3], [0.3, 0.3]),
        ([0.0, 0.0], [0.0009, 0.0]),
        ([0.0, 0.0], [0.0006, 0.0006]),
        ([10.0, 0.0], [20.0, 0.0]),
        ([-9.0, -9.0], [-5.0, -4.0]),
    ] {
        let p = with_fade(start, end);
        assert_eq!(p.sanitized().frost_fade, None, "{start:?} {end:?}");
        assert_eq!(p.to_gpu(0).fade, [0.0; 4]);
    }
    let kept = with_fade([0.0, 0.0], [0.0011, 0.0]).sanitized();
    assert_eq!(kept.frost_fade, Some(fade([0.0, 0.0], [0.0011, 0.0])));
    let clamped = with_fade([-9.0, 0.5], [f32::MAX, 4.0]).sanitized();
    assert_eq!(clamped.frost_fade, Some(fade([-4.0, 0.5], [4.0, 4.0])));
}

#[test]
fn packed_gradient_runs_from_zero_at_start_to_one_at_end() {
    for (start, end) in [
        ([0.5, 0.0], [0.5, 1.0]),
        ([0.0, 0.5], [1.0, 0.5]),
        ([0.0, 0.0], [1.0, 1.0]),
        ([0.8, 0.9], [0.2, 0.1]),
        ([-4.0, -4.0], [4.0, 4.0]),
    ] {
        let [sx, sy, gx, gy] = with_fade(start, end).to_gpu(0).fade;
        assert_eq!([sx, sy], start);
        let t = |p: [f32; 2]| (p[0] - sx) * gx + (p[1] - sy) * gy;
        let mid = [(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0];
        for (p, want) in [(start, 0.0), (mid, 0.5), (end, 1.0)] {
            assert!((t(p) - want).abs() < 1e-5, "{start:?} {end:?} {p:?}");
        }
    }
    let g = with_fade([0.0, 0.25], [0.0, 0.75]).to_gpu(0);
    assert_eq!(g.fade, [0.0, 0.25, 0.0, 2.0]);
}

#[test]
fn mask_comes_from_the_argument_only() {
    for (mask, want) in [
        (0, 0.0),
        (1, 1.0),
        (0x8000, 32768.0),
        (0xFFFF, 65535.0),
        (0x1_0005, 5.0),
        (u32::MAX, 65535.0),
    ] {
        for merge_slots in [0, 7, u16::MAX] {
            let p = LiquidParams {
                merge_slots,
                ..Default::default()
            };
            assert_eq!(p.to_gpu(mask).params[1], want, "{mask:#x}");
        }
    }
}

#[test]
fn hostile_values_never_reach_the_shader() {
    let hostile = [
        NAN,
        INF,
        -INF,
        f32::MAX,
        f32::MIN,
        f32::MIN_POSITIVE,
        1e-45,
        -0.0,
        0.0,
        0.001,
        1.0,
        -4.0,
        4.0,
        1e9,
    ];
    for a in hostile {
        for b in hostile {
            for c in hostile {
                for d in hostile {
                    let p = LiquidParams {
                        merge_px: a,
                        lens_corner_power: b,
                        presence: c,
                        corner_radii: Some([a, b, c, d]),
                        frost_fade: Some(fade([a, b], [c, d])),
                        ..Default::default()
                    };
                    let s = p.sanitized();
                    assert_eq!(s.sanitized(), s, "{p:?}");
                    assert!(all_finite(p.to_gpu(u32::MAX)), "{p:?}");
                    assert_eq!(p.to_gpu(9), s.to_gpu(9), "{p:?}");
                }
            }
        }
    }
}

/// Raw bit patterns from a fixed xorshift, half of them folded into a small
/// range so that in-bounds values and near-misses are as common as wild ones.
fn next(seed: &mut u64) -> f32 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    if *seed & 1 == 0 {
        f32::from_bits((*seed >> 16) as u32)
    } else {
        ((*seed >> 16) % 2_000_001) as f32 / 100_000.0 - 10.0
    }
}

#[test]
fn random_bit_patterns_always_land_in_the_documented_ranges() {
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let (mut cases, mut fades) = (0, 0);
    for _ in 0..200_000 {
        let v: [f32; 11] = std::array::from_fn(|_| next(&mut seed));
        let p = LiquidParams {
            merge_px: v[0],
            lens_corner_power: v[1],
            presence: v[2],
            corner_radii: Some([v[3], v[4], v[5], v[6]]),
            frost_fade: Some(fade([v[7], v[8]], [v[9], v[10]])),
            ..Default::default()
        };
        let s = p.sanitized();
        assert_eq!(s.sanitized(), s, "{v:?}");
        let g = p.to_gpu(seed as u32);
        assert!(all_finite(g), "{v:?}");
        let [merge, mask, power, presence] = g.params;
        assert!((0.0..=64.0).contains(&merge), "{v:?}");
        assert!(mask.fract() == 0.0 && (0.0..=65535.0).contains(&mask));
        assert!((2.0..=8.0).contains(&power), "{v:?}");
        assert!((0.0..=1.0).contains(&presence), "{v:?}");
        assert!(g.corner_radii.iter().all(|r| (0.0..=4096.0).contains(r)));
        let [sx, sy, gx, gy] = g.fade;
        if let Some(f) = s.frost_fade {
            fades += 1;
            assert_eq!([sx, sy], f.start);
            // Never all zero (that reads as no gradient), never steeper than 1 / 0.001.
            let len = gx.hypot(gy);
            assert!(len > 0.08 && len < 1000.01, "{v:?} {len}");
            let t = (f.end[0] - sx) * gx + (f.end[1] - sy) * gy;
            assert!((t - 1.0).abs() < 1e-5, "{v:?} {t}");
        } else {
            assert_eq!(g.fade, [0.0; 4], "{v:?}");
        }
        cases += 1;
    }
    assert_eq!(cases, 200_000);
    assert!(fades > 20_000, "only {fades} fades kept");
}

#[test]
fn the_shortest_fade_is_the_same_in_every_direction_and_place() {
    let mut cases = 0;
    for start in [[0.0, 0.0], [0.5, 0.5], [3.9, -3.9], [-3.9, 3.9]] {
        for degrees in (0..360).step_by(15) {
            let (sin, cos) = (degrees as f32).to_radians().sin_cos();
            for (length, keep) in [(0.0009, false), (0.0011, true), (0.5, true)] {
                let end = [start[0] + cos * length, start[1] + sin * length];
                let s = with_fade(start, end).sanitized();
                // Coordinates past the documented -4..4 are clamped.
                let want = keep.then(|| fade(start, end.map(|v| v.clamp(-4.0, 4.0))));
                assert_eq!(s.frost_fade, want, "{start:?} {degrees} {length}");
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 4 * 24 * 3);
}
