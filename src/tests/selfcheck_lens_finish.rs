//! `LensBank::finish`: jump to where the movements would end.

use super::*;
use crate::spring::Spring1D;

type Bank = LensBank;
type State = (&'static str, fn(&mut Bank));
/// Count, geometry and parameters, and the slots, of a frame.
type Shown = (u32, Vec<([f32; 4], [f32; 4])>, Vec<usize>);
/// What is done, and whether finishing it changes the picture.
type Case = (&'static str, bool, fn(&mut Bank));

fn spec(x: f32, y: f32, w: f32, h: f32) -> LensSpec {
    LensSpec::capsule(x, y, w, h)
}

fn faded(mut s: LensSpec, opacity: f32) -> LensSpec {
    s.opacity = opacity;
    s
}

fn a() -> LensSpec {
    spec(10.0, 20.0, 80.0, 32.0)
}

fn run(bank: &mut Bank, frames: usize) {
    for _ in 0..frames {
        bank.step(1.0 / 60.0);
    }
}

fn springs(bank: &Bank) -> Vec<(usize, [Spring1D; 6])> {
    bank.slots
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            let s = s.as_ref()?;
            let r = &s.rect;
            Some((i, [r.x, r.y, r.width, r.height, r.radius, s.opacity]))
        })
        .collect()
}

fn bits(bank: &Bank) -> Vec<(usize, [[u32; 3]; 6])> {
    springs(bank)
        .into_iter()
        .map(|(i, s)| {
            (
                i,
                s.map(|s| [s.value, s.velocity, s.target].map(f32::to_bits)),
            )
        })
        .collect()
}

/// What a frame shows: count, geometry, parameters, and which slots are in it.
fn shown(bank: &Bank) -> Shown {
    let (gpu, n) = bank.pack_gpu();
    (
        n,
        gpu.iter().map(|l| (l.rect, l.params)).collect(),
        bank.packed().map(|(slot, _)| slot).collect(),
    )
}

/// Banks with something left to do.
const MOVING: &[State] = &[
    ("fresh fade-in", |b| b.set(0, Some(a()))),
    ("mid-flight retarget", |b| {
        b.set(3, Some(a()));
        run(b, 5);
        b.set(3, Some(spec(300.0, 90.0, 40.0, 60.0)));
        run(b, 3);
    }),
    ("fade-out before any step", |b| {
        b.set_snapped(0, Some(a()));
        b.set(0, None);
    }),
    ("fade-out mid-way", |b| {
        b.set_snapped(0, Some(a()));
        b.set(0, None);
        run(b, 4);
    }),
    ("fade-in cancelled before any step", |b| {
        b.set(0, Some(a()));
        b.set(0, None);
    }),
    ("reversed fade", |b| {
        b.set_snapped(0, Some(a()));
        b.set(0, None);
        run(b, 4);
        b.set(0, Some(a()));
    }),
    ("only x", |b| {
        b.set_snapped(1, Some(a()));
        b.set(1, Some(LensSpec { x: 200.0, ..a() }));
    }),
    ("only y", |b| {
        b.set_snapped(1, Some(a()));
        b.set(1, Some(LensSpec { y: 200.0, ..a() }));
    }),
    ("only width", |b| {
        b.set_snapped(1, Some(a()));
        b.set(
            1,
            Some(LensSpec {
                width: 200.0,
                ..a()
            }),
        );
    }),
    ("only height", |b| {
        b.set_snapped(1, Some(a()));
        b.set(
            1,
            Some(LensSpec {
                height: 200.0,
                ..a()
            }),
        );
    }),
    ("only radius", |b| {
        b.set_snapped(1, Some(a()));
        b.set(
            1,
            Some(LensSpec {
                corner_radius: 2.0,
                ..a()
            }),
        );
    }),
    ("only opacity", |b| {
        b.set_snapped(1, Some(a()));
        b.set(1, Some(faded(a(), 0.4)));
    }),
    ("all slots", |b| {
        for i in 0..MAX_LENSES {
            let at = i as f32 * 30.0;
            b.set_snapped(i, Some(a()));
            if i % 3 == 0 {
                b.set(i, None);
            } else {
                b.set(i, Some(spec(at, at, 20.0 + at, 24.0)));
            }
        }
        run(b, 2);
    }),
    ("huge and non-finite input", |b| {
        b.set_snapped(0, Some(a()));
        b.set(0, Some(spec(f32::MAX, -f32::MAX, f32::MAX, 3.0)));
        b.set_snapped(1, Some(a()));
        let mut bad = a();
        bad.x = f32::NAN;
        bad.width = f32::INFINITY;
        bad.opacity = f32::NAN;
        b.set(1, Some(bad));
    }),
    ("sub-tolerance leftover", |b| {
        b.set_snapped(0, Some(a()));
        b.set(0, Some(LensSpec { x: 10.001, ..a() }));
    }),
    ("visibility moves to another slot", |b| {
        b.set_snapped(0, Some(a()));
        b.set(0, None);
        b.set(1, Some(a()));
    }),
];

#[test]
fn finish_lands_every_spring_on_its_target() {
    for (name, make) in MOVING {
        let mut bank = Bank::new();
        make(&mut bank);
        let before = shown(&bank);
        let fading: Vec<usize> = springs(&bank)
            .iter()
            .filter(|(_, s)| s[5].target <= 0.002)
            .map(|(i, _)| *i)
            .collect();
        let targets: Vec<(usize, [f32; 6])> = springs(&bank)
            .iter()
            .filter(|(i, _)| !fading.contains(i))
            .map(|(i, s)| (*i, s.map(|s| s.target)))
            .collect();

        let changed = bank.finish();

        let at: Vec<(usize, [f32; 6])> = springs(&bank)
            .iter()
            .map(|(i, s)| (*i, s.map(|s| s.value)))
            .collect();
        assert_eq!(at, targets, "{name}");
        for (_, s) in springs(&bank) {
            assert!(s.iter().all(|s| s.velocity == 0.0), "{name}");
        }
        assert!(!bank.is_animating(), "{name}");
        assert_eq!(changed, shown(&bank) != before, "{name}");
        let kept = bits(&bank);
        assert!(!bank.finish(), "{name}: second call");
        assert_eq!(bits(&bank), kept, "{name}: second call");
    }
}

#[test]
fn finish_shows_what_stepping_ends_at() {
    for (name, make) in MOVING {
        // Values near f32::MAX overflow the stepped spring itself.
        if *name == "huge and non-finite input" {
            continue;
        }
        let (mut jumped, mut stepped) = (Bank::new(), Bank::new());
        make(&mut jumped);
        make(&mut stepped);
        jumped.finish();
        let mut steps = 0;
        while stepped.step(1.0 / 240.0) {
            steps += 1;
            assert!(steps < 10_000, "{name}: never rests");
        }
        let ((got, n), (want, m)) = (jumped.pack_gpu(), stepped.pack_gpu());
        assert_eq!(n, m, "{name}");
        for (g, w) in got.iter().zip(&want) {
            let pairs = g.rect.iter().zip(&w.rect);
            let pairs = pairs.chain(g.params.iter().zip(&w.params));
            for (g, w) in pairs.chain(g.tint.iter().zip(&w.tint)) {
                assert!((g - w).abs() < 0.01, "{name}: {g} against {w}");
            }
        }
        assert_eq!(jumped.packed_mask(!0), stepped.packed_mask(!0), "{name}");
    }
}

#[test]
fn finish_reports_only_visible_changes() {
    let cases: &[Case] = &[
        ("visible fade-out", true, |b| {
            b.set_snapped(0, Some(a()));
            b.set(0, None);
        }),
        ("same array, other slot", true, |b| {
            b.set_snapped(0, Some(a()));
            b.set(0, None);
            b.set(1, Some(a()));
        }),
        ("unseen fade-in cancelled", false, |b| {
            b.set(0, Some(a()));
            b.set(0, None);
        }),
        ("hidden lens moves", false, |b| {
            b.set_snapped(0, Some(faded(a(), 0.0)));
            b.set(0, Some(faded(spec(90.0, 9.0, 8.0, 8.0), 0.0)));
        }),
        ("thinner than a pixel moves", false, |b| {
            let thin = LensSpec { width: 0.5, ..a() };
            b.set_snapped(0, Some(thin));
            b.set(0, Some(LensSpec { x: 90.0, ..thin }));
        }),
    ];
    for (name, want, make) in cases {
        let mut bank = Bank::new();
        make(&mut bank);
        assert_eq!(bank.finish(), *want, "{name}");
    }
}

#[test]
fn finish_leaves_a_bank_at_rest_alone() {
    let rest: &[State] = &[
        ("empty", |_| {}),
        ("snapped", |b| {
            b.set_snapped(0, Some(a()));
            b.set_snapped(MAX_LENSES - 1, Some(faded(a(), 0.5)));
        }),
        ("stepped to rest", |b| {
            b.set(2, Some(a()));
            run(b, 200);
        }),
        ("nan tint", |b| {
            let mut s = a();
            s.tint_rgba = [f32::NAN; 4];
            b.set_snapped(0, Some(s));
        }),
    ];
    for (name, make) in rest {
        let mut bank = Bank::new();
        make(&mut bank);
        let kept = bits(&bank);
        assert!(!bank.finish(), "{name}");
        assert_eq!(bits(&bank), kept, "{name}");
    }
}

#[test]
fn finish_drops_hidden_lenses_as_step_does() {
    let mut bank = Bank::new();
    bank.set_snapped(0, Some(faded(a(), 0.0)));
    bank.set_snapped(1, Some(faded(a(), 0.002)));
    bank.set_snapped(2, Some(a()));
    bank.set_snapped(3, Some(faded(a(), 0.0)));
    bank.set(3, None);
    assert!(!bank.finish());
    let left: Vec<usize> = springs(&bank).iter().map(|(i, _)| *i).collect();
    assert_eq!(left, [2]);
}

#[test]
fn lenses_set_after_finish_animate_as_usual() {
    let later = spec(400.0, 5.0, 60.0, 60.0);
    for (name, make) in MOVING {
        if *name == "huge and non-finite input" {
            continue;
        }
        let (mut jumped, mut stepped) = (Bank::new(), Bank::new());
        make(&mut jumped);
        make(&mut stepped);
        jumped.finish();
        run(&mut stepped, 600);
        for slot in [0, 1, 3] {
            jumped.set(slot, Some(later));
            stepped.set(slot, Some(later));
        }
        assert!(jumped.is_animating(), "{name}");
        for frame in 0..90 {
            assert_eq!(jumped.step(1.0 / 60.0), stepped.step(1.0 / 60.0), "{name}");
            let ((got, n), (want, m)) = (jumped.pack_gpu(), stepped.pack_gpu());
            assert_eq!(n, m, "{name} frame {frame}");
            for (g, w) in got.iter().zip(&want) {
                let pairs = g.rect.iter().zip(&w.rect);
                for (g, w) in pairs.chain(g.params.iter().zip(&w.params)) {
                    assert!((g - w).abs() < 0.01, "{name} frame {frame}");
                }
            }
        }
    }
}

/// A repeatable stream of choices, so a failing seed can be replayed.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % sides) as usize
    }

    fn pick(&mut self, from: &[f32]) -> f32 {
        from[self.roll(from.len() as u64)]
    }
}

/// Positions, sizes and opacities around every limit the bank branches on.
const PLACES: &[f32] = &[
    0.0,
    -0.0,
    10.0,
    10.001,
    -250.5,
    4000.0,
    f32::NAN,
    f32::INFINITY,
];
const SIZES: &[f32] = &[-5.0, 0.0, 0.999, 1.0, 1.001, 32.0, 32.001, 900.0, f32::NAN];
const OPACITIES: &[f32] = &[
    -1.0,
    0.0,
    0.0019,
    0.002,
    0.0021,
    0.004,
    0.5,
    1.0,
    2.0,
    f32::NAN,
];

fn any_spec(d: &mut Dice) -> LensSpec {
    let mut s = spec(0.0, 0.0, 1.0, 1.0);
    s.x = d.pick(PLACES);
    s.y = d.pick(PLACES);
    s.width = d.pick(SIZES);
    s.height = d.pick(SIZES);
    s.corner_radius = d.pick(SIZES);
    s.opacity = d.pick(OPACITIES);
    s.tint_rgba = [d.pick(&[0.0, 0.25, 1.0]); 4];
    s
}

fn play(bank: &mut Bank, d: &mut Dice, moves: usize) {
    // Few slots, so that moves pile up on the same lens.
    let slots = [0, 1, 2, MAX_LENSES - 1];
    for _ in 0..moves {
        let slot = slots[d.roll(4)];
        match d.roll(8) {
            0 | 1 => bank.set(slot, Some(any_spec(d))),
            2 => bank.set_snapped(slot, Some(any_spec(d))),
            3 | 4 => bank.set(slot, None),
            5 => bank.set_snapped(slot, None),
            _ => {
                let dt = d.pick(&[0.0, -1.0, f32::NAN, 1.0e-4, 0.004, 0.016, 0.25]);
                bank.step(dt);
            }
        }
    }
}

/// Everything a caller can see: the packed array and each slot's place in it.
fn seen(bank: &Bank) -> ([GpuLens; MAX_LENSES], u32, [u32; MAX_LENSES]) {
    let (gpu, n) = bank.pack_gpu();
    let places = std::array::from_fn(|i| bank.packed_mask(1 << i));
    (gpu, n, places)
}

fn rest(bank: &mut Bank) {
    let mut steps = 0;
    while bank.step(1.0 / 240.0) {
        steps += 1;
        assert!(steps < 100_000, "never rests");
    }
}

#[test]
fn any_history_finishes_where_stepping_would() {
    let (mut cases, mut changes) = (0, 0);
    for seed in 0..20_000_u64 {
        let moves = 1 + (seed % 17) as usize;
        let (mut jumped, mut stepped) = (Bank::new(), Bank::new());
        let (mut d, mut e) = (Dice(seed), Dice(seed));
        play(&mut jumped, &mut d, moves);
        play(&mut stepped, &mut e, moves);

        let before = seen(&jumped);
        let changed = jumped.finish();
        assert_eq!(changed, seen(&jumped) != before, "seed {seed}");
        assert!(!jumped.is_animating(), "seed {seed}");

        // A resting spring is exactly on its target, so the two banks agree bit for bit.
        rest(&mut stepped);
        assert_eq!(bits(&jumped), bits(&stepped), "seed {seed}");
        assert_eq!(seen(&jumped), seen(&stepped), "seed {seed}");
        assert!(!stepped.finish(), "seed {seed}: at rest");
        assert_eq!(bits(&jumped), bits(&stepped), "seed {seed}: at rest");
        assert!(!jumped.finish(), "seed {seed}: twice");

        play(&mut jumped, &mut d, moves);
        play(&mut stepped, &mut e, moves);
        assert_eq!(bits(&jumped), bits(&stepped), "seed {seed}: later");
        assert_eq!(seen(&jumped), seen(&stepped), "seed {seed}: later");

        cases += 1;
        changes += usize::from(changed);
    }
    assert_eq!(cases, 20_000);
    assert!((2_000..18_000).contains(&changes), "{changes}");
}

#[test]
fn finish_recovers_from_values_too_large_to_step() {
    const HUGE: &[f32] = &[f32::MAX, -f32::MAX, 1.0e30, -1.0e30, 0.0, 50.0];
    let mut cases = 0;
    for seed in 0..5_000_u64 {
        let mut d = Dice(seed);
        let mut bank = Bank::new();
        for _ in 0..6 {
            let mut s = a();
            s.x = d.pick(HUGE);
            s.y = d.pick(HUGE);
            s.width = d.pick(HUGE);
            s.height = d.pick(HUGE);
            s.corner_radius = d.pick(HUGE);
            let slot = d.roll(3);
            if d.roll(4) == 0 {
                bank.set_snapped(slot, Some(s));
            } else {
                bank.set(slot, Some(s));
            }
            bank.step(d.pick(&[0.0, 0.016, 0.25]));
        }
        bank.finish();
        assert!(!bank.is_animating(), "seed {seed}");
        for (_, springs) in springs(&bank) {
            for s in springs {
                assert!(
                    s.value == s.target && s.velocity == 0.0,
                    "seed {seed}: {s:?}"
                );
            }
        }
        assert!(!bank.finish(), "seed {seed}: twice");
        cases += 1;
    }
    assert_eq!(cases, 5_000);
}
