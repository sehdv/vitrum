//! Attack on "animations off shows the end state at once".

use super::tests::{LiquidWindow, WINDOW_RGB, draw_first_frame, liquid_with_presence, settings};
use super::*;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

struct State {
    windows: HashMap<Hwnd, ManagedWindow>,
    global_look: Option<LookParams>,
    transition: LookTransition,
    looks: Looks,
    shared: Arc<RwLock<SharedSnapshot>>,
}

impl State {
    fn new() -> Self {
        Self {
            windows: HashMap::new(),
            global_look: None,
            transition: LookTransition::new(LookParams::default()),
            looks: settings(),
            shared: Arc::default(),
        }
    }

    fn send(&mut self, cmd: EngineCmd) {
        assert!(handle_cmd(
            cmd,
            &mut self.windows,
            &mut self.global_look,
            &mut self.transition,
            &mut self.looks,
            &self.shared,
        ));
    }

    fn step(&mut self) {
        step_motion(
            &mut self.windows,
            &mut self.global_look,
            &mut self.transition,
            &self.looks,
            1.0 / 60.0,
        );
    }

    fn prefs(&mut self, change: impl Fn(&mut SystemGlassPrefs)) {
        let mut prefs = self.looks.prefs;
        change(&mut prefs);
        refresh_looks(&mut self.windows, &mut self.looks, prefs, WINDOW_RGB);
    }

    fn renderer(&mut self, hwnd: Hwnd) -> &mut GlassRenderer {
        let win = self.windows.get_mut(&hwnd).expect("attached");
        win.renderer.as_mut().expect("live")
    }
}

fn wished_looks() -> Vec<LookParams> {
    let mut looks: Vec<_> = GlassPreset::ALL
        .into_iter()
        .map(LookParams::from_preset)
        .collect();
    looks.push(LookParams {
        frost: f32::NAN,
        tint: f32::INFINITY,
        ..Default::default()
    });
    looks.push(LookParams {
        tint_color: Some([1.0, 0.0, 0.5]),
        ..Default::default()
    });
    looks
}

/// Commands in any order and in batches: whenever the worker is still, every
/// window has the last look the app asked for.
#[test]
fn any_command_order_ends_at_the_wished_look_while_still() {
    let hidden: Vec<_> = (0..3).map(|_| LiquidWindow::new(false)).collect();
    let looks = wished_looks();
    let text = |v: &dyn std::fmt::Debug| format!("{v:?}");
    let (mut still_steps, mut jumps) = (0, 0);
    for seed in 1..=300u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut state = State::new();
        let mut wanted = looks[rng.below(looks.len())];
        state.send(EngineCmd::SetGlobalLook(wanted));
        let mut trace = Vec::new();
        for _ in 0..40 {
            let hwnd = hidden[rng.below(hidden.len())].hwnd();
            let op = rng.below(9);
            trace.push(op);
            match op {
                0 | 1 => {
                    wanted = looks[rng.below(looks.len())];
                    state.send(EngineCmd::TransitionGlobalLook(wanted));
                }
                2 => {
                    wanted = looks[rng.below(looks.len())];
                    state.send(EngineCmd::SetGlobalLook(wanted));
                }
                3 => {
                    let options = GlassOptions::default();
                    state.send(EngineCmd::Attach { hwnd, options });
                }
                4 => state.send(EngineCmd::Detach(hwnd)),
                5 => state.prefs(|p| p.animations_enabled ^= true),
                6 => {
                    let follow = !state.looks.follow;
                    state.send(EngineCmd::SetFollowSystemPrefs(follow));
                }
                7 => state.prefs(|p| p.high_contrast ^= true),
                _ => {}
            }
            // Some commands arrive in one batch.
            if rng.below(3) == 0 {
                continue;
            }
            let under_way = state.transition.is_active();
            state.step();
            if !state.looks.follow || state.looks.prefs.animations_enabled {
                continue;
            }
            still_steps += 1;
            jumps += usize::from(under_way);
            let case = format!("seed {seed}: {trace:?}");
            assert!(!state.transition.is_active(), "{case}");
            assert_eq!(text(&state.global_look), text(&Some(wanted)), "{case}");
            let (end, solid) = state.looks.adapt(wanted, BackdropReading::default());
            for win in state.windows.values() {
                assert_eq!(text(&win.options.look), text(&wanted), "{case}");
                if let Some(sent) = win.sent.last() {
                    assert_eq!(text(sent), text(&(end, solid)), "{case}");
                }
            }
        }
    }
    assert!(still_steps > 1000 && jumps > 100, "{still_steps} {jumps}");
}

/// Two live solid panes with many lenses: one step ends every movement of both,
/// draws it once and leaves nothing to draw.
#[test]
fn every_renderer_ends_every_movement_in_one_frame() {
    let wins = [LiquidWindow::new(true), LiquidWindow::new(true)];
    let hwnds = [wins[0].hwnd(), wins[1].hwnd()];
    let mut state = State::new();
    state.looks.prefs.transparency_enabled = false;
    for hwnd in hwnds {
        let options = GlassOptions::default();
        state.send(EngineCmd::Attach { hwnd, options });
        // The project's rule for runners without capture.
        if state
            .windows
            .get(&hwnd)
            .is_none_or(|w| w.renderer.is_none())
        {
            eprintln!("SKIP: capture unavailable");
            return;
        }
        if !draw_first_frame(state.renderer(hwnd)) {
            eprintln!("SKIP: no frame arrived");
            return;
        }
    }
    let present = |state: &mut State, hwnd| {
        let renderer = state.renderer(hwnd);
        renderer.render_frame(None).expect("render")
    };
    let mut rng = Rng(0x5EED);
    let mut moved = [0; 2];
    for round in 0..150 {
        // Half the rounds start their movements while still, half get switched off later.
        let late = rng.below(2) == 0;
        state.prefs(|p| p.animations_enabled = late);
        for _ in 0..=rng.below(4) {
            let hwnd = hwnds[rng.below(2)];
            let slot = [0, 1, 7, 15, 16][rng.below(5)];
            let mut spec = LensSpec::capsule(rng.below(60) as f32, 5.0, 40.0, 20.0);
            spec.opacity = [0.4, 1.0, 7.0][rng.below(3)];
            let spec = (rng.below(4) != 0).then_some(spec);
            state.send(match rng.below(4) {
                0 | 1 => EngineCmd::SetLens { hwnd, slot, spec },
                2 => EngineCmd::SetLensSnapped { hwnd, slot, spec },
                _ => EngineCmd::SetLiquid {
                    hwnd,
                    liquid: liquid_with_presence([0.0, 0.3, 1.0][rng.below(3)]),
                },
            });
        }
        if late {
            // With animations on a step ends nothing.
            let before = hwnds.map(|h| state.renderer(h).is_animating());
            state.step();
            let after = hwnds.map(|h| state.renderer(h).is_animating());
            assert_eq!(before, after, "jumped with animations on: round {round}");
            for hwnd in hwnds {
                present(&mut state, hwnd);
            }
            state.prefs(|p| p.animations_enabled = false);
        }
        let was = hwnds.map(|h| state.renderer(h).is_animating());
        state.step();
        for (i, hwnd) in hwnds.into_iter().enumerate() {
            let case = format!("round {round}, window {i}, late {late}");
            assert!(!state.renderer(hwnd).is_animating(), "{case}");
            let drawn = present(&mut state, hwnd);
            assert!(drawn || !was[i], "end state not drawn: {case}");
            moved[i] += usize::from(was[i]);
        }
        // At rest: neither a step nor a change of the setting draws anything.
        for animations in [true, false] {
            state.prefs(|p| p.animations_enabled = animations);
            state.step();
            for hwnd in hwnds {
                assert!(!present(&mut state, hwnd), "redrawn at rest: round {round}");
            }
        }
    }
    assert!(moved[0] > 20 && moved[1] > 20, "{moved:?}");
}
