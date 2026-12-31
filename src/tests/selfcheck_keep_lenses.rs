//! Attacks on the lenses a window keeps (child module of `engine`, so it reaches the worker's
//! parts).

use std::sync::atomic::Ordering::SeqCst;

use super::tests::{
    Lenses, PROBE, PROBED, STARVED, SWITCH, TestWindow, handle, lock, renderer_with, settle,
    wait_until,
};
use super::*;

const PATIENT: Duration = Duration::from_secs(60);

/// The worker's state without its loop.
struct Bench {
    windows: HashMap<Hwnd, ManagedWindow>,
    global_look: Option<LookParams>,
    transition: LookTransition,
    vibrancy: f32,
    shared: Arc<RwLock<SharedSnapshot>>,
}

impl Bench {
    fn new() -> Self {
        Self {
            windows: HashMap::new(),
            global_look: None,
            transition: LookTransition::new(LookParams::default()),
            vibrancy: 0.0,
            shared: Arc::default(),
        }
    }

    fn send(&mut self, cmd: EngineCmd) {
        assert!(handle(
            cmd,
            &mut self.windows,
            &mut self.global_look,
            &mut self.transition,
            &mut self.vibrancy,
            &self.shared,
        ));
    }
}

fn attach(hwnd: Hwnd) -> EngineCmd {
    EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    }
}

/// The next number of a fixed sequence (xorshift), below `bound`.
fn draw(state: &mut u64, bound: usize) -> usize {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state % bound as u64) as usize
}

/// Ordinary and odd lenses: faint, invisible, tinted, far off, not a number.
fn odd_lens(kind: usize, at: f32) -> LensSpec {
    let mut spec = LensSpec::capsule(at, 3.0, 30.0, 20.0);
    match kind % 6 {
        1 => spec.opacity = 0.4,
        2 => spec.opacity = 0.0,
        3 => spec = spec.with_tint(0.1, 0.5, 0.9, 0.3),
        4 => (spec.x, spec.y) = (-500.0, 1.0e6),
        5 => (spec.x, spec.rim_boost) = (f32::NAN, f32::INFINITY),
        _ => {}
    }
    spec
}

#[test]
fn long_streams_of_every_command_keep_each_record_right() {
    let owned = [(); 3].map(|()| TestWindow::hidden());
    let stranger = TestWindow::hidden();
    let gone = Hwnd::new(0x7FFF_0011).expect("non-zero");
    let targets = [
        owned[0].hwnd(),
        owned[1].hwnd(),
        owned[2].hwnd(),
        stranger.hwnd(),
        gone,
    ];
    let mut bench = Bench::new();
    let mut model: HashMap<Hwnd, Lenses> = HashMap::new();
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut kept_most = 0;

    for step in 0..40_000 {
        let which = draw(&mut state, targets.len());
        let hwnd = targets[which];
        let slot = match draw(&mut state, 20) {
            18 => MAX_LENSES + draw(&mut state, 3),
            19 => usize::MAX,
            n => n % MAX_LENSES,
        };
        let spec = (draw(&mut state, 3) > 0)
            .then(|| odd_lens(draw(&mut state, 6), draw(&mut state, 90) as f32));
        let mut record = |slot: usize| {
            if let Some(kept) = model.get_mut(&hwnd).and_then(|m| m.get_mut(slot)) {
                *kept = spec;
            }
        };
        match draw(&mut state, 40) {
            // The stranger is never attached.
            0 if which != 3 => {
                bench.send(attach(hwnd));
                if which != 4 {
                    model.insert(hwnd, [None; MAX_LENSES]);
                }
            }
            1 => {
                bench.send(EngineCmd::Detach(hwnd));
                model.remove(&hwnd);
            }
            2 => bench.send(EngineCmd::SetCursor {
                hwnd,
                cursor_px: Some([1.0, 2.0]),
            }),
            3 => bench.send(EngineCmd::SetWindowOptions {
                hwnd,
                options: GlassOptions::default(),
            }),
            4 => bench.send(EngineCmd::SetVibrancy(0.5)),
            5 => bench.send(EngineCmd::SetGlobalLook(LookParams::default())),
            6 => bench.send(EngineCmd::TransitionGlobalLook(LookParams::default())),
            n if n % 2 == 0 => {
                bench.send(EngineCmd::SetLens { hwnd, slot, spec });
                record(slot);
            }
            _ => {
                bench.send(EngineCmd::SetLensSnapped { hwnd, slot, spec });
                record(slot);
            }
        }
        // Text, so that a lens that is not a number still equals itself.
        for hwnd in targets {
            assert_eq!(
                format!("{:?}", bench.windows.get(&hwnd).map(|w| w.lenses)),
                format!("{:?}", model.get(&hwnd)),
                "step {step}, window {hwnd:?}"
            );
        }
        kept_most = kept_most.max(model.values().flat_map(|m| m.iter().flatten()).count());
    }
    assert!(kept_most >= MAX_LENSES, "the streams kept only {kept_most}");
}

#[test]
fn a_new_renderer_holds_exactly_the_lenses_it_was_given_at_rest() {
    let window = TestWindow::hidden();
    window.show();
    let hwnd = window.hwnd();

    let mut banks: Vec<Lenses> = vec![[None; MAX_LENSES]];
    for kind in 0..6 {
        banks.push(std::array::from_fn(|i| {
            Some(odd_lens(kind, i as f32 * 7.0))
        }));
    }
    for slot in 0..MAX_LENSES {
        let mut bank = [None; MAX_LENSES];
        bank[slot] = Some(odd_lens(0, 11.0));
        banks.push(bank);
    }
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    for _ in 0..20 {
        banks.push(std::array::from_fn(|i| {
            (draw(&mut state, 2) == 0).then(|| odd_lens(draw(&mut state, 6), i as f32))
        }));
    }
    assert_eq!(banks.len(), 43);

    for (case, bank) in banks.iter().enumerate() {
        let mut renderer =
            renderer_with(hwnd, GlassOptions::default(), bank).expect("attach a renderer");
        assert!(!renderer.is_animating(), "bank {case} fades or moves");
        for (slot, want) in bank.iter().enumerate() {
            // Nothing to animate towards what is already there.
            if want.is_some() {
                renderer.set_lens(slot, *want);
                assert!(
                    !renderer.is_animating(),
                    "bank {case} slot {slot}: not there"
                );
            }
            // Only a lens that can be seen has something to fade out.
            renderer.set_lens(slot, None);
            assert_eq!(
                renderer.is_animating(),
                want.is_some_and(|l| l.opacity > 0.0),
                "bank {case} slot {slot}: {want:?}"
            );
            renderer.set_lens_snapped(slot, None);
        }
    }
}

#[test]
fn a_live_renderer_still_springs_and_snaps_as_before() {
    let window = TestWindow::hidden();
    window.show();
    let hwnd = window.hwnd();
    let mut bench = Bench::new();
    bench.send(attach(hwnd));
    let first = Some(odd_lens(0, 5.0));
    let second = Some(odd_lens(0, 60.0));
    let steps = [
        (false, 0, first, true),
        (true, 0, second, false),
        (false, 0, first, true),
        (true, 0, first, false),
        (false, 0, None, true),
        (true, 0, None, false),
        (false, MAX_LENSES, first, false),
        (true, usize::MAX, first, false),
    ];
    for (step, (snapped, slot, spec, moving)) in steps.into_iter().enumerate() {
        bench.send(if snapped {
            EngineCmd::SetLensSnapped { hwnd, slot, spec }
        } else {
            EngineCmd::SetLens { hwnd, slot, spec }
        });
        let renderer = bench.windows[&hwnd].renderer.as_ref().expect("a renderer");
        assert_eq!(renderer.is_animating(), moving, "step {step}");
        if let Some(kept) = bench.windows[&hwnd].lenses.get(slot) {
            assert_eq!(*kept, spec, "step {step}: not recorded");
        }
    }
}

#[test]
fn lenses_changed_while_no_renderer_can_be_made_are_all_in_the_one_that_comes() {
    let _switch = lock(&SWITCH);
    STARVED.store(0, SeqCst);
    let (blocked, free) = (TestWindow::hidden(), TestWindow::hidden());
    let (hwnd, other) = (blocked.hwnd(), free.hwnd());
    let arm = |hwnd: Hwnd, want: Lenses| {
        *lock(&PROBED) = None;
        *lock(&PROBE) = Some((hwnd.0, want));
    };
    let probed = || {
        assert!(wait_until(PATIENT, || lock(&PROBED).is_some()), "no frame");
        *lock(&PROBED)
    };

    let engine = GlassEngine::default();
    engine.attach(hwnd, GlassOptions::default());
    engine.attach(other, GlassOptions::default());
    let mut want: Lenses = [None; MAX_LENSES];
    let mut others: Lenses = [None; MAX_LENSES];
    for (slot, lens) in want.iter_mut().enumerate() {
        *lens = Some(odd_lens(0, slot as f32 * 6.0));
        engine.set_lens(hwnd, slot, *lens);
    }
    others[7] = Some(odd_lens(3, 44.0));
    engine.set_lens(other, 7, others[7]);
    settle(&engine);

    // A window takes one renderer at a time, so this one keeps the engine's from being made.
    let blocker = GlassRenderer::attach(hwnd, CaptureConfig::default(), GlassOptions::default())
        .expect("attach the blocker");
    blocked.show();
    assert!(wait_until(PATIENT, || {
        engine.status(hwnd) == Some(WindowStatus::Recovering)
    }));
    for slot in (0..MAX_LENSES).step_by(2) {
        want[slot] = None;
        engine.set_lens(hwnd, slot, None);
    }
    for slot in (1..MAX_LENSES).step_by(4) {
        want[slot] = Some(odd_lens(1, 90.0 - slot as f32));
        engine.set_lens_snapped(hwnd, slot, want[slot]);
    }
    settle(&engine);
    assert_eq!(engine.status(hwnd), Some(WindowStatus::Recovering));

    arm(hwnd, want);
    drop(blocker);
    assert_eq!(probed(), Some(true), "after the outage");

    // The other window kept its own.
    arm(other, others);
    free.show();
    engine.set_cursor(other, Some([4.0, 4.0]));
    assert_eq!(probed(), Some(true), "the other window");
}
