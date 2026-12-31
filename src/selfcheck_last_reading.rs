//! Attack tests for the last-reading rule in `engine.rs`.

use super::*;

/// The frost-free gates of `GlassRenderer`, which needs a window: `set_backdrop_luma` and `set_look`.
struct Gates {
    luma: f32,
    look: LookParams,
}

impl Gates {
    fn apply(&mut self, luma: f32, look: Option<LookParams>) -> bool {
        let mut dirty = false;
        if (self.luma - luma).abs() > 0.005 {
            self.luma = luma;
            dirty = true;
        }
        if let Some(look) = look
            && self.look != look
        {
            self.look = look;
            dirty = true;
        }
        dirty
    }
}

/// Reads a still backdrop until no further frame is drawn. Returns samples and final reading.
fn settle(from: [u8; 3], to: [u8; 3], look: LookParams, strength: f32) -> (usize, BackdropReading) {
    let bgra = |[r, g, b]: [u8; 3]| [b, g, r, 255];
    let mut tracker = BackdropTracker::default();
    let first = tracker.ingest_bgra(&bgra(from));
    let mut gates = Gates {
        luma: first.luma,
        look: apply_vibrancy(look, first, strength),
    };
    let mut rule = SampleRule::default();
    let (mut frame, mut samples, mut dirty) = (1_u64, 0_usize, true);
    while dirty && samples < 500 {
        frame += 1;
        if !rule.drawn(frame) {
            assert!(!rule.idle(Duration::ZERO));
            assert!(rule.idle(QUIET_GAP), "frame {frame} is never read");
        }
        rule.read();
        samples += 1;
        let previous = tracker.reading();
        let reading = tracker.ingest_bgra(&bgra(to));
        dirty = gates.apply(
            reading.luma,
            vibrant_look(look, previous, reading, strength),
        );
    }
    assert!(
        !dirty,
        "{from:?}->{to:?} strength {strength} still draws after {samples} samples: {look:?}"
    );
    (samples, tracker.reading())
}

trait PartialEqSelf {
    /// `false` for a look that holds a NaN.
    fn partial_eq_self(&self) -> bool;
}

impl PartialEqSelf for LookParams {
    fn partial_eq_self(&self) -> bool {
        !format!("{self:?}").contains("NaN")
    }
}

fn corners() -> Vec<[u8; 3]> {
    (0..8_u8)
        .map(|i| [(i & 1) * 255, (i >> 1 & 1) * 255, (i >> 2 & 1) * 255])
        .collect()
}

/// Looks that are odd but accepted: non-finite values are sanitized only on upload.
fn looks() -> Vec<LookParams> {
    let base = LookParams::default();
    let mut all = vec![
        base,
        LookParams::from_preset(GlassPreset::Frosted),
        LookParams::from_preset(GlassPreset::LightFrost),
        LookParams {
            tint_color: Some([0.0; 3]),
            ..base
        },
        LookParams {
            tint_color: Some([1.0, 0.0, f32::NAN]),
            ..base
        },
    ];
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for field in 0..7 {
            let mut look = base;
            *[
                &mut look.frost,
                &mut look.tint,
                &mut look.refraction,
                &mut look.dispersion,
                &mut look.saturation,
                &mut look.rim_light,
                &mut look.grain,
            ][field] = bad;
            all.push(look);
        }
    }
    all
}

#[test]
fn every_event_order_follows_the_rule() {
    #[derive(Clone, Copy)]
    enum Event {
        Draw { read_ok: bool },
        Tick { since: Duration, read_ok: bool },
    }
    let tick = |since, read_ok| Event::Tick { since, read_ok };
    let events = [
        Event::Draw { read_ok: true },
        Event::Draw { read_ok: false },
        tick(Duration::ZERO, true),
        tick(Duration::from_nanos(99_999_999), true),
        tick(Duration::from_millis(100), true),
        tick(Duration::from_millis(100), false),
        tick(Duration::MAX, true),
    ];
    let mut cases = 0;
    for start in [0_u64, 5, 13] {
        for mut code in 0..7_u32.pow(7) {
            cases += 1;
            let order = code;
            let mut rule = SampleRule::default();
            let mut frame = start;
            // Spec: a drawn frame stays unread until a successful read or one idle try.
            let mut unread = false;
            for step in 0..7 {
                match events[(code % 7) as usize] {
                    Event::Draw { read_ok } => {
                        frame += 1;
                        let due = rule.drawn(frame);
                        assert_eq!(due, frame == 1 || frame.is_multiple_of(8), "frame {frame}");
                        unread = !(due && read_ok);
                        if due && read_ok {
                            rule.read();
                        }
                    }
                    Event::Tick { since, read_ok } => {
                        let due = rule.idle(since);
                        let want = unread && since >= Duration::from_millis(100);
                        assert_eq!(due, want, "start {start} order {order} step {step}");
                        if due {
                            unread = false;
                            if read_ok {
                                rule.read();
                            }
                        }
                    }
                }
                code /= 7;
            }
        }
    }
    assert_eq!(cases, 3 * 823_543);
}

#[test]
fn cadence_is_unchanged_up_to_the_last_frame_number() {
    for frame in (1..=4096_u64).chain(u64::MAX - 16..=u64::MAX) {
        let due = SampleRule::default().drawn(frame);
        assert_eq!(due, frame == 1 || frame.is_multiple_of(8), "frame {frame}");
    }
}

#[test]
fn every_grey_step_settles_near_the_new_backdrop() {
    let mut cases = 0;
    let mut longest = 0;
    for from in 0..=255_u8 {
        for to in 0..=255_u8 {
            cases += 1;
            let (samples, reading) = settle([from; 3], [to; 3], LookParams::default(), 0.0);
            longest = longest.max(samples);
            let off = (reading.luma - f32::from(to) / 255.0).abs();
            assert!(off <= 0.005 / 0.22 + 1e-6, "{from}->{to}: off by {off}");
        }
    }
    assert_eq!(cases, 65_536);
    println!("longest grey settle: {longest}");
    assert!(longest <= 17, "{longest}");
}

#[test]
fn every_look_and_strength_comes_to_rest() {
    let strengths = [
        0.0,
        0.001,
        0.0011,
        0.35,
        1.0,
        5.0,
        -1.0,
        f32::NAN,
        f32::INFINITY,
    ];
    let mut cases = 0;
    let mut longest = 0;
    for look in looks() {
        for strength in strengths {
            for from in corners() {
                for to in corners() {
                    cases += 1;
                    longest = longest.max(settle(from, to, look, strength).0);
                }
            }
        }
    }
    assert_eq!(cases, 26 * 9 * 64);
    println!("longest settle: {longest}");
}

#[test]
fn the_tint_follows_every_reading_unless_it_would_redraw_forever() {
    let old = BackdropReading::default();
    let new = BackdropReading { luma: 0.9, ..old };
    for look in looks() {
        let comparable = look.partial_eq_self();
        for strength in [0.0, 0.001, 0.0011, 1.0, f32::NAN] {
            for (previous, reading) in [(old, old), (old, new)] {
                let got = vibrant_look(look, previous, reading, strength).is_some();
                let want = strength > 0.001 && (comparable || previous != reading);
                assert_eq!(got, want, "strength {strength} {look:?}");
            }
        }
    }
}

#[test]
fn a_read_without_a_renderer_leaves_the_frame_unread() {
    for strength in [0.0, 1.0] {
        let mut win = ManagedWindow {
            renderer: None,
            options: GlassOptions::default(),
            tracker: BackdropTracker::default(),
            monitor: MonitorTracker::default(),
            recovery: RecoveryBackoff::default(),
            next_recovery_at: None,
            status: WindowStatus::Running,
            last_render: Instant::now(),
            frame_counter: 2,
            sampling: SampleRule::default(),
            last_pacing: None,
            was_rendered: true,
        };
        win.sampling.drawn(win.frame_counter);
        sample_backdrop(&mut win, strength);
        assert_eq!(win.tracker.reading(), BackdropReading::default());
        assert!(
            win.sampling.idle(QUIET_GAP),
            "a failed read counted as read"
        );
    }
}
