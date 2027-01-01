//! Following the Windows accessibility settings: what the renderers are given.

use super::tests::{LiquidWindow, WINDOW_RGB, liquid_with_presence, settings};
use super::*;

/// Every mix of high contrast, transparency and app theme.
fn all_prefs() -> impl Iterator<Item = SystemGlassPrefs> {
    (0..8).map(|bits| SystemGlassPrefs {
        high_contrast: bits & 1 != 0,
        transparency_enabled: bits & 2 == 0,
        apps_use_light_theme: bits & 4 != 0,
        ..Default::default()
    })
}

fn reading(dominant_rgb: [f32; 3], prefers_light_ui: bool) -> BackdropReading {
    BackdropReading {
        dominant_rgb,
        prefers_light_ui,
        ..Default::default()
    }
}

fn readings() -> [BackdropReading; 2] {
    [
        reading([0.9, 0.1, 0.2], false),
        reading([0.1, 0.8, 0.9], true),
    ]
}

/// `Debug` prints every float so that it reads back to the same bits.
fn bits(value: impl std::fmt::Debug) -> String {
    format!("{value:?}")
}

/// What a renderer must get, composed straight from the public helpers.
fn expected(
    wished: LookParams,
    reading: BackdropReading,
    looks: Looks,
) -> (LookParams, Option<[f32; 3]>) {
    let p = looks.prefs;
    if looks.follow && (p.high_contrast || !p.transparency_enabled) {
        (
            effective_look_for_prefs(wished, p),
            solid_backdrop_for_prefs(wished, p, looks.window_rgb),
        )
    } else {
        (apply_vibrancy(wished, reading, looks.vibrancy), None)
    }
}

#[test]
fn helper_adapts_only_solid_panes_and_restores_every_bit() {
    for preset in GlassPreset::ALL {
        let wished = LookParams::from_preset(preset);
        for (prefs, vibrancy, follow) in all_prefs()
            .flat_map(|p| [(p, 0.0), (p, 0.5)])
            .flat_map(|(p, v)| [(p, v, true), (p, v, false)])
        {
            for reading in readings() {
                let looks = Looks {
                    prefs,
                    vibrancy,
                    follow,
                    ..settings()
                };
                let got = looks.adapt(wished, reading);
                assert_eq!(
                    bits(got),
                    bits(expected(wished, reading, looks)),
                    "{preset:?} {looks:?}"
                );
                let solid = follow && (prefs.high_contrast || !prefs.transparency_enabled);
                assert_eq!(got.1.is_some(), solid, "{preset:?} {looks:?}");
                if solid {
                    assert_eq!(bits(got), bits(looks.adapt(wished, readings()[0])));
                } else {
                    assert_eq!(got.0.tone, wished.tone, "Auto follows the backdrop");
                }

                // There and back again.
                let mut moved = looks;
                for other in all_prefs() {
                    moved.refresh(other, [1.0; 3]);
                    moved.refresh(prefs, WINDOW_RGB);
                    assert_eq!(bits(moved.adapt(wished, reading)), bits(got));
                }
            }
        }
    }
}

#[test]
fn refresh_reports_a_change_only_while_following() {
    let base = settings();
    let solid = SystemGlassPrefs {
        transparency_enabled: false,
        ..base.prefs
    };
    for follow in [true, false] {
        for (prefs, rgb, changed) in [
            (base.prefs, WINDOW_RGB, false),
            (solid, WINDOW_RGB, true),
            (base.prefs, [0.0; 3], true),
            (solid, [0.0; 3], true),
        ] {
            let mut looks = Looks { follow, ..base };
            assert_eq!(looks.refresh(prefs, rgb), changed && follow);
            assert_eq!((looks.prefs, looks.window_rgb), (prefs, rgb), "stored");
            assert!(!looks.refresh(prefs, rgb), "the second time");
        }
    }
}

#[test]
fn settings_are_read_once_a_second_while_a_window_is_attached() {
    for (millis, attached, due) in [
        (0, true, false),
        (999, true, false),
        (1000, true, true),
        (3_600_000, true, true),
        (0, false, false),
        (1000, false, false),
        (3_600_000, false, false),
    ] {
        assert_eq!(
            read_due(Duration::from_millis(millis), attached),
            due,
            "{millis} ms, attached {attached}"
        );
    }
}

#[test]
fn creation_gives_the_adapted_look_without_vibrancy() {
    let options = GlassOptions {
        look: LookParams::from_preset(GlassPreset::VisionGlass),
        cursor_sheen: 0.75,
        ..Default::default()
    };
    for prefs in all_prefs() {
        for follow in [true, false] {
            let looks = Looks {
                prefs,
                follow,
                vibrancy: 0.5,
                ..settings()
            };
            let none = Looks {
                vibrancy: 0.0,
                ..looks
            };
            let (look, solid) = expected(options.look, BackdropReading::default(), none);
            assert_eq!(
                bits(creation_look(options, &looks)),
                bits((GlassOptions { look, ..options }, solid)),
                "{looks:?}"
            );
        }
    }
}

/// Two hidden windows, so no renderer and no capture are needed.
#[test]
fn only_commands_that_change_a_look_send_one() {
    let (a, b) = (LiquidWindow::new(false), LiquidWindow::new(false));
    let (a, b) = (a.hwnd(), b.hwnd());
    let wished = LookParams::from_preset(GlassPreset::VisionGlass);
    let other = LookParams::from_preset(GlassPreset::Frosted);
    let options = GlassOptions {
        look: other,
        ..Default::default()
    };

    for prefs in all_prefs() {
        for follow in [true, false] {
            let mut windows = HashMap::new();
            let mut global_look = None;
            let mut look_transition = LookTransition::new(LookParams::default());
            let mut looks = Looks {
                prefs,
                follow,
                ..settings()
            };
            let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
            let mut send = |windows: &mut HashMap<Hwnd, ManagedWindow>, looks: &mut Looks, cmd| {
                for win in windows.values_mut() {
                    win.sent.clear();
                }
                handle_cmd(
                    cmd,
                    windows,
                    &mut global_look,
                    &mut look_transition,
                    looks,
                    &shared,
                );
            };
            for hwnd in [a, b] {
                let attach = EngineCmd::Attach {
                    hwnd,
                    options: GlassOptions {
                        look: wished,
                        ..Default::default()
                    },
                };
                send(&mut windows, &mut looks, attach);
            }

            // (command, windows that get a look, wished look of `a` and `b` afterwards)
            let table = [
                (
                    EngineCmd::SetGlobalLook(wished),
                    vec![a, b],
                    [wished, wished],
                ),
                (EngineCmd::SetVibrancy(0.5), vec![a, b], [wished, wished]),
                (
                    EngineCmd::SetWindowOptions { hwnd: a, options },
                    vec![a],
                    [other, wished],
                ),
                (
                    EngineCmd::SetFollowSystemPrefs(follow),
                    vec![],
                    [other, wished],
                ),
                (
                    EngineCmd::SetFollowSystemPrefs(!follow),
                    vec![a, b],
                    [other, wished],
                ),
                (
                    EngineCmd::SetFollowSystemPrefs(follow),
                    vec![a, b],
                    [other, wished],
                ),
                (
                    EngineCmd::SetLens {
                        hwnd: a,
                        slot: 0,
                        spec: None,
                    },
                    vec![],
                    [other, wished],
                ),
                (
                    EngineCmd::SetLensSnapped {
                        hwnd: a,
                        slot: 0,
                        spec: None,
                    },
                    vec![],
                    [other, wished],
                ),
                (
                    EngineCmd::SetCursor {
                        hwnd: a,
                        cursor_px: None,
                    },
                    vec![],
                    [other, wished],
                ),
                (
                    EngineCmd::SetLiquid {
                        hwnd: a,
                        liquid: liquid_with_presence(0.5),
                    },
                    vec![],
                    [other, wished],
                ),
                (
                    EngineCmd::TransitionGlobalLook(other),
                    vec![],
                    [other, wished],
                ),
                (EngineCmd::Detach(b), vec![], [other, wished]),
            ];
            for (row, (cmd, targets, want)) in table.into_iter().enumerate() {
                send(&mut windows, &mut looks, cmd);
                for (hwnd, want) in [a, b].into_iter().zip(want) {
                    let Some(win) = windows.get(&hwnd) else {
                        continue;
                    };
                    assert_eq!(win.options.look, want, "row {row}: wished look");
                    let sent = if targets.contains(&hwnd) {
                        vec![looks.adapt(want, win.tracker.reading())]
                    } else {
                        vec![]
                    };
                    assert_eq!(bits(&win.sent), bits(sent), "row {row} {looks:?}");
                }
            }

            // New settings from the worker's read.
            let changed = SystemGlassPrefs {
                apps_use_light_theme: !prefs.apps_use_light_theme,
                ..prefs
            };
            for (new, sends) in [(prefs, false), (changed, looks.follow), (changed, false)] {
                let win = windows.get_mut(&a).expect("attached");
                win.sent.clear();
                refresh_looks(&mut windows, &mut looks, new, WINDOW_RGB);
                assert_eq!(windows[&a].sent.len(), usize::from(sends), "{looks:?}");
                assert_eq!(windows[&a].options.look, other);
            }
        }
    }
}

/// Polls until `done`, for at most ten seconds.
fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn worker_alive(engine: &GlassEngine) -> bool {
    engine.worker.as_ref().is_some_and(|w| !w.is_finished())
}

#[test]
fn system_prefs_are_readable_right_after_start() {
    let engine = GlassEngine::default();
    assert_eq!(engine.system_prefs(), query_system_glass_prefs());
    let win = LiquidWindow::new(false);
    for follow in [false, false, true, true] {
        engine.set_follow_system_prefs(follow);
    }
    engine.attach(win.hwnd(), GlassOptions::default());
    wait_for("attach was not processed", || {
        engine.status(win.hwnd()).is_some()
    });
    assert_eq!(engine.system_prefs(), query_system_glass_prefs());
    assert!(worker_alive(&engine));
}

/// The sample follow-up and the transition step run inside `run_worker`;
/// this drives them on a live window and asks that the worker survives.
#[test]
fn a_live_worker_keeps_rendering_through_looks_and_opt_out() {
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos,
    };

    let win = LiquidWindow::new(true);
    // Off the spot the other tests use, so that it covers none of their windows.
    // SAFETY: `win` owns the window; no other handle is passed in.
    unsafe {
        SetWindowPos(
            win.0,
            None,
            400,
            300,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
        )
    }
    .expect("move the test window");
    let engine = GlassEngine::default();
    engine.set_vibrancy(0.5);
    engine.attach(win.hwnd(), GlassOptions::default());
    engine.transition_preset(GlassPreset::Frosted);
    let ticks = || {
        let metrics = engine.metrics();
        metrics.frames_rendered + metrics.frames_skipped
    };
    for follow in [false, true] {
        engine.set_follow_system_prefs(follow);
        let from = ticks();
        wait_for("the worker stopped ticking", || {
            ticks() >= from + 3 || engine.status(win.hwnd()) == Some(WindowStatus::Fallback)
        });
    }
    engine.detach(win.hwnd());
    wait_for("detach was not processed", || {
        engine.status(win.hwnd()).is_none()
    });
    assert!(worker_alive(&engine));
}

/// Whatever the desktop shows and whatever strength is asked for, a solid pane
/// ignores both, and any other pane gets exactly the vibrant look.
#[test]
fn hostile_readings_and_strengths_never_reach_a_solid_pane() {
    let colours = [
        [f32::NAN; 3],
        [f32::INFINITY, -1.0, 2.0],
        [0.0; 3],
        [1.0; 3],
        [0.3, 0.9, 0.1],
    ];
    let strengths = [0.0, -1.0, 0.001, 0.5, 1.0, 40.0, f32::NAN, f32::INFINITY];
    let mut tried = 0;
    for preset in GlassPreset::ALL {
        let wished = LookParams::from_preset(preset);
        for prefs in all_prefs() {
            for (follow, vibrancy) in strengths.iter().flat_map(|&v| [(true, v), (false, v)]) {
                let looks = Looks {
                    prefs,
                    follow,
                    vibrancy,
                    ..settings()
                };
                for rgb in colours {
                    let reading = BackdropReading {
                        luma: rgb[0],
                        dominant_rgb: rgb,
                        prefers_light_ui: rgb[1] > 0.5,
                    };
                    let got = looks.adapt(wished, reading);
                    assert_eq!(
                        bits(got),
                        bits(expected(wished, reading, looks)),
                        "{preset:?} {looks:?} {rgb:?}"
                    );
                    if got.1.is_some() {
                        let calm = looks.adapt(wished, BackdropReading::default());
                        assert_eq!(bits(got), bits(calm), "{preset:?} {looks:?} {rgb:?}");
                    }
                    tried += 1;
                }
            }
        }
    }
    assert_eq!(tried, GlassPreset::ALL.len() * 8 * 16 * 5);
}

/// A repeatable stream of choices.
struct Choices(u64);

impl Choices {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n
    }
}

/// Long command sequences against a model of the rules: who is sent a look,
/// which look, and that the wished one is never overwritten by an adapted one.
#[test]
fn any_command_order_sends_what_the_rules_say() {
    let held = [LiquidWindow::new(false), LiquidWindow::new(false)];
    let ids = [held[0].hwnd(), held[1].hwnd()];
    let presets = [
        GlassPreset::VisionGlass,
        GlassPreset::Frosted,
        GlassPreset::Liquid,
    ];
    let colours = [WINDOW_RGB, [0.0; 3], [1.0; 3]];
    let prefs: Vec<_> = all_prefs()
        .flat_map(|p| {
            [None, Some([0.2, 0.4, 0.6])].map(|accent_rgb| SystemGlassPrefs { accent_rgb, ..p })
        })
        .collect();
    let (mut sends, mut solid_sends) = (0, 0);

    for seed in 0..40 {
        let mut pick = Choices(seed);
        let mut windows = HashMap::new();
        let mut global_look = None;
        let mut look_transition = LookTransition::new(LookParams::default());
        let mut looks = settings();
        let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
        // The model.
        let mut model = settings();
        let mut global = None;
        let mut wished: [Option<LookParams>; 2] = [None; 2];

        for step in 0..150 {
            for win in windows.values_mut() {
                let win: &mut ManagedWindow = win;
                win.sent.clear();
            }
            let at = pick.below(2);
            let hwnd = ids[at];
            let look = LookParams::from_preset(presets[pick.below(presets.len())]);
            let options = GlassOptions {
                look,
                ..Default::default()
            };
            let mut send = [false; 2];
            let what = pick.below(9);
            let cmd = match what {
                0 => {
                    wished[at] = Some(global.unwrap_or(look));
                    Some(EngineCmd::Attach { hwnd, options })
                }
                1 => {
                    wished[at] = None;
                    Some(EngineCmd::Detach(hwnd))
                }
                2 => {
                    global = Some(look);
                    wished = wished.map(|w| w.map(|_| look));
                    send = [true; 2];
                    Some(EngineCmd::SetGlobalLook(look))
                }
                3 => {
                    wished[at] = wished[at].map(|_| look);
                    send[at] = true;
                    Some(EngineCmd::SetWindowOptions { hwnd, options })
                }
                4 => {
                    let strength = [0.0, 0.5, 2.0, f32::NAN][pick.below(4)];
                    model.vibrancy = if strength.is_nan() {
                        0.0
                    } else {
                        strength.min(1.0)
                    };
                    send = [true; 2];
                    Some(EngineCmd::SetVibrancy(strength))
                }
                5 => {
                    let follow = pick.below(2) == 0;
                    send = [model.follow != follow; 2];
                    model.follow = follow;
                    Some(EngineCmd::SetFollowSystemPrefs(follow))
                }
                6 => Some(EngineCmd::TransitionGlobalLook(look)),
                7 => Some(EngineCmd::SetLiquid {
                    hwnd,
                    liquid: liquid_with_presence(0.5),
                }),
                _ => {
                    // Often the same settings again, or only one of the two new.
                    let new = if pick.below(2) == 0 {
                        model.prefs
                    } else {
                        prefs[pick.below(prefs.len())]
                    };
                    let rgb = if pick.below(2) == 0 {
                        model.window_rgb
                    } else {
                        colours[pick.below(colours.len())]
                    };
                    let changed = new != model.prefs || rgb != model.window_rgb;
                    send = [changed && model.follow; 2];
                    (model.prefs, model.window_rgb) = (new, rgb);
                    refresh_looks(&mut windows, &mut looks, new, rgb);
                    None
                }
            };
            if let Some(cmd) = cmd {
                assert!(handle_cmd(
                    cmd,
                    &mut windows,
                    &mut global_look,
                    &mut look_transition,
                    &mut looks,
                    &shared,
                ));
            }

            let name = format!("seed {seed} step {step} command {what} {model:?}");
            for at in 0..2 {
                let win = windows.get(&ids[at]);
                assert_eq!(win.map(|w| w.options.look), wished[at], "{name}");
                let (Some(win), Some(look)) = (win, wished[at]) else {
                    continue;
                };
                let want = send[at].then(|| expected(look, BackdropReading::default(), model));
                assert_eq!(
                    bits(&win.sent),
                    bits(want.into_iter().collect::<Vec<_>>()),
                    "{name}"
                );
                sends += win.sent.len();
                solid_sends += win.sent.iter().filter(|s| s.1.is_some()).count();
            }
        }
    }
    assert!(sends > 1000 && solid_sends > 200, "{sends} {solid_sends}");
}

/// The window colour is what a high-contrast pane is painted with, so a new
/// one alone must reach the window.
#[test]
fn a_new_window_colour_alone_repaints_high_contrast_panes() {
    let win = LiquidWindow::new(false);
    let mut windows = HashMap::new();
    let mut looks = settings();
    looks.prefs.high_contrast = true;
    let shared = Arc::new(RwLock::new(SharedSnapshot::default()));
    assert!(handle_cmd(
        EngineCmd::Attach {
            hwnd: win.hwnd(),
            options: GlassOptions::default(),
        },
        &mut windows,
        &mut None,
        &mut LookTransition::new(LookParams::default()),
        &mut looks,
        &shared,
    ));
    let prefs = looks.prefs;
    for rgb in [[1.0; 3], [0.0; 3], [0.25, 0.5, 0.75]] {
        refresh_looks(&mut windows, &mut looks, prefs, rgb);
        let sent = windows
            .get_mut(&win.hwnd())
            .map(|w| std::mem::take(&mut w.sent));
        let solid: Vec<_> = sent.into_iter().flatten().map(|s| s.1).collect();
        assert_eq!(solid, [Some(rgb)]);
    }
}

#[test]
fn settings_are_not_read_early_or_without_windows() {
    let second = Duration::from_secs(1);
    assert!(!read_due(second - Duration::from_nanos(1), true));
    assert!(read_due(second, true));
    assert!(read_due(Duration::MAX, true));
    assert!(!read_due(Duration::MAX, false));
}
