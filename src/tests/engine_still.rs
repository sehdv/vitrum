//! Animations off: the end state shows at once.

use super::tests::{LiquidWindow, WINDOW_RGB, draw_first_frame, liquid_with_presence, settings};
use super::*;

/// What the worker holds, driven by hand.
struct Worker {
    windows: HashMap<Hwnd, ManagedWindow>,
    global_look: Option<LookParams>,
    transition: LookTransition,
    looks: Looks,
    shared: Arc<RwLock<SharedSnapshot>>,
}

impl Worker {
    fn new(follow: bool, animations_enabled: bool) -> Self {
        let mut looks = settings();
        looks.follow = follow;
        looks.prefs.animations_enabled = animations_enabled;
        Self {
            windows: HashMap::new(),
            global_look: None,
            transition: LookTransition::new(LookParams::default()),
            looks,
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

    fn attach(&mut self, hwnd: Hwnd) {
        let options = GlassOptions::default();
        self.send(EngineCmd::Attach { hwnd, options });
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

    /// The looks handed on since the last call, per window.
    fn sent(&mut self) -> Vec<Vec<LookParams>> {
        self.windows
            .values_mut()
            .map(|w| w.sent.drain(..).map(|s| s.0).collect())
            .collect()
    }
}

#[test]
fn look_transition_jumps_while_still_and_springs_otherwise() {
    let hidden = [LiquidWindow::new(false), LiquidWindow::new(false)];
    for preset in GlassPreset::ALL {
        let target = LookParams::from_preset(preset);
        for start in [None, Some(GlassPreset::Liquid), Some(GlassPreset::Frosted)] {
            let start = start.map(LookParams::from_preset);
            for (follow, animations) in [(true, false), (true, true), (false, false)] {
                let case = format!("{preset:?} from {start:?}, {follow} {animations}");
                let mut w = Worker::new(follow, animations);
                hidden.iter().for_each(|win| w.attach(win.hwnd()));
                if let Some(look) = start {
                    w.send(EngineCmd::SetGlobalLook(look));
                }
                w.sent();
                w.send(EngineCmd::TransitionGlobalLook(target));
                w.step();
                if start.unwrap_or_default() == target {
                    assert_eq!(w.sent(), vec![vec![]; 2], "{case}");
                    continue;
                }
                let (end, _) = w.looks.adapt(target, BackdropReading::default());
                if follow && !animations {
                    assert_eq!(w.sent(), vec![vec![end]; 2], "{case}");
                } else {
                    assert!(w.transition.is_active(), "{case}");
                    assert!(w.sent().iter().all(|s| s != &[end]), "{case}");
                    (0..120).for_each(|_| w.step());
                    assert!(w.sent().iter().all(|s| s.len() > 1), "{case}");
                }
                assert_eq!(w.global_look, Some(target), "{case}");
                assert!(!w.transition.is_active(), "{case}");
                w.step();
                assert_eq!(w.sent(), vec![vec![]; 2], "at rest: {case}");
            }
        }
    }
}

#[test]
fn look_transition_under_way_jumps_when_animations_go_off() {
    let hidden = LiquidWindow::new(false);
    let target = LookParams::from_preset(GlassPreset::Frosted);
    let mut w = Worker::new(true, true);
    w.attach(hidden.hwnd());
    w.send(EngineCmd::TransitionGlobalLook(target));
    w.step();
    assert!(w.transition.is_active());
    let mut prefs = w.looks.prefs;
    prefs.animations_enabled = false;
    refresh_looks(&mut w.windows, &mut w.looks, prefs, WINDOW_RGB);
    w.sent();
    w.step();
    let (end, _) = w.looks.adapt(target, BackdropReading::default());
    assert_eq!(w.sent(), [[end]]);
    assert!(!w.transition.is_active());
}

/// Panes are solid here, so a new screen frame alone never presents one.
#[test]
fn lens_and_presence_movements_jump_while_still() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let lens = |x| Some(LensSpec::capsule(x, 10.0, 40.0, 20.0));
    let set = |x| EngineCmd::SetLens {
        hwnd,
        slot: 0,
        spec: x,
    };
    let held = || EngineCmd::SetLensSnapped {
        hwnd,
        slot: 0,
        spec: lens(10.0),
    };
    let liquid = || EngineCmd::SetLiquid {
        hwnd,
        liquid: liquid_with_presence(0.3),
    };
    type Case<'a> = (&'a str, &'a dyn Fn(&mut Worker), &'a dyn Fn() -> EngineCmd);
    let cases: [Case; 4] = [
        ("new lens", &|_| {}, &|| set(lens(10.0))),
        ("lens move", &|w| w.send(held()), &|| set(lens(60.0))),
        ("lens fade", &|w| w.send(held()), &|| set(None)),
        ("presence", &|_| {}, &liquid),
    ];
    for (name, prepare, movement) in cases {
        for (follow, animations) in [(true, false), (true, true), (false, false)] {
            let case = format!("{name}, {follow} {animations}");
            let mut w = Worker::new(follow, animations);
            w.looks.prefs.transparency_enabled = false;
            // Following off leaves the pane glass, so make it solid by hand.
            w.attach(hwnd);
            prepare(&mut w);
            let Some(renderer) = w.windows.get_mut(&hwnd).and_then(|m| m.renderer.as_mut()) else {
                eprintln!("SKIP {case}: capture unavailable");
                return;
            };
            renderer.set_solid_backdrop(Some(WINDOW_RGB));
            if !draw_first_frame(renderer) {
                eprintln!("SKIP {case}: no frame arrived");
                return;
            }
            let animating = |w: &Worker| {
                let renderer = w.windows[&hwnd].renderer.as_ref();
                renderer.expect("live").is_animating()
            };
            let presented = |w: &mut Worker| {
                let renderer = w.windows.get_mut(&hwnd).and_then(|m| m.renderer.as_mut());
                renderer.expect("live").render_frame(None).expect("render")
            };
            w.send(movement());
            w.step();
            if !follow || animations {
                assert!(animating(&w), "{case}");
                presented(&mut w);
                // The setting goes off, or following comes back, mid-movement.
                w.looks.follow = true;
                w.looks.prefs.animations_enabled = false;
                w.step();
            }
            assert!(!animating(&w), "{case}");
            assert!(presented(&mut w), "end state not drawn: {case}");
            w.step();
            assert!(!presented(&mut w), "redrawn at rest: {case}");
        }
    }
}
