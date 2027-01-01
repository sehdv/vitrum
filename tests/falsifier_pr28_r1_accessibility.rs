#![allow(warnings, clippy::all)]
//! Solid panes that turn back into glass, and actions of a screen reader that a key would refuse.

#[path = "../examples/m13_access.rs"]
mod example;

use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use example::{App, RESET, SEARCH, SECTION, SHOW, SIZE, SOUND, VOLUME};
use vitrum::accesskit::{Action, ActionRequest, Node, NodeId, TreeId};
use vitrum::components::accordion::GlassAccordion;
use vitrum::components::combobox::GlassCombobox;
use vitrum::components::fab::GlassFab;
use vitrum::components::search_pill::GlassSearchPill;
use vitrum::components::select::GlassSelect;
use vitrum::components::sidebar::{GlassSidebar, SidebarMode};
use vitrum::components::tree_row::GlassTreeRow;
use vitrum::components::{PointerEvent, UiRect};
use vitrum::{
    AccessAction, Accessible, FocusId, GlassEngine, GlassOptions, Hwnd, KeyCode, LensSpec,
    LookParams, Modifiers, PowerPolicy, ToneMode, WindowStatus,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, REG_DWORD, RegCreateKeyW, RegLoadAppKeyW,
    RegOverridePredefKey, RegSetValueExW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics, MSG,
    PM_REMOVE, PeekMessageW, RegisterClassW, SM_CXSCREEN, SM_CYSCREEN, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};
use windows_core::{HSTRING, PCWSTR, w};

// ---- the transparency setting of this process alone ----

/// The `Personalize` key of a private registry file. This process reads it in place of the
/// user's own, which stays untouched.
struct Settings {
    key: isize,
    _turn: MutexGuard<'static, ()>,
}

impl Settings {
    fn private() -> Self {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        static KEY: Mutex<isize> = Mutex::new(0);
        let turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let mut key = KEY.lock().unwrap_or_else(PoisonError::into_inner);
        if *key == 0 {
            let file = std::env::temp_dir()
                .join(format!("vitrum-falsifier-pr28-{}.dat", std::process::id()));
            let file = HSTRING::from(file.as_os_str());
            let (mut hive, mut made) = (HKEY::default(), HKEY::default());
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
                RegLoadAppKeyW(&file, &mut hive, KEY_ALL_ACCESS.0, 0, None)
                    .ok()
                    .expect("load a private registry file");
                RegCreateKeyW(
                    hive,
                    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
                    &mut made,
                )
                .ok()
                .expect("create the key");
                RegOverridePredefKey(HKEY_CURRENT_USER, Some(hive))
                    .ok()
                    .expect("read the private file in this process");
            }
            *key = made.0 as isize;
        }
        Self {
            key: *key,
            _turn: turn,
        }
    }

    fn set_transparency(&self, on: bool) {
        let data = u32::from(on).to_le_bytes();
        unsafe {
            RegSetValueExW(
                HKEY(self.key as *mut _),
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

// ---- windows of one colour, and a pane over them ----

struct Window(HWND);

extern "system" fn plain(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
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
                w!("vitrum-falsifier-pr28"),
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

    fn id(&self) -> Hwnd {
        Hwnd::new(self.0.0 as isize).expect("non-null window")
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// A pane over one colour, while the middle of the screen has the opposite one.
struct Stage {
    pane: Window,
    _middle: Window,
    _behind: Window,
}

const BLACK: PCWSTR = w!("VitrumFalsifierPr28Black");
const WHITE: PCWSTR = w!("VitrumFalsifierPr28White");

impl Stage {
    fn new(dark: bool) -> Self {
        static CLASSES: Once = Once::new();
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
        let (behind, middle) = if dark { (BLACK, WHITE) } else { (WHITE, BLACK) };
        let stage = Self {
            _behind: Window::open(behind, false, [10, 10, cx - 90, cy - 90]),
            _middle: Window::open(middle, false, [cx - 70, cy - 70, 140, 140]),
            pane: Window::open(w!("STATIC"), true, [cx / 2 - 90, cy / 2 - 50, 120, 70]),
        };
        pump(Duration::from_millis(300));
        stage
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
        thread::sleep(Duration::from_millis(2));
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

/// Glass whose tone follows what lies behind it.
fn options() -> GlassOptions {
    GlassOptions {
        look: LookParams {
            tone: ToneMode::Auto,
            ..LookParams::default()
        },
        ..GlassOptions::default()
    }
}

/// Attaches the pane and waits for its first frame.
fn start(case: &str, stage: &Stage, follow: bool) -> GlassEngine {
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.set_follow_system_prefs(follow);
    engine.attach(stage.pane.id(), options());
    let mut again = 0;
    wait_for(&format!("{case}: a drawn frame"), 60, || {
        let status = engine.status(stage.pane.id());
        if status == Some(WindowStatus::Fallback) {
            again += 1;
            assert!(again <= 5, "{case}: the engine cannot capture");
            engine.detach(stage.pane.id());
            pump(Duration::from_secs(1));
            engine.attach(stage.pane.id(), options());
            pump(Duration::from_millis(200));
        }
        status == Some(WindowStatus::Running) && engine.metrics().frames_rendered > 0
    });
    engine
}

/// Draws `frames` more frames by moving a lens, then takes the lens away and lets the pane rest.
fn redraw(case: &str, engine: &GlassEngine, stage: &Stage, frames: u64) {
    for i in 0..frames {
        let before = engine.metrics().frames_rendered;
        let lens = LensSpec::capsule(5.0 + (i % 40) as f32, 5.0, 30.0, 20.0);
        engine.set_lens_snapped(stage.pane.id(), 0, Some(lens));
        wait_for(&format!("{case}: redraw {i}"), 30, || {
            engine.metrics().frames_rendered > before
        });
    }
    engine.set_lens_snapped(stage.pane.id(), 0, None);
    pump(Duration::from_millis(300));
}

/// The setting the engine itself reports to have read.
fn switch(case: &str, settings: &Settings, engine: &GlassEngine, transparency: bool) {
    settings.set_transparency(transparency);
    wait_for(&format!("{case}: the setting is read"), 20, || {
        engine.system_prefs().transparency_enabled == transparency
    });
}

/// The pane is glass: the brightness that picks its tone must become that of what lies behind it,
/// on a still screen or within its first few frames, if another program makes it draw more.
fn assert_sees_what_is_behind(case: &str, engine: &GlassEngine, stage: &Stage, dark: bool) {
    let (start, first) = (Instant::now(), engine.metrics().frames_rendered);
    loop {
        let frames = engine.metrics().frames_rendered - first;
        let luma = engine.backdrop_reading(stage.pane.id()).luma;
        if (dark && luma < 0.2) || (!dark && luma > 0.8) {
            break;
        }
        let behind = if dark { "black" } else { "white" };
        assert!(
            start.elapsed() < Duration::from_secs(8) && frames < 4,
            "{case}: glass over {behind} is toned for brightness {luma} after {frames} frames"
        );
        pump(Duration::from_millis(5));
    }
}

/// A window opened while transparency is off, which is then switched on.
#[test]
fn a_pane_first_drawn_solid_becomes_the_right_glass() {
    let settings = Settings::private();
    settings.set_transparency(false);
    let stage = Stage::new(true);
    let engine = start("first solid", &stage, true);
    assert!(!engine.system_prefs().transparency_enabled);
    switch("first solid", &settings, &engine, true);
    assert_sees_what_is_behind("first solid", &engine, &stage, true);
}

/// Dark and bright behind the pane x first drawn as glass or solid x redraws while solid.
#[test]
fn every_return_from_solid_is_toned_for_what_is_behind() {
    let settings = Settings::private();
    let mut cases = 0;
    for dark in [true, false] {
        for solid_first in [false, true] {
            for redraws in [0, 24] {
                let case = format!("dark {dark}, solid first {solid_first}, {redraws} redraws");
                settings.set_transparency(!solid_first);
                let stage = Stage::new(dark);
                let engine = start(&case, &stage, true);
                if !solid_first {
                    assert_sees_what_is_behind(&case, &engine, &stage, dark);
                    switch(&case, &settings, &engine, false);
                }
                pump(Duration::from_millis(200));
                redraw(&case, &engine, &stage, redraws);
                switch(&case, &settings, &engine, true);
                assert_sees_what_is_behind(&case, &engine, &stage, dark);
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 8);
}

/// Glass all the time, and an app that opted out while transparency is off.
#[test]
fn keeps_glass_toned_for_what_is_behind() {
    let settings = Settings::private();
    let mut cases = 0;
    for dark in [true, false] {
        for (transparency, follow) in [(true, true), (false, false)] {
            let case = format!("dark {dark}, transparency {transparency}, follow {follow}");
            settings.set_transparency(transparency);
            let stage = Stage::new(dark);
            let engine = start(&case, &stage, follow);
            assert_sees_what_is_behind(&case, &engine, &stage, dark);
            redraw(&case, &engine, &stage, 24);
            assert_sees_what_is_behind(&case, &engine, &stage, dark);
            cases += 1;
        }
    }
    assert_eq!(cases, 4);
}

// ---- the focus a screen reader asks for ----

fn ask(app: &mut App, id: FocusId, action: Action) {
    app.apply(&AccessAction {
        control: Some(id),
        request: ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node: NodeId(u64::from(id) + 1),
            data: None,
        },
    });
}

/// Every control that `Tab` reaches, in both directions.
fn tab_stops(app: &mut App) -> Vec<FocusId> {
    let mut stops = Vec::new();
    for shift in [false, true] {
        for _ in 0..20 {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::NONE
            };
            assert!(app.key(modifiers, KeyCode::Tab), "Tab keeps the window");
            stops.extend(app.focused());
        }
    }
    stops.sort_unstable();
    stops.dedup();
    stops
}

#[test]
fn a_screen_reader_cannot_focus_the_disabled_slider() {
    let mut app = App::new();
    ask(&mut app, SOUND, Action::Click);
    ask(&mut app, SHOW, Action::Focus);
    ask(&mut app, VOLUME, Action::Focus);
    assert_eq!(app.focused(), Some(SHOW), "the slider is disabled");
}

/// Sound on and off x where the focus was x every id: the focus moves exactly where `Tab` can go.
#[test]
fn a_screen_reader_focuses_what_tab_reaches() {
    let (mut moved, mut refused) = (0, 0);
    for sound in [true, false] {
        let make = || {
            let mut app = App::new();
            if !sound {
                ask(&mut app, SOUND, Action::Click);
            }
            app
        };
        let stops = tab_stops(&mut make());
        let mut want = vec![RESET, SOUND, SHOW, SIZE, SECTION, SEARCH];
        if sound {
            want.push(VOLUME);
        }
        want.sort_unstable();
        assert_eq!(stops, want, "sound {sound}");
        for from in [None, Some(RESET), Some(SHOW), Some(SEARCH)] {
            for id in 0..=20 {
                let case = format!("sound {sound}, from {from:?} to {id}");
                let mut app = make();
                if let Some(from) = from {
                    ask(&mut app, from, Action::Focus);
                }
                assert_eq!(app.focused(), from, "{case}");
                ask(&mut app, id, Action::Focus);
                if stops.contains(&id) {
                    assert_eq!(app.focused(), Some(id), "{case}");
                    moved += 1;
                } else {
                    assert_eq!(app.focused(), from, "{case}: must be refused");
                    refused += 1;
                }
            }
        }
    }
    assert_eq!((moved, refused), (4 * 13, 2 * 4 * 21 - 4 * 13));
}

// ---- opening and closing ----

const AREA: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 200.0,
    height: 300.0,
};

fn hovered_sidebar() -> GlassSidebar {
    let mut side = GlassSidebar::new(0.0, 0.0, 300.0, 48.0, 220.0);
    side.on_pointer(PointerEvent::Move { x: 10.0, y: 10.0 });
    side
}

/// Each offered `Expand` or `Collapse`, done with the key of the control for it, must leave the
/// control in the state it names. Returns how many were offered.
fn keeps_its_word<C: Clone + Accessible>(
    case: &str,
    control: &C,
    node: impl Fn(&C) -> Node,
    act: impl Fn(&mut C, bool),
) -> usize {
    let mut offered = 0;
    for (action, open) in [(Action::Expand, true), (Action::Collapse, false)] {
        if node(control).supports_action(action) {
            let mut control = control.clone();
            act(&mut control, open);
            assert_eq!(
                node(&control).is_expanded(),
                Some(open),
                "{case}: {action:?} is offered but does not do it"
            );
            offered += 1;
        }
    }
    offered
}

fn sidebar_key(side: &mut GlassSidebar, open: bool) {
    side.on_key(if open { KeyCode::Right } else { KeyCode::Left });
}

#[test]
fn a_sidebar_held_open_by_the_pointer_offers_no_dead_collapse() {
    let side = hovered_sidebar();
    assert_eq!(side.access_node("N").is_expanded(), Some(true));
    keeps_its_word("hovered", &side, |s| s.access_node("N"), sidebar_key);
}

/// Every control that opens, closed and open.
#[test]
fn expand_and_collapse_do_what_they_say() {
    let whole = |offered: usize, case: &str| assert_eq!(offered, 1, "{case}: one action");
    for mode in [SidebarMode::Compact, SidebarMode::Expanded] {
        let mut side = GlassSidebar::new(0.0, 0.0, 300.0, 48.0, 220.0);
        side.set_mode(mode);
        let case = format!("sidebar {mode:?}");
        whole(
            keeps_its_word(&case, &side, |s| s.access_node("N"), sidebar_key),
            &case,
        );
    }
    let side = hovered_sidebar();
    keeps_its_word(
        "sidebar hovered",
        &side,
        |s| s.access_node("N"),
        sidebar_key,
    );
    let mut left = side;
    left.on_pointer(PointerEvent::Leave);
    whole(
        keeps_its_word("sidebar left", &left, |s| s.access_node("N"), sidebar_key),
        "sidebar left",
    );

    for open in [false, true] {
        let escape = |open: bool| {
            if open {
                KeyCode::Enter
            } else {
                KeyCode::Escape
            }
        };
        let mut fab = GlassFab::new(100.0, 200.0, 50.0, 3);
        let mut pill = GlassSearchPill::new(AREA, AREA);
        let mut select = GlassSelect::new(AREA, vec!["a".into(), "b".into()], 0);
        let mut combo = GlassCombobox::new(AREA, vec!["a".into(), "b".into()], 20.0, 4);
        let mut parts = GlassAccordion::new(0.0, 0.0, 200.0, 4.0, false, &[(30.0, 60.0); 2]);
        if open {
            fab.toggle();
            pill.set_expanded(true);
            select.toggle_open();
            combo.on_key(Modifiers::NONE, KeyCode::Down);
            parts.toggle(0);
        }
        let row = GlassTreeRow::new(AREA, 0, open, false);
        let offered = [
            keeps_its_word(
                "fab",
                &fab,
                |c| c.access_node("N"),
                |c, o| {
                    c.on_key(escape(o));
                },
            ),
            keeps_its_word(
                "search",
                &pill,
                |c| c.access_node("N"),
                |c, o| {
                    c.on_key(escape(o));
                },
            ),
            keeps_its_word(
                "select",
                &select,
                |c| c.access_node("N"),
                |c, o| {
                    c.on_key(escape(o));
                },
            ),
            keeps_its_word(
                "combobox",
                &combo,
                |c| c.access_node("N"),
                |c, o| {
                    let key = if o { KeyCode::Down } else { KeyCode::Escape };
                    c.on_key(Modifiers::NONE, key);
                },
            ),
            keeps_its_word(
                "tree row",
                &row,
                |c| c.access_node("N"),
                |c, o| {
                    c.on_key(if o { KeyCode::Right } else { KeyCode::Left });
                },
            ),
            keeps_its_word(
                "accordion",
                &parts,
                |c| c.access_item(0, "N").expect("a section"),
                |c, _| {
                    c.on_key(KeyCode::Space);
                },
            ),
        ];
        assert_eq!(offered, [1; 6], "open {open}");
    }
}
