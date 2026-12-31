use vitrum::{GpuLens, LensBank, LensSpec, MAX_LENSES};

/// Lens whose x centre names its slot, so a packed entry can be traced back.
fn spec(slot: usize) -> LensSpec {
    LensSpec::capsule(1000.0 * slot as f32, 20.0, 80.0, 32.0)
}

fn slot_of(lens: &GpuLens) -> usize {
    ((lens.rect[0] - lens.rect[2]) / 1000.0).round() as usize
}

const SLOTS: [u16; 10] = [
    0,
    1,
    2,
    1 << 7,
    1 << 15,
    0x5555,
    0xAAAA,
    0x8089,
    0x00FF,
    u16::MAX,
];

/// The mask traced from `pack_gpu` itself, compared for many slot choices.
fn check(bank: &LensBank) {
    let (gpu, count) = bank.pack_gpu();
    for slots in SLOTS {
        let want = (0..count as usize)
            .filter(|&i| slots & (1 << slot_of(&gpu[i])) != 0)
            .fold(0u32, |m, i| m | 1 << i);
        let got = bank.packed_mask(slots);
        assert_eq!(got, want, "slots {slots:#06x}, count {count}");
        assert_eq!(got >> count, 0, "bit at or above count {count}");
    }
}

fn bank_of(slots: &[usize]) -> LensBank {
    let mut bank = LensBank::new();
    for &s in slots {
        bank.set_snapped(s, Some(spec(s)));
    }
    bank
}

#[test]
fn bits_follow_packed_positions() {
    let all: Vec<usize> = (0..MAX_LENSES).collect();
    let gaps: &[usize] = &[0, 3, 7, 15];
    let cases: &[(&[usize], u16, u32)] = &[
        (&[], u16::MAX, 0),
        (&[], 0, 0),
        (gaps, 0, 0),
        (gaps, u16::MAX, 0b1111),
        (gaps, 1, 0b0001),
        (gaps, 1 << 3, 0b0010),
        (gaps, 1 << 15, 0b1000),
        (gaps, 0x8008, 0b1010),
        (gaps, 0x7F76, 0),
        (&[5], 1 << 5, 1),
        (&[15], 1 << 15, 1),
        (&all, u16::MAX, 0xFFFF),
        (&all, 0x5555, 0x5555),
        (&all, 1 << 15, 0x8000),
    ];
    for &(filled, slots, want) in cases {
        let bank = bank_of(filled);
        assert_eq!(
            bank.packed_mask(slots),
            want,
            "filled {filled:?}, slots {slots:#06x}"
        );
        check(&bank);
    }
}

#[test]
fn skipped_lenses_shift_later_bits_down() {
    // (width, height, opacity, packed)
    let cases = [
        (80.0, 32.0, 0.0, false),
        (80.0, 32.0, 0.002, false),
        (80.0, 32.0, 0.0021, true),
        (0.999, 32.0, 1.0, false),
        (80.0, 0.999, 1.0, false),
        (1.0, 1.0, 1.0, true),
        (0.0, 0.0, 1.0, false),
        (-5.0, 32.0, 1.0, false),
    ];
    for (width, height, opacity, packed) in cases {
        for odd in [0usize, 4, 9] {
            let mut bank = bank_of(&[0, 4, 9]);
            let mut lens = spec(odd);
            lens.width = width;
            lens.height = height;
            lens.opacity = opacity;
            bank.set_snapped(odd, Some(lens));

            let others: Vec<usize> = [0, 4, 9]
                .into_iter()
                .filter(|&s| packed || s != odd)
                .collect();
            let case = format!("{width}x{height} at {opacity} in slot {odd}");
            assert_eq!(bank.pack_gpu().1 as usize, others.len(), "{case}");
            for (i, &s) in others.iter().enumerate() {
                assert_eq!(bank.packed_mask(1 << s), 1 << i, "{case}, slot {s}");
            }
            if !packed {
                assert_eq!(bank.packed_mask(1 << odd), 0, "{case}");
            }
            check(&bank);
        }
    }
}

#[test]
fn agrees_with_pack_gpu_while_animating() {
    let mut bank = bank_of(&[2, 9]);
    check(&bank);
    bank.set(0, Some(spec(0)));
    bank.set(5, Some(spec(5)));
    let mut bad = spec(12);
    bad.width = f32::NAN;
    bad.opacity = f32::NAN;
    bank.set(12, Some(bad));
    for frame in 0..200 {
        if frame == 20 {
            bank.set(2, None);
        }
        if frame == 40 {
            let mut hidden = spec(9);
            hidden.opacity = 0.0;
            bank.set(9, Some(hidden));
        }
        if frame == 100 {
            bank.set(2, Some(spec(2)));
            bank.set(5, None);
        }
        check(&bank);
        bank.step(1.0 / 60.0);
    }
    assert_eq!(bank.pack_gpu().1, 2);
    assert_eq!(bank.packed_mask(u16::MAX), 0b11);
}

#[test]
fn pack_gpu_output_is_unchanged() {
    let mut bank = LensBank::new();
    bank.set_snapped(1, Some(spec(1).with_tint(0.1, 0.2, 0.3, 0.4)));
    let mut hidden = spec(2);
    hidden.opacity = 0.0;
    bank.set_snapped(2, Some(hidden));
    let mut square = LensSpec::capsule(10.0, 6.0, 40.0, 20.0);
    square.corner_radius = 99.0;
    square.opacity = 0.5;
    square.refraction_boost = 1.5;
    square.rim_boost = 0.5;
    bank.set_snapped(6, Some(square));

    let (gpu, count) = bank.pack_gpu();
    assert_eq!(count, 2);
    assert_eq!(gpu[0].rect, [1040.0, 36.0, 40.0, 16.0]);
    assert_eq!(gpu[0].params, [16.0, 1.0, 1.25, 1.2]);
    assert_eq!(gpu[0].tint, [0.1, 0.2, 0.3, 0.4]);
    assert_eq!(gpu[1].rect, [30.0, 16.0, 20.0, 10.0]);
    assert_eq!(gpu[1].params, [10.0, 0.5, 1.5, 0.5]);
    assert!(gpu[2..].iter().all(|l| *l == GpuLens::default()));
}

/// Small deterministic generator, so a failure repeats.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }
}

/// Expected mask from the chosen slots and the slots known to be packed.
fn expected(packed: u16, slots: u16) -> u32 {
    (0..MAX_LENSES)
        .filter(|&s| packed & (1 << s) != 0)
        .enumerate()
        .filter(|&(_, s)| slots & (1 << s) != 0)
        .fold(0, |m, (i, _)| m | 1 << i)
}

#[test]
fn every_slot_mask_on_mixed_banks() {
    let mut calls = 0;
    for filled in [0u16, 1, 0x8000, 0x8001, 0x1234, 0xAAAA, 0xF00F, u16::MAX] {
        let slots: Vec<usize> = (0..MAX_LENSES).filter(|s| filled & (1 << s) != 0).collect();
        let bank = bank_of(&slots);
        for chosen in 0..=u16::MAX {
            let got = bank.packed_mask(chosen);
            assert_eq!(got, expected(filled, chosen), "{filled:#06x}/{chosen:#06x}");
            calls += 1;
        }
    }
    assert_eq!(calls, 8 * 65536);
}

#[test]
fn every_occupancy() {
    for filled in 0..=u16::MAX {
        let mut bank = LensBank::new();
        for s in (0..MAX_LENSES).filter(|s| filled & (1 << s) != 0) {
            bank.set_snapped(s, Some(spec(s)));
        }
        for chosen in [0, u16::MAX, filled, !filled, filled.rotate_left(1), 0x9249] {
            let got = bank.packed_mask(chosen);
            assert_eq!(got, expected(filled, chosen), "{filled:#06x}/{chosen:#06x}");
        }
    }
}

#[test]
fn random_mixes_of_skipped_and_packed_lenses() {
    // (width, height, opacity, packed)
    let kinds = [
        (80.0, 32.0, 1.0, true),
        (1.0, 1.0, 0.0021, true),
        (f32::MAX, f32::MAX, 7.0, true),
        (80.0, 32.0, 0.002, false),
        (80.0, 32.0, f32::NAN, false),
        (80.0, 32.0, f32::INFINITY, false),
        (80.0, 32.0, -1.0, false),
        (f32::NAN, 32.0, 1.0, false),
        (80.0, f32::INFINITY, 1.0, false),
        (-f32::MAX, 32.0, 1.0, false),
    ];
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for case in 0..20_000 {
        let mut bank = LensBank::new();
        let mut packed = 0u16;
        let mut used = [None; MAX_LENSES];
        for (s, slot) in used.iter_mut().enumerate() {
            let pick = rng.below(kinds.len() as u64 + 3) as usize;
            let Some(&(width, height, opacity, shown)) = kinds.get(pick) else {
                continue;
            };
            let mut lens = spec(s);
            (lens.width, lens.height, lens.opacity) = (width, height, opacity);
            bank.set_snapped(s, Some(lens));
            packed |= u16::from(shown) << s;
            *slot = Some(pick);
        }
        let count = bank.pack_gpu().1;
        assert_eq!(count, packed.count_ones(), "case {case}: {used:?}");
        for chosen in [0, u16::MAX, packed, !packed, rng.below(65536) as u16] {
            let got = bank.packed_mask(chosen);
            assert_eq!(
                got,
                expected(packed, chosen),
                "case {case}: {used:?}/{chosen:#06x}"
            );
        }
    }
}

#[test]
fn random_animation_histories() {
    let mut rng = Rng(42);
    let mut states = 0;
    for _ in 0..300 {
        let mut bank = LensBank::new();
        for _ in 0..200 {
            let slot = rng.below(MAX_LENSES as u64 + 2) as usize;
            let mut lens = spec(slot);
            lens.opacity = [0.0, 0.002, 0.003, 0.5, 1.0][rng.below(5) as usize];
            lens.width = [0.0, 0.5, 1.0, 80.0][rng.below(4) as usize];
            match rng.below(8) {
                0 => bank.set(slot, Some(lens)),
                1 => bank.set(slot, None),
                2 => bank.set_snapped(slot, Some(lens)),
                3 => bank.set_snapped(slot, None),
                n => {
                    let dt = [1.0 / 60.0, 0.001, 5.0, f32::NAN][n as usize - 4];
                    bank.step(dt);
                }
            }
            check(&bank);
            states += 1;
        }
    }
    assert_eq!(states, 60_000);
}
