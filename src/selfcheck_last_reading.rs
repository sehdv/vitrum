//! Attack tests for the rule in `engine.rs` that samples until the reading has settled.

use super::engine_window::window_without_renderer;
use super::*;

fn bgra([r, g, b]: [u8; 3]) -> [u8; 4] {
    [b, g, r, 255]
}

fn with_vibrancy(vibrancy: f32) -> Looks {
    Looks {
        vibrancy,
        ..tests::settings()
    }
}

/// Samples a still backdrop until the reading has settled. Returns the number of samples.
fn settle(win: &mut ManagedWindow, from: [u8; 3], to: [u8; 3], looks: &Looks) -> usize {
    win.tracker = BackdropTracker::default();
    win.tracker.ingest_bgra(&bgra(from));
    win.settled = false;
    let mut samples = 0;
    while !win.settled {
        ingest_sample(win, looks, Some(&bgra(to)));
        samples += 1;
        let look = win.options.look;
        assert!(samples <= 30, "{from:?}->{to:?} never settles: {look:?}");
    }
    win.sent.clear();
    samples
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
fn every_grey_step_settles_at_the_new_backdrop() {
    let mut win = window_without_renderer(2);
    let looks = with_vibrancy(0.0);
    let mut cases = 0;
    for from in 0..=255_u8 {
        for to in 0..=255_u8 {
            cases += 1;
            settle(&mut win, [from; 3], [to; 3], &looks);
            let reading = win.tracker.reading();
            let off = (reading.luma - f32::from(to) / 255.0).abs();
            assert!(off <= 0.005, "{from}->{to}: off by {off}");
        }
    }
    assert_eq!(cases, 65_536);
    settle(&mut win, [0; 3], [255; 3], &looks);
    assert!(win.tracker.reading().prefers_light_ui);
}

/// A look with a NaN never equals itself, so handing it on again would redraw forever.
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
    for look in looks() {
        let mut win = window_without_renderer(2);
        win.options.look = look;
        for strength in strengths {
            let settings = with_vibrancy(strength);
            for from in corners() {
                for to in corners() {
                    cases += 1;
                    settle(&mut win, from, to, &settings);
                    // The frame that the last look caused is read once more.
                    win.settled = false;
                    ingest_sample(&mut win, &settings, Some(&bgra(to)));
                    let case = format!("{from:?}->{to:?} strength {strength} {look:?}");
                    assert!(win.settled && win.sent.is_empty(), "{case}");
                }
            }
        }
    }
    assert_eq!(cases, 26 * 9 * 64);
}

#[test]
fn the_tint_follows_every_changed_reading() {
    for look in looks() {
        for strength in [0.0, 0.001, 0.0011, 1.0, f32::NAN] {
            let settings = with_vibrancy(strength);
            for (to, changed) in [([0; 3], false), ([230; 3], true)] {
                let mut win = window_without_renderer(2);
                win.options.look = look;
                win.tracker.ingest_bgra(&bgra([0; 3]));
                ingest_sample(&mut win, &settings, Some(&bgra(to)));
                let want = usize::from(changed && strength > 0.001);
                assert_eq!(win.sent.len(), want, "strength {strength} {look:?}");
                assert_eq!(win.settled, !changed, "strength {strength} {look:?}");
            }
        }
    }
}

/// Every order of good and failed samples follows one rule: a sample that changes nothing
/// settles the reading, and only one that changes it is handed on.
#[test]
fn every_order_of_samples_follows_the_rule() {
    let (black, white) = (bgra([0; 3]), bgra([255; 3]));
    let samples = [None, Some(&[][..]), Some(&black[..]), Some(&white[..])];
    let settings = with_vibrancy(1.0);
    let mut cases = 0;
    for frame in [0, 1, 2, 8] {
        for mut code in 0..4_usize.pow(6) {
            cases += 1;
            let mut win = window_without_renderer(frame);
            for step in 0..6 {
                let sample = samples[code % 4];
                code /= 4;
                win.settled = false;
                win.sent.clear();
                let before = win.tracker.reading();
                ingest_sample(&mut win, &settings, sample);
                let moved = (win.tracker.reading().luma - before.luma).abs() >= 0.001;
                let case = format!("frame {frame} step {step} {sample:?}");
                assert_eq!(win.settled, !moved, "{case}");
                // Nothing read yet is nothing to hand on.
                let known = win.tracker.reading() != BackdropReading::default();
                assert_eq!(win.sent.len(), usize::from(moved && known), "{case}");
                if sample.is_none() {
                    assert_eq!(win.tracker.reading(), before, "{case}");
                }
            }
        }
    }
    assert_eq!(cases, 4 * 4096);
}

#[test]
fn without_a_renderer_nothing_is_read_or_waited_for() {
    for strength in [0.0, 1.0] {
        let mut win = window_without_renderer(2);
        let looks = with_vibrancy(strength);
        win.settled = false;
        assert!(!win.awaits_sample(&looks), "keeps the worker awake");
        sample_backdrop(&mut win, &looks);
        assert_eq!(win.tracker.reading(), BackdropReading::default());
        assert!(win.sent.is_empty(), "strength {strength}");
    }
}
