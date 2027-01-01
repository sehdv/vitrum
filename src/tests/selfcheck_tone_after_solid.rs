//! A pane that was solid is toned at once for what lies behind it when its glass returns.
//!
//! The transparency setting is read from a private registry file. That override is process wide,
//! so each real-engine test runs again in a process of its own.

use super::tests::{lock, settings};
use super::*;
use std::sync::Mutex;
use windows::Win32::Foundation::RECT;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, REG_DWORD, RegCreateKeyW, RegLoadAppKeyW,
    RegOverridePredefKey, RegSetValueExW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetSystemMetrics, MSG, PM_REMOVE, PeekMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN,
    SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, w};

const CHILD: &str = "VITRUM_TONE_AFTER_SOLID";

/// Runs \`body\` in a child process that runs only the test \`name\`, one child at a time.
fn in_child(name: &str, body: fn()) {
    static TURN: Mutex<()> = Mutex::new(());
    if std::env::var_os(CHILD).is_some() {
        return body();
    }
    let _turn = lock(&TURN);
    let (_, module) = module_path!().split_once("::").expect("a module path");
    let out = std::process::Command::new(std::env::current_exe().expect("the test binary"))
        .args([&format!("{module}::{name}"), "--exact", "--nocapture"])
        .env(CHILD, "1")
        .output()
        .expect("run the child");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
}

/// The \`Personalize\` key of a private registry file, read in place of the user's own.
struct Transparency(HKEY);

impl Transparency {
    fn private() -> Self {
        let file = std::env::temp_dir().join(format!("vitrum-tone-{}.dat", std::process::id()));
        let file = HSTRING::from(file.as_os_str());
        let (mut hive, mut key) = (HKEY::default(), HKEY::default());
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            RegLoadAppKeyW(&file, &mut hive, KEY_ALL_ACCESS.0, 0, None)
                .ok()
                .expect("load a private registry file");
            RegCreateKeyW(
                hive,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                &mut key,
            )
            .ok()
            .expect("create the key");
            RegOverridePredefKey(HKEY_CURRENT_USER, Some(hive))
                .ok()
                .expect("read the private file in this process");
        }
        Self(key)
    }

    fn set(&self, on: bool) {
        let data = u32::from(on).to_le_bytes();
        unsafe {
            RegSetValueExW(
                self.0,
                w!("EnableTransparency"),
                None,
                REG_DWORD,
                Some(&data),
            )
        }
        .ok()
        .expect("write the private setting");
    }
}

struct Window(HWND);

unsafe extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, message, w, l) }
}

impl Window {
    fn open(class: PCWSTR, glass: bool, [x, y, width, height]: [i32; 4]) -> Self {
        let extra = if glass {
            WS_EX_NOREDIRECTIONBITMAP
        } else {
            Default::default()
        };
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra,
                class,
                w!("vitrum-tone-after-solid"),
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                width,
                height,
                None,
                None,
                None,
                None,
            )
        };
        Self(window.expect("create the test window"))
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

const BLACK: PCWSTR = w!("VitrumToneBlack");
const WHITE: PCWSTR = w!("VitrumToneWhite");

/// A pane over one colour. Dropping \`cover\` puts the other colour behind it, which the middle of
/// the screen has from the start.
struct Stage {
    pane: Window,
    cover: Option<Window>,
    _under: Window,
    _middle: Window,
}

impl Stage {
    fn new(dark: bool) -> Self {
        static CLASSES: std::sync::Once = std::sync::Once::new();
        CLASSES.call_once(|| {
            for (name, colour) in [(BLACK, 0), (WHITE, 0x00FF_FFFF)] {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(plain),
                    lpszClassName: name,
                    hbrBackground: unsafe { CreateSolidBrush(COLORREF(colour)) },
                    ..Default::default()
                };
                assert_ne!(unsafe { RegisterClassW(&class) }, 0, "register a class");
            }
        });
        let [cx, cy] = [SM_CXSCREEN, SM_CYSCREEN].map(|m| unsafe { GetSystemMetrics(m) } / 2);
        assert!(cx >= 400 && cy >= 300, "the screen is too small: {cx} {cy}");
        let (over, under) = if dark { (BLACK, WHITE) } else { (WHITE, BLACK) };
        let behind = [10, 10, cx - 90, cy - 90];
        let stage = Self {
            _under: Window::open(under, false, behind),
            cover: Some(Window::open(over, false, behind)),
            _middle: Window::open(under, false, [cx - 70, cy - 70, 140, 140]),
            pane: Window::open(w!("STATIC"), true, [cx / 2 - 90, cy / 2 - 50, 120, 70]),
        };
        pump(Duration::from_millis(300));
        stage
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.pane.0.0 as isize).expect("non-null window")
    }
}

fn pump(time: Duration) {
    let end = Instant::now() + time;
    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        if Instant::now() >= end {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn wait_for(what: &str, limit: u64, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(limit),
            "{what}: not within {limit} s"
        );
        pump(Duration::from_millis(5));
    }
}

/// Attaches glass whose tone follows what lies behind it and waits for its first frame.
fn start(case: &str, stage: &Stage, follow: bool) -> GlassEngine {
    let options = GlassOptions {
        look: LookParams {
            tone: crate::ToneMode::Auto,
            ..LookParams::default()
        },
        ..GlassOptions::default()
    };
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.set_follow_system_prefs(follow);
    engine.attach(stage.id(), options);
    let mut again = 0;
    wait_for(&format!("{case}: a drawn frame"), 60, || {
        let status = engine.status(stage.id());
        if status == Some(WindowStatus::Fallback) {
            again += 1;
            assert!(again <= 5, "{case}: the engine cannot capture");
            engine.detach(stage.id());
            pump(Duration::from_secs(1));
            engine.attach(stage.id(), options);
            pump(Duration::from_millis(200));
        }
        status == Some(WindowStatus::Running) && engine.metrics().frames_rendered > 0
    });
    pump(Duration::from_millis(300));
    engine
}

/// Draws one more frame by moving a lens.
fn draw(case: &str, engine: &GlassEngine, stage: &Stage, i: u32) {
    let before = engine.metrics().frames_rendered;
    let lens = LensSpec::capsule(5.0 + (i % 40) as f32, 5.0, 30.0, 20.0);
    engine.set_lens_snapped(stage.id(), 0, Some(lens));
    wait_for(&format!("{case}: redraw {i}"), 30, || {
        engine.metrics().frames_rendered > before
    });
}

fn switch(case: &str, setting: &Transparency, engine: &GlassEngine, on: bool) {
    setting.set(on);
    wait_for(&format!("{case}: the setting is read"), 20, || {
        engine.system_prefs().transparency_enabled == on
    });
    pump(Duration::from_millis(300));
}

fn luma(engine: &GlassEngine, stage: &Stage) -> f32 {
    engine.backdrop_reading(stage.id()).luma
}

fn whole(luma: f32, dark: bool) -> bool {
    if dark { luma < 0.05 } else { luma > 0.95 }
}

/// Dark and bright behind the pane x first drawn as glass or solid x redraws while solid. What is
/// behind changes while the pane is solid.
#[test]
fn a_return_from_solid_takes_the_new_backdrop_whole() {
    in_child("a_return_from_solid_takes_the_new_backdrop_whole", || {
        let setting = Transparency::private();
        for dark in [true, false] {
            for solid_first in [false, true] {
                for redraws in [0, 24] {
                    let case = format!("dark {dark}, solid first {solid_first}, {redraws} redraws");
                    setting.set(!solid_first);
                    let mut stage = Stage::new(dark);
                    let engine = start(&case, &stage, true);
                    if solid_first {
                        let unread = BackdropReading::default().luma;
                        assert_eq!(luma(&engine, &stage), unread, "{case}: sampled while solid");
                    } else {
                        assert!(whole(luma(&engine, &stage), dark), "{case}: first glass");
                        switch(&case, &setting, &engine, false);
                    }
                    let kept = engine.backdrop_reading(stage.id());
                    stage.cover = None;
                    pump(Duration::from_millis(300));
                    (0..redraws).for_each(|i| draw(&case, &engine, &stage, i));
                    engine.set_lens_snapped(stage.id(), 0, None);
                    pump(Duration::from_millis(300));
                    assert_eq!(engine.backdrop_reading(stage.id()), kept, "{case}: solid");

                    let first = engine.metrics().frames_rendered;
                    setting.set(true);
                    wait_for(&format!("{case}: toned again"), 20, || {
                        let now = luma(&engine, &stage);
                        let frames = engine.metrics().frames_rendered - first;
                        assert!(
                            now == kept.luma || whole(now, !dark),
                            "{case}: a smoothed step to {now} from {}",
                            kept.luma
                        );
                        assert!(frames < 4, "{case}: brightness {now} after {frames} frames");
                        whole(now, !dark)
                    });
                }
            }
        }
    });
}

/// Glass all the time, and an app that opted out while transparency is off: the first frame is
/// taken whole, and later changes only on an 8th frame and smoothed.
#[test]
fn a_pane_never_solid_samples_as_before() {
    in_child("a_pane_never_solid_samples_as_before", || {
        let setting = Transparency::private();
        for dark in [true, false] {
            for (transparency, follow) in [(true, true), (false, false)] {
                let case = format!("dark {dark}, transparency {transparency}, follow {follow}");
                setting.set(transparency);
                let mut stage = Stage::new(dark);
                let engine = start(&case, &stage, follow);
                let (mut frames, mut last) =
                    (engine.metrics().frames_rendered, luma(&engine, &stage));
                assert!(whole(last, dark), "{case}: first frame {last}");
                let (first, target) = (last, if dark { 1.0 } else { 0.0 });
                stage.cover = None;
                let mut steps = 0;
                for i in 0..24 {
                    draw(&case, &engine, &stage, i);
                    pump(Duration::from_millis(100));
                    let (drawn, now) = (engine.metrics().frames_rendered, luma(&engine, &stage));
                    if now != last {
                        assert!(drawn / 8 > frames / 8, "{case}: sampled at frame {drawn}");
                        if steps == 0 {
                            let part = (now - first) / (target - first);
                            assert!((0.15..0.45).contains(&part), "{case}: moved {part}");
                        }
                        steps += 1;
                    }
                    (frames, last) = (drawn, now);
                }
                assert!(steps >= 2, "{case}: {steps} later samples");
            }
        }
    });
}

/// The fresh tracker of a first glass frame holds no tone: a locked one is in the window's look.
#[test]
fn a_locked_tone_does_not_depend_on_the_reading() {
    let looks = Looks {
        vibrancy: 1.0,
        ..settings()
    };
    for tone in [
        crate::ToneMode::Light,
        crate::ToneMode::Dark,
        crate::ToneMode::Auto,
    ] {
        let wished = LookParams {
            tone,
            ..LookParams::default()
        };
        let (look, solid) = looks.adapt(wished, BackdropTracker::default().reading());
        assert_eq!((look.tone, solid), (tone, None));
    }
}

/// Fills a window with \`colour\` (\`0x00BB_GGRR\`) until it is painted again.
fn paint(window: &Window, colour: u32) {
    unsafe {
        let mut area = RECT::default();
        GetClientRect(window.0, &mut area).expect("the size of the window");
        let (dc, brush) = (GetDC(Some(window.0)), CreateSolidBrush(COLORREF(colour)));
        assert_ne!(FillRect(dc, &area, brush), 0, "paint the window");
        let _ = DeleteObject(brush.into());
        ReleaseDC(Some(window.0), dc);
    }
    pump(Duration::from_millis(300));
}

fn near(a: BackdropReading, b: BackdropReading) -> bool {
    let pairs = a
        .dominant_rgb
        .iter()
        .zip(b.dominant_rgb)
        .chain([(&a.luma, b.luma)]);
    a.prefers_light_ui == b.prefers_light_ui && pairs.into_iter().all(|(x, y)| (x - y).abs() < 0.01)
}

fn reading(engine: &GlassEngine, stage: &Stage) -> BackdropReading {
    engine.backdrop_reading(stage.id())
}

/// Turns the pane solid or back to glass by following or ignoring the settings, which say that
/// transparency is off.
fn solid(engine: &GlassEngine, on: bool) {
    let before = engine.metrics().frames_rendered;
    engine.set_follow_system_prefs(on);
    wait_for("the pane is drawn again", 30, || {
        engine.metrics().frames_rendered > before
    });
    pump(Duration::from_millis(200));
}

/// Many returns in a row over colours, greys in the hysteresis band included: each one must read
/// all that a pane attached anew over the same colour reads. Around the 8th frame, with vibrancy,
/// with the pane hidden while it returns, and flipped faster than frames are drawn.
#[test]
fn every_later_return_reads_as_a_new_pane_would() {
    in_child("every_later_return_reads_as_a_new_pane_would", || {
        const COLOURS: [u32; 8] = [
            0x0000_0000,
            0x00FF_FFFF,
            0x0080_8080,
            0x007C_7C7C,
            0x008C_8C8C,
            0x0000_00FF,
            0x00FF_0000,
            0x0030_3030,
        ];
        let setting = Transparency::private();
        setting.set(false);
        let stage = Stage::new(true);
        paint(&stage._middle, 0x0000_FF00);
        let cover = stage.cover.as_ref().expect("covered");
        let engine = start("colours", &stage, false);
        assert!(!engine.system_prefs().transparency_enabled);

        let new_pane: Vec<_> = COLOURS
            .iter()
            .map(|&colour| {
                paint(cover, colour);
                engine.detach(stage.id());
                pump(Duration::from_millis(500));
                let before = engine.metrics().frames_rendered;
                engine.attach(stage.id(), GlassOptions::default());
                wait_for("a new pane", 30, || {
                    engine.metrics().frames_rendered > before
                });
                pump(Duration::from_millis(300));
                reading(&engine, &stage)
            })
            .collect();
        assert!(
            new_pane[0].luma < 0.05 && new_pane[1].luma > 0.95,
            "{new_pane:?}"
        );

        let mut returns = 0;
        for (turn, &at) in [1, 2, 3, 4, 0, 5, 6, 7, 2, 0, 1].iter().enumerate() {
            let case = format!("turn {turn}, colour {:06x}", COLOURS[at]);
            let redraws = [0, 1, 6, 7, 8, 9][turn % 6];
            let hidden = turn % 4 == 3;
            engine.set_vibrancy((turn % 2) as f32);
            solid(&engine, true);
            let kept = reading(&engine, &stage);
            paint(cover, COLOURS[at]);
            (0..redraws).for_each(|i| draw(&case, &engine, &stage, i));
            assert_eq!(
                reading(&engine, &stage),
                kept,
                "{case}: sampled while solid"
            );
            if hidden {
                let _ = unsafe { ShowWindow(stage.pane.0, SW_HIDE) };
                pump(Duration::from_millis(300));
                engine.set_follow_system_prefs(false);
                pump(Duration::from_millis(300));
                assert_eq!(
                    reading(&engine, &stage),
                    kept,
                    "{case}: sampled while hidden"
                );
                let _ = unsafe { ShowWindow(stage.pane.0, SW_SHOWNOACTIVATE) };
            } else {
                engine.set_follow_system_prefs(false);
            }
            wait_for(&case, 20, || {
                let now = reading(&engine, &stage);
                assert!(
                    now == kept || near(now, new_pane[at]),
                    "{case}: {now:?} between {kept:?} and {:?}",
                    new_pane[at]
                );
                near(now, new_pane[at])
            });
            for i in 0..9 {
                draw(&case, &engine, &stage, i);
                let now = reading(&engine, &stage);
                assert!(near(now, new_pane[at]), "{case}: later {now:?}");
            }
            returns += 1;
        }
        assert_eq!(returns, 11);

        for (turn, &at) in [0, 1, 4, 3].iter().enumerate() {
            let case = format!("flipping {turn}, colour {:06x}", COLOURS[at]);
            solid(&engine, true);
            let kept = reading(&engine, &stage);
            paint(cover, COLOURS[at]);
            for i in 0..60 {
                engine.set_follow_system_prefs(i % 2 == 0);
                pump(Duration::from_millis(i % 7 * 6));
                let now = reading(&engine, &stage);
                assert!(
                    near(now, kept) || near(now, new_pane[at]),
                    "{case}, flip {i}: {now:?}"
                );
            }
            engine.set_follow_system_prefs(false);
            wait_for(&case, 20, || near(reading(&engine, &stage), new_pane[at]));
        }
    });
}
