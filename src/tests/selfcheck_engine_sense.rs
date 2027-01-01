//! Watches, calm glass and the grid of a window the engine manages (child module of
//! `engine`, so it reaches the worker's parts).

use std::sync::atomic::Ordering::SeqCst;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

use super::tests::{
    REBUILDS, STARVED, SWITCH, TestWindow, handle, lock, renderer_with, settle, wait_until,
};
use super::*;
use crate::sensor::{BackdropEventKind, WatchRect, WatchState};
use std::collections::BTreeMap;

const PATIENT: Duration = Duration::from_secs(5);
const STILL: BackdropEventKind = BackdropEventKind::Still;
const CHANGED: BackdropEventKind = BackdropEventKind::Changed;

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

    /// What is kept for `hwnd`: watches, calm and grid.
    fn wanted(&self, hwnd: Hwnd) -> Option<Wanted> {
        let sense = &self.windows.get(&hwnd)?.sense;
        Some((sense.watches.clone(), sense.calm, sense.grid))
    }
}

type Wanted = (BTreeMap<WatchId, Watch>, CalmParams, bool);

fn watch(still_ms: u64) -> Watch {
    Watch::new(WatchRect::ALL, Duration::from_millis(still_ms))
}

const CALM: CalmParams = CalmParams {
    seconds: 2.0,
    hold: false,
};

/// Left half red, right half blue.
fn picture() -> BackdropImage {
    let rgba: Vec<u8> = (0..32 * 18)
        .flat_map(|i| {
            if i % 32 < 16 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            }
        })
        .collect();
    BackdropImage::from_rgba(32, 18, &rgba).expect("a picture")
}

fn attach(hwnd: Hwnd) -> EngineCmd {
    EngineCmd::Attach {
        hwnd,
        options: GlassOptions::default(),
    }
}

fn attach_over(hwnd: Hwnd) -> EngineCmd {
    EngineCmd::AttachImage {
        hwnd,
        picture: (picture(), BackdropArea::Window),
        options: GlassOptions::default(),
    }
}

fn some_events(n: u32) -> Vec<BackdropEvent> {
    (0..n)
        .map(|i| BackdropEvent {
            id: WatchId(i),
            kind: STILL,
        })
        .collect()
}

fn some_grid() -> BackdropGrid {
    BackdropGrid::from_bgra(&[0; 16 * 9 * 4], 16, 9).expect("a grid")
}

// Every order of four commands on a hidden window, against a model.
#[test]
fn values_are_kept_over_every_attach_and_dropped_by_detach() {
    #[derive(Debug, Clone, Copy)]
    enum Op {
        Watch(u32, Option<u64>),
        Calm(CalmParams),
        Grid(bool),
        Attach,
        AttachImage,
        Detach,
    }
    const OPS: [Op; 10] = [
        Op::Watch(1, Some(20)),
        Op::Watch(1, Some(30)),
        Op::Watch(1, None),
        Op::Calm(CALM),
        Op::Calm(CalmParams {
            seconds: 0.0,
            hold: false,
        }),
        Op::Grid(true),
        Op::Grid(false),
        Op::Attach,
        Op::AttachImage,
        Op::Detach,
    ];
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let mut bench = Bench::new();

    for case in 0..OPS.len().pow(4) {
        bench.send(EngineCmd::Detach(hwnd));
        let mut model: Option<Wanted> = None;
        let ops = [0, 1, 2, 3].map(|i| OPS[case / OPS.len().pow(i) % OPS.len()]);
        for op in ops {
            bench.shared.write().expect("lock").keep_backdrop(
                hwnd,
                some_events(1),
                Some(some_grid()),
            );
            bench.send(match op {
                Op::Watch(id, still) => EngineCmd::SetWatch {
                    hwnd,
                    id: WatchId(id),
                    watch: still.map(watch),
                },
                Op::Calm(calm) => EngineCmd::SetCalm { hwnd, calm },
                Op::Grid(on) => EngineCmd::SetGrid { hwnd, on },
                Op::Attach => attach(hwnd),
                Op::AttachImage => attach_over(hwnd),
                Op::Detach => EngineCmd::Detach(hwnd),
            });
            match (op, &mut model) {
                (Op::Attach | Op::AttachImage, model) => {
                    model.get_or_insert_default();
                }
                (Op::Detach, model) => *model = None,
                (Op::Watch(id, Some(ms)), Some(kept)) => {
                    kept.0.insert(WatchId(id), watch(ms));
                }
                (Op::Watch(id, None), Some(kept)) => {
                    kept.0.remove(&WatchId(id));
                }
                (Op::Calm(calm), Some(kept)) => kept.1 = calm,
                (Op::Grid(on), Some(kept)) => kept.2 = on,
                _ => {}
            }
            assert_eq!(bench.wanted(hwnd), model, "{ops:?}");
            let snap = bench.shared.read().expect("lock");
            let detached = matches!(op, Op::Detach);
            let grid_off = matches!(op, Op::Grid(false)) && model.is_some();
            assert_eq!(snap.events.contains_key(&hwnd), !detached, "{ops:?}");
            assert_eq!(
                snap.grids.contains_key(&hwnd),
                !detached && !grid_off,
                "{ops:?}"
            );
            drop(snap);
        }
    }
}

#[test]
fn a_failed_attach_keeps_the_values() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let mut bench = Bench::new();
    bench.send(attach(hwnd));
    bench.send(EngineCmd::SetCalm { hwnd, calm: CALM });
    bench.send(EngineCmd::SetGrid { hwnd, on: true });
    window.show();
    // A window composed already cannot be attached again.
    let Ok(_blocker) = renderer_with(hwnd, GlassOptions::default(), &[None; MAX_LENSES]) else {
        return;
    };
    bench.send(attach(hwnd));
    assert!(bench.windows[&hwnd].renderer.is_none());
    assert_eq!(bench.wanted(hwnd), Some((BTreeMap::new(), CALM, true)));
}

#[test]
fn watches_are_limited_as_in_a_renderer() {
    let mut sense = Sense::default();
    let mut state = WatchState::default();
    let now = Instant::now();
    // (id, still after; None removes)
    let ops = (0..70).map(|id| (id, Some(20))).chain([
        (3, Some(40)),
        (99, Some(20)),
        (0, None),
        (99, Some(20)),
        (100, Some(20)),
    ]);
    for (id, ms) in ops {
        sense.keep_watch(WatchId(id), ms.map(watch));
        // A renderer given the kept watches refuses none of them.
        state.set(WatchId(id), ms.map(watch), now);
        for (&id, &kept) in &sense.watches {
            assert!(state.set(id, Some(kept), now), "{id:?}");
        }
    }
    let ids: Vec<u32> = sense.watches.keys().map(|id| id.0).collect();
    assert_eq!(ids, (1..64).chain([99]).collect::<Vec<_>>());
    assert_eq!(sense.watches[&WatchId(3)], watch(40));
}

#[test]
fn the_newest_256_events_are_kept_oldest_first() {
    let hwnd = Hwnd::new(1).expect("hwnd");
    let engine = GlassEngine::default();
    for total in [0, 1, 255, 256, 257, 600] {
        for batch in [1, 7, 1000] {
            let all = some_events(total);
            for events in all.chunks(batch) {
                let mut snap = engine.shared.write().expect("lock");
                snap.keep_backdrop(hwnd, events.to_vec(), None);
            }
            let newest = &all[all.len().saturating_sub(256)..];
            assert_eq!(engine.take_backdrop_events(hwnd), newest, "{total}/{batch}");
            assert_eq!(engine.take_backdrop_events(hwnd), [], "{total}/{batch}");
        }
    }
}

#[test]
fn an_unknown_window_gets_and_gives_nothing() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let engine = GlassEngine::default();
    engine.set_watch(hwnd, WatchId(1), Some(watch(20)));
    engine.set_calm(hwnd, CALM);
    engine.set_grid(hwnd, true);
    settle(&engine);
    assert_eq!(engine.status(hwnd), None);
    assert_eq!(engine.take_backdrop_events(hwnd), []);
    assert_eq!(engine.backdrop_grid(hwnd), None);
}

#[test]
fn a_renderer_is_given_what_is_wanted_and_paused_once() {
    let window = TestWindow::hidden();
    window.show();
    let mut renderer = GlassRenderer::attach_image(
        window.hwnd(),
        &picture(),
        BackdropArea::Window,
        GlassOptions::default(),
    )
    .expect("a renderer over a picture");

    let mut unused = Sense::default();
    unused.give(&mut renderer);
    unused.pause(Some(&mut renderer));
    assert_eq!((unused.sent_calm, unused.pauses), (None, 0));

    let mut sense = Sense {
        calm: CALM,
        ..Sense::default()
    };
    sense.keep_watch(WatchId(1), Some(watch(20)));
    sense.give(&mut renderer);
    assert_eq!(sense.sent_calm, Some(CALM));
    sense.pause(None);
    sense.pause(Some(&mut renderer));
    sense.pause(Some(&mut renderer));
    assert_eq!(sense.pauses, 1);
    sense.give(&mut renderer);
    sense.pause(Some(&mut renderer));
    assert_eq!(sense.pauses, 2);
}

/// Waits until `want` events have come, then a little longer for any too many.
fn events(engine: &GlassEngine, hwnd: Hwnd, want: usize) -> Vec<BackdropEventKind> {
    let mut got = Vec::new();
    let take = |got: &mut Vec<_>| {
        got.extend(engine.take_backdrop_events(hwnd).iter().map(|e| e.kind));
    };
    wait_until(PATIENT, || {
        take(&mut got);
        got.len() >= want
    });
    thread::sleep(Duration::from_millis(150));
    take(&mut got);
    got
}

fn grid_of(engine: &GlassEngine, hwnd: Hwnd) -> BackdropGrid {
    assert!(
        wait_until(PATIENT, || engine.backdrop_grid(hwnd).is_some()),
        "no grid"
    );
    engine.backdrop_grid(hwnd).expect("just seen")
}

/// An engine with a shown window over a picture, watched, calm and with the grid on.
fn sensing(window: &TestWindow) -> GlassEngine {
    window.show();
    let hwnd = window.hwnd();
    let engine = GlassEngine::default();
    engine.attach_image(
        hwnd,
        picture(),
        BackdropArea::Window,
        GlassOptions::default(),
    );
    engine.set_watch(hwnd, WatchId(1), Some(watch(50)));
    engine.set_calm(hwnd, CALM);
    engine.set_grid(hwnd, true);
    engine
}

#[test]
fn an_app_gets_events_and_the_grid_over_every_new_renderer() {
    let _switch = lock(&SWITCH);
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let engine = sensing(&window);
    assert_eq!(events(&engine, hwnd, 1), [STILL]);
    let grid = grid_of(&engine, hwnd);
    let rgb = |col| grid.cell(col, 4).expect("a cell").rgb;
    assert!(rgb(2)[0] > 0.9 && rgb(2)[2] < 0.1, "{:?}", rgb(2));
    assert!(rgb(13)[2] > 0.9 && rgb(13)[0] < 0.1, "{:?}", rgb(13));

    engine.set_grid(hwnd, false);
    assert!(wait_until(PATIENT, || engine.backdrop_grid(hwnd).is_none()));
    thread::sleep(Duration::from_millis(150));
    assert_eq!(engine.backdrop_grid(hwnd), None);
    engine.set_grid(hwnd, true);
    grid_of(&engine, hwnd);

    // Attached again: a new renderer, and the watch starts anew.
    engine.attach_image(
        hwnd,
        picture(),
        BackdropArea::Window,
        GlassOptions::default(),
    );
    assert_eq!(events(&engine, hwnd, 1), [STILL]);

    // A renderer without a frame for too long is rebuilt by the loop.
    REBUILDS.store(0, SeqCst);
    STARVED.store(hwnd.0, SeqCst);
    let rebuilt = wait_until(PATIENT, || REBUILDS.load(SeqCst) > 0);
    engine.shared.write().expect("lock").grids.clear();
    STARVED.store(0, SeqCst);
    assert!(rebuilt, "no rebuild");
    assert_eq!(events(&engine, hwnd, 1), [STILL]);
    grid_of(&engine, hwnd);
}

#[test]
fn a_hidden_window_reports_nothing_and_its_return_is_a_change() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let engine = sensing(&window);
    assert_eq!(events(&engine, hwnd, 1), [STILL]);

    // SAFETY: Our own live window, on its own thread.
    let _ = unsafe { ShowWindow(HWND(hwnd.0 as *mut _), SW_HIDE) };
    assert!(wait_until(PATIENT, || matches!(
        engine.status(hwnd),
        Some(WindowStatus::Paused(_))
    )));
    engine.set_watch(hwnd, WatchId(2), Some(watch(20)));
    assert_eq!(events(&engine, hwnd, 0), []);

    window.show();
    let mut got = events(&engine, hwnd, 3);
    got.sort_by_key(|kind| *kind == STILL);
    // The old watch hears of a change and rests again; the new one only comes to rest.
    assert_eq!(got, [CHANGED, STILL, STILL]);
}

#[test]
fn a_destroyed_window_drops_events_and_grid() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let engine = sensing(&window);
    grid_of(&engine, hwnd);
    // The grid can arrive before the first status: without it "gone" would be seen at once.
    assert!(wait_until(PATIENT, || engine.status(hwnd).is_some()));
    let mut snap = engine.shared.write().expect("lock");
    snap.keep_backdrop(hwnd, some_events(3), None);
    drop(snap);
    drop(window);
    assert!(wait_until(PATIENT, || engine.status(hwnd).is_none()));
    assert_eq!(engine.take_backdrop_events(hwnd), []);
    assert_eq!(engine.backdrop_grid(hwnd), None);
}

/// Draws until nothing is left to draw.
fn quiet(renderer: &mut GlassRenderer) {
    assert!(wait_until(PATIENT, || !renderer
        .render_frame(None)
        .expect("a frame")));
}

fn draws(renderer: &mut GlassRenderer) -> bool {
    renderer.render_frame(None).expect("a frame")
}

/// A bench with a renderer over a picture, drawn to rest.
fn drawing(window: &TestWindow) -> Bench {
    window.show();
    let mut bench = Bench::new();
    bench.send(attach_over(window.hwnd()));
    quiet(renderer_of(&mut bench, window.hwnd()));
    bench
}

fn renderer_of(bench: &mut Bench, hwnd: Hwnd) -> &mut GlassRenderer {
    let win = bench.windows.get_mut(&hwnd).expect("attached");
    win.renderer.as_mut().expect("a renderer")
}

/// The ids the renderer reports, until `want` of them have come and for a little longer.
fn reported(renderer: &mut GlassRenderer, want: usize) -> Vec<u32> {
    let mut ids = Vec::new();
    let mut ask = |ids: &mut Vec<u32>| {
        draws(renderer);
        ids.extend(renderer.take_backdrop_events().iter().map(|e| e.id.0));
    };
    wait_until(PATIENT, || {
        ask(&mut ids);
        ids.len() >= want
    });
    thread::sleep(Duration::from_millis(100));
    ask(&mut ids);
    ids.sort_unstable();
    ids
}

// A command can come between a new attach and the first frame of its renderer.
#[test]
fn a_refused_watch_never_reaches_a_new_renderer() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let mut bench = drawing(&window);
    let set = |id| EngineCmd::SetWatch {
        hwnd,
        id: WatchId(id),
        watch: Some(watch(16)),
    };
    (0..64).for_each(|id| bench.send(set(id)));
    bench.send(attach_over(hwnd));
    (64..70).for_each(|id| bench.send(set(id)));
    let win = bench.windows.get_mut(&hwnd).expect("attached");
    let renderer = win.renderer.as_mut().expect("a renderer");
    win.sense.give(renderer);
    assert_eq!(reported(renderer, 64), (0..64).collect::<Vec<_>>());
}

#[test]
fn a_command_reaches_the_renderer_there_is() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let mut bench = drawing(&window);
    for calm in [
        CalmParams {
            seconds: 0.0,
            hold: true,
        },
        CalmParams::default(),
        CALM,
        CalmParams::default(),
    ] {
        bench.send(EngineCmd::SetCalm { hwnd, calm });
        let renderer = renderer_of(&mut bench, hwnd);
        assert!(draws(renderer), "{calm:?}");
        quiet(renderer);
    }

    let set = |watch| EngineCmd::SetWatch {
        hwnd,
        id: WatchId(7),
        watch,
    };
    bench.send(set(Some(watch(16))));
    assert_eq!(reported(renderer_of(&mut bench, hwnd), 1), [7]);
    bench.send(set(Some(watch(30))));
    bench.send(set(None));
    assert_eq!(reported(renderer_of(&mut bench, hwnd), 0), [0; 0]);

    bench.send(EngineCmd::SetGrid { hwnd, on: true });
    let renderer = renderer_of(&mut bench, hwnd);
    assert!(wait_until(PATIENT, || {
        draws(renderer);
        renderer.take_grid().is_some()
    }));
}

#[test]
fn values_given_again_redraw_nothing() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let mut bench = drawing(&window);
    let win = bench.windows.get_mut(&hwnd).expect("attached");
    let renderer = win.renderer.as_mut().expect("a renderer");
    let mut sense = Sense {
        calm: CalmParams {
            seconds: 0.0,
            hold: true,
        },
        grid: true,
        ..Sense::default()
    };
    sense.keep_watch(WatchId(1), Some(watch(16)));
    sense.give(renderer);
    assert!(draws(renderer), "calm did not reach the renderer");
    quiet(renderer);
    for _ in 0..20 {
        sense.give(renderer);
        assert!(!draws(renderer));
    }
}

#[test]
fn values_set_without_a_renderer_reach_the_first_one() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    let engine = GlassEngine::default();
    engine.attach_image(
        hwnd,
        picture(),
        BackdropArea::Window,
        GlassOptions::default(),
    );
    engine.set_watch(hwnd, WatchId(1), Some(watch(50)));
    engine.set_grid(hwnd, true);
    settle(&engine);
    assert_eq!(events(&engine, hwnd, 0), []);
    window.show();
    assert_eq!(events(&engine, hwnd, 1), [STILL]);
    grid_of(&engine, hwnd);
}

#[test]
fn values_reach_the_renderer_of_a_retried_attach() {
    let window = TestWindow::hidden();
    let hwnd = window.hwnd();
    window.show();
    // A window composed already cannot be attached again.
    let Ok(blocker) = renderer_with(hwnd, GlassOptions::default(), &[None; MAX_LENSES]) else {
        return;
    };
    let engine = GlassEngine::default();
    engine.attach(hwnd, GlassOptions::default());
    engine.set_watch(hwnd, WatchId(1), Some(watch(50)));
    engine.set_grid(hwnd, true);
    settle(&engine);
    assert_ne!(engine.status(hwnd), Some(WindowStatus::Running));
    assert_eq!(engine.take_backdrop_events(hwnd), []);
    drop(blocker);
    grid_of(&engine, hwnd);
    assert!(!events(&engine, hwnd, 1).is_empty());
}

// Random commands on two windows without renderers, against a model.
#[test]
fn commands_change_their_own_window_only() {
    let windows = [TestWindow::hidden(), TestWindow::hidden()];
    let hwnds = windows.each_ref().map(TestWindow::hwnd);
    let mut bench = Bench::new();
    let mut model: [Option<Wanted>; 2] = [None, None];
    let mut state = 0x9e37_79b9_u64;
    let mut draw = |bound: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % bound
    };
    for step in 0..5000 {
        let (which, op, id, ms) = (draw(2) as usize, draw(6), draw(5) as u32, draw(3));
        let hwnd = hwnds[which];
        let kept = &mut model[which];
        let id = WatchId(id);
        let watch = (ms > 0).then(|| watch(ms * 20));
        let calm = CalmParams {
            seconds: ms as f32,
            hold: id.0 == 0,
        };
        bench.send(match op {
            0 => {
                kept.get_or_insert_default();
                attach(hwnd)
            }
            1 => {
                *kept = None;
                EngineCmd::Detach(hwnd)
            }
            2 => {
                if let Some(kept) = kept {
                    kept.1 = calm;
                }
                EngineCmd::SetCalm { hwnd, calm }
            }
            3 => {
                if let Some(kept) = kept {
                    kept.2 = ms > 0;
                }
                EngineCmd::SetGrid { hwnd, on: ms > 0 }
            }
            _ => {
                if let Some(kept) = kept {
                    match watch {
                        Some(watch) => kept.0.insert(id, watch),
                        None => kept.0.remove(&id),
                    };
                }
                EngineCmd::SetWatch { hwnd, id, watch }
            }
        });
        for (hwnd, model) in hwnds.iter().zip(&model) {
            assert_eq!(&bench.wanted(*hwnd), model, "step {step}");
        }
    }
}
