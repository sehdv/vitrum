//! Every control that takes a `UiRect` and input stays panic-free when the rectangle
//! was built by struct literal with hostile fields. On huge and negative fields all it
//! hands out is finite. On non-finite fields it may hand out a hostile lens, which
//! `LensBank` must clean, and a timeline's stored progress must stay finite. At the
//! ends of `f32` nothing may panic.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Once;

use vitrum::components::*;
use vitrum::{DropShadow, GlassShape, GpuLens, KeyCode, LensBank, LensSpec};

const G: UiRect = UiRect {
    x: 10.0,
    y: 20.0,
    width: 200.0,
    height: 40.0,
};
const VIEWPORT: UiRect = UiRect {
    x: 0.0,
    y: 0.0,
    width: 600.0,
    height: 400.0,
};
const SELECTION: UiRect = UiRect {
    x: 80.0,
    y: 100.0,
    width: 40.0,
    height: 20.0,
};

const KEYS: [KeyCode; 15] = [
    KeyCode::Char('a'),
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Backspace,
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
];

/// What counts as a fault, besides a panic.
#[derive(Clone, Copy, Default, PartialEq)]
enum Judge {
    /// Every value and lens the control hands out.
    #[default]
    All,
    /// Lenses as the bank shows them, and stored state.
    Banked,
    /// Nothing.
    Panics,
}

/// Faults of one control: what went wrong, and the first rectangle that did it.
#[derive(Default)]
struct Out {
    faults: BTreeMap<String, String>,
    case: String,
    pointer_heard: bool,
    key_heard: bool,
    judge: Judge,
    bank: LensBank,
    /// Lenses already sent through the bank, by their bits: most repeat.
    seen: std::collections::HashSet<[u32; 12]>,
}

/// What an input answered: `None` if ignored, else the numbers it handed back.
type Answer = Option<[f32; 2]>;

fn yes(answered: bool) -> Answer {
    answered.then_some([0.0; 2])
}

fn event<T>(answer: Option<T>) -> Answer {
    yes(answer.is_some())
}

fn number(answer: Option<f32>) -> Answer {
    answer.map(|v| [v, 0.0])
}

impl Out {
    fn fault(&mut self, what: String) {
        self.faults.entry(what).or_insert_with(|| self.case.clone());
    }

    fn val(&mut self, name: &str, values: &[f32]) {
        if self.judge == Judge::All && !values.iter().all(|v| v.is_finite()) {
            self.fault(format!("non-finite value {name}"));
        }
    }

    /// State a control keeps, which must stay finite on every rectangle.
    fn stored(&mut self, name: &str, value: f32) {
        if self.judge != Judge::Panics && !value.is_finite() {
            self.fault(format!("non-finite stored {name}"));
        }
    }

    /// Retargets one live bank across all the lenses, then fills a fresh one both ways.
    fn banked(&mut self, name: &str, l: LensSpec) {
        let [r, g, b, a] = l.tint_rgba;
        let bits = [
            l.x,
            l.y,
            l.width,
            l.height,
            l.corner_radius,
            l.opacity,
            l.refraction_boost,
            l.rim_boost,
            r,
            g,
            b,
            a,
        ];
        if !self.seen.insert(bits.map(f32::to_bits)) {
            return;
        }
        let mut live = std::mem::take(&mut self.bank);
        live.set(0, Some(l));
        let mut fresh = LensBank::new();
        fresh.set(0, Some(l));
        fresh.set_snapped(1, Some(l));
        for dt in [1.0 / 60.0, 1.0 / 60.0, 1.0] {
            for bank in [&mut live, &mut fresh] {
                bank.step(dt);
                let (lenses, count) = bank.pack_gpu();
                for gpu in &lenses[..count as usize] {
                    self.packed(name, gpu);
                }
            }
        }
        self.bank = live;
    }

    /// One lens as the GPU would get it.
    fn packed(&mut self, name: &str, gpu: &GpuLens) {
        for (field, v) in [
            ("rect", gpu.rect),
            ("params", gpu.params),
            ("tint", gpu.tint),
        ] {
            if !v.iter().all(|v| v.is_finite()) {
                self.fault(format!("non-finite bank {name}.{field}"));
            }
        }
    }

    fn rect(&mut self, name: &str, r: UiRect) {
        self.val(name, &[r.x, r.y, r.width, r.height]);
    }

    fn lens(&mut self, name: &str, l: LensSpec) {
        match self.judge {
            Judge::All => {}
            Judge::Banked => return self.banked(name, l),
            Judge::Panics => return,
        }
        let [r, g, b, a] = l.tint_rgba;
        let fields = [
            ("x", l.x),
            ("y", l.y),
            ("width", l.width),
            ("height", l.height),
            ("corner_radius", l.corner_radius),
            ("opacity", l.opacity),
            ("refraction_boost", l.refraction_boost),
            ("rim_boost", l.rim_boost),
            ("tint.r", r),
            ("tint.g", g),
            ("tint.b", b),
            ("tint.a", a),
        ];
        for (field, v) in fields {
            if !v.is_finite() {
                self.fault(format!("non-finite lens {name}.{field}"));
            }
        }
    }

    fn lenses(&mut self, name: &str, all: impl IntoIterator<Item = LensSpec>) {
        for l in all {
            self.lens(name, l);
        }
    }

    fn shape(&mut self, name: &str, s: GlassShape) {
        match s {
            GlassShape::FullWindow {
                corner_radius_px, ..
            } => self.val(name, &[corner_radius_px]),
            GlassShape::RoundedRect {
                x,
                y,
                width,
                height,
                corner_radius_px,
                ..
            } => self.val(name, &[x, y, width, height, corner_radius_px]),
            GlassShape::Capsule {
                x,
                y,
                width,
                height,
            } => self.val(name, &[x, y, width, height]),
        }
    }

    fn shadow(&mut self, name: &str, s: DropShadow) {
        self.val(name, &[s.opacity, s.blur_px, s.offset_y_px]);
    }
}

thread_local! {
    static CATCHING: Cell<bool> = const { Cell::new(false) };
    static PANIC: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Runs `f`, turning a panic into a fault that names its place and message.
fn guarded(o: &mut Out, f: impl FnOnce(&mut Out)) {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if CATCHING.get() {
                let at = info
                    .location()
                    .map(|l| format!("{}:{}", l.file(), l.line()));
                let text = info
                    .payload()
                    .downcast_ref::<&str>()
                    .map(|s| (*s).to_owned())
                    .or_else(|| info.payload().downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                // The message of a `clamp` panic carries the values; keep the start.
                let text: String = text.chars().take(28).collect();
                PANIC.set(format!("panic at {} ({text})", at.unwrap_or_default()));
            } else {
                previous(info);
            }
        }));
    });
    CATCHING.set(true);
    let result = catch_unwind(AssertUnwindSafe(|| f(o)));
    CATCHING.set(false);
    if result.is_err() {
        o.fault(PANIC.take());
    }
}

/// The middle and ends of each rectangle, where they are finite, then points
/// around `G` and around the bar that `SELECTION` opens.
fn points(a: UiRect, b: UiRect) -> Vec<(f32, f32)> {
    let mut all = Vec::new();
    for r in [a, b] {
        let y = r.y + 0.5 * r.height;
        for x in [r.x + 0.5 * r.width, r.x + 1.0, r.x + r.width - 1.0] {
            if x.is_finite() && y.is_finite() {
                all.push((x, y));
            }
        }
    }
    for x in [-50.0, 11.0, 50.0, 100.0, 190.0, 209.0, 599.0] {
        for y in [-50.0, 21.0, 40.0, 59.0, 75.0, 399.0] {
            all.push((x, y));
        }
    }
    all
}

fn pointer_script(a: UiRect, b: UiRect) -> Vec<PointerEvent> {
    let mut all = Vec::new();
    let points = points(a, b);
    for &(x, y) in &points {
        all.push(PointerEvent::Move { x, y });
        all.push(PointerEvent::Down { x, y });
        all.push(PointerEvent::Move { x: x + 60.0, y });
        all.push(PointerEvent::Up { x: x + 60.0, y });
        all.push(PointerEvent::Leave);
    }
    // One long drag from the first point over every point.
    if let Some(&(x, y)) = points.first() {
        all.push(PointerEvent::Down { x, y });
    }
    all.extend(points.iter().map(|&(x, y)| PointerEvent::Move { x, y }));
    all.push(PointerEvent::Up { x: 599.0, y: 399.0 });
    all
}

/// How to drive one control.
struct Control<T> {
    make: fn(UiRect, UiRect) -> T,
    check: fn(&T, &mut Out),
    step: fn(&mut T, f32),
    pointer: Option<fn(&mut T, PointerEvent) -> Answer>,
    key: Option<fn(&mut T, KeyCode) -> Answer>,
    /// Scroll, setters and toggles.
    other: fn(&mut T),
}

/// Pointer, keys and the other inputs, each on a fresh control and then all on one.
fn drive<T>(o: &mut Out, a: UiRect, b: UiRect, c: &Control<T>) {
    let after = |t: &mut T, o: &mut Out| {
        (c.check)(t, o);
        for dt in [1.0 / 60.0, 1.0] {
            (c.step)(t, dt);
            (c.check)(t, o);
        }
    };
    let pointer = |t: &mut T, o: &mut Out| {
        if let Some(input) = c.pointer {
            for event in pointer_script(a, b) {
                if let Some(values) = input(t, event) {
                    o.pointer_heard = true;
                    o.val("returned", &values);
                }
                after(t, o);
            }
        }
    };
    let keys = |t: &mut T, o: &mut Out| {
        if let Some(input) = c.key {
            // Forward, backward, then each key twice in a row.
            let twice = KEYS.iter().flat_map(|&k| [k, k]);
            for key in KEYS.into_iter().chain(KEYS.into_iter().rev()).chain(twice) {
                if let Some(values) = input(t, key) {
                    o.key_heard = true;
                    o.val("returned", &values);
                }
                after(t, o);
            }
        }
    };
    let other = |t: &mut T, o: &mut Out| {
        for _ in 0..3 {
            (c.other)(t);
            after(t, o);
        }
    };
    type Phase<'a, T> = &'a dyn Fn(&mut T, &mut Out);
    let phases: [Phase<T>; 3] = [&pointer, &keys, &other];
    for phase in phases {
        guarded(o, |o| {
            let mut t = (c.make)(a, b);
            after(&mut t, o);
            phase(&mut t, o);
        });
    }
    guarded(o, |o| {
        let mut t = (c.make)(a, b);
        for phase in [&other as &dyn Fn(&mut T, &mut Out), &pointer, &keys, &other] {
            phase(&mut t, o);
        }
    });
}

type Run = fn(&mut Out, UiRect, UiRect);

/// Name, run, and the good second rectangle of a control that takes two.
type Entry = (&'static str, Run, Option<(UiRect, UiRect)>);

macro_rules! control {
    ($($field:ident: $value:expr),+ $(,)?) => {
        |o: &mut Out, a: UiRect, b: UiRect| drive(o, a, b, &Control { $($field: $value),+ })
    };
}

fn controls() -> Vec<Entry> {
    vec![
        (
            "button",
            control! {
                make: |r, _| GlassButton::pill(r),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| yes(t.on_pointer(e))),
                key: Some(|t, k| yes(t.on_key(k))),
                other: |_| {},
            },
            None,
        ),
        (
            "card",
            control! {
                make: |r, _| GlassCard::new(r, 12.0, CardElevation::Floating),
                check: |t, o| { o.shape("shape", t.shape()); o.shadow("shadow", t.shadow()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| {
                t.on_pointer(e);
                yes(t.state() != InteractionState::Idle)
            }),
                key: None,
                other: |_| {},
            },
            None,
        ),
        (
            "carousel",
            control! {
                make: |r, _| GlassCarousel::new(r, 4),
                check: |t, o| { o.val("state", &[t.state().1]); o.lens("indicator_lens", t.indicator_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.next(); t.next(); t.prev(); t.select(3); },
            },
            None,
        ),
        (
            "checkbox",
            control! {
                make: |r, _| GlassCheckbox::new(r, false),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| yes(t.on_pointer(e))),
                key: Some(|t, k| yes(t.on_key(k))),
                other: |t| t.toggle(),
            },
            None,
        ),
        (
            "compare_slider",
            control! {
                make: |r, _| GlassCompareSlider::new(r, 0.5),
                check: |t, o| { o.val("split", &[t.split()]); o.val("stretch", &[t.stretch()]); o.lens("lens_spec", t.lens_spec()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| number(t.on_pointer(e))),
                key: Some(|t, k| number(t.on_key(k))),
                other: |t| { t.set_split(0.0); t.set_split(0.9); },
            },
            None,
        ),
        (
            "context_bar",
            control! {
                make: |selection, viewport| {
                    let mut t = (GlassContextBar::new(3), selection, viewport);
                    show_bar(&mut t);
                    t
                },
                check: |t, o| o.lenses("bar_lens", t.0.bar_lens()),
                step: |t, dt| { t.0.step(dt); },
                // A press or Escape hides the bar, so it is shown again for the next inputs.
                pointer: Some(|t, e| {
                    if matches!(e, PointerEvent::Move { .. }) {
                        show_bar(t);
                    }
                    event(t.0.on_pointer(e))
                }),
                key: Some(|t, k| {
                    if k == KeyCode::Right {
                        show_bar(t);
                    }
                    event(t.0.on_key(k))
                }),
                other: |t| t.0.hide(),
            },
            Some((SELECTION, VIEWPORT)),
        ),
        (
            "contrast_slider",
            control! {
                make: |r, _| GlassContrastSlider::new(r, 0.5, vec![0.2, 0.8]),
                check: |t, o| {
                    o.val("value", &[t.value()]);
                    o.val("presets", t.presets());
                    o.val("stretch", &[t.stretch()]);
                    o.lens("lens_spec", t.lens_spec());
                },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| number(t.on_pointer(e))),
                key: Some(|t, k| number(t.on_key(k))),
                other: |t| { t.on_scroll(1.0); t.on_scroll(-3.0); t.select_preset(1); t.set_value(0.3); },
            },
            None,
        ),
        (
            "dock",
            control! {
                make: |r, _| GlassDock::new(r, 5, 1.6),
                check: |t, o| { o.val("item_scales", &t.item_scales()); o.lenses("hover_lens", t.hover_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |_| {},
            },
            None,
        ),
        (
            "drawer",
            control! {
                make: |r, _| {
                    let mut t = GlassDrawer::new(r, DrawerEdge::Right, 120.0);
                    t.set_open(true);
                    t
                },
                check: |t, o| { o.rect("current_rect", t.current_rect()); o.lenses("lens_spec", t.lens_spec()); },
                step: |t, dt| { t.step(dt); },
                // A press outside closes it, so each pointer move opens it again.
                pointer: Some(|t, e| {
                    if matches!(e, PointerEvent::Move { .. }) {
                        t.set_open(true);
                    }
                    yes(t.on_pointer(e))
                }),
                key: Some(|t, k| yes(t.on_key(k))),
                other: |t| { t.set_open(false); t.set_open(true); },
            },
            None,
        ),
        (
            "drawer_bottom",
            control! {
                make: |r, _| {
                    let mut t = GlassDrawer::new(r, DrawerEdge::Bottom, 30.0);
                    t.set_open(true);
                    t
                },
                check: |t, o| { o.rect("current_rect", t.current_rect()); o.lenses("lens_spec", t.lens_spec()); },
                step: |t, dt| { t.step(dt); },
                // A press outside closes it, so each pointer move opens it again.
                pointer: Some(|t, e| {
                    if matches!(e, PointerEvent::Move { .. }) {
                        t.set_open(true);
                    }
                    yes(t.on_pointer(e))
                }),
                key: Some(|t, k| yes(t.on_key(k))),
                other: |t| { t.set_open(false); t.set_open(true); },
            },
            None,
        ),
        (
            "media_card",
            control! {
                make: |r, _| GlassMediaCard::new(r),
                check: |t, o| {
                    let (shape, shadow) = t.surface();
                    o.shape("surface", shape);
                    o.shadow("surface", shadow);
                    o.lenses("lenses", t.lenses());
                },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| play(t.on_pointer(e))),
                key: Some(|t, k| play(t.on_key(k))),
                other: |_| {},
            },
            None,
        ),
        (
            "modal",
            control! {
                make: |r, _| {
                    let mut t = GlassModal::new(r, 120.0, 30.0, 8.0);
                    t.set_open(true);
                    t
                },
                check: |t, o| { o.val("scrim_opacity", &[t.scrim_opacity()]); o.lenses("lens_spec", t.lens_spec()); },
                step: |t, dt| { t.step(dt); },
                // A press outside closes it, so each pointer move opens it again.
                pointer: Some(|t, e| {
                    if matches!(e, PointerEvent::Move { .. }) {
                        t.set_open(true);
                    }
                    yes(t.on_pointer(e))
                }),
                key: Some(|t, k| yes(t.on_key(k))),
                other: |t| { t.set_open(false); t.set_open(true); },
            },
            None,
        ),
        (
            "navbar",
            control! {
                make: |r, _| GlassNavbar::from_widths(r, &[40.0, 40.0, 40.0], 4.0, 0),
                check: |t, o| { o.rect("bounds", t.bounds()); o.lens("active_lens", t.active_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.set_active(2); },
            },
            None,
        ),
        (
            "pagination",
            control! {
                make: |r, _| GlassPagination::new(r, 6, 1),
                check: |t, o| check_pagination(t, o),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| scroll_pagination(t),
            },
            None,
        ),
        (
            "pagination_vertical",
            control! {
                make: |r, _| GlassPagination::new(r, 6, 1).with_axis(PaginationAxis::Vertical),
                check: |t, o| check_pagination(t, o),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| scroll_pagination(t),
            },
            None,
        ),
        (
            "pill_input",
            control! {
                make: |r, _| GlassPillInput::new(r, 8),
                check: |t, o| o.lens("lens", t.lens()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| yes(t.on_pointer(e))),
                key: None,
                other: |t| { t.set_focused(true); t.push_char('a'); t.push_char('b'); t.backspace(); },
            },
            None,
        ),
        (
            "radio_group",
            control! {
                make: |r, _| GlassRadioGroup::new(r, 3, 0),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: None,
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| t.select(2),
            },
            None,
        ),
        (
            "range_slider",
            control! {
                make: |r, _| GlassRangeSlider::new(r, 0.2, 0.8, 0.1),
                check: |t, o| {
                    let (low, high) = t.range();
                    o.val("range", &[low, high]);
                    o.val("min_gap", &[t.min_gap()]);
                    o.lenses("thumb_lenses", t.thumb_lenses());
                },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| t.on_pointer(e).map(|(low, high)| [low, high])),
                key: Some(|t, k| t.on_key(k).map(|(low, high)| [low, high])),
                other: |_| {},
            },
            None,
        ),
        (
            "rating",
            control! {
                make: |r, _| GlassRating::new(r, 5, 2),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: None,
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| t.set_rating(4),
            },
            None,
        ),
        (
            "search_pill",
            control! {
                make: |collapsed, expanded| GlassSearchPill::new(collapsed, expanded),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| yes(t.on_pointer(e))),
                key: Some(|t, k| yes(t.on_key(k))),
                other: |t| { t.set_expanded(true); t.step(0.01); t.set_expanded(false); },
            },
            Some((G, VIEWPORT)),
        ),
        (
            "select",
            control! {
                make: |r, _| GlassSelect::new(r, vec!["a".into(), "b".into(), "c".into()], 0),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: None,
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.toggle_open(); t.select(2); },
            },
            None,
        ),
        (
            "sheet_tabs",
            control! {
                make: |r, _| GlassSheetTabs::new(r, 10.0, 2.0, 3),
                check: |t, o| o.lens("active_lens", t.active_lens()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| t.select(2),
            },
            None,
        ),
        (
            "slider",
            control! {
                make: |r, _| GlassSlider::new(r, 0.5),
                check: |t, o| { o.val("value", &[t.value()]); o.lens("thumb_lens", t.thumb_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| number(t.on_pointer(e))),
                key: Some(|t, k| number(t.on_key(k))),
                other: |t| t.set_value(0.9),
            },
            None,
        ),
        (
            "split_pane",
            control! {
                make: |r, _| GlassSplitPane::new(r, 0.5),
                check: |t, o| {
                    o.val("ratio", &[t.ratio(), t.min_ratio(), t.max_ratio()]);
                    let (left, right) = t.panes();
                    o.rect("panes", left);
                    o.rect("panes", right);
                    o.lenses("handle_lens", t.handle_lens());
                },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| number(t.on_pointer(e))),
                key: Some(|t, k| number(t.on_key(k))),
                other: |_| {},
            },
            None,
        ),
        (
            "status_bar",
            control! {
                make: |r, _| {
                    let mut t = GlassStatusBar::new(r);
                    for slot in [StatusSlot::Left, StatusSlot::Center, StatusSlot::Right] {
                        t.push_pill(slot, 40.0);
                    }
                    t
                },
                check: |t, o| o.lenses("lenses", t.lenses()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.push_pill(StatusSlot::Right, 20.0); },
            },
            None,
        ),
        (
            "stepper",
            control! {
                make: |r, _| GlassStepper::new(r, 5, 0, 10, 1),
                check: |t, o| o.lenses("active_lens", t.active_lens()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |_| {},
            },
            None,
        ),
        (
            "switch",
            control! {
                make: |r, _| GlassSwitch::new(r, false),
                check: |t, o| check_switch(t, o),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.set_checked(true); t.on_scroll(-1.0); },
            },
            None,
        ),
        (
            "switch_multi",
            control! {
                make: |r, _| GlassSwitch::multi(r, 4, 1),
                check: |t, o| check_switch(t, o),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer_multi(e))),
                key: Some(|t, k| event(t.on_key_multi(k))),
                other: |t| { t.on_scroll(1.0); t.select(3); t.set_option_count(5); },
            },
            None,
        ),
        (
            "tab_strip",
            control! {
                make: |r, _| GlassTabStrip::new(r, 3, 80.0),
                check: |t, o| o.lens("active_lens", t.active_lens()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.add_tab(); t.close_tab(0); },
            },
            None,
        ),
        (
            "tabs",
            control! {
                make: |r, _| GlassSegmentedTabs::new(r, 3, 0),
                check: |t, o| o.lens("active_lens", t.active_lens()),
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.select(2); },
            },
            None,
        ),
        (
            "timeline",
            control! {
                make: |r, _| GlassTimeline::new(r, 0.5, vec![0.25, 0.75]),
                check: |t, o| { o.stored("progress", t.progress()); o.lens("playhead_lens", t.playhead_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| seek(t.on_pointer(e))),
                key: Some(|t, k| seek(t.on_key(k))),
                other: |_| {},
            },
            None,
        ),
        (
            "tree_row",
            control! {
                make: |r, _| GlassTreeRow::new(r, 2, false, true),
                check: |t, o| o.lens("lens_spec", t.lens_spec()),
                step: |t, dt| { t.step(dt); },
                pointer: None,
                key: Some(|t, k| event(t.on_key(k))),
                other: |t| { t.toggle_expanded(); t.set_selected(true); },
            },
            None,
        ),
        (
            "volume_hud",
            control! {
                make: |r, _| {
                    let mut t = GlassVolumeHud::new(r, 0.5);
                    t.set_level(0.5, 100.0);
                    t
                },
                check: |t, o| { o.val("level", &[t.level()]); o.lenses("pill_lens", t.pill_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| number(t.on_pointer(e))),
                key: Some(|t, k| number(t.on_key(k))),
                other: |t| t.set_level(0.8, 100.0),
            },
            None,
        ),
        (
            "window_chrome",
            control! {
                make: |r, _| GlassTitleBar::new(r, 34.0),
                check: |t, o| { o.rect("drag_region", t.drag_region()); o.lenses("hovered_lens", t.hovered_lens()); },
                step: |t, dt| { t.step(dt); },
                pointer: Some(|t, e| event(t.on_pointer(e))),
                key: None,
                other: |_| {},
            },
            None,
        ),
    ]
}

fn show_bar(t: &mut (GlassContextBar, UiRect, UiRect)) {
    t.0.show_above(t.1, 180.0, 36.0, t.2);
}

fn seek(answer: Option<TimelineEvent>) -> Answer {
    answer.map(|e| match e {
        TimelineEvent::Scrubbed(at) | TimelineEvent::MarkerSelected(_, at) => [at, 0.0],
    })
}

fn play(answer: Option<MediaEvent>) -> Answer {
    answer.map(|e| match e {
        MediaEvent::TogglePlay(_) => [0.0; 2],
        MediaEvent::Seek(at) => [at, 0.0],
    })
}

fn check_pagination(t: &GlassPagination, o: &mut Out) {
    o.val("progress", &[t.progress()]);
    o.val("position", &[t.position()]);
    o.val("stretch", &[t.stretch()]);
    o.lens("lens_spec", t.lens_spec());
}

fn scroll_pagination(t: &mut GlassPagination) {
    t.scroll_by(1.0);
    t.scroll_by(-2.0);
    t.set_progress(0.7);
    t.go_to(4);
    t.set_visible_span(2);
    t.set_pages(9);
}

fn check_switch(t: &GlassSwitch, o: &mut Out) {
    o.val("progress", &[t.progress()]);
    o.val("position", &[t.position()]);
    o.val("stretch", &[t.stretch()]);
    o.lens("thumb_lens", t.thumb_lens());
}

/// Every rectangle whose fields are each the good one or one of `bad`.
fn rects(good: UiRect, bad: &[f32]) -> Vec<UiRect> {
    let pick = |v: f32| std::iter::once(v).chain(bad.iter().copied());
    let mut all = Vec::new();
    for x in pick(good.x) {
        for y in pick(good.y) {
            for width in pick(good.width) {
                for height in pick(good.height) {
                    all.push(UiRect {
                        x,
                        y,
                        width,
                        height,
                    });
                }
            }
        }
    }
    all
}

/// Runs every control over every hostile rectangle and lists all faults at once.
fn assert_clean(bad: &[f32], judge: Judge) {
    // One thread per control: the sweep is slow in a debug build.
    let report = std::thread::scope(|scope| {
        let running: Vec<_> = controls()
            .into_iter()
            .map(|entry| scope.spawn(move || sweep(entry, bad, judge)))
            .collect();
        running
            .into_iter()
            .map(|one| one.join().expect("a sweep outside a control panicked"))
            .collect::<String>()
    });
    assert!(report.is_empty(), "\n{report}");
}

fn sweep((name, run, two): Entry, bad: &[f32], judge: Judge) -> String {
    let mut o = Out {
        judge,
        ..Out::default()
    };
    let (good_a, good_b) = two.unwrap_or((G, G));
    for r in rects(good_a, bad) {
        o.case = format!("{r:?}");
        run(&mut o, r, good_b);
    }
    if two.is_some() {
        for r in rects(good_b, bad) {
            o.case = format!("second {r:?}");
            run(&mut o, good_a, r);
        }
        for r in rects(good_a, bad) {
            o.case = format!("both {r:?}");
            run(&mut o, r, r);
        }
    }
    o.faults
        .iter()
        .map(|(what, case)| format!("{name}: {what} <- {case}\n"))
        .collect()
}

#[test]
fn non_finite_fields_panic_nowhere_and_the_bank_cleans_every_lens() {
    assert_clean(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY], Judge::Banked);
}

#[test]
fn huge_and_negative_fields_leave_every_control_finite() {
    assert_clean(&[1e9, -1e9, -5.0], Judge::All);
}

// Only panics are judged here: the bank can overflow at the ends of `f32`.
#[test]
fn extreme_fields_panic_nowhere() {
    assert_clean(&[f32::MAX, f32::MIN], Judge::Panics);
}

#[test]
fn good_rectangles_are_clean_and_every_control_answers() {
    for (name, run, two) in controls() {
        let mut o = Out::default();
        let (a, b) = two.unwrap_or((G, G));
        run(&mut o, a, b);
        assert!(o.faults.is_empty(), "{name}: {:?}", o.faults);
        let no_pointer = ["radio_group", "rating", "select", "tree_row"].contains(&name);
        let no_key = ["card", "pill_input", "window_chrome"].contains(&name);
        assert_eq!(o.pointer_heard, !no_pointer, "{name}: pointer");
        assert_eq!(o.key_heard, !no_key, "{name}: key");
    }
    // A sweep over nothing would pass: 31 controls, three of them twice.
    assert_eq!(controls().len(), 34);
    let swept = rects(G, &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
    assert_eq!(swept.len(), 4 * 4 * 4 * 4);
    let fields: [fn(&UiRect) -> f32; 4] = [|r| r.x, |r| r.y, |r| r.width, |r| r.height];
    for field in fields {
        assert_eq!(swept.iter().filter(|r| field(r).is_nan()).count(), 64);
    }
    // Only the rectangle is hostile: the pointer itself never is.
    for r in swept {
        let finite = |&(x, y): &(f32, f32)| x.is_finite() && y.is_finite();
        assert!(points(r, r).iter().all(finite), "{r:?}");
    }
}

/// A sweep that cannot fail proves nothing: each kind of fault must be reported.
#[test]
fn the_sweep_reports_each_kind_of_fault() {
    let broken: Run = control! {
        make: |r, _| r.x,
        check: |x, o| {
            o.val("x", &[*x]);
            o.lens("fake", LensSpec { x: *x, ..GlassButton::pill(G).lens_spec() });
        },
        step: |_, _| {},
        pointer: Some(|x, _| {
            assert!(x.is_finite(), "boom");
            yes(true)
        }),
        key: Some(|x, _| number(Some(*x))),
        other: |_| {},
    };
    let mut o = Out::default();
    broken(&mut o, UiRect { x: f32::NAN, ..G }, G);
    let kinds: Vec<&str> = o.faults.keys().map(String::as_str).collect();
    assert_eq!(kinds.len(), 4, "{kinds:?}");
    assert_eq!(kinds[0], "non-finite lens fake.x");
    assert_eq!(kinds[1], "non-finite value returned");
    assert_eq!(kinds[2], "non-finite value x");
    assert!(kinds[3].starts_with("panic at "), "{kinds:?}");
    assert!(kinds[3].ends_with("(boom)"), "{kinds:?}");
}

/// Behind the bank only what reaches the GPU, stored state and panics count.
#[test]
fn the_hostile_sweep_reports_what_the_bank_lets_through() {
    let lens = GlassButton::pill(G).lens_spec();
    let mut o = Out {
        judge: Judge::Banked,
        ..Out::default()
    };
    o.val("x", &[f32::NAN]);
    o.lens(
        "cleaned",
        LensSpec {
            x: f32::NAN,
            width: f32::INFINITY,
            tint_rgba: [f32::NAN; 4],
            ..lens
        },
    );
    assert!(o.faults.is_empty(), "{:?}", o.faults);
    o.packed(
        "leak",
        &GpuLens {
            tint: [f32::NAN; 4],
            ..GpuLens::default()
        },
    );
    o.stored("progress", f32::NAN);
    guarded(&mut o, |_| panic!("boom"));
    let kinds: Vec<&str> = o.faults.keys().map(String::as_str).collect();
    assert_eq!(kinds.len(), 3, "{kinds:?}");
    assert_eq!(kinds[0], "non-finite bank leak.tint");
    assert_eq!(kinds[1], "non-finite stored progress");
    assert!(kinds[2].ends_with("(boom)"), "{kinds:?}");

    let mut o = Out {
        judge: Judge::Panics,
        ..Out::default()
    };
    o.stored("progress", f32::NAN);
    o.lens(
        "leak",
        LensSpec {
            tint_rgba: [f32::NAN; 4],
            ..lens
        },
    );
    assert!(o.faults.is_empty(), "{:?}", o.faults);
    guarded(&mut o, |_| panic!("boom"));
    assert_eq!(o.faults.len(), 1, "{:?}", o.faults);
}
