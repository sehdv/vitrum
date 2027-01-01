//! Animations off: the glass effects and the moving grain stand still.

use super::tests::{LiquidWindow, WINDOW_RGB, at_rest, draw_first_frame, settings};
use super::*;
use crate::backdrop::{BackdropArea, BackdropImage};
use std::thread::sleep;

/// What a renderer must be given, written out from the rule.
fn expected(wished: GlassEffects, follow: bool, animations: bool) -> GlassEffects {
    if follow && !animations {
        GlassEffects {
            speed: 0.0,
            grain_motion: false,
            ..wished
        }
    } else {
        wished
    }
}

struct Worker {
    windows: HashMap<Hwnd, ManagedWindow>,
    global_look: Option<LookParams>,
    transition: LookTransition,
    looks: Looks,
    shared: Arc<RwLock<SharedSnapshot>>,
}

impl Worker {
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

    fn animations(&mut self, on: bool) {
        let mut prefs = self.looks.prefs;
        prefs.animations_enabled = on;
        refresh_looks(&mut self.windows, &mut self.looks, prefs, WINDOW_RGB);
    }

    fn renderer(&mut self, hwnd: Hwnd) -> Option<&mut GlassRenderer> {
        self.windows.get_mut(&hwnd)?.renderer.as_mut()
    }
}

fn wished_effects() -> Vec<GlassEffects> {
    let mut all: Vec<_> = GlassEffects::ALL_NAMED
        .into_iter()
        .flat_map(|(_, e)| [e, e.moving(1.5)])
        .collect();
    all.push(GlassEffects::default());
    all.push(GlassEffects {
        film: f32::NAN,
        grain_motion: true,
        ..GlassEffects::PEARL.moving(f32::INFINITY)
    });
    all
}

/// Hidden windows and one whose capture fails: no renderer, the same record.
#[test]
fn any_command_order_hands_on_the_still_value_and_keeps_the_wished_one() {
    CAPTURE_FAILS.set(Some(|| CaptureError::Timeout));
    let wins = [
        LiquidWindow::new(false),
        LiquidWindow::new(false),
        LiquidWindow::new(true),
    ];
    let all = wished_effects();
    // NaN is never equal to itself.
    let text = |e: GlassEffects| format!("{e:?}");
    let (mut still_sends, mut moving_sends) = (0, 0);
    for seed in 1..=200u64 {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let mut below = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let mut w = Worker::new();
        let mut model: HashMap<Hwnd, GlassEffects> = HashMap::new();
        let mut trace = Vec::new();
        for _ in 0..50 {
            let hwnd = wins[below(wins.len())].hwnd();
            let before = (w.looks.follow, w.looks.prefs.animations_enabled);
            let op = below(8);
            trace.push(op);
            // Whether this command must hand the window's effects on.
            let mut due: Vec<Hwnd> = Vec::new();
            match op {
                0 => {
                    let options = GlassOptions::default();
                    w.send(EngineCmd::Attach { hwnd, options });
                    model.entry(hwnd).or_default();
                }
                1 => {
                    w.send(EngineCmd::Detach(hwnd));
                    model.remove(&hwnd);
                }
                2 | 3 => {
                    let effects = all[below(all.len())];
                    w.send(EngineCmd::SetEffects { hwnd, effects });
                    if let Some(kept) = model.get_mut(&hwnd) {
                        *kept = effects;
                        due.push(hwnd);
                    }
                }
                4 => {
                    w.send(EngineCmd::SetFollowSystemPrefs(!before.0));
                    due.extend(model.keys());
                }
                5 => {
                    w.animations(!before.1);
                    if before.0 {
                        due.extend(model.keys());
                    }
                }
                6 => {
                    w.send(EngineCmd::SetGlobalLook(LookParams::default()));
                    due.extend(model.keys());
                }
                _ => {
                    w.send(EngineCmd::SetFollowSystemPrefs(before.0));
                }
            }
            let case = format!("seed {seed}: {trace:?}");
            assert_eq!(w.windows.len(), model.len(), "{case}");
            let (follow, animations) = (w.looks.follow, w.looks.prefs.animations_enabled);
            for (hwnd, win) in &mut w.windows {
                let wished = model[hwnd];
                assert!(win.renderer.is_none(), "{case}");
                assert_eq!(text(win.effects), text(wished), "{case}");
                let sent: Vec<_> = std::mem::take(&mut win.sent_effects);
                assert_eq!(!sent.is_empty(), due.contains(hwnd), "{case}");
                for got in sent {
                    assert_eq!(
                        text(got),
                        text(expected(wished, follow, animations)),
                        "{case}"
                    );
                    if follow && !animations {
                        still_sends += 1;
                    } else {
                        moving_sends += 1;
                    }
                }
            }
        }
    }
    assert!(
        still_sends > 300 && moving_sends > 300,
        "{still_sends} {moving_sends}"
    );
    CAPTURE_FAILS.set(None);
}

/// Over a still picture only the effects make new frames.
fn attach_picture(w: &mut Worker, hwnd: Hwnd) {
    w.send(EngineCmd::AttachImage {
        hwnd,
        picture: (BackdropImage::solid([40, 90, 160]), BackdropArea::Window),
        // A look with grain: moving grain is only drawn where it shows.
        options: GlassOptions {
            look: crate::LookParams {
                grain: 0.04,
                ..Default::default()
            },
            ..Default::default()
        },
    });
}

fn frames(w: &mut Worker, hwnd: Hwnd, millis: u64) -> usize {
    let renderer = w.renderer(hwnd).expect("live");
    let start = Instant::now();
    let mut drawn = 0;
    while start.elapsed() < Duration::from_millis(millis) {
        drawn += usize::from(renderer.render_frame(None).expect("render"));
        sleep(Duration::from_millis(5));
    }
    drawn
}

/// A renderer handed the effects it holds stays clean, and draws for any other.
/// Each try needs a fresh renderer: the probe itself hands the value over. A
/// moving one may be due by itself, hence the tries. An attach may fail for now, as
/// the system lets go of the last renderer late; five in a row: `None`.
fn new_renderer_holds(w: &mut Worker, hwnd: Hwnd, effects: GlassEffects) -> Option<bool> {
    let (mut probed, mut unready) = (0, 0);
    while probed < 20 {
        attach_picture(w, hwnd);
        let drawn = w
            .renderer(hwnd)
            .and_then(|r| draw_first_frame(r).then_some(r));
        let Some(renderer) = drawn.and_then(at_rest) else {
            unready += 1;
            if unready == 5 {
                return None;
            }
            sleep(Duration::from_millis(100));
            continue;
        };
        (probed, unready) = (probed + 1, 0);
        renderer.set_effects(effects);
        if matches!(renderer.render_frame(None), Ok(false)) {
            return Some(true);
        }
    }
    Some(false)
}

#[test]
fn a_new_renderer_gets_the_still_value() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let wished = GlassEffects {
        grain_motion: true,
        ..GlassEffects::OIL_SLICK.moving(1.0)
    };
    for (follow, animations) in [(true, false), (true, true), (false, false)] {
        let case = format!("follow {follow}, animations {animations}");
        let mut w = Worker::new();
        w.looks.follow = follow;
        w.looks.prefs.animations_enabled = animations;
        attach_picture(&mut w, hwnd);
        w.send(EngineCmd::SetEffects {
            hwnd,
            effects: wished,
        });
        let given = expected(wished, follow, animations);
        let Some(held) = new_renderer_holds(&mut w, hwnd, given) else {
            eprintln!("SKIP: capture unavailable");
            return;
        };
        assert!(held, "{case}");
        let other = GlassEffects::default();
        assert_eq!(
            new_renderer_holds(&mut w, hwnd, other),
            Some(false),
            "{case}"
        );
        // The other of the two values would have been seen too.
        let not_given = expected(wished, true, given != wished);
        assert_eq!(
            new_renderer_holds(&mut w, hwnd, not_given),
            Some(false),
            "{case}"
        );
        assert_eq!(w.windows[&hwnd].effects, wished, "{case}");
    }
}

#[test]
fn live_effects_stop_and_start_with_the_setting() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let film = GlassEffects::OIL_SLICK.moving(1.0);
    let water = GlassEffects::POOL.moving(2.0);
    for effects in [film, water, GlassEffects::FILM_GRAIN] {
        let mut w = Worker::new();
        attach_picture(&mut w, hwnd);
        if !w.renderer(hwnd).is_some_and(draw_first_frame) {
            eprintln!("SKIP: capture unavailable");
            return;
        }
        w.send(EngineCmd::SetEffects { hwnd, effects });
        let moves = |w: &mut Worker, what: &str| {
            assert!(frames(w, hwnd, 400) > 2, "{what}: {effects:?}");
        };
        let stands = |w: &mut Worker, what: &str| {
            frames(w, hwnd, 20);
            assert_eq!(frames(w, hwnd, 300), 0, "{what}: {effects:?}");
        };
        moves(&mut w, "before");
        w.animations(false);
        stands(&mut w, "animations off");
        w.send(EngineCmd::SetEffects {
            hwnd,
            effects: effects.moving(3.0),
        });
        stands(&mut w, "set while still");
        w.animations(true);
        moves(&mut w, "animations on");
        w.animations(false);
        stands(&mut w, "off again");
        w.send(EngineCmd::SetFollowSystemPrefs(false));
        moves(&mut w, "not following");
        w.send(EngineCmd::SetFollowSystemPrefs(true));
        stands(&mut w, "following again");
    }
}

/// Every mix of values and settings, judged by the clock that paces the redraws:
/// what is handed on while still never makes a picture due.
#[test]
fn no_value_moves_while_still_and_none_is_changed_otherwise() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -1.0,
        0.0,
        1e-6,
        0.5,
        4.0,
        1e9,
    ];
    let strength = [f32::NAN, -1.0, 0.0, 0.5, 9.0];
    // NaN is never equal to itself.
    let text = |e: GlassEffects| format!("{e:?}");
    let runs = |e: GlassEffects| {
        let mut clock = crate::effects::EffectClock::default();
        let dts = [1.0 / 120.0, 0.1, 0.25, 10.0];
        dts.iter()
            .cycle()
            .take(40)
            .filter(|dt| clock.step(e, **dt))
            .count()
    };
    let (mut cases, mut stopped) = (0, 0);
    for bits in 0..32u32 {
        let mut looks = settings();
        looks.follow = bits & 1 != 0;
        looks.prefs.animations_enabled = bits & 2 != 0;
        looks.prefs.high_contrast = bits & 4 != 0;
        looks.prefs.transparency_enabled = bits & 8 != 0;
        looks.prefs.apps_use_light_theme = bits & 16 != 0;
        let (follow, animations) = (looks.follow, looks.prefs.animations_enabled);
        for speed in odd {
            for film in strength {
                for caustics in strength {
                    for grain_motion in [false, true] {
                        let wished = GlassEffects {
                            film,
                            caustics,
                            grain_motion,
                            speed,
                            film_nm: speed,
                            film_variation: film,
                            caustic_scale_px: caustics,
                        };
                        let got = looks.effects(wished);
                        let case = format!("bits {bits}: {wished:?}");
                        let want = expected(wished, follow, animations);
                        assert_eq!(text(got), text(want), "{case}");
                        cases += 1;
                        if follow && !animations {
                            assert_eq!(runs(got), 0, "{case}");
                            assert_eq!(text(looks.effects(got)), text(got), "{case}");
                            stopped += usize::from(runs(wished) > 0);
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 32 * 9 * 5 * 5 * 2);
    assert!(stopped > 500, "{stopped}");
}

/// Effects at rest cost no redraw, however the settings change; stopping moving
/// ones costs at most the one picture that shows them at rest.
#[test]
fn a_change_of_setting_costs_no_needless_frame() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let mut w = Worker::new();
    attach_picture(&mut w, hwnd);
    if !w.renderer(hwnd).is_some_and(draw_first_frame) {
        eprintln!("SKIP: capture unavailable");
        return;
    }
    let toggles = [
        (true, false),
        (false, false),
        (false, true),
        (true, true),
        (true, false),
        (true, true),
    ];
    let still_wished = [
        GlassEffects::default(),
        GlassEffects::PEARL,
        GlassEffects::POOL,
        // A speed that moves nothing: the value changes with the setting, the picture does not.
        GlassEffects::default().moving(4.0),
    ];
    for effects in still_wished {
        w.send(EngineCmd::SetEffects { hwnd, effects });
        frames(&mut w, hwnd, 20);
        for (follow, animations) in toggles {
            w.send(EngineCmd::SetFollowSystemPrefs(follow));
            w.animations(animations);
            w.send(EngineCmd::SetEffects { hwnd, effects });
            let case = format!("{effects:?}, {follow} {animations}");
            // A changed value is drawn once; one that stands still is never changed.
            let limit = usize::from(effects.speed > 0.0);
            assert!(frames(&mut w, hwnd, 60) <= limit, "{case}");
        }
    }
    let effects = GlassEffects::SOAP_FILM.moving(4.0);
    w.send(EngineCmd::SetEffects { hwnd, effects });
    assert!(frames(&mut w, hwnd, 300) > 2);
    w.animations(false);
    assert!(frames(&mut w, hwnd, 300) <= 1);
}
