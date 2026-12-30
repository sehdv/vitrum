//! The liquid state of the renderer, driven without a window.

use super::LiquidState;
use crate::lens::{LensBank, LensSpec};
use crate::liquid::{FrostFade, GpuLiquid, LiquidParams};
use crate::spring::Spring1D;

const DT: f32 = 1.0 / 60.0;

fn presence(value: f32) -> LiquidParams {
    LiquidParams {
        presence: value,
        ..LiquidParams::default()
    }
}

fn packed_presence(state: &LiquidState) -> f32 {
    state.gpu(&LensBank::new()).params[3]
}

/// A state whose first frame has been drawn, settled at `from`.
fn drawn(from: f32) -> LiquidState {
    let mut state = LiquidState::new();
    state.set(presence(from), true);
    state
}

#[test]
fn bad_values_are_sanitized_on_entry_and_are_not_dirty_twice() {
    let fade = |x: f32| {
        Some(FrostFade {
            start: [x, 0.0],
            end: [1.0, 1.0],
        })
    };
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1e30, 1e30] {
        let raw = LiquidParams {
            merge_px: bad,
            merge_slots: 5,
            lens_corner_power: bad,
            corner_radii: Some([bad; 4]),
            frost_fade: fade(bad),
            presence: bad,
        };
        for snap in [true, false] {
            let mut state = LiquidState::new();
            state.set(raw, snap);
            assert_eq!(state.params, raw.sanitized(), "{bad}");
            assert!(!state.set(raw, snap), "{bad} marked dirty twice");
            for _ in 0..600 {
                state.step(DT);
            }
            let want = raw.sanitized().to_gpu(0);
            assert_eq!(state.gpu(&LensBank::new()), want, "{bad}");
        }
    }
}

#[test]
fn presence_snaps_until_a_frame_is_drawn_then_springs() {
    for value in [0.0, 0.5, 1.0] {
        let mut state = LiquidState::new();
        // Several changes before the first frame all snap.
        state.set(presence(0.3), true);
        state.set(presence(value), true);
        assert_eq!(packed_presence(&state), value);
        assert!(!state.is_animating());
        assert!(!state.step(DT));
    }
    // After a frame the change springs, also when it is the first call.
    for target in [0.0, 0.5] {
        let mut state = LiquidState::new();
        assert!(state.set(presence(target), false));
        assert!(state.is_animating());
        assert_eq!(packed_presence(&state), 1.0);
        assert!(state.step(DT));
        let now = packed_presence(&state);
        assert!(now < 1.0 && now > target, "{now}");
    }
}

#[test]
fn presence_settles_exactly_and_reports_the_last_step() {
    for (from, to) in [
        (1.0, 0.0),
        (0.0, 1.0),
        (1.0, 0.999),
        (0.0, 0.001),
        (0.2, 0.7),
    ] {
        for dt in [1.0 / 240.0, DT, 0.25, 10.0] {
            let mut state = drawn(from);
            state.set(presence(to), false);
            assert!(state.is_animating(), "{from} -> {to}");
            let mut last = packed_presence(&state);
            for _ in 0..2000 {
                let changed = state.step(dt);
                let now = packed_presence(&state);
                // The renderer draws only when told so: no silent change.
                assert!(changed || now == last, "{from} -> {to} at {dt}");
                last = now;
                if !state.is_animating() {
                    break;
                }
            }
            assert!(!state.is_animating(), "{from} -> {to} at {dt}");
            assert_eq!(last, to, "{from} -> {to} at {dt}");
            assert!(!state.step(dt));
        }
    }
    // No time passing neither moves nor finishes it.
    for dt in [0.0, -1.0, f32::NAN] {
        let mut state = drawn(1.0);
        state.set(presence(0.0), false);
        state.step(dt);
        assert!(state.is_animating());
        assert_eq!(packed_presence(&state), 1.0);
    }
}

#[test]
fn overshoot_never_leaves_the_range() {
    for (from, via, to) in [(0.0, 1.0, 0.98), (1.0, 0.0, 0.02), (0.0, 1.0, 1.0)] {
        for turn in 1..30 {
            let mut state = drawn(from);
            state.set(presence(via), false);
            for _ in 0..turn {
                state.step(DT);
            }
            state.set(presence(to), false);
            for _ in 0..600 {
                state.step(DT);
                let now = packed_presence(&state);
                assert!((0.0..=1.0).contains(&now), "{now}");
            }
            assert_eq!(packed_presence(&state), to);
        }
    }
}

#[test]
fn equal_values_are_clean_and_others_apply_at_once() {
    let mut state = LiquidState::new();
    assert!(!state.set(LiquidParams::default(), false));
    assert!(!state.is_animating());

    assert!(state.set(presence(0.0), false));
    state.step(DT);
    let moving = packed_presence(&state);
    assert!(!state.set(presence(0.0), false));
    assert_eq!(packed_presence(&state), moving);

    let other = LiquidParams {
        merge_px: 32.0,
        merge_slots: 3,
        lens_corner_power: 5.0,
        corner_radii: Some([24.0, 24.0, 0.0, 24.0]),
        frost_fade: Some(FrostFade {
            start: [0.0, 0.0],
            end: [0.0, 1.0],
        }),
        presence: 0.0,
    };
    assert!(state.set(other, false));
    let expected = LiquidParams {
        presence: moving,
        ..other
    };
    assert_eq!(state.gpu(&LensBank::new()), expected.to_gpu(0));
    // The other change did not restart or stop the motion.
    state.step(DT);
    assert!(packed_presence(&state) < moving);
}

#[test]
fn defaults_pack_todays_values_and_the_mask_follows_packed_order() {
    let mut lenses = LensBank::new();
    let spec = LensSpec::capsule(0.0, 0.0, 40.0, 20.0);
    lenses.set_snapped(1, Some(spec));
    lenses.set_snapped(
        3,
        Some(LensSpec {
            opacity: 0.0,
            ..spec
        }),
    );
    lenses.set_snapped(4, Some(spec));
    lenses.set_snapped(9, Some(spec));

    let mut state = LiquidState::new();
    let default = state.gpu(&LensBank::new());
    assert_eq!(default, GpuLiquid::default());

    for (slots, mask) in [(u16::MAX, 0b111), (0, 0), (1 << 4, 0b010), (1 << 3, 0)] {
        state.set(
            LiquidParams {
                merge_slots: slots,
                ..LiquidParams::default()
            },
            false,
        );
        let got = state.gpu(&lenses);
        assert_eq!(got.params[1], mask as f32, "slots {slots:b}");
        assert_eq!(got, state.params.to_gpu(mask), "slots {slots:b}");
    }
}

/// Deterministic pseudo-random numbers below `n`.
fn roll(seed: &mut u64, n: u64) -> usize {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    ((*seed >> 33) % n) as usize
}

#[test]
fn random_sequences_follow_a_plain_spring_and_never_lose_a_frame() {
    let values = [
        0.0,
        0.001,
        0.25,
        0.5,
        0.999,
        1.0,
        -3.0,
        7.0,
        f32::NAN,
        f32::INFINITY,
    ];
    let steps = [0.0, 1e-6, 0.001, DT, 0.05, 0.25, 5.0, -1.0, f32::NAN];
    let mut seed = 1;
    let mut moving_checks = 0;
    for run in 0..400 {
        let mut state = LiquidState::new();
        let mut model = Spring1D::new(1.0, 18.0);
        let mut params = LiquidParams::default();
        let (mut shown, mut dirty, mut drawn) = (f32::NAN, true, false);
        for op in 0..200 {
            if roll(&mut seed, 4) == 0 {
                let new = LiquidParams {
                    merge_px: values[roll(&mut seed, 10)] * 16.0,
                    presence: values[roll(&mut seed, 10)],
                    ..LiquidParams::default()
                };
                let changed = new.sanitized() != params;
                assert_eq!(state.set(new, !drawn), changed, "run {run} op {op}");
                if changed {
                    params = new.sanitized();
                    if drawn {
                        model.set_target(params.presence);
                    } else {
                        model.snap(params.presence);
                    }
                    dirty = true;
                }
            }
            let dt = steps[roll(&mut seed, 9)];
            dirty |= state.step(dt);
            model.step(dt);
            let want = LiquidParams {
                presence: model.value,
                ..params
            };
            let got = state.gpu(&LensBank::new());
            assert_eq!(got, want.to_gpu(0), "run {run} op {op}");
            moving_checks += u32::from(state.is_animating());
            if !state.is_animating() {
                assert_eq!(got.params[3], params.presence, "run {run} op {op}");
            }
            // A frame: drawn only when due, and it may fail.
            if dirty && roll(&mut seed, 3) != 0 {
                shown = got.params[3];
                (dirty, drawn) = (false, true);
            }
            if !dirty {
                assert_eq!(shown, got.params[3], "run {run} op {op}");
            }
        }
    }
    assert!(moving_checks > 1000, "{moving_checks}");
}

#[test]
fn retargeting_to_the_current_value_mid_flight_keeps_moving_and_returns() {
    for turn in 1..20 {
        let mut state = drawn(1.0);
        state.set(presence(0.0), false);
        for _ in 0..turn {
            state.step(DT);
        }
        let here = packed_presence(&state);
        assert!(state.set(presence(here), false));
        assert!(state.is_animating(), "turn {turn}");
        for _ in 0..600 {
            state.step(DT);
        }
        assert!(!state.is_animating(), "turn {turn}");
        assert_eq!(packed_presence(&state), here);
    }
}

#[test]
fn the_merge_mask_names_the_packed_lenses_of_the_chosen_slots() {
    let mut seed = 2;
    let mut bits = 0;
    for run in 0..500 {
        let mut lenses = LensBank::new();
        for slot in 0..16u16 {
            let spec = LensSpec {
                opacity: [0.0, 0.5, 1.0][roll(&mut seed, 3)],
                ..LensSpec::capsule(100.0 * f32::from(slot), 0.0, 40.0, 20.0)
            };
            match roll(&mut seed, 3) {
                0 => lenses.set_snapped(usize::from(slot), Some(spec)),
                // Still at opacity 0 until stepped.
                1 => lenses.set(usize::from(slot), Some(spec)),
                _ => {}
            }
        }
        if run % 2 == 0 {
            lenses.step(DT);
        }
        let slots = roll(&mut seed, 65_536) as u16;
        let mut state = LiquidState::new();
        state.set(
            LiquidParams {
                merge_slots: slots,
                ..LiquidParams::default()
            },
            true,
        );
        // Each lens' x tells which slot it came from.
        let (packed, count) = lenses.pack_gpu();
        let mut want = 0u32;
        for (i, lens) in packed.iter().take(count as usize).enumerate() {
            let slot = ((lens.rect[0] - 20.0) / 100.0).round() as u32;
            want |= ((u32::from(slots) >> slot) & 1) << i;
        }
        bits += want.count_ones();
        assert_eq!(state.gpu(&lenses).params[1], want as f32, "run {run}");
    }
    assert!(bits > 500, "{bits}");
}
