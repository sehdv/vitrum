//! The controls of the `m13_access` example, read and used by a real UI
//! Automation client on another thread. The window is never shown.

#[allow(dead_code)]
#[path = "../examples/m13_access.rs"]
mod app;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use app::*;
use vitrum::components::UiRect;
use vitrum::{AccessWindow, Hwnd, KeyCode, Modifiers};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, w};

const WAIT: Duration = Duration::from_secs(10);

extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: forwards the arguments Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn window() -> HWND {
    // SAFETY: the class name and procedure live as long as the program.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("vitrum-real-window-test"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            w!("test"),
            WS_OVERLAPPEDWINDOW,
            200,
            150,
            600,
            600,
            None,
            None,
            None,
            None,
        )
        .expect("window")
    }
}

fn automation() -> windows::core::Result<IUIAutomation2> {
    // SAFETY: COM is set up on this thread before it is used.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
        let limit = WAIT.as_millis() as u32;
        uia.SetConnectionTimeout(limit)?;
        uia.SetTransactionTimeout(limit)?;
        // Acting on a control must not move anyone's focus.
        uia.SetAutoSetFocus(false)?;
        Ok(uia)
    }
}

struct Client {
    uia: IUIAutomation2,
    window: isize,
    keys: Sender<(bool, KeyCode)>,
}

impl Client {
    /// The elements below the window by name, without those of its title bar.
    fn controls(&self) -> Vec<(String, IUIAutomationElement)> {
        // SAFETY: COM calls on live interfaces.
        unsafe {
            let window = HWND(self.window as *mut _);
            let root = self.uia.ElementFromHandle(window).expect("root");
            let all = self.uia.CreateTrueCondition().expect("condition");
            let found = root.FindAll(TreeScope_Children, &all).expect("find");
            (0..found.Length().expect("length"))
                .filter_map(|i| {
                    let e = found.GetElement(i).expect("element");
                    // An element can go away while it is read.
                    let kind = e.CurrentControlType().ok()?;
                    let name = e.CurrentName().ok()?.to_string();
                    (kind != UIA_TitleBarControlTypeId).then_some((name, e))
                })
                .collect()
        }
    }

    fn find(&self, name: &str) -> Option<IUIAutomationElement> {
        let found = self.controls().into_iter().find(|(n, _)| n == name);
        found.map(|(_, e)| e)
    }

    fn get(&self, name: &str) -> IUIAutomationElement {
        self.find(name)
            .unwrap_or_else(|| panic!("no control {name}"))
    }

    fn pattern<T: Interface>(&self, name: &str, id: UIA_PATTERN_ID) -> T {
        // SAFETY: COM call on a live element.
        unsafe { self.get(name).GetCurrentPatternAs(id) }.unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn toggle(&self, name: &str) -> IUIAutomationTogglePattern {
        self.pattern(name, UIA_TogglePatternId)
    }

    fn range(&self, name: &str) -> IUIAutomationRangeValuePattern {
        self.pattern(name, UIA_RangeValuePatternId)
    }

    fn item(&self, name: &str) -> IUIAutomationSelectionItemPattern {
        self.pattern(name, UIA_SelectionItemPatternId)
    }

    fn search(&self) -> IUIAutomationExpandCollapsePattern {
        self.pattern("Search", UIA_ExpandCollapsePatternId)
    }

    fn on(&self, name: &str) -> bool {
        // SAFETY: COM call on a live pattern.
        unsafe { self.toggle(name).CurrentToggleState() }.expect("state") == ToggleState_On
    }

    fn value(&self, name: &str) -> f64 {
        // SAFETY: COM call on a live pattern.
        unsafe { self.range(name).CurrentValue() }.expect("value")
    }

    fn selected(&self, names: [&str; 3]) -> Vec<bool> {
        names
            .into_iter()
            // SAFETY: COM call on a live pattern.
            .map(|n| {
                unsafe { self.item(n).CurrentIsSelected() }
                    .expect("selected")
                    .as_bool()
            })
            .collect()
    }

    fn open(&self) -> bool {
        // SAFETY: COM call on a live pattern.
        let state = unsafe { self.search().CurrentExpandCollapseState() }.expect("state");
        state == ExpandCollapseState_Expanded
    }

    fn enabled(&self, name: &str) -> bool {
        // SAFETY: COM call on a live element.
        unsafe { self.get(name).CurrentIsEnabled() }
            .expect("enabled")
            .as_bool()
    }

    fn focused(&self) -> Vec<String> {
        self.controls()
            .into_iter()
            // SAFETY: COM call on a live element.
            .filter(|(_, e)| unsafe { e.CurrentHasKeyboardFocus() }.is_ok_and(|f| f.as_bool()))
            .map(|(n, _)| n)
            .collect()
    }

    fn press(&self, shift: bool, key: KeyCode) {
        self.keys.send((shift, key)).expect("key");
    }
}

/// Waits for the window thread to have applied what was asked of it.
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let limit = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < limit, "not seen: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs `job` as a client on its own thread while this one runs the app.
fn run(job: impl FnOnce(&Client) + Send + 'static) {
    let window = window();
    let mut app = App::new();
    let (sender, actions) = channel();
    let mut access = AccessWindow::new(Hwnd(window.0 as isize), &app.tree(), move |a| {
        let _ = sender.send(a);
    })
    .expect("attach");
    // SAFETY: gives the adapter the focus, not the window.
    unsafe { SendMessageW(window, WM_SETFOCUS, None, None) };
    let (keys, pressed): (Sender<_>, Receiver<(bool, KeyCode)>) = channel();
    let handle = window.0 as isize;
    let client = std::thread::spawn(move || match automation() {
        Ok(uia) => job(&Client {
            uia,
            window: handle,
            keys,
        }),
        Err(error) => eprintln!("SKIPPED: no UI Automation: {error}"),
    });
    // Longer than any one wait of the client, so that its message is the one shown.
    let limit = Instant::now() + 6 * WAIT;
    while !client.is_finished() {
        assert!(Instant::now() < limit, "the client hangs");
        let mut message = MSG::default();
        // SAFETY: pumps the messages of this thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        app.serve(&actions, &mut access);
        for (shift, key) in pressed.try_iter() {
            let modifiers = Modifiers {
                shift,
                ..Modifiers::NONE
            };
            app.key(modifiers, key);
            access.update(&app.tree(), app.focused());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let result = client.join();
    drop(access);
    // SAFETY: a window of this thread.
    unsafe { DestroyWindow(window) }.expect("destroy");
    if let Err(panic) = result {
        std::panic::resume_unwind(panic);
    }
}

const NAMES: [&str; 14] = [
    "Reset",
    "Sound",
    "Volume",
    "Show progress",
    "Progress",
    "Size",
    "Small",
    "Medium",
    "Large",
    "Section",
    "Home",
    "Files",
    "About",
    "Search",
];

fn names(c: &Client) -> Vec<String> {
    c.controls().into_iter().map(|(n, _)| n).collect()
}

#[test]
fn every_control_is_found_with_its_type_state_and_place() {
    run(|c| {
        assert_eq!(names(c), NAMES);
        let mut origin = POINT::default();
        // SAFETY: the window outlives the client.
        let found = unsafe { ClientToScreen(HWND(c.window as *mut _), &mut origin) };
        assert!(found.as_bool());
        let row = |at: UiRect, i: f32| UiRect {
            y: at.y + i * at.height / 3.0,
            height: at.height / 3.0,
            ..at
        };
        let column = |at: UiRect, i: f32| UiRect {
            x: at.x + i * at.width / 3.0,
            width: at.width / 3.0,
            ..at
        };
        for (name, kind, at) in [
            ("Reset", UIA_ButtonControlTypeId, RESET_AT),
            ("Sound", UIA_ButtonControlTypeId, SOUND_AT),
            ("Volume", UIA_SliderControlTypeId, VOLUME_AT),
            ("Show progress", UIA_CheckBoxControlTypeId, SHOW_AT),
            ("Progress", UIA_ProgressBarControlTypeId, PROGRESS_AT),
            ("Size", UIA_GroupControlTypeId, SIZE_AT),
            ("Small", UIA_RadioButtonControlTypeId, row(SIZE_AT, 0.0)),
            ("Medium", UIA_RadioButtonControlTypeId, row(SIZE_AT, 1.0)),
            ("Large", UIA_RadioButtonControlTypeId, row(SIZE_AT, 2.0)),
            ("Section", UIA_TabControlTypeId, SECTION_AT),
            ("Home", UIA_TabItemControlTypeId, column(SECTION_AT, 0.0)),
            ("Files", UIA_TabItemControlTypeId, column(SECTION_AT, 1.0)),
            ("About", UIA_TabItemControlTypeId, column(SECTION_AT, 2.0)),
            ("Search", UIA_ButtonControlTypeId, SEARCH_AT),
        ] {
            let e = c.get(name);
            // SAFETY: COM calls on a live element.
            let (got_kind, r) = unsafe {
                (
                    e.CurrentControlType().expect("type"),
                    e.CurrentBoundingRectangle().expect("rectangle"),
                )
            };
            assert_eq!(got_kind, kind, "{name}");
            let got = [
                r.left - origin.x,
                r.top - origin.y,
                r.right - origin.x,
                r.bottom - origin.y,
            ];
            let want = [at.x, at.y, at.x + at.width, at.y + at.height].map(|v| v as i32);
            assert_eq!(got, want, "{name}");
            // Inside the client area the example asks for.
            assert!(
                got[0] >= 0 && got[1] >= 0 && got[2] <= 440 && got[3] <= 420,
                "{name}"
            );
            assert!(c.enabled(name), "{name}");
        }
        assert!(c.on("Sound") && c.on("Show progress"));
        assert!((c.value("Volume") - 0.4).abs() < 1e-6);
        assert!((c.value("Progress") - 0.4).abs() < 1e-6);
        assert_eq!(c.selected(SIZES), [false, true, false]);
        assert_eq!(c.selected(SECTIONS), [true, false, false]);
        assert!(!c.open());
    });
}

#[test]
fn using_a_control_through_its_pattern_changes_what_is_read() {
    run(|c| {
        // SAFETY (all blocks here): COM calls on live patterns.
        for value in [0.0, 0.75, 1.0] {
            unsafe { c.range("Volume").SetValue(value) }.expect("set");
            until("volume", || c.value("Volume") == value);
            until("progress", || c.value("Progress") == value);
        }
        let invoke: IUIAutomationInvokePattern = c.pattern("Reset", UIA_InvokePatternId);
        unsafe { invoke.Invoke() }.expect("invoke");
        until("reset", || c.value("Volume") == 0.5);

        for i in [0, 2, 1] {
            for group in [SIZES, SECTIONS] {
                unsafe { c.item(group[i]).Select() }.expect("select");
                let want: Vec<bool> = (0..3).map(|j| i == j).collect();
                until(group[i], || c.selected(group) == want);
            }
        }

        for open in [true, false, true] {
            let search = c.search();
            unsafe {
                if open {
                    search.Expand().expect("expand");
                } else {
                    search.Collapse().expect("collapse");
                }
            }
            until("search", || c.open() == open);
        }
        let wide = unsafe { c.get("Search").CurrentBoundingRectangle() }.expect("rectangle");
        assert_eq!(wide.right - wide.left, SEARCH_OPEN_AT.width as i32);

        for on in [false, true] {
            unsafe { c.toggle("Sound").Toggle() }.expect("toggle");
            until("sound", || c.on("Sound") == on);
        }
    });
}

#[test]
fn a_removed_control_is_gone_and_a_disabled_one_says_so() {
    run(|c| {
        for _ in 0..2 {
            // SAFETY (all blocks here): COM calls on live elements and patterns.
            unsafe { c.toggle("Show progress").Toggle() }.expect("hide");
            until("progress gone", || c.find("Progress").is_none());
            let without: Vec<_> = NAMES.into_iter().filter(|n| *n != "Progress").collect();
            assert_eq!(names(c), without);
            unsafe { c.toggle("Show progress").Toggle() }.expect("show");
            until("progress back", || c.find("Progress").is_some());

            unsafe { c.toggle("Sound").Toggle() }.expect("off");
            until("disabled", || !c.enabled("Volume"));
            let refused = unsafe { c.range("Volume").SetValue(0.9) };
            assert!(refused.is_err(), "a disabled slider was set");
            assert_eq!(c.value("Volume"), c.value("Progress"));
            assert!((c.value("Volume") - 0.4).abs() < 1e-6);
            unsafe { c.toggle("Sound").Toggle() }.expect("on");
            until("enabled", || c.enabled("Volume"));
        }
    });
}

#[test]
fn tab_moves_the_reported_focus() {
    const ORDER: [&str; 7] = [
        "Reset",
        "Sound",
        "Volume",
        "Show progress",
        "Size",
        "Section",
        "Search",
    ];
    let go = |c: &Client, shift, name: &str| {
        c.press(shift, KeyCode::Tab);
        until(name, || c.focused() == [name]);
    };
    run(move |c| {
        for name in ORDER.into_iter().chain(["Reset"]) {
            go(c, false, name);
        }
        for name in ORDER.into_iter().rev() {
            go(c, true, name);
        }
        go(c, false, "Sound");
        // SAFETY: COM call on a live pattern.
        unsafe { c.toggle("Sound").Toggle() }.expect("off");
        until("disabled", || !c.enabled("Volume"));
        go(c, false, "Show progress");
        go(c, true, "Sound");
    });
}

#[test]
fn only_escape_closes() {
    let mut app = App::new();
    for (key, open) in [
        (KeyCode::Tab, true),
        (KeyCode::Space, true),
        (KeyCode::Enter, true),
        (KeyCode::Escape, false),
    ] {
        assert_eq!(app.key(Modifiers::NONE, key), open, "{key:?}");
    }
}
