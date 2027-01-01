//! Real windows, read by a real UI Automation client on another thread.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use vitrum::accesskit::{Action, ActionData, Node, Role};
use vitrum::components::UiRect;
use vitrum::{AccessAction, AccessError, AccessTree, AccessWindow, FocusId, Hwnd};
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
use windows::core::{BSTR, w};

const WAIT: Duration = Duration::from_secs(10);
const PING: u32 = WM_APP + 1;
const SLIDER: FocusId = 0;
const BUTTON: FocusId = u32::MAX;

thread_local!(static PINGS: Cell<u32> = const { Cell::new(0) });
/// Work the window procedure runs once, when it gets the message.
type Hook = RefCell<Option<(u32, Box<dyn FnOnce()>)>>;
thread_local!(static HOOK: Hook = const { RefCell::new(None) });

extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == PING {
        PINGS.with(|p| p.set(p.get() + 1));
        return LRESULT(7);
    }
    if message == WM_GETOBJECT && l.0 as i32 == OBJID_MENU.0 {
        return LRESULT(11);
    }
    let hook = HOOK.with(|h| h.borrow_mut().take_if(|(m, _)| *m == message));
    if let Some((_, work)) = hook {
        work();
    }
    // SAFETY: forwards the arguments Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// A hidden window of the calling thread.
fn window(parent: Option<HWND>) -> HWND {
    // SAFETY: the class name and procedure live as long as the program.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("vitrum-access-test"),
            ..Default::default()
        };
        RegisterClassW(&class); // fails harmlessly after the first time
        CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            w!("test"),
            WS_OVERLAPPEDWINDOW,
            200,
            150,
            500,
            400,
            parent,
            None,
            None,
            None,
        )
        .expect("window")
    }
}

fn raw(window: HWND) -> Hwnd {
    Hwnd(window.0 as isize)
}

fn destroy(window: HWND) {
    // SAFETY: a window of this thread.
    unsafe { DestroyWindow(window) }.expect("destroy");
}

fn ping(window: HWND) {
    let before = PINGS.with(Cell::get);
    // SAFETY: a window of this thread.
    let answer = unsafe { SendMessageW(window, PING, None, None) };
    assert_eq!((answer.0, PINGS.with(Cell::get)), (7, before + 1));
}

fn node(role: Role, label: &str, actions: &[Action]) -> Node {
    let mut node = Node::new(role);
    node.set_label(label);
    for &action in actions {
        node.add_action(action);
    }
    node
}

fn slider(label: &str, value: f64) -> Node {
    let mut node = node(Role::Slider, label, &[Action::Focus, Action::SetValue]);
    node.set_numeric_value(value);
    node.set_min_numeric_value(0.0);
    node.set_max_numeric_value(1.0);
    node
}

const SLIDER_AT: UiRect = UiRect {
    x: 10.0,
    y: 20.0,
    width: 120.0,
    height: 30.0,
};
const BUTTON_AT: UiRect = UiRect {
    x: 40.0,
    y: 90.0,
    width: 80.0,
    height: 25.0,
};

fn tree(value: f64) -> AccessTree {
    let mut tree = AccessTree::new("Settings");
    tree.set(SLIDER, SLIDER_AT, slider("Volume", value));
    tree.set(
        BUTTON,
        BUTTON_AT,
        node(Role::Button, "Apply", &[Action::Focus, Action::Click]),
    );
    tree
}

type Actions = Arc<Mutex<Vec<AccessAction>>>;

fn attach(window: HWND, tree: &AccessTree) -> (AccessWindow, Actions) {
    let actions = Actions::default();
    let sink = actions.clone();
    let access = AccessWindow::new(raw(window), tree, move |a| {
        sink.lock().expect("actions").push(a);
    })
    .expect("attach");
    (access, actions)
}

struct Client {
    uia: IUIAutomation2,
    window: isize,
    ask: Sender<()>,
    done: Receiver<()>,
}

impl Client {
    /// Has the window thread run its next step and waits for it.
    fn step(&self) {
        self.ask.send(()).expect("ask");
        self.done
            .recv_timeout(WAIT)
            .expect("the window thread ran the step");
    }

    fn root(&self) -> IUIAutomationElement {
        // SAFETY: COM calls on live interfaces.
        unsafe { self.uia.ElementFromHandle(HWND(self.window as *mut _)) }.expect("root")
    }

    /// The elements below the window, without those of its title bar.
    fn controls(&self) -> Vec<(String, IUIAutomationElement)> {
        // SAFETY: COM calls on live interfaces.
        unsafe {
            let all = self.uia.CreateTrueCondition().expect("condition");
            let found = self.root().FindAll(TreeScope_Children, &all).expect("find");
            (0..found.Length().expect("length"))
                .map(|i| found.GetElement(i).expect("element"))
                .filter(|e| e.CurrentControlType().expect("type") != UIA_TitleBarControlTypeId)
                .map(|e| (e.CurrentName().expect("name").to_string(), e))
                .collect()
        }
    }

    fn names(&self) -> Vec<String> {
        self.controls().into_iter().map(|(name, _)| name).collect()
    }

    fn find(&self, name: &str) -> IUIAutomationElement {
        let found = self.controls().into_iter().find(|(n, _)| n == name);
        found.unwrap_or_else(|| panic!("no control named {name}")).1
    }
}

fn pattern<T: windows::core::Interface>(e: &IUIAutomationElement, id: UIA_PATTERN_ID) -> T {
    // SAFETY: COM call on a live element.
    unsafe { e.GetCurrentPatternAs(id) }.expect("pattern")
}

fn range(e: &IUIAutomationElement) -> (f64, f64, f64) {
    let p: IUIAutomationRangeValuePattern = pattern(e, UIA_RangeValuePatternId);
    // SAFETY: COM calls on a live pattern.
    unsafe {
        (
            p.CurrentValue().expect("value"),
            p.CurrentMinimum().expect("minimum"),
            p.CurrentMaximum().expect("maximum"),
        )
    }
}

/// Runs `job` as a client on its own thread while this one pumps messages.
fn client<R: Send + 'static>(
    window: HWND,
    mut on_step: impl FnMut(),
    job: impl FnOnce(&Client) -> R + Send + 'static,
) -> R {
    let (ask, asked) = channel();
    let (ack, done) = channel();
    let handle = window.0 as isize;
    let thread = std::thread::spawn(move || {
        // SAFETY: COM is set up on this thread before it is used.
        let uia: IUIAutomation2 = unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED)
                .ok()
                .expect("com");
            CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).expect("uia")
        };
        // SAFETY: COM calls on a live interface.
        unsafe {
            let limit = WAIT.as_millis() as u32;
            uia.SetConnectionTimeout(limit).expect("timeout");
            uia.SetTransactionTimeout(limit).expect("timeout");
        }
        job(&Client {
            uia,
            window: handle,
            ask,
            done,
        })
    });
    let mut deadline = Instant::now() + WAIT;
    while !thread.is_finished() {
        assert!(Instant::now() < deadline, "the client hangs");
        let mut message = MSG::default();
        // SAFETY: pumps the messages of this thread.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&message);
            }
        }
        if asked.try_recv().is_ok() {
            on_step();
            ack.send(()).expect("ack");
            deadline = Instant::now() + WAIT;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    thread
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn refused(window: Hwnd) -> Option<AccessError> {
    AccessWindow::new(window, &tree(0.0), |_| {}).err()
}

#[test]
fn a_window_that_would_panic_accesskit_gives_an_error() {
    let destroyed = window(None);
    destroy(destroyed);
    let shown = window(None);
    // SAFETY: a window of this thread.
    let _ = unsafe { ShowWindow(shown, SW_SHOWNOACTIVATE) };
    let (made, foreign) = channel();
    let (end, ended) = channel::<()>();
    let other = std::thread::spawn(move || {
        let w = window(None);
        made.send(w.0 as isize).expect("send");
        let _ = ended.recv_timeout(WAIT);
        destroy(w);
    });
    let foreign = Hwnd(foreign.recv_timeout(WAIT).expect("window"));
    // SAFETY: no arguments.
    let desktop = raw(unsafe { GetDesktopWindow() });
    let taken = window(None);
    let (_first, _) = attach(taken, &tree(0.0));

    for (name, hwnd, error) in [
        ("zero", Hwnd(0), AccessError::NotAWindow),
        ("garbage", Hwnd(0x7fff_fff0), AccessError::NotAWindow),
        ("destroyed", raw(destroyed), AccessError::NotAWindow),
        ("other thread", foreign, AccessError::WrongThread),
        ("desktop", desktop, AccessError::WrongThread),
        ("shown", raw(shown), AccessError::AlreadyVisible),
        ("taken", raw(taken), AccessError::AlreadyAttached),
    ] {
        assert_eq!(refused(hwnd), Some(error), "{name}");
        assert!(error.to_string().len() > 20, "{name}: {error}");
    }
    let _: &dyn std::error::Error = &AccessError::NotAWindow;
    end.send(()).expect("end");
    other.join().expect("other");
    destroy(shown);
    destroy(taken);
}

#[test]
fn hidden_windows_attach_and_attach_again_after_a_drop() {
    // SAFETY: HWND_MESSAGE is the parent of message-only windows.
    for parent in [None, Some(HWND_MESSAGE)] {
        let w = window(parent);
        for _ in 0..3 {
            let (access, _) = attach(w, &tree(0.0));
            ping(w);
            drop(access);
            ping(w);
        }
        destroy(w);
    }
}

#[test]
fn a_client_reads_the_latest_tree_and_its_actions_arrive() {
    let w = window(None);
    let (mut access, actions) = attach(w, &AccessTree::new("Old"));
    access.update(&tree(0.1), None);
    access.update(&tree(0.4), Some(SLIDER));
    // SAFETY: a window of this thread.
    let _ = unsafe { ShowWindow(w, SW_SHOWNOACTIVATE) };
    let origin = move || {
        let mut p = POINT::default();
        // SAFETY: the window outlives the client.
        assert!(unsafe { ClientToScreen(w, &mut p) }.as_bool());
        (p.x, p.y)
    };
    let origins = Arc::new(Mutex::new(vec![origin()]));
    let seen = origins.clone();
    let on_step = move || {
        // SAFETY: a window of this thread.
        unsafe { SetWindowPos(w, None, 320, 260, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) }
            .expect("move");
        seen.lock().expect("origins").push(origin());
    };
    client(w, on_step, move |c| {
        // SAFETY: COM calls on live elements and patterns.
        unsafe {
            assert_eq!(
                c.root().CurrentName().expect("name").to_string(),
                "Settings"
            );
            assert_eq!(c.names(), ["Volume", "Apply"]);
            let (volume, apply) = (c.find("Volume"), c.find("Apply"));
            assert_eq!(
                volume.CurrentControlType().expect("type"),
                UIA_SliderControlTypeId
            );
            assert_eq!(
                apply.CurrentControlType().expect("type"),
                UIA_ButtonControlTypeId
            );
            assert_eq!(range(&volume), (0.4, 0.0, 1.0));
            let at = |e: &IUIAutomationElement, r: UiRect, (x, y): (i32, i32)| {
                let got = e.CurrentBoundingRectangle().expect("rectangle");
                let want = [r.x, r.y, r.x + r.width, r.y + r.height].map(|v| v as i32);
                let got = [got.left - x, got.top - y, got.right - x, got.bottom - y];
                assert_eq!(got, want);
            };
            let first = origins.lock().expect("origins")[0];
            at(&volume, SLIDER_AT, first);
            at(&apply, BUTTON_AT, first);
            c.step();
            let moved = origins.lock().expect("origins")[1];
            assert_ne!(moved, first);
            at(&c.find("Apply"), BUTTON_AT, moved);

            let invoke: IUIAutomationInvokePattern = pattern(&apply, UIA_InvokePatternId);
            invoke.Invoke().expect("invoke");
            let value: IUIAutomationRangeValuePattern = pattern(&volume, UIA_RangeValuePatternId);
            value.SetValue(0.7).expect("set value");
            volume.SetFocus().expect("focus");
        }
    });
    // UI Automation also focuses a control before it acts on it, and may
    // answer a call before the provider ran it.
    let limit = Instant::now() + WAIT;
    let got = loop {
        let all: Vec<_> = actions
            .lock()
            .expect("actions")
            .iter()
            .map(|a| (a.control, a.request.action, a.request.data.clone()))
            .collect();
        if all.len() >= 3 && all.last() == Some(&(Some(SLIDER), Action::Focus, None))
            || Instant::now() > limit
        {
            break all;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    assert_eq!(got.last(), Some(&(Some(SLIDER), Action::Focus, None)));
    let acted: Vec<_> = got
        .into_iter()
        .filter(|(_, action, _)| *action != Action::Focus)
        .collect();
    assert_eq!(
        acted,
        [
            (Some(BUTTON), Action::Click, None),
            (
                Some(SLIDER),
                Action::SetValue,
                Some(ActionData::NumericValue(0.7))
            ),
        ]
    );
    drop(access);
    destroy(w);
}

#[test]
fn updates_reach_a_client_that_is_already_connected() {
    let w = window(None);
    let (mut access, _) = attach(w, &tree(0.0));
    // SAFETY: gives the adapter the focus, as a real focus change would.
    unsafe { SendMessageW(w, WM_SETFOCUS, None, None) };
    let expected = Arc::new(Mutex::new((Vec::new(), None::<String>)));
    let model = expected.clone();
    let mut now = tree(0.0);
    let mut present: Vec<FocusId> = vec![SLIDER, BUTTON];
    let mut seed = 1_u32;
    let name = |id| match id {
        SLIDER => "Volume".to_owned(),
        BUTTON => "Apply".to_owned(),
        _ => format!("item {id}"),
    };
    let on_step = move || {
        for _ in 0..4 {
            seed = seed.wrapping_mul(48_271) % 0x7fff_ffff;
            let id = [SLIDER, BUTTON, 1, 2, 3][(seed % 5) as usize];
            if seed % 3 == 0 {
                now.remove(id);
                present.retain(|&p| p != id);
            } else {
                let value = f64::from(seed % 11) / 10.0;
                let node = match id {
                    SLIDER => slider(&name(id), value),
                    _ => node(Role::Button, &name(id), &[Action::Focus]),
                };
                now.set(id, BUTTON_AT, node);
                if !present.contains(&id) {
                    present.push(id);
                }
            }
            let focus = [None, Some(id), present.first().copied()][(seed % 7 % 3) as usize];
            access.update(&now, focus);
            let focused = focus.filter(|f| present.contains(f)).map(name);
            *model.lock().expect("model") = (present.iter().map(|&p| name(p)).collect(), focused);
        }
    };
    client(w, on_step, move |c| {
        assert_eq!(c.names(), ["Volume", "Apply"]);
        for round in 0..25 {
            c.step();
            let (names, focused): (Vec<String>, _) = expected.lock().expect("model").clone();
            let controls = c.controls();
            let got: Vec<_> = controls.iter().map(|(n, _)| n.clone()).collect();
            assert_eq!(got, names, "round {round}");
            let has_focus: Vec<_> = controls
                .iter()
                // SAFETY: COM call on a live element.
                .filter(|(_, e)| {
                    unsafe { e.CurrentHasKeyboardFocus() }
                        .expect("focus")
                        .as_bool()
                })
                .map(|(n, _)| n.clone())
                .collect();
            assert_eq!(has_focus, Vec::from_iter(focused), "round {round}");
        }
    });
    destroy(w);
}

#[test]
fn neither_destroying_nor_dropping_first_panics() {
    for connected in [false, true] {
        for drop_first in [false, true] {
            let w = window(None);
            let (access, _) = attach(w, &tree(0.0));
            let mut access = Some(access);
            let on_step = move || {
                if drop_first {
                    drop(access.take());
                    ping(w);
                    destroy(w);
                } else {
                    destroy(w);
                    let held = access.as_mut().expect("adapter");
                    held.update(&tree(0.5), Some(SLIDER));
                    held.update(&AccessTree::new("gone"), None);
                    drop(access.take());
                }
            };
            if connected {
                client(w, on_step, |c| {
                    let volume = c.find("Volume");
                    c.step();
                    // SAFETY: COM call on an element whose window is gone.
                    assert!(unsafe { volume.CurrentName() }.is_err());
                });
            } else {
                let mut on_step = on_step;
                on_step();
            }
        }
    }
}

#[test]
fn a_dropped_adapter_leaves_nothing_behind_for_a_client() {
    let w = window(None);
    let (access, _) = attach(w, &tree(0.0));
    let mut access = Some(access);
    let on_step = move || {
        drop(access.take());
        ping(w);
    };
    client(w, on_step, |c| {
        let volume = c.find("Volume");
        c.step();
        // SAFETY: COM call on an element whose adapter is gone.
        assert!(unsafe { volume.CurrentName() }.is_err());
        assert_eq!(c.names(), Vec::<String>::new());
    });
    destroy(w);
}

#[test]
fn no_handle_value_panics() {
    let free = window(None);
    let taken = window(None);
    let (_first, _) = attach(taken, &tree(0.0));
    let aliases = |w: HWND| {
        let h = w.0 as isize;
        [h | 1 << 32, h & 0xffff, h ^ 0x1_0000, h + 1, h - 1, -h]
    };
    let odd = [
        1,
        2,
        -1,
        -2,
        -3,
        0xffff,
        0x1_0000,
        0xffff_ffff,
        isize::MAX,
        isize::MIN,
    ];
    let mut tried = 0;
    for h in odd.into_iter().chain(aliases(free)).chain(aliases(taken)) {
        let error = refused(Hwnd(h)); // an Ok adapter is dropped here
        if odd.contains(&h) {
            assert!(error.is_some(), "{h:#x} was accepted");
        }
        ping(free);
        ping(taken);
        tried += 1;
    }
    assert_eq!(tried, 22);
    assert_eq!(refused(raw(taken)), Some(AccessError::AlreadyAttached));
    destroy(free);
    destroy(taken);
}

#[test]
fn the_window_keeps_its_own_procedure() {
    let w = window(None);
    // SAFETY: a window of this thread.
    let procedure_of = || unsafe { GetWindowLongPtrW(w, GWLP_WNDPROC) };
    let menu = || {
        let object = LPARAM(OBJID_MENU.0 as isize);
        // SAFETY: a window of this thread.
        unsafe { SendMessageW(w, WM_GETOBJECT, None, Some(object)) }.0
    };
    let original = procedure_of();
    for _ in 0..3 {
        let (access, _) = attach(w, &tree(0.0));
        assert_ne!(procedure_of(), original);
        assert_eq!(menu(), 11);
        ping(w);
        drop(access);
        assert_eq!((procedure_of(), menu()), (original, 11));
    }
    destroy(w);
}

#[test]
fn adapter_calls_from_inside_the_window_procedure_do_not_panic() {
    let messages = [
        WM_APP + 2,
        WM_SETFOCUS,
        WM_KILLFOCUS,
        WM_CLOSE,
        WM_DESTROY,
        WM_NCDESTROY,
    ];
    let mut tried = 0;
    for message in messages {
        for drops in [false, true] {
            for connected in [false, true] {
                let w = window(None);
                let (access, _) = attach(w, &tree(0.0));
                let access = Rc::new(RefCell::new(Some(access)));
                let held = access.clone();
                let ran = Rc::new(Cell::new(false));
                let flag = ran.clone();
                let work = move || {
                    let mut held = held.borrow_mut();
                    if drops {
                        held.take();
                    } else {
                        let access = held.as_mut().expect("adapter");
                        access.update(&tree(0.9), Some(BUTTON));
                        access.update(&AccessTree::new("empty"), None);
                    }
                    flag.set(true);
                };
                let send = move || {
                    HOOK.with(|h| *h.borrow_mut() = Some((message, Box::new(work.clone()))));
                    if message == WM_DESTROY || message == WM_NCDESTROY {
                        destroy(w);
                    } else {
                        // SAFETY: a window of this thread.
                        unsafe { SendMessageW(w, message, None, None) };
                    }
                };
                if connected {
                    client(w, send, |c| {
                        c.find("Volume");
                        c.step();
                    });
                } else {
                    send();
                }
                assert!(ran.get(), "message {message}: the hook did not run");
                drop(access.borrow_mut().take());
                // SAFETY: IsWindow accepts any handle value.
                if unsafe { IsWindow(Some(w)) }.as_bool() {
                    destroy(w);
                }
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 24);
}

#[test]
fn a_dropped_adapter_releases_the_handler() {
    for connected in [false, true] {
        for destroy_first in [false, true] {
            let w = window(None);
            let owned = Arc::new(());
            let kept = owned.clone();
            let access = AccessWindow::new(raw(w), &tree(0.0), move |_| {
                let _ = &kept;
            })
            .expect("attach");
            if connected {
                client(w, || {}, |c| assert_eq!(c.names(), ["Volume", "Apply"]));
            }
            if destroy_first {
                destroy(w);
                drop(access);
            } else {
                drop(access);
                destroy(w);
            }
            assert_eq!(Arc::strong_count(&owned), 1, "{connected} {destroy_first}");
        }
    }
}

const IDS: [FocusId; 6] = [0, 1, 2, 1000, u32::MAX - 1, u32::MAX];
const LABELS: [&str; 6] = ["", "plain", "é 漢字 🎉", "two\r\nlines", "C:\\a\\b", "a\tb"];

fn buttons(labels: [&str; 6]) -> AccessTree {
    let mut tree = AccessTree::new("Many");
    for (id, label) in IDS.into_iter().zip(labels) {
        let mut b = node(Role::Button, label, &[Action::Click]);
        b.set_author_id(id.to_string());
        tree.set(id, BUTTON_AT, b);
    }
    tree
}

#[test]
fn each_press_arrives_once_with_its_own_id_and_stale_elements_press_nothing() {
    let w = window(None);
    let (mut access, actions) = attach(w, &buttons(LABELS));
    let seen = actions.clone();
    let mut steps = 0;
    let mut held = None;
    let on_step = move || {
        steps += 1;
        match steps {
            1 => {
                let mut fewer = buttons(LABELS);
                fewer.remove(1000);
                access.update(&fewer, None);
                held = Some(std::mem::replace(&mut access, attach_none()));
            }
            _ => drop(held.take()),
        }
    };
    fn attach_none() -> AccessWindow {
        attach(window(None), &tree(0.0)).0
    }
    client(w, on_step, move |c| {
        let held: Vec<IUIAutomationInvokePattern> = c
            .controls()
            .iter()
            .map(|(_, e)| pattern(e, UIA_InvokePatternId))
            .collect();
        assert_eq!(held.len(), 6);
        let presses = || {
            seen.lock()
                .expect("actions")
                .iter()
                .filter(|a| a.request.action == Action::Click)
                .map(|a| a.control.expect("a control"))
                .collect::<Vec<_>>()
        };
        let mut want = Vec::new();
        for round in 0..3 {
            for (p, id) in held.iter().zip(IDS) {
                // SAFETY: COM call on a live pattern.
                unsafe { p.Invoke() }.expect("invoke");
                want.push(id);
                let limit = Instant::now() + WAIT;
                while presses().len() < want.len() && Instant::now() < limit {
                    std::thread::sleep(Duration::from_millis(1));
                }
                assert_eq!(presses(), want, "round {round}");
            }
        }
        c.step();
        // SAFETY: COM call on a pattern whose control is gone.
        assert!(unsafe { held[3].Invoke() }.is_err(), "removed control");
        c.step();
        for p in &held {
            // SAFETY: COM call on a pattern whose adapter is gone.
            assert!(unsafe { p.Invoke() }.is_err(), "dropped adapter");
        }
        assert_eq!(presses(), want);
    });
    destroy(w);
}

#[test]
fn odd_values_and_labels_pass_without_a_crash() {
    let w = window(None);
    let mut first = tree(f64::NAN);
    let mut text = node(Role::TextInput, "text", &[Action::SetValue]);
    text.set_value("start");
    first.set(1, BUTTON_AT, text);
    let (mut access, actions) = attach(w, &first);
    let long = "x".repeat(100_000);
    let on_step = move || {
        for label in LABELS.into_iter().chain(["a\0b", long.as_str()]) {
            let mut next = tree(f64::INFINITY);
            next.set(
                BUTTON,
                BUTTON_AT,
                node(Role::Button, label, &[Action::Click]),
            );
            access.update(&next, Some(BUTTON));
        }
        access.update(&buttons(["0", "1", "2", "3", "4", "5"]), Some(77));
    };
    let numbers = [0.0, -5.0, 1e300, f64::NAN, f64::INFINITY];
    let seen = actions.clone();
    client(w, on_step, move |c| {
        let volume: IUIAutomationRangeValuePattern =
            pattern(&c.find("Volume"), UIA_RangeValuePatternId);
        let text: IUIAutomationValuePattern = pattern(&c.find("text"), UIA_ValuePatternId);
        for number in numbers {
            // SAFETY: COM call on a live pattern; a refusal is fine too.
            let _ = unsafe { volume.SetValue(number) };
        }
        for value in ["", "é 漢字 🎉"] {
            // SAFETY: COM call on a live pattern.
            unsafe { text.SetValue(&BSTR::from(value)) }.expect("set text");
        }
        let texts = || {
            seen.lock()
                .expect("actions")
                .iter()
                .filter_map(|a| match &a.request.data {
                    Some(ActionData::Value(v)) => Some((a.control, v.to_string())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let limit = Instant::now() + WAIT;
        while texts().len() < 2 && Instant::now() < limit {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            texts(),
            [(Some(1), String::new()), (Some(1), "é 漢字 🎉".to_owned())]
        );
        c.step();
        assert_eq!(c.names(), ["0", "1", "2", "3", "4", "5"]);
    });
    destroy(w);
}

#[test]
fn later_clients_two_windows_and_a_new_adapter_read_the_current_tree() {
    let named = |name: &str| {
        let mut tree = AccessTree::new("w");
        tree.set(1, BUTTON_AT, node(Role::Button, name, &[Action::Click]));
        tree
    };
    let (a, b) = (window(None), window(None));
    let (mut first, _) = attach(a, &named("first"));
    let (_second, _) = attach(b, &named("second"));
    client(a, || {}, |c| assert_eq!(c.names(), ["first"]));
    client(b, || {}, |c| assert_eq!(c.names(), ["second"]));
    first.update(&named("updated"), None);
    client(a, || {}, |c| assert_eq!(c.names(), ["updated"]));
    drop(first);
    let (_again, _) = attach(a, &named("again"));
    client(a, || {}, |c| assert_eq!(c.names(), ["again"]));
    client(b, || {}, |c| assert_eq!(c.names(), ["second"]));
    destroy(a);
    destroy(b);
}
