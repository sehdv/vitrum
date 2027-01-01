//! A window keeps the time its effects have reached when it gets a new renderer.

use super::tests::{LiquidWindow, settings};
use super::*;
use std::thread::sleep;

/// The clock after `steps` full steps, and the effects that moved it.
fn run(steps: u32) -> (EffectClock, GlassEffects) {
    let effects = GlassEffects {
        grain_motion: true,
        ..GlassEffects::PEARL.moving(4.0)
    };
    let mut clock = EffectClock::default();
    for _ in 0..steps {
        clock.step(effects, 0.25);
    }
    (clock, effects)
}

/// Phase and grain frame of a clock, as the shader sees them.
fn shown(clock: EffectClock) -> (f32, f32) {
    let gpu = clock.gpu(run(0).1);
    (gpu.film[3], gpu.light[2])
}

fn send(windows: &mut HashMap<Hwnd, ManagedWindow>, cmd: EngineCmd) {
    assert!(handle_cmd(
        cmd,
        windows,
        &mut None,
        &mut LookTransition::new(LookParams::default()),
        &mut settings(),
        &Arc::default(),
    ));
}

fn over_picture(hwnd: Hwnd, options: GlassOptions) -> EngineCmd {
    EngineCmd::AttachImage {
        hwnd,
        picture: (BackdropImage::solid([40, 90, 160]), BackdropArea::Window),
        options,
    }
}

#[test]
fn every_attach_keeps_each_windows_clock_until_detach() {
    let other = GlassOptions {
        look: LookParams {
            grain: 0.1,
            ..LookParams::default()
        },
        ..GlassOptions::default()
    };
    for visible in [true, false] {
        let wins = [LiquidWindow::new(visible), LiquidWindow::new(visible)];
        let ids = [wins[0].hwnd(), wins[1].hwnd()];
        let clocks = [run(8).0, run(3).0];
        let mut windows = HashMap::new();
        for (hwnd, clock) in ids.into_iter().zip(clocks) {
            send(&mut windows, over_picture(hwnd, GlassOptions::default()));
            windows.get_mut(&hwnd).expect("attached").effect_clock = clock;
        }
        let again = [
            over_picture(ids[0], GlassOptions::default()),
            over_picture(ids[0], other),
            EngineCmd::Attach {
                hwnd: ids[0],
                options: other,
            },
        ];
        for (n, cmd) in again.into_iter().enumerate() {
            send(&mut windows, cmd);
            for (hwnd, clock) in ids.into_iter().zip(clocks) {
                let kept = windows.get(&hwnd).expect("attached").effect_clock;
                assert_eq!(shown(kept), shown(clock), "visible {visible}, attach {n}");
            }
        }
        send(&mut windows, EngineCmd::Detach(ids[0]));
        send(&mut windows, over_picture(ids[0], other));
        let fresh = windows.get(&ids[0]).expect("attached").effect_clock;
        assert_eq!(shown(fresh), shown(EffectClock::default()), "after detach");
        let kept = windows.get(&ids[1]).expect("attached").effect_clock;
        assert_eq!(shown(kept), shown(clocks[1]), "the other window");
    }
}

#[test]
fn a_new_renderer_draws_at_the_kept_time() {
    let win = LiquidWindow::new(true);
    let (kept, effects) = run(8);
    // Standing still, and moving slowly enough to tell a resume from a restart.
    for speed in [0.0, 0.1] {
        let effects = GlassEffects {
            grain_motion: false,
            ..effects.moving(speed)
        };
        // Built directly: another program in front would defer an attach.
        let mut renderer = GlassRenderer::attach_image(
            win.hwnd(),
            &BackdropImage::solid([40, 90, 160]),
            BackdropArea::Window,
            GlassOptions::default(),
        )
        .expect("renderer over a picture");
        renderer.set_effects(effects);
        let mut clock = kept;
        sleep(Duration::from_millis(100));
        assert!(
            (0..50).any(|_| {
                sleep(Duration::from_millis(10));
                matches!(draw(&mut renderer, &mut clock), Ok(true))
            }),
            "no first frame"
        );
        assert_eq!(shown(renderer.effect_clock()), shown(clock), "read back");
        let moved = shown(clock).0 - shown(kept).0;
        if speed > 0.0 {
            assert!(moved > 0.0 && moved < 0.1, "moved {moved}");
        } else {
            assert_eq!(shown(clock), shown(kept));
        }
    }
}

fn picture_renderer(win: &LiquidWindow, grain: f32) -> GlassRenderer {
    GlassRenderer::attach_image(
        win.hwnd(),
        &BackdropImage::solid([40, 90, 160]),
        BackdropArea::Window,
        GlassOptions {
            look: LookParams {
                grain,
                ..LookParams::default()
            },
            ..GlassOptions::default()
        },
    )
    .expect("renderer over a picture")
}

#[test]
fn time_runs_on_over_renderer_after_renderer_whatever_they_show() {
    let moving = run(0).1;
    let shapes = [
        moving,
        GlassEffects {
            grain_motion: false,
            ..moving
        },
        GlassEffects {
            speed: 0.0,
            ..moving
        },
        GlassEffects {
            speed: 0.0,
            grain_motion: false,
            ..moving
        },
        GlassEffects::default(),
    ];
    let win = LiquidWindow::new(true);
    let mut cases = 0;
    for effects in shapes {
        for solid in [None, Some([0.5; 3])] {
            for (grain, presence) in [(0.04, 1.0), (0.04, 0.0), (0.0, 1.0), (0.0, 0.0)] {
                let case = format!("{effects:?}, solid {solid:?}, grain {grain} x {presence}");
                let mut clock = run(8).0;
                for _ in 0..3 {
                    let before = clock;
                    let mut renderer = picture_renderer(&win, grain);
                    renderer.set_solid_backdrop(solid);
                    renderer.set_liquid(LiquidParams {
                        presence,
                        ..LiquidParams::default()
                    });
                    renderer.set_effects(effects);
                    sleep(Duration::from_millis(100));
                    draw(&mut renderer, &mut clock).expect("draw over a picture");
                    let flows = effects.speed > 0.0;
                    assert_eq!(shown(clock).0 != shown(before).0, flows, "{case}");
                    // 100 ms are at least one grain frame; unseen grain waits.
                    let grain_due = effects.grain_motion && grain * presence > 0.0;
                    assert_eq!(shown(clock).1 != shown(before).1, grain_due, "{case}");
                    assert_eq!(shown(renderer.effect_clock()), shown(clock), "{case}");
                }
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 40);
}

#[test]
fn a_frame_that_fails_keeps_the_time() {
    let win = LiquidWindow::new(true);
    let mut renderer = picture_renderer(&win, 0.0);
    renderer.set_effects(GlassEffects {
        speed: 0.0,
        grain_motion: false,
        ..run(0).1
    });
    drop(win);
    let mut clock = run(8).0;
    assert!(draw(&mut renderer, &mut clock).is_err(), "window is gone");
    assert_eq!(shown(clock), shown(run(8).0));
}

#[test]
fn an_attach_that_fails_for_now_and_other_commands_keep_the_time() {
    let win = LiquidWindow::new(true);
    let hwnd = win.hwnd();
    let mut windows = HashMap::new();
    send(&mut windows, over_picture(hwnd, GlassOptions::default()));
    let window = windows.get_mut(&hwnd).expect("attached");
    assert_eq!(shown(window.effect_clock), shown(EffectClock::default()));
    window.effect_clock = run(8).0;
    // In front of everything: a covered window defers the attach and never fails.
    // SAFETY: Owned test window, moved to the top without activating it.
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging as ui;
        ui::SetWindowPos(
            win.0,
            Some(ui::HWND_TOPMOST),
            0,
            0,
            0,
            0,
            ui::SWP_NOMOVE | ui::SWP_NOSIZE | ui::SWP_NOACTIVATE,
        )
    }
    .expect("raise the window");
    let options = GlassOptions::default();
    CAPTURE_FAILS.set(Some(|| CaptureError::Timeout));
    let commands = [
        EngineCmd::Attach { hwnd, options },
        EngineCmd::SetEffects {
            hwnd,
            effects: GlassEffects::PEARL,
        },
        EngineCmd::SetLiquid {
            hwnd,
            liquid: LiquidParams::default(),
        },
        EngineCmd::SetWindowOptions { hwnd, options },
        EngineCmd::SetLens {
            hwnd,
            slot: 0,
            spec: None,
        },
        EngineCmd::Attach { hwnd, options },
    ];
    for (n, cmd) in commands.into_iter().enumerate() {
        send(&mut windows, cmd);
        let window = windows.get(&hwnd).expect("still kept");
        assert!(window.renderer.is_none(), "command {n}");
        assert_eq!(window.status, WindowStatus::Recovering, "command {n}");
        assert_eq!(shown(window.effect_clock), shown(run(8).0), "command {n}");
    }
    CAPTURE_FAILS.set(None);
}
