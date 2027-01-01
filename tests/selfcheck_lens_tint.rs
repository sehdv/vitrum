//! A broken tint must not reach the GPU, where a merged group would carry it into a neighbour.

use vitrum::{GpuLens, LensBank, LensSpec, MAX_LENSES};

const FINE: [f32; 4] = [0.2, 0.7, 0.3, 0.6];
const PATHS: [&str; 3] = ["set_snapped", "set new", "set retarget"];

fn spec(x: f32, tint: [f32; 4]) -> LensSpec {
    let mut spec = LensSpec::capsule(x, 20.0, 80.0, 32.0);
    spec.tint_rgba = tint;
    spec
}

/// Lens 0 with `spec`, entered by `path`, beside a fine lens 1; both fully faded in.
fn pack(path: &str, spec_0: LensSpec) -> [GpuLens; 2] {
    let mut bank = LensBank::new();
    match path {
        "set_snapped" => bank.set_snapped(0, Some(spec_0)),
        "set new" => bank.set(0, Some(spec_0)),
        _ => {
            bank.set_snapped(0, Some(spec(spec_0.x, FINE)));
            bank.set(0, Some(spec_0));
        }
    }
    bank.set_snapped(1, Some(spec(100.0, FINE)));
    for _ in 0..120 {
        bank.step(1.0 / 60.0);
    }
    let (gpu, count) = bank.pack_gpu();
    assert_eq!(count, 2, "{path}");
    [gpu[0], gpu[1]]
}

fn bits(tint: [f32; 4]) -> [u32; 4] {
    tint.map(f32::to_bits)
}

/// Lens 0 must pack `want`; its shape and its neighbour must be those of a fine tint.
fn check(tint: [f32; 4], want: [f32; 4]) {
    for path in PATHS {
        let [got, neighbour] = pack(path, spec(0.0, tint));
        let [clean, clean_neighbour] = pack(path, spec(0.0, FINE));
        assert_eq!(bits(got.tint), bits(want), "{path} {tint:?}");
        assert_eq!(
            (got.rect, got.params),
            (clean.rect, clean.params),
            "{path} {tint:?}"
        );
        assert_eq!(neighbour, clean_neighbour, "{path} {tint:?}");
    }
}

#[test]
fn a_part_that_is_not_finite_leaves_the_lens_untinted() {
    for bad in [f32::NAN, -f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for channel in 0..4 {
            let mut tint = FINE;
            tint[channel] = bad;
            check(tint, [0.0; 4]);
        }
        check([bad; 4], [0.0; 4]);
    }
    // One part that is not finite wins over parts that only need clamping.
    check([2.0, -1.0, f32::NAN, 1e30], [0.0; 4]);
}

#[test]
fn a_finite_part_is_clamped_on_its_own() {
    for (bad, want) in [
        (1e30, 1.0),
        (-1e30, 0.0),
        (f32::MAX, 1.0),
        (f32::MIN, 0.0),
        (1.5, 1.0),
        (1.0 + f32::EPSILON, 1.0),
        (-0.5, 0.0),
        (-f32::MIN_POSITIVE, 0.0),
    ] {
        for channel in 0..4 {
            let mut tint = FINE;
            tint[channel] = bad;
            let mut clamped = FINE;
            clamped[channel] = want;
            check(tint, clamped);
        }
    }
}

#[test]
fn a_tint_in_range_arrives_bit_for_bit() {
    for tint in [
        [0.0; 4],
        [-0.0; 4],
        [1.0; 4],
        FINE,
        [
            f32::MIN_POSITIVE,
            f32::from_bits(1),
            1.0 - f32::EPSILON,
            0.3,
        ],
    ] {
        check(tint, tint);
    }
}

#[test]
fn with_tint_follows_the_same_rule() {
    for (given, want) in [
        ([f32::INFINITY, 0.5, 0.5, 0.5], [0.0; 4]),
        ([0.5, f32::NEG_INFINITY, 0.5, 0.5], [0.0; 4]),
        ([0.5, 0.5, f32::NAN, 0.5], [0.0; 4]),
        ([0.5, 0.5, 0.5, f32::INFINITY], [0.0; 4]),
        ([2.0, -1.0, 1e30, 0.4], [1.0, 0.0, 1.0, 0.4]),
        (FINE, FINE),
    ] {
        let [r, g, b, a] = given;
        let lens = LensSpec::capsule(0.0, 20.0, 80.0, 32.0).with_tint(r, g, b, a);
        assert_eq!(bits(lens.tint_rgba), bits(want), "{given:?}");
    }
}

/// The rule worked out on the bit patterns, without the float functions under test.
fn ruled(tint: [f32; 4]) -> [u32; 4] {
    let raw = bits(tint);
    if raw.iter().any(|b| b & 0x7f80_0000 == 0x7f80_0000) {
        return [0; 4];
    }
    raw.map(|b| match b {
        0x8000_0000 => b,
        _ if b >> 31 == 1 => 0,
        _ => b.min(1.0_f32.to_bits()),
    })
}

#[test]
fn any_bit_pattern_in_any_slot_after_any_history_follows_the_rule() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = move |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let edges = [
        0.0,
        -0.0,
        1.0,
        0.5,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -1.0,
    ];
    let mut bank = LensBank::new();
    // What each slot was last given; a slot told to go keeps its tint while it fades.
    let mut last = [None::<[f32; 4]>; MAX_LENSES];
    let (mut checked, mut zeroed, mut kept) = (0, 0, 0);
    for round in 0..20_000 {
        let slot = next(MAX_LENSES as u64 + 2) as usize;
        let mut tint = [0.0; 4];
        for part in &mut tint {
            *part = match next(8) {
                0 => f32::from_bits(next(1 << 32) as u32),
                1 => edges[next(edges.len() as u64) as usize],
                _ => next(1_000_001) as f32 / 1e6,
            };
        }
        let given = spec(0.0, tint);
        match next(6) {
            0 => bank.set(slot, None),
            1 => {
                bank.set_snapped(slot, None);
                if let Some(last) = last.get_mut(slot) {
                    *last = None;
                }
            }
            n => {
                if n < 4 {
                    bank.set(slot, Some(given));
                } else {
                    bank.set_snapped(slot, Some(given));
                }
                if let Some(last) = last.get_mut(slot) {
                    *last = Some(tint);
                }
            }
        }
        bank.step([0.0, 0.016, 0.25][next(3) as usize]);
        let (gpu, count) = bank.pack_gpu();
        for (index, (lens_slot, _)) in (0..MAX_LENSES)
            .map(|s| (s, bank.packed_mask(1 << s)))
            .filter(|(_, mask)| *mask != 0)
            .enumerate()
        {
            let tint = last[lens_slot].expect("a packed lens was given");
            let got = bits(gpu[index].tint);
            assert_eq!(got, ruled(tint), "round {round} slot {lens_slot} {tint:?}");
            checked += 1;
            zeroed += usize::from(got == [0; 4]);
            kept += usize::from(got == bits(tint));
        }
        assert!(
            gpu[count as usize..]
                .iter()
                .all(|l| *l == GpuLens::default())
        );
    }
    assert!(
        checked > 50_000 && zeroed > 1_000 && kept > 10_000,
        "{checked} {zeroed} {kept}"
    );
}
