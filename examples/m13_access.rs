//! Glass controls that a screen reader can read and use.
//!
//! `cargo run --example m13_access`; `Tab` and `Shift+Tab` move the focus,
//! and the focused control takes `Space`, `Enter`, the arrows, `Home`, `End`
//! and the page keys. `Esc` collapses the open search field when it has the
//! focus, and otherwise closes. `--seconds <n>` closes the window by itself.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use vitrum::accesskit::{Action, ActionData};
use vitrum::components::UiRect;
use vitrum::components::button::GlassButton;
use vitrum::components::checkbox::GlassCheckbox;
use vitrum::components::progress::GlassProgress;
use vitrum::components::radio_group::GlassRadioGroup;
use vitrum::components::scene::GlassScene;
use vitrum::components::search_pill::GlassSearchPill;
use vitrum::components::slider::GlassSlider;
use vitrum::components::switch::GlassSwitch;
use vitrum::components::tabs::GlassSegmentedTabs;
use vitrum::{
    AccessAction, AccessTree, AccessWindow, Accessible, FocusId, FocusManager, GlassEngine,
    GlassOptions, Hwnd, KeyCode, LensSpec, Modifiers, PowerPolicy,
};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CombineRgn, CreateCompatibleDC,
    CreateFontW, CreateRectRgn, CreateSolidBrush, DEFAULT_CHARSET, DeleteDC, DeleteObject,
    EndPaint, FillRect, GetTextExtentPoint32W, HFONT, InvalidateRect, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, RGN_OR, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
    TextOutW,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

pub const TITLE: &str = "Vitrum settings";

pub const RESET: FocusId = 1;
pub const SOUND: FocusId = 2;
pub const VOLUME: FocusId = 3;
pub const SHOW: FocusId = 4;
pub const PROGRESS: FocusId = 5;
pub const SIZE: FocusId = 6;
pub const SECTION: FocusId = 10;
pub const SEARCH: FocusId = 14;
/// The parts of a group follow its id.
pub const SIZES: [&str; 3] = ["Small", "Medium", "Large"];
pub const SECTIONS: [&str; 3] = ["Home", "Files", "About"];

const fn rect(x: f32, y: f32, width: f32, height: f32) -> UiRect {
    UiRect {
        x,
        y,
        width,
        height,
    }
}

// shortcut: fixed window pixels, scale by the window's DPI when it must look alike everywhere.
pub const RESET_AT: UiRect = rect(24.0, 24.0, 140.0, 40.0);
pub const SOUND_AT: UiRect = rect(24.0, 84.0, 72.0, 32.0);
pub const VOLUME_AT: UiRect = rect(24.0, 136.0, 260.0, 24.0);
pub const SHOW_AT: UiRect = rect(24.0, 180.0, 22.0, 22.0);
pub const PROGRESS_AT: UiRect = rect(24.0, 222.0, 260.0, 10.0);
pub const SIZE_AT: UiRect = rect(24.0, 252.0, 100.0, 90.0);
pub const SECTION_AT: UiRect = rect(24.0, 360.0, 300.0, 36.0);
pub const SEARCH_AT: UiRect = rect(340.0, 24.0, 40.0, 40.0);
pub const SEARCH_OPEN_AT: UiRect = rect(200.0, 24.0, 220.0, 40.0);

/// A line of text beside a control, at window pixels.
#[derive(Clone, PartialEq)]
pub struct Label {
    pub x: i32,
    pub y: i32,
    pub text: String,
    /// Drawn grey, for a disabled control.
    pub dim: bool,
}

thread_local! {
    /// What `WM_PAINT` draws.
    static LABELS: RefCell<Vec<Label>> = const { RefCell::new(Vec::new()) };
}

/// The client area.
pub const WIDTH: i32 = 480;
pub const HEIGHT: i32 = 420;

/// The controls and the focus among them.
pub struct App {
    reset: GlassButton,
    sound: GlassSwitch,
    volume: GlassSlider,
    show: GlassCheckbox,
    progress: GlassProgress,
    size: GlassRadioGroup,
    section: GlassSegmentedTabs,
    search: GlassSearchPill,
    focus: FocusManager,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        let mut focus = FocusManager::new();
        // The order of registration is the Tab order.
        for (id, at) in [
            (RESET, RESET_AT),
            (SOUND, SOUND_AT),
            (VOLUME, VOLUME_AT),
            (SHOW, SHOW_AT),
            (SIZE, SIZE_AT),
            (SECTION, SECTION_AT),
            (SEARCH, SEARCH_AT),
        ] {
            focus.register(id, at, 8.0);
        }
        Self {
            reset: GlassButton::pill(RESET_AT),
            sound: GlassSwitch::new(SOUND_AT, true),
            volume: GlassSlider::new(VOLUME_AT, 0.4),
            show: GlassCheckbox::new(SHOW_AT, true),
            progress: GlassProgress::new(PROGRESS_AT, 0.4),
            size: GlassRadioGroup::new(SIZE_AT, SIZES.len(), 1),
            section: GlassSegmentedTabs::new(SECTION_AT, SECTIONS.len(), 0),
            search: GlassSearchPill::new(SEARCH_AT, SEARCH_OPEN_AT),
            focus,
        }
    }

    pub fn tree(&self) -> AccessTree {
        let mut tree = AccessTree::new(TITLE);
        tree.set(RESET, RESET_AT, self.reset.access_node("Reset"));
        tree.set(SOUND, SOUND_AT, self.sound.access_node("Sound"));
        let mut volume = self.volume.access_node("Volume");
        if !self.sound.is_checked() {
            volume.set_disabled();
        }
        tree.set(VOLUME, VOLUME_AT, volume);
        tree.set(SHOW, SHOW_AT, self.show.access_node("Show progress"));
        if self.show.is_checked() {
            tree.set(PROGRESS, PROGRESS_AT, self.progress.access_node("Progress"));
        }
        tree.set(SIZE, SIZE_AT, self.size.access_node("Size"));
        for (i, (label, id)) in SIZES.iter().zip(SIZE + 1..).enumerate() {
            let row = SIZE_AT.height / SIZES.len() as f32;
            let at = rect(SIZE_AT.x, SIZE_AT.y + i as f32 * row, SIZE_AT.width, row);
            if let Some(node) = self.size.access_item(i, label) {
                tree.set(id, at, node);
            }
        }
        tree.set(SECTION, SECTION_AT, self.section.access_node("Section"));
        for (i, (label, id)) in SECTIONS.iter().zip(SECTION + 1..).enumerate() {
            let width = SECTION_AT.width / SECTIONS.len() as f32;
            let x = SECTION_AT.x + i as f32 * width;
            let at = rect(x, SECTION_AT.y, width, SECTION_AT.height);
            if let Some(node) = self.section.access_item(i, label) {
                tree.set(id, at, node);
            }
        }
        tree.set(SEARCH, self.search_at(), self.search.access_node("Search"));
        tree
    }

    pub fn focused(&self) -> Option<FocusId> {
        self.focus.focused()
    }

    fn search_at(&self) -> UiRect {
        if self.search.is_expanded() {
            SEARCH_OPEN_AT
        } else {
            SEARCH_AT
        }
    }

    /// Keeps the focus ring around the pill, which changes its size.
    fn place_search(&mut self) {
        self.focus.register(SEARCH, self.search_at(), 8.0);
    }

    /// Moves the focus ring on by `dt` seconds and returns it.
    pub fn ring_after(&mut self, dt: f32) -> Option<LensSpec> {
        self.focus.step(dt);
        self.focus.ring_lens()
    }

    /// The focus passes over the slider while the sound is off.
    fn passed_over(&self, id: FocusId) -> bool {
        id == VOLUME && !self.sound.is_checked()
    }

    /// Does what assistive technology asks, and prints it.
    pub fn apply(&mut self, action: &AccessAction) {
        let Some(id) = action.control else {
            return;
        };
        println!("control {id}: {:?}", action.request.action);
        match (id, action.request.action) {
            (_, Action::Focus) if !self.passed_over(id) => {
                self.focus.focus(id);
            }
            (RESET, Action::Click) => {
                self.reset.on_key(KeyCode::Enter);
                self.set_volume(0.5);
            }
            (SOUND, Action::Click) => {
                self.sound.set_checked(!self.sound.is_checked());
                if !self.sound.is_checked() && self.focused() == Some(VOLUME) {
                    self.focus.focus(SOUND);
                }
            }
            (VOLUME, _) if !self.sound.is_checked() => {}
            (VOLUME, Action::SetValue) => {
                if let Some(ActionData::NumericValue(value)) = action.request.data {
                    self.set_volume(value as f32);
                }
            }
            (VOLUME, Action::Increment | Action::Decrement) => {
                let up = action.request.action == Action::Increment;
                self.volume
                    .on_key(if up { KeyCode::Right } else { KeyCode::Left });
                self.set_volume(self.volume.value());
            }
            (SHOW, Action::Click) => self.show.toggle(),
            (SEARCH, Action::Click | Action::Expand) => self.search.set_expanded(true),
            (SEARCH, Action::Collapse) => self.search.set_expanded(false),
            (_, Action::Click) if (SIZE + 1..SECTION).contains(&id) => {
                self.size.select((id - SIZE - 1) as usize);
            }
            (_, Action::Click) if (SECTION + 1..SEARCH).contains(&id) => {
                self.section.select((id - SECTION - 1) as usize);
            }
            _ => {}
        }
        self.place_search();
    }

    fn set_volume(&mut self, value: f32) {
        self.volume.set_value(value);
        self.progress.set_progress(self.volume.value());
    }

    /// `Tab` moves the focus and other keys go to the focused control. Returns
    /// `false` when the key closes the window.
    pub fn key(&mut self, modifiers: Modifiers, key: KeyCode) -> bool {
        match key {
            KeyCode::Tab => {
                self.focus.on_key(modifiers, key);
                if self.focused().is_some_and(|id| self.passed_over(id)) {
                    self.focus.on_key(modifiers, key);
                }
            }
            // An open search field takes it first.
            KeyCode::Escape => {
                let collapsed = self.focused() == Some(SEARCH) && self.search.on_key(key);
                self.place_search();
                return collapsed;
            }
            _ => self.press(key),
        }
        self.place_search();
        true
    }

    fn press(&mut self, key: KeyCode) {
        match self.focused() {
            Some(RESET) if self.reset.on_key(key) => self.set_volume(0.5),
            Some(SOUND) => {
                self.sound.on_key(key);
            }
            Some(VOLUME) if self.sound.is_checked() => {
                if let Some(value) = self.volume.on_key(key) {
                    self.set_volume(value);
                }
            }
            Some(SHOW) => {
                self.show.on_key(key);
            }
            Some(SIZE) => {
                self.size.on_key(key);
            }
            Some(SECTION) => {
                self.section.on_key(key);
            }
            Some(SEARCH) => {
                self.search.on_key(key);
            }
            _ => {}
        }
    }

    /// The names and state marks of the controls.
    pub fn labels(&self) -> Vec<Label> {
        let label = |x, y, text: String| Label {
            x,
            y,
            text,
            dim: false,
        };
        let percent = |value: f32| (value * 100.0).round();
        let sound = if self.sound.is_checked() { "on" } else { "off" };
        let show = if self.show.is_checked() { "x" } else { " " };
        let search = if self.search.is_expanded() {
            "open"
        } else {
            "closed"
        };
        let mut volume = label(
            304,
            140,
            format!("Volume {}%", percent(self.volume.value())),
        );
        if !self.sound.is_checked() {
            volume.text.push_str(" (disabled)");
            volume.dim = true;
        }
        let mut labels = vec![
            label(24, 67, "Reset".into()),
            label(108, 92, format!("Sound: {sound}")),
            volume,
            label(60, 183, format!("[{show}] Show progress")),
            label(240, 289, "Size".into()),
            label(340, 370, "Section".into()),
            label(320, 67, format!("Search: {search}")),
        ];
        if self.show.is_checked() {
            // The bar is only ever set to the volume.
            let text = format!("Progress {}%", percent(self.volume.value()));
            labels.push(label(304, 219, text));
        }
        for (i, name) in SIZES.iter().enumerate() {
            let mark = if i == self.size.selected() { "o" } else { " " };
            labels.push(label(136, 259 + 30 * i as i32, format!("({mark}) {name}")));
        }
        for (i, name) in SECTIONS.iter().enumerate() {
            let text = if i == self.section.selected() {
                format!("> {name} <")
            } else {
                (*name).into()
            };
            labels.push(label(50 + 100 * i as i32, 400, text));
        }
        labels
    }

    /// Applies the actions that arrived and offers the new state.
    pub fn serve(&mut self, actions: &Receiver<AccessAction>, access: &mut AccessWindow) {
        let mut changed = false;
        for action in actions.try_iter() {
            self.apply(&action);
            changed = true;
        }
        if changed {
            access.update(&self.tree(), self.focused());
        }
    }

    /// Moves the glass on by `dt` seconds and sends its lenses to the engine.
    fn draw(&mut self, dt: f32, scene: &mut GlassScene, engine: &GlassEngine, hwnd: Hwnd) {
        self.reset.step(dt);
        self.sound.step(dt);
        self.volume.step(dt);
        self.show.step(dt);
        self.progress.step(dt);
        self.size.step(dt);
        self.section.step(dt);
        self.search.step(dt);
        let ring = self.ring_after(dt);
        let shown = self.show.is_checked();
        scene.clear();
        for lens in [
            Some(self.reset.lens_spec()),
            Some(self.sound.thumb_lens()),
            Some(self.volume.thumb_lens()),
            Some(self.show.lens_spec()),
            self.progress.fill_lens().filter(|_| shown),
            Some(self.size.lens_spec()),
            Some(self.section.active_lens()),
            Some(self.search.lens_spec()),
            ring,
        ]
        .into_iter()
        .flatten()
        {
            scene.push_lens(lens);
        }
        scene.sync_to_engine(engine, hwnd);
    }
}

extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        // SAFETY: ends the message loop of this thread.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: forwards the arguments Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, w, l) }
}

/// The child window with the labels, which lies above the glass.
extern "system" fn label_procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_PAINT => {
            paint(window);
            LRESULT(0)
        }
        // The mouse passes to the window behind.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        // SAFETY: forwards the arguments Windows gave this procedure.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

fn label_font() -> HFONT {
    // SAFETY: a system font; the caller deletes it.
    unsafe {
        CreateFontW(
            // shortcut: 14 pixels high at every DPI, like the fixed rectangles of the controls.
            14,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

/// The rectangle each label covers, measured with the font it is drawn in.
pub fn label_rects(labels: &[Label]) -> Vec<RECT> {
    // SAFETY: a memory context and a font, both freed after the font is taken out again.
    unsafe {
        let hdc = CreateCompatibleDC(None);
        let font = label_font();
        let old = SelectObject(hdc, font.into());
        let rects = labels
            .iter()
            .map(|label| {
                let text: Vec<u16> = label.text.encode_utf16().collect();
                let mut size = SIZE::default();
                let _ = GetTextExtentPoint32W(hdc, &text, &mut size);
                RECT {
                    left: label.x,
                    top: label.y,
                    right: label.x + size.cx,
                    bottom: label.y + size.cy,
                }
            })
            .collect();
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(hdc);
        rects
    }
}

/// Cuts the child window to the labels and repaints it.
fn show_labels(window: HWND, labels: Vec<Label>) {
    // SAFETY: a window of this thread; Windows owns the region once it is set.
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        for r in label_rects(&labels) {
            let part = CreateRectRgn(r.left, r.top, r.right, r.bottom);
            CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        LABELS.set(labels);
        SetWindowRgn(window, Some(region), false);
        let _ = InvalidateRect(Some(window), None, false);
    }
}

/// Paints the background and the labels; the region hides all but the labels.
fn paint(window: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: the paint sequence of a `WM_PAINT`, with a brush deleted after use.
    unsafe {
        let hdc = BeginPaint(window, &mut ps);
        let brush = CreateSolidBrush(COLORREF(0x0030_2824));
        FillRect(hdc, &ps.rcPaint, brush);
        let _ = DeleteObject(brush.into());
        SetBkMode(hdc, TRANSPARENT);
        let font = label_font();
        let old = SelectObject(hdc, font.into());
        LABELS.with_borrow(|labels| {
            for label in labels {
                let colour = if label.dim { 0x0080_8080 } else { 0x00F0_F0F0 };
                SetTextColor(hdc, COLORREF(colour));
                let text: Vec<u16> = label.text.encode_utf16().collect();
                let _ = TextOutW(hdc, label.x, label.y, &text);
            }
        });
        SelectObject(hdc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(window, &ps);
    }
}

/// The key of a `WM_KEYDOWN`, if the app takes it.
pub fn key_code(virtual_key: usize) -> Option<KeyCode> {
    match virtual_key {
        0x09 => Some(KeyCode::Tab),
        0x0D => Some(KeyCode::Enter),
        0x1B => Some(KeyCode::Escape),
        0x20 => Some(KeyCode::Space),
        0x21 => Some(KeyCode::PageUp),
        0x22 => Some(KeyCode::PageDown),
        0x23 => Some(KeyCode::End),
        0x24 => Some(KeyCode::Home),
        0x25 => Some(KeyCode::Left),
        0x26 => Some(KeyCode::Up),
        0x27 => Some(KeyCode::Right),
        0x28 => Some(KeyCode::Down),
        _ => None,
    }
}

/// Whether a `WM_KEYDOWN` acts: a held `Space` or `Enter` presses once.
pub fn acts(key: KeyCode, lparam: isize) -> bool {
    // Bit 30 of `lParam` marks an auto-repeat.
    !matches!(key, KeyCode::Space | KeyCode::Enter) || lparam & (1 << 30) == 0
}

/// The time limit the arguments ask for.
pub fn seconds(
    mut args: impl Iterator<Item = String>,
) -> Result<Option<Duration>, Box<dyn std::error::Error>> {
    match (args.next().as_deref(), args.next(), args.next()) {
        (None, ..) => Ok(None),
        (Some("--seconds"), Some(n), None) => Ok(Some(Duration::from_secs(n.parse()?))),
        _ => Err("usage: m13_access [--seconds <n>]".into()),
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let limit = seconds(std::env::args().skip(1))?;

    let mut app = App::new();
    // SAFETY: the class name and procedure live as long as the program.
    let window = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("VitrumM13Access"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut outer = RECT {
            right: WIDTH,
            bottom: HEIGHT,
            ..Default::default()
        };
        AdjustWindowRectEx(&mut outer, style, false, Default::default())?;
        CreateWindowExW(
            // With a redirection surface, which the child window draws into.
            Default::default(),
            class.lpszClassName,
            w!("Vitrum settings"),
            style,
            200,
            150,
            outer.right - outer.left,
            outer.bottom - outer.top,
            None,
            None,
            None,
            None,
        )?
    };
    let hwnd = Hwnd(window.0 as isize);
    // SAFETY: the class name and procedure live as long as the program.
    let labels_window = unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(label_procedure),
            lpszClassName: w!("VitrumM13Labels"),
            ..Default::default()
        };
        RegisterClassW(&class);
        CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            None,
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            WIDTH,
            HEIGHT,
            Some(window),
            None,
            None,
            None,
        )?
    };

    let (sender, actions) = channel();
    // Before the window is shown, as AccessKit requires.
    let mut access = AccessWindow::new(hwnd, &app.tree(), move |action| {
        // Fails only while the program ends.
        let _ = sender.send(action);
    })?;
    // SAFETY: a window of this thread.
    let _ = unsafe { ShowWindow(window, SW_SHOW) };
    let engine = GlassEngine::start(PowerPolicy::default());
    engine.attach(hwnd, GlassOptions::default());

    let mut scene = GlassScene::new();
    let started = Instant::now();
    let mut last = started;
    let mut shift = false;
    'run: while limit.is_none_or(|limit| started.elapsed() < limit) {
        let mut message = MSG::default();
        // SAFETY: pumps the messages of this thread.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                break 'run;
            }
            // 0x10 is the Shift key.
            // shortcut: a release in another window is missed until Shift is pressed again here,
            // ask GetKeyState when the windows crate has its keyboard feature.
            if message.wParam.0 == 0x10 && matches!(message.message, WM_KEYDOWN | WM_KEYUP) {
                shift = message.message == WM_KEYDOWN;
            }
            if message.message == WM_KEYDOWN
                && let Some(key) = key_code(message.wParam.0)
                && acts(key, message.lParam.0)
            {
                let modifiers = Modifiers {
                    shift,
                    ..Modifiers::NONE
                };
                if !app.key(modifiers, key) {
                    break 'run;
                }
                access.update(&app.tree(), app.focused());
            }
            // SAFETY: a message just taken from the queue.
            unsafe { DispatchMessageW(&message) };
        }
        app.serve(&actions, &mut access);
        let labels = app.labels();
        if LABELS.with_borrow(|shown| *shown != labels) {
            show_labels(labels_window, labels);
        }
        let now = Instant::now();
        app.draw((now - last).as_secs_f32(), &mut scene, &engine, hwnd);
        last = now;
        std::thread::sleep(Duration::from_millis(16));
    }
    engine.detach(hwnd);
    Ok(())
}
