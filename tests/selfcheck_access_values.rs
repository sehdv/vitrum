//! Nodes of the controls that hold a value, against the ARIA Authoring Practices.
//!
//! Sources of the roles: "Slider" (slider), "Slider (Multi-Thumb)" (range),
//! "Rating Slider" and "Media Seek Slider" (rating, timeline), "Spinbutton"
//! (stepper), "Window Splitter" (split pane) and "Meter" (gauge). Dial, volume,
//! compare and contrast take the nearest, "Slider". Progress has no pattern: it
//! is the ARIA `progressbar` role.

use accesskit_consumer::{NodeRef, Tree, TreeChangeHandler};
use vitrum::accesskit::{Action, Node, Orientation, Role};
use vitrum::components::compare_slider::GlassCompareSlider;
use vitrum::components::contrast_slider::GlassContrastSlider;
use vitrum::components::dial::GlassDial;
use vitrum::components::gauge::GlassGauge;
use vitrum::components::progress::{GlassProgress, ProgressMode};
use vitrum::components::range_slider::GlassRangeSlider;
use vitrum::components::rating::GlassRating;
use vitrum::components::slider::GlassSlider;
use vitrum::components::split_pane::GlassSplitPane;
use vitrum::components::stepper::GlassStepper;
use vitrum::components::timeline::GlassTimeline;
use vitrum::components::volume_hud::GlassVolumeHud;
use vitrum::components::{PointerEvent, UiRect};
use vitrum::{AccessTree, Accessible, KeyCode};

/// Value, minimum and maximum, as the control's own getters give them.
type Numbers = [Option<f64>; 3];

const KEYS: [KeyCode; 14] = [
    KeyCode::Right,
    KeyCode::Right,
    KeyCode::Up,
    KeyCode::Left,
    KeyCode::Down,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Home,
    KeyCode::Left,
    KeyCode::PageUp,
    KeyCode::End,
    KeyCode::Right,
    KeyCode::Enter,
    KeyCode::Down,
];

const SETTABLE: &[Action] = &[
    Action::Focus,
    Action::Increment,
    Action::Decrement,
    Action::SetValue,
];
const STEPPED: &[Action] = &[Action::Focus, Action::Increment, Action::Decrement];

trait Subject: Accessible {
    fn key(&mut self, key: KeyCode);
    fn numbers(&self) -> Numbers;
}

macro_rules! subject {
    ($control:ty, |$c:ident| $numbers:expr) => {
        impl Subject for $control {
            fn key(&mut self, key: KeyCode) {
                let _ = self.on_key(key);
            }

            fn numbers(&self) -> Numbers {
                let $c = self;
                $numbers
            }
        }
    };
}

fn unit(value: f32) -> Numbers {
    [Some(f64::from(value)), Some(0.0), Some(1.0)]
}

subject!(GlassSlider, |c| unit(c.value()));
subject!(GlassDial, |c| unit(c.value()));
subject!(GlassVolumeHud, |c| unit(c.level()));
subject!(GlassCompareSlider, |c| unit(c.split()));
subject!(GlassContrastSlider, |c| unit(c.value()));
subject!(GlassTimeline, |c| unit(c.progress()));
subject!(GlassRating, |c| [
    Some(c.rating() as f64),
    Some(0.0),
    Some(c.max_stars() as f64)
]);

subject!(GlassSplitPane, |c| [
    Some(f64::from(c.ratio())),
    Some(f64::from(c.min_ratio())),
    Some(f64::from(c.max_ratio()))
]);
subject!(GlassStepper, |c| [
    Some(f64::from(c.value())),
    Some(f64::from(c.min())),
    Some(f64::from(c.max()))
]);
subject!(GlassRangeSlider, |c| {
    let ((low, high), gap) = (c.range(), c.min_gap());
    let [value, min, max] = if c.active_thumb() == 0 {
        [low, 0.0, (high - gap).max(low)]
    } else {
        [high, (low + gap).min(high), 1.0]
    };
    [value, min, max].map(|n| Some(f64::from(n)))
});

impl Subject for GlassGauge {
    fn key(&mut self, _: KeyCode) {}

    fn numbers(&self) -> Numbers {
        [self.value(), self.min(), self.max()].map(|n| Some(f64::from(n)))
    }
}

impl Subject for GlassProgress {
    fn key(&mut self, _: KeyCode) {}

    fn numbers(&self) -> Numbers {
        match self.mode() {
            ProgressMode::Determinate(value) => unit(value),
            ProgressMode::Indeterminate => [None; 3],
        }
    }
}

struct Case {
    control: Box<dyn Subject>,
    role: Role,
    orientation: Option<Orientation>,
    /// Step and jump.
    steps: [Option<f64>; 2],
    actions: &'static [Action],
}

fn case(
    control: impl Subject + 'static,
    role: Role,
    steps: [Option<f64>; 2],
    actions: &'static [Action],
) -> Case {
    Case {
        control: Box::new(control),
        role,
        orientation: None,
        steps,
        actions,
    }
}

fn bounds(width: f32) -> UiRect {
    UiRect::new(10.0, 20.0, width, 40.0)
}

/// Every control, built from the same raw number, which may be anything.
fn cases(raw: f32, width: f32) -> Vec<Case> {
    let b = bounds(width);
    let fine = [Some(0.01), Some(0.1)];
    let mut volume = case(
        GlassVolumeHud::new(b, raw),
        Role::Slider,
        [Some(0.02), Some(0.1)],
        SETTABLE,
    );
    volume.orientation = Some(Orientation::Vertical);
    let stars = |max: usize| {
        case(
            GlassRating::new(b, max, 3),
            Role::Slider,
            [Some(1.0), None],
            SETTABLE,
        )
    };
    let mut split = case(
        GlassSplitPane::new(b, raw),
        Role::Splitter,
        fine,
        // A pane without width cannot be split.
        if b.width > 0.0 && width > 0.0 {
            STEPPED
        } else {
            &[Action::Focus]
        },
    );
    split.orientation = Some(Orientation::Vertical);
    let stepper = |initial: i32, min: i32, max: i32, by: i32| {
        let step = f64::from(by.max(1));
        case(
            GlassStepper::new(b, initial, min, max, by),
            Role::SpinButton,
            [Some(step), Some(10.0 * step)],
            STEPPED,
        )
    };
    let range = |low: f32, high: f32, gap: f32| {
        case(
            GlassRangeSlider::new(b, low, high, gap),
            Role::Slider,
            fine,
            STEPPED,
        )
    };
    let mut loading = GlassProgress::new(b, raw);
    loading.set_indeterminate();
    let gauge = |min: f32, max: f32| {
        case(
            GlassGauge::new(raw, raw, raw, min, max, raw),
            Role::Meter,
            [None; 2],
            &[],
        )
    };
    vec![
        split,
        stepper(3, -10, 10, 2),
        stepper(0, i32::MIN, i32::MAX, i32::MAX),
        stepper(7, 7, 7, 0),
        range(raw, 0.8, 0.1),
        range(0.7, 0.9, 0.3),
        range(raw, raw, raw),
        case(
            GlassProgress::new(b, raw),
            Role::ProgressIndicator,
            [None; 2],
            &[],
        ),
        case(loading, Role::ProgressIndicator, [None; 2], &[]),
        gauge(0.0, 100.0),
        gauge(raw, raw),
        gauge(-f32::MAX, f32::MAX),
        case(GlassSlider::new(b, raw), Role::Slider, fine, SETTABLE),
        case(
            GlassDial::new(raw, raw, raw, raw),
            Role::Slider,
            fine,
            SETTABLE,
        ),
        stars(5),
        stars(0),
        stars(usize::MAX),
        volume,
        case(
            GlassCompareSlider::new(b, raw),
            Role::Slider,
            fine,
            SETTABLE,
        ),
        case(
            GlassContrastSlider::new(b, raw, vec![raw]),
            Role::Slider,
            fine,
            SETTABLE,
        ),
        case(
            GlassTimeline::new(b, raw, vec![raw]),
            Role::Slider,
            fine,
            STEPPED,
        ),
    ]
}

fn close(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-6 && a.is_finite(),
        (a, b) => a == b,
    }
}

struct Quiet;

impl TreeChangeHandler for Quiet {
    fn node_added(&mut self, _: &NodeRef) {}
    fn node_updated(&mut self, _: &NodeRef, _: &NodeRef) {}
    fn focus_moved(&mut self, _: Option<&NodeRef>, _: Option<&NodeRef>) {}
    fn node_removed(&mut self, _: &NodeRef) {}
}

fn check(case: &Case, label: &str, node: &Node) {
    let role = case.role;
    assert_eq!(node.role(), role);
    assert_eq!(node.label(), Some(label), "{role:?}");
    assert_eq!(node.orientation(), case.orientation, "{role:?}");
    assert!(!node.is_hidden() && !node.is_disabled(), "{role:?}");
    let got = [
        node.numeric_value(),
        node.min_numeric_value(),
        node.max_numeric_value(),
    ];
    let want = case.control.numbers();
    assert!(
        got.iter().zip(want).all(|(&a, b)| close(a, b)),
        "{role:?} {label}: node {got:?}, control {want:?}"
    );
    let steps = [node.numeric_value_step(), node.numeric_value_jump()];
    assert!(
        steps.iter().zip(case.steps).all(|(&a, b)| close(a, b)),
        "{role:?} {label}: steps {steps:?}"
    );
    for action in [
        Action::Click,
        Action::Focus,
        Action::Increment,
        Action::Decrement,
        Action::SetValue,
    ] {
        assert_eq!(
            node.supports_action(action),
            case.actions.contains(&action),
            "{role:?} {label} {action:?}"
        );
    }
}

/// The node follows the control through every key and stays valid in a tree.
fn drive(mut case: Case) {
    let mut tree = AccessTree::new("values");
    let area = bounds(100.0);
    let node = case.control.access_node("before");
    check(&case, "before", &node);
    tree.set(1, area, node);
    let mut consumer = Tree::new(tree.update(Some(1)), false);
    for key in KEYS {
        case.control.key(key);
        let node = case.control.access_node("after");
        check(&case, "after", &node);
        tree.set(1, area, node);
        consumer.update_and_process_changes(tree.update(Some(1)), &mut Quiet);
    }
}

#[test]
fn every_control_describes_itself_and_follows_its_keys() {
    cases(0.4, 200.0).into_iter().for_each(drive);
}

#[test]
fn any_state_gives_finite_numbers_and_a_valid_tree() {
    for raw in [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -f32::MAX,
        f32::MAX,
        0.0,
        1.0,
    ] {
        for width in [0.0, 200.0, f32::NAN] {
            cases(raw, width).into_iter().for_each(drive);
        }
    }
}

#[test]
fn a_step_in_the_node_is_what_one_key_moves() {
    for mut case in cases(0.4, 200.0) {
        for (key, step) in [KeyCode::Right, KeyCode::PageUp]
            .into_iter()
            .zip(case.steps)
        {
            let Some(step) = step else { continue };
            let before = case.control.numbers();
            if before[0] >= before[2] {
                continue;
            }
            case.control.key(key);
            let moved = case.control.numbers()[0].zip(before[0]).map(|(a, b)| a - b);
            let room = before[2].zip(before[0]).map(|(max, at)| max - at);
            assert!(
                close(moved, room.map(|room| room.min(step))),
                "{:?} {key:?}: moved {moved:?}",
                case.role
            );
        }
    }
}

#[test]
fn the_limits_in_the_node_are_where_home_and_end_go() {
    for mut case in cases(0.4, 200.0) {
        if case.actions.is_empty() {
            continue;
        }
        for _ in 0..2 {
            for (key, limit) in [(KeyCode::Home, 1), (KeyCode::End, 2)] {
                case.control.key(key);
                let numbers = case.control.numbers();
                assert!(close(numbers[0], numbers[limit]), "{:?} {key:?}", case.role);
            }
            // The other handle of a range slider.
            case.control.key(KeyCode::Enter);
        }
    }
}

#[test]
fn gauge_and_progress_follow_what_the_app_sets() {
    let area = bounds(200.0);
    let mut gauge = GlassGauge::new(0.0, 0.0, 40.0, -50.0, 50.0, 0.0);
    let mut progress = GlassProgress::new(area, 0.0);
    for value in [25.0, -1000.0, 1000.0, f32::NAN, 0.5] {
        gauge.set_value(value);
        progress.set_progress(value);
        for control in [&gauge as &dyn Subject, &progress] {
            let node = control.access_node("set");
            assert!(close(node.numeric_value(), control.numbers()[0]), "{value}");
        }
    }
    progress.set_indeterminate();
    assert_eq!(progress.access_node("busy").numeric_value(), None);
    progress.set_progress(0.25);
    assert_eq!(progress.access_node("back").numeric_value(), Some(0.25));
}

/// A track with a NaN edge lets the pointer put a NaN into a handle or the playhead.
#[test]
fn a_nan_left_in_a_control_never_reaches_its_node() {
    for (x, width) in [
        (f32::NAN, 200.0),
        (f32::INFINITY, f32::INFINITY),
        (0.0, f32::NAN),
    ] {
        let area = UiRect {
            x,
            y: 0.0,
            width,
            height: 40.0,
        };
        let mut range = GlassRangeSlider::new(area, 0.2, 0.8, 0.1);
        let mut timeline = GlassTimeline::new(area, 0.4, Vec::new());
        for at in [0.0, 50.0, 190.0] {
            let down = PointerEvent::Down { x: at, y: 0.0 };
            for _ in 0..2 {
                let _ = range.on_pointer(down);
                let _ = timeline.on_pointer(down);
                for control in [&range as &dyn Subject, &timeline] {
                    let node = control.access_node("broken");
                    let numbers = [
                        node.numeric_value(),
                        node.min_numeric_value(),
                        node.max_numeric_value(),
                    ];
                    assert!(
                        numbers.iter().all(|n| n.is_some_and(f64::is_finite)),
                        "{x} {width} {at}: {numbers:?}"
                    );
                }
                let _ = range.on_key(KeyCode::Enter);
            }
        }
    }
}

/// Every input a control takes, so that random ones can be thrown at it.
trait Poke: Subject {
    fn poke(&mut self, event: PointerEvent, number: f32);
}

macro_rules! poke {
    ($control:ty, |$c:ident, $event:ident, $number:ident| $body:block) => {
        impl Poke for $control {
            fn poke(&mut self, $event: PointerEvent, $number: f32) {
                let $c = self;
                $body
            }
        }
    };
}

poke!(GlassSlider, |c, event, number| {
    let _ = c.on_pointer(event);
    c.set_value(number);
});
poke!(GlassDial, |c, event, number| {
    let _ = c.on_pointer(event);
    c.nudge(number);
    let _ = c.on_scroll(number);
});
poke!(GlassRating, |c, _event, number| {
    c.set_rating(number as usize)
});
poke!(GlassVolumeHud, |c, event, number| {
    let _ = c.on_pointer(event);
    c.set_level(number, number);
    c.step(number);
});
poke!(GlassCompareSlider, |c, event, number| {
    let _ = c.on_pointer(event);
    c.set_split(number);
});
poke!(GlassContrastSlider, |c, event, number| {
    let _ = c.on_pointer(event);
    c.set_value(number);
    let _ = c.on_scroll(number);
});
poke!(GlassTimeline, |c, event, _number| {
    let _ = c.on_pointer(event);
});
poke!(GlassRangeSlider, |c, event, _number| {
    let _ = c.on_pointer(event);
});
poke!(GlassSplitPane, |c, event, _number| {
    let _ = c.on_pointer(event);
});
poke!(GlassStepper, |c, event, number| {
    let _ = c.on_pointer(event);
    c.step(number);
});
poke!(GlassGauge, |c, _event, number| { c.set_value(number) });
poke!(GlassProgress, |c, _event, number| {
    if number > 100.0 {
        c.set_indeterminate();
    } else {
        c.set_progress(number);
    }
});

const NUMBERS: [f32; 14] = [
    f32::NAN,
    f32::INFINITY,
    f32::NEG_INFINITY,
    -f32::MAX,
    f32::MAX,
    -1.0,
    0.0,
    1e-7,
    0.3,
    0.999_95,
    1.0,
    50.0,
    199.0,
    1e9,
];

fn everything(area: UiRect, a: f32, b: f32, c: f32) -> Vec<Box<dyn Poke>> {
    vec![
        Box::new(GlassSlider::new(area, a)),
        Box::new(GlassDial::new(a, b, c, a)),
        Box::new(GlassRating::new(area, a as usize, b as usize)),
        Box::new(GlassVolumeHud::new(area, a)),
        Box::new(GlassCompareSlider::new(area, a)),
        Box::new(GlassContrastSlider::new(area, a, vec![b, c])),
        Box::new(GlassTimeline::new(area, a, vec![b, c])),
        Box::new(GlassRangeSlider::new(area, a, b, c)),
        Box::new(GlassSplitPane::new(area, a)),
        Box::new(GlassStepper::new(
            area, a as i32, b as i32, c as i32, a as i32,
        )),
        Box::new(GlassGauge::new(a, b, c, a, b, c)),
        Box::new(GlassProgress::new(area, a)),
    ]
}

/// Long random runs; the rules hold after every single input.
#[test]
fn random_inputs_never_break_a_node() {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut pick = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut checked = 0;
    for round in 0..300 {
        let sound = round % 2 == 0;
        let area = if sound {
            UiRect::new(0.0, 0.0, [0.0, 1.0, 200.0, 1e9][pick(4)], 40.0)
        } else {
            UiRect {
                x: NUMBERS[pick(14)],
                y: NUMBERS[pick(14)],
                width: NUMBERS[pick(14)],
                height: NUMBERS[pick(14)],
            }
        };
        let (a, b, c) = (NUMBERS[pick(14)], NUMBERS[pick(14)], NUMBERS[pick(14)]);
        for mut control in everything(area, a, b, c) {
            let label = ["", "Volume", "\u{97f3}\u{91cf} \u{1f50a}\r\n"][pick(3)];
            let mut tree = AccessTree::new("random");
            tree.set(1, area, control.access_node(label));
            let mut consumer = Tree::new(tree.update(Some(1)), false);
            for _ in 0..40 {
                let at = [NUMBERS[pick(14)], 100.0, 5.0][pick(3)];
                let (x, y) = (at, [0.0, 20.0, f32::NAN][pick(3)]);
                let event = match pick(4) {
                    0 => PointerEvent::Down { x, y },
                    1 => PointerEvent::Move { x, y },
                    2 => PointerEvent::Up { x, y },
                    _ => PointerEvent::Leave,
                };
                match pick(3) {
                    0 => control.key(KEYS[pick(KEYS.len())]),
                    1 => control.key(KeyCode::Char(['0', '1', '4', '9', 'x'][pick(5)])),
                    _ => control.poke(event, NUMBERS[pick(14)]),
                }
                let node = control.access_node(label);
                let role = node.role();
                let numbers = [
                    node.numeric_value(),
                    node.min_numeric_value(),
                    node.max_numeric_value(),
                ];
                let context = format!("{role:?} {area:?} {a} {b} {c}: {numbers:?}");
                assert_eq!(node.label(), Some(label), "{context}");
                assert!(numbers.iter().flatten().all(|n| n.is_finite()), "{context}");
                if let [Some(value), Some(min), Some(max)] = numbers {
                    assert!(min - 1e-6 <= value && value <= max + 1e-6, "{context}");
                }
                if sound {
                    let want = control.numbers();
                    assert!(
                        numbers.iter().zip(want).all(|(&n, w)| close(n, w)),
                        "{context}, control {want:?}"
                    );
                }
                tree.set(1, area, node);
                consumer.update_and_process_changes(tree.update(Some(1)), &mut Quiet);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 300 * 12 * 40);
}
