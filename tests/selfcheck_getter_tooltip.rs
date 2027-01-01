//! The state `GlassTooltip` reports to screen readers.

use vitrum::components::{GlassTooltip, UiRect};

#[derive(Debug, Clone, Copy)]
enum Op {
    /// Show with this number as anchor position, size and gap.
    Show(f32),
    Hide,
    Step(f32),
}

fn apply(tip: &mut GlassTooltip, op: Op) {
    match op {
        Op::Show(n) => tip.show_for_anchor(
            UiRect::new(n, n, n, n),
            n,
            n,
            UiRect::new(0.0, 0.0, 400.0, 300.0),
            n,
        ),
        Op::Hide => tip.hide(),
        Op::Step(dt) => {
            tip.step(dt);
        }
    }
}

#[test]
fn a_new_tooltip_is_not_visible() {
    assert!(!GlassTooltip::new().is_visible());
    assert!(!GlassTooltip::default().is_visible());
}

#[test]
fn is_visible_follows_the_last_request() {
    let hostile = [
        100.0,
        0.0,
        -50.0,
        1.0e30,
        f32::MAX,
        f32::MIN,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ];
    let steps = [0.0, 1.0 / 60.0, 10.0, -1.0, f32::NAN, f32::INFINITY];
    for n in hostile {
        for dt in steps {
            let mut tip = GlassTooltip::new();
            let script = [
                (Op::Step(dt), false),
                (Op::Hide, false),
                (Op::Show(n), true),
                (Op::Step(dt), true),
                (Op::Show(n), true),
                (Op::Hide, false),
                (Op::Step(dt), false),
                (Op::Hide, false),
                (Op::Show(n), true),
            ];
            for (op, visible) in script {
                apply(&mut tip, op);
                assert_eq!(tip.is_visible(), visible, "{op:?} with n={n}, dt={dt}");
            }
        }
    }
}

#[test]
fn is_visible_is_the_request_not_the_fade() {
    let mut tip = GlassTooltip::new();
    apply(&mut tip, Op::Show(100.0));
    assert!(tip.is_visible(), "asked for, though nothing is drawn yet");
    assert!(tip.lens_spec().is_none());

    for _ in 0..60 {
        apply(&mut tip, Op::Step(1.0 / 60.0));
    }
    apply(&mut tip, Op::Hide);
    assert!(!tip.is_visible(), "hidden, though still fading out");
    assert!(tip.lens_spec().is_some());
}
