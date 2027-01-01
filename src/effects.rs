//! Window effects that change by themselves: a thin film, water light and
//! moving grain.

use std::f64::consts::TAU;

use crate::components::finite_or;

/// Seconds for one loop of the phase at speed `1`.
const LOOP_SECS: f64 = 24.0;
/// Shortest time between two pictures of a moving phase.
const PHASE_STEP: f64 = 1.0 / 30.0;
/// Time each grain frame is shown.
const GRAIN_STEP: f64 = 1.0 / 12.0;
/// Number of grain frames before they repeat.
const GRAIN_FRAMES: u32 = 64;
/// Longest time one step counts.
const MAX_DT: f32 = 0.25;
/// Absorbs the rounding of `f32` time steps.
const SLACK: f64 = 1e-6;

/// Effect parameters, one value per window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassEffects {
    /// Thin film strength, `0..=1`.
    pub film: f32,
    /// Mean film thickness, `80..=1200` nm.
    pub film_nm: f32,
    /// How much the thickness varies over the pane, `0..=1`.
    pub film_variation: f32,
    /// Water light strength, `0..=1`.
    pub caustics: f32,
    /// Size of the water light pattern, `24..=800` px.
    pub caustic_scale_px: f32,
    /// Whether the grain changes over time.
    pub grain_motion: bool,
    /// Speed of film and water light, `0..=4`; `0` is still.
    pub speed: f32,
}

impl Default for GlassEffects {
    fn default() -> Self {
        Self::OFF
    }
}

impl GlassEffects {
    const OFF: Self = Self {
        film: 0.0,
        film_nm: 420.0,
        film_variation: 0.35,
        caustics: 0.0,
        caustic_scale_px: 140.0,
        grain_motion: false,
        speed: 0.0,
    };

    /// A soft mother-of-pearl sheen.
    pub const PEARL: Self = Self {
        film: 0.45,
        film_variation: 0.2,
        ..Self::OFF
    };
    /// The colours of a soap film.
    pub const SOAP_FILM: Self = Self {
        film: 0.7,
        film_nm: 520.0,
        film_variation: 0.6,
        ..Self::OFF
    };
    /// Strong, uneven colours like oil on water.
    pub const OIL_SLICK: Self = Self {
        film: 0.9,
        film_nm: 800.0,
        film_variation: 1.0,
        ..Self::OFF
    };
    /// Light on the floor of a pool.
    pub const POOL: Self = Self {
        caustics: 0.6,
        ..Self::OFF
    };
    /// Grain that changes like film stock.
    pub const FILM_GRAIN: Self = Self {
        grain_motion: true,
        ..Self::OFF
    };

    /// The ready-made sets with their names.
    pub const ALL_NAMED: [(&'static str, Self); 5] = [
        ("pearl", Self::PEARL),
        ("soap_film", Self::SOAP_FILM),
        ("oil_slick", Self::OIL_SLICK),
        ("pool", Self::POOL),
        ("film_grain", Self::FILM_GRAIN),
    ];

    /// The same effects, moving at `speed`.
    #[must_use]
    pub const fn moving(self, speed: f32) -> Self {
        Self { speed, ..self }
    }

    /// Replaces non-finite values with the defaults and bounds the rest.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let d = Self::OFF;
        let bound = |v, fallback, lo, hi| finite_or(v, fallback).clamp(lo, hi);
        Self {
            film: bound(self.film, d.film, 0.0, 1.0),
            film_nm: bound(self.film_nm, d.film_nm, 80.0, 1200.0),
            film_variation: bound(self.film_variation, d.film_variation, 0.0, 1.0),
            caustics: bound(self.caustics, d.caustics, 0.0, 1.0),
            caustic_scale_px: bound(self.caustic_scale_px, d.caustic_scale_px, 24.0, 800.0),
            grain_motion: self.grain_motion,
            speed: bound(self.speed, d.speed, 0.0, 4.0),
        }
    }

    /// Whether the effects change the picture or its grain.
    #[must_use]
    pub fn is_visible(self) -> bool {
        let e = self.sanitized();
        e.film > 0.0 || e.caustics > 0.0 || e.grain_motion
    }
}

/// [`GlassEffects`] as the shader reads them.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuEffects {
    /// `[film, film nm, film variation, phase]`.
    pub film: [f32; 4],
    /// `[caustics, caustic scale px, grain frame, 0]`.
    pub light: [f32; 4],
}

const _: () = assert!(size_of::<GpuEffects>() == 32);

impl Default for GpuEffects {
    fn default() -> Self {
        EffectClock::default().gpu(GlassEffects::default())
    }
}

/// Turns real time into the phase and grain frame of one window.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct EffectClock {
    /// Time not yet turned into a step.
    pending: f64,
    /// `0..TAU`.
    phase: f64,
    /// Time the current grain frame has been shown.
    grain_shown: f64,
    grain_frame: u32,
}

impl EffectClock {
    /// Advances by `dt` seconds. Returns `true` when a new picture is due.
    pub(crate) fn step(&mut self, effects: GlassEffects, dt: f32) -> bool {
        let e = effects.sanitized();
        let flows = e.speed > 0.0 && (e.film > 0.0 || e.caustics > 0.0);
        if !flows && !e.grain_motion {
            self.pending = 0.0;
            return false;
        }
        // A moving phase sets the pace, so grain never adds pictures to it.
        let quantum = if flows { PHASE_STEP } else { GRAIN_STEP };
        let dt = if dt.is_nan() {
            0.0
        } else {
            dt.clamp(0.0, MAX_DT)
        };
        // Time left over from a slower pace must not turn into extra steps.
        self.pending %= quantum;
        self.pending += f64::from(dt);
        let steps = ((self.pending + SLACK) / quantum).floor();
        if steps < 1.0 {
            return false;
        }
        let elapsed = steps * quantum;
        self.pending -= elapsed;
        if flows {
            let turn = elapsed * f64::from(e.speed) * TAU / LOOP_SECS;
            self.phase = (self.phase + turn) % TAU;
        }
        if !e.grain_motion {
            return flows;
        }
        self.grain_shown += elapsed;
        let frames = ((self.grain_shown + SLACK) / GRAIN_STEP).floor();
        self.grain_shown -= frames * GRAIN_STEP;
        self.grain_frame = (self.grain_frame + frames as u32) % GRAIN_FRAMES;
        flows || frames > 0.0
    }

    /// Shader values of `effects` at this time.
    pub(crate) fn gpu(&self, effects: GlassEffects) -> GpuEffects {
        let e = effects.sanitized();
        // Rounding to `f32` must not reach 2 pi.
        let phase = Some(self.phase as f32)
            .filter(|p| *p < std::f32::consts::TAU)
            .unwrap_or(0.0);
        let frame = if e.grain_motion { self.grain_frame } else { 0 };
        GpuEffects {
            film: [e.film, e.film_nm, e.film_variation, phase],
            light: [e.caustics, e.caustic_scale_px, frame as f32, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURN: f32 = std::f32::consts::TAU;

    fn flowing(speed: f32) -> GlassEffects {
        GlassEffects::PEARL.moving(speed)
    }

    fn grainy(speed: f32) -> GlassEffects {
        GlassEffects::FILM_GRAIN.moving(speed)
    }

    fn phase(clock: &EffectClock) -> f32 {
        clock.gpu(flowing(1.0)).film[3]
    }

    fn frame(clock: &EffectClock) -> f32 {
        clock.gpu(grainy(0.0)).light[2]
    }

    /// Steps `secs` in ticks of `dt` and counts the due pictures.
    fn run(clock: &mut EffectClock, e: GlassEffects, dt: f32, secs: f32) -> u32 {
        let ticks = (secs / dt).round() as u32;
        (0..ticks).map(|_| u32::from(clock.step(e, dt))).sum()
    }

    fn assert_turn(got: f32, turns: f64, what: &str) {
        let want = (turns.rem_euclid(1.0) * TAU) as f32;
        let off = (got - want).abs();
        assert!(off.min(TURN - off) < 1e-3, "{what}: {got} for {want}");
    }

    #[test]
    fn the_phase_loops_in_24_seconds_times_the_speed() {
        for dt in [1.0 / 120.0, 0.008, 1.0 / 60.0, 1.0 / 30.0, 0.1, 0.25] {
            for speed in [0.5, 1.0, 4.0] {
                for secs in [6.0_f32, 24.0, 48.0] {
                    let mut clock = EffectClock::default();
                    run(&mut clock, flowing(speed), dt, secs);
                    // Ticks do not always add up to `secs`.
                    let real = f64::from((secs / dt).round()) * f64::from(dt);
                    let whole = ((real + 1e-5) * 30.0).floor() / 30.0;
                    let what = format!("dt {dt}, speed {speed}, {secs} s");
                    assert_turn(phase(&clock), whole * f64::from(speed) / 24.0, &what);
                }
            }
        }
    }

    #[test]
    fn nothing_happens_under_a_step_and_the_rest_is_kept() {
        let mut clock = EffectClock::default();
        assert!(!clock.step(flowing(1.0), 0.0333));
        assert_eq!(phase(&clock), 0.0);
        assert!(clock.step(flowing(1.0), 0.0001));
        assert_turn(phase(&clock), 1.0 / 720.0, "one step");
    }

    #[test]
    fn the_phase_stays_below_a_full_turn() {
        let mut clock = EffectClock::default();
        for i in 0..1_000_000 {
            clock.step(flowing(0.1 + (i % 40) as f32 * 0.1), 0.25);
            let p = phase(&clock);
            assert!((0.0..TURN).contains(&p), "{p}");
        }
        clock.phase = TAU - 1e-12;
        assert_eq!(phase(&clock), 0.0);
    }

    #[test]
    fn what_makes_a_picture_due() {
        let d = GlassEffects::default();
        let pool = GlassEffects::POOL;
        for (e, per_second) in [
            (d, 0),
            (d.moving(4.0), 0),
            (GlassEffects::PEARL, 0),
            (pool, 0),
            (flowing(1.0), 30),
            (pool.moving(0.01), 30),
            (flowing(f32::NAN), 0),
            (flowing(-1.0), 0),
            (
                GlassEffects {
                    film: f32::NAN,
                    ..d.moving(1.0)
                },
                0,
            ),
            (grainy(0.0), 12),
            (grainy(4.0), 12),
        ] {
            let mut clock = EffectClock::default();
            assert_eq!(run(&mut clock, e, 0.008, 10.0), per_second * 10, "{e:?}");
            let flows = per_second == 30;
            assert_eq!(phase(&clock) != 0.0, flows, "{e:?}");
        }
    }

    #[test]
    fn grain_shows_twelve_frames_a_second_and_repeats_after_64() {
        for dt in [0.008, 1.0 / 60.0, 1.0 / 12.0, 0.25] {
            let mut clock = EffectClock::default();
            let mut seen = 0.0;
            for _ in 0..2000 {
                clock.step(grainy(0.0), dt);
                seen = f32::max(seen, frame(&clock));
                assert!(frame(&clock) <= 63.0);
            }
            assert_eq!(seen, 63.0);
            let total = (2000.0 * f64::from(dt) * 12.0 + 1e-4).floor() as u32;
            assert_eq!(frame(&clock), (total % 64) as f32, "dt {dt}");
        }
    }

    #[test]
    fn film_and_grain_together_stay_at_30_pictures() {
        let both = GlassEffects {
            grain_motion: true,
            ..flowing(1.0)
        };
        for dt in [0.008_f32, 0.033] {
            let mut clock = EffectClock::default();
            let (mut due, mut frames) = (0_u32, 0_u32);
            let ticks = (60.0 / dt).round() as u32;
            for _ in 0..ticks {
                let before = frame(&clock);
                let new = clock.step(both, dt);
                due += u32::from(new);
                if frame(&clock) != before {
                    assert!(new, "grain moved without a picture");
                    frames += 1;
                }
            }
            let real = f64::from(ticks) * f64::from(dt);
            assert_eq!(due, (real * 30.0 + 1e-4).floor() as u32, "dt {dt}");
            assert!(frames.abs_diff((real * 12.0) as u32) <= 1, "{frames}");
        }
    }

    #[test]
    fn stopping_keeps_the_phase() {
        let mut clock = EffectClock::default();
        run(&mut clock, flowing(1.0), 0.02, 5.0);
        let kept = phase(&clock);
        for still in [
            flowing(0.0),
            GlassEffects::default(),
            flowing(1.0).moving(0.0),
        ] {
            assert_eq!(run(&mut clock, still, 0.1, 30.0), 0);
            assert_eq!(phase(&clock), kept);
        }
        assert!(clock.step(flowing(1.0), 0.034));
        assert_turn(
            phase(&clock),
            f64::from(kept) / TAU + 1.0 / 720.0,
            "resumed",
        );
    }

    #[test]
    fn grain_frame_is_sent_only_while_grain_moves() {
        let mut clock = EffectClock::default();
        run(&mut clock, grainy(0.0), 0.1, 1.0);
        assert_eq!(frame(&clock), 12.0);
        assert_eq!(clock.gpu(GlassEffects::default()), GpuEffects::default());
        run(&mut clock, GlassEffects::default(), 0.1, 1.0);
        assert_eq!(frame(&clock), 12.0);
    }

    #[test]
    fn odd_time_steps_are_bounded_without_a_burst() {
        for (dt, counts_as) in [
            (-1.0, 0.0),
            (f32::NAN, 0.0),
            (f32::NEG_INFINITY, 0.0),
            (0.26, 0.25),
            (3600.0, 0.25),
            (f32::INFINITY, 0.25),
        ] {
            let (mut odd, mut plain) = (EffectClock::default(), EffectClock::default());
            let due = odd.step(flowing(1.0), dt);
            assert_eq!(due, plain.step(flowing(1.0), counts_as), "{dt}");
            assert_eq!(phase(&odd), phase(&plain), "{dt}");
            // Nothing is left over to make a second picture.
            assert!(!odd.step(flowing(1.0), 0.0), "{dt}");
            assert!(odd.step(flowing(1.0), 0.034), "{dt}");
        }
    }

    #[test]
    fn raw_values_never_reach_the_shader() {
        let bad = GlassEffects {
            film: f32::NAN,
            film_nm: f32::INFINITY,
            film_variation: 7.0,
            caustics: -3.0,
            caustic_scale_px: 0.0,
            grain_motion: false,
            speed: f32::NAN,
        };
        let g = EffectClock::default().gpu(bad);
        assert_eq!(g.film, [0.0, 420.0, 1.0, 0.0]);
        assert_eq!(g.light, [0.0, 24.0, 0.0, 0.0]);
    }

    /// Repeatable mixed tick lengths and effect changes.
    fn random(seed: &mut u64, n: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (*seed >> 33) as usize % n
    }

    const TICKS: [f32; 9] = [0.0, 0.001, 0.008, 1.0 / 60.0, 0.033, 0.034, 0.1, 0.25, 9.0];

    #[test]
    fn uneven_ticks_keep_the_pace_of_real_time() {
        for seed in 1..=200_u64 {
            let mut state = seed;
            let speed = [0.01, 0.5, 1.0, 4.0][random(&mut state, 4)];
            let mut clock = EffectClock::default();
            let (mut real, mut due) = (0.0_f64, 0_u32);
            for _ in 0..500 {
                let dt = TICKS[random(&mut state, TICKS.len())];
                due += u32::from(clock.step(flowing(speed), dt));
                real += f64::from(dt.min(0.25));
            }
            let whole = ((real + 1e-5) * 30.0).floor() / 30.0;
            assert!(f64::from(due) <= real * 30.0 + 1.0, "seed {seed}");
            assert_turn(phase(&clock), whole * f64::from(speed) / 24.0, "uneven");
        }
    }

    #[test]
    fn changing_effects_never_jumps_or_overdraws() {
        let d = GlassEffects::default();
        let both = GlassEffects {
            grain_motion: true,
            ..flowing(4.0)
        };
        let sets = [d, flowing(0.0), flowing(4.0), grainy(0.0), both];
        for seed in 1..=500_u64 {
            let mut state = seed;
            let mut clock = EffectClock::default();
            let mut e = d;
            let (mut real, mut due) = (0.0_f64, 0_u32);
            for i in 0..600 {
                if random(&mut state, 4) == 0 {
                    e = sets[random(&mut state, sets.len())];
                }
                let dt = TICKS[random(&mut state, TICKS.len())];
                let counted = f64::from(dt.min(0.25));
                let (at, shown) = (clock.phase, clock.grain_frame);
                let new = clock.step(e, dt);
                due += u32::from(new);
                real += counted;
                let what = format!("seed {seed}, call {i}, dt {dt}, {e:?}");
                let flows = e.speed > 0.0 && e.film > 0.0;
                let steps = (clock.phase - at).rem_euclid(TAU) / TAU * 24.0 * 30.0 / 4.0;
                let most = if flows {
                    (counted * 30.0).floor() + 1.0
                } else {
                    0.0
                };
                assert!(steps < most + 0.01, "{what}: {steps} steps");
                let frames = (clock.grain_frame + 64 - shown) % 64;
                assert!(e.grain_motion || frames == 0, "{what}");
                assert!(frames <= 4, "{what}: {frames} frames");
                assert!(new || (frames == 0 && steps < 0.01), "{what}");
                assert!(flows || e.grain_motion || !new, "{what}");
                assert!((0.0..TURN).contains(&phase(&clock)), "{what}");
                assert!(frame(&clock) <= 63.0, "{what}");
            }
            assert!(f64::from(due) <= real * 30.0 + 1.0, "seed {seed}");
        }
    }

    #[test]
    fn every_value_has_its_own_place_in_the_shader_block() {
        let e = GlassEffects {
            film: 0.1,
            film_nm: 90.0,
            film_variation: 0.2,
            caustics: 0.3,
            caustic_scale_px: 50.0,
            grain_motion: true,
            speed: 2.0,
        };
        let mut clock = EffectClock::default();
        assert!(clock.step(e, 0.25));
        let g = clock.gpu(e);
        assert_eq!(g.film[..3], [0.1, 90.0, 0.2]);
        // 7 steps of 1/30 s at twice the speed, in a loop of 24 s.
        assert_turn(g.film[3], 7.0 / 30.0 * 2.0 / 24.0, "packed");
        assert_eq!(g.light, [0.3, 50.0, 2.0, 0.0]);
    }
}
