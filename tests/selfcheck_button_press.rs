//! A pressed button leans towards the touched point.

use vitrum::Spring1D;
use vitrum::components::{GlassButton, GlassMediaCard, InteractionState, PointerEvent, UiRect};
use vitrum::{LensSpec, PressDeform};

const DT: f32 = 1.0 / 60.0;

/// `(x, y, width, height, radius)`: pill, square, large and offset.
const SHAPES: [(f32, f32, f32, f32, f32); 4] = [
    (0.0, 0.0, 120.0, 40.0, 20.0),
    (10.0, 20.0, 48.0, 48.0, 8.0),
    (100.0, 100.0, 400.0, 300.0, 24.0),
    (-75.0, -30.0, 60.0, 200.0, 0.0),
];

fn button(s: (f32, f32, f32, f32, f32)) -> GlassButton {
    GlassButton::new(UiRect::new(s.0, s.1, s.2, s.3), s.4)
}

fn down(x: f32, y: f32) -> PointerEvent {
    PointerEvent::Down { x, y }
}

fn moved(x: f32, y: f32) -> PointerEvent {
    PointerEvent::Move { x, y }
}

fn up(x: f32, y: f32) -> PointerEvent {
    PointerEvent::Up { x, y }
}

/// The touch point as `PressDeform::press` takes it.
fn at(s: (f32, f32, f32, f32, f32), x: f32, y: f32) -> [f32; 2] {
    [
        (x - (s.0 + 0.5 * s.2)) / (0.5 * s.2),
        (y - (s.1 + 0.5 * s.3)) / (0.5 * s.3),
    ]
}

fn centre(s: (f32, f32, f32, f32, f32)) -> (f32, f32) {
    (s.0 + 0.5 * s.2, s.1 + 0.5 * s.3)
}

fn assert_finite(lens: LensSpec, what: &str) {
    for v in [
        lens.x,
        lens.y,
        lens.width,
        lens.height,
        lens.corner_radius,
        lens.opacity,
        lens.refraction_boost,
        lens.rim_boost,
    ] {
        assert!(v.is_finite(), "{what}: {lens:?}");
    }
    assert!(lens.width >= 0.0 && lens.height >= 0.0, "{what}: {lens:?}");
}

/// A pressed button, a twin held at the centre and the lean expected between them.
struct Rig {
    shape: (f32, f32, f32, f32, f32),
    real: GlassButton,
    twin: GlassButton,
    shadow: PressDeform,
}

impl Rig {
    fn new(shape: (f32, f32, f32, f32, f32)) -> Self {
        Self {
            shape,
            real: button(shape),
            twin: button(shape),
            shadow: PressDeform::new(),
        }
    }

    fn down(&mut self, x: f32, y: f32) {
        let (cx, cy) = centre(self.shape);
        self.real.on_pointer(down(x, y));
        self.twin.on_pointer(down(cx, cy));
        self.shadow.press(at(self.shape, x, y));
    }

    fn drag(&mut self, x: f32, y: f32) {
        let (cx, cy) = centre(self.shape);
        self.real.on_pointer(moved(x, y));
        self.twin.on_pointer(moved(cx, cy));
        self.shadow.press(at(self.shape, x, y));
    }

    fn release(&mut self, event: PointerEvent) {
        self.real.on_pointer(event);
        self.twin.on_pointer(match event {
            PointerEvent::Up { x, y } => up(x, y),
            other => other,
        });
        self.shadow.release();
    }

    fn run(&mut self, frames: usize, what: &str) {
        for frame in 0..frames {
            self.real.step(DT);
            self.twin.step(DT);
            self.shadow.step(DT);
            let got = self.real.lens_spec();
            assert_finite(got, what);
            assert_eq!(
                got,
                self.shadow.apply(self.twin.lens_spec()),
                "{what} frame {frame}"
            );
        }
    }
}

/// Points inside each shape, as fractions of its half size.
const INSIDE: [[f32; 2]; 8] = [
    [0.9, 0.0],
    [-0.9, 0.0],
    [0.0, 0.9],
    [0.0, -0.9],
    [0.6, 0.6],
    [-0.6, -0.6],
    [0.3, -0.2],
    [0.0, 0.0],
];

fn point(s: (f32, f32, f32, f32, f32), f: [f32; 2]) -> (f32, f32) {
    let (cx, cy) = centre(s);
    (cx + f[0] * 0.5 * s.2, cy + f[1] * 0.5 * s.3)
}

#[test]
fn down_inside_leans_towards_the_touch() {
    for shape in SHAPES {
        for f in INSIDE {
            let (x, y) = point(shape, f);
            let mut rig = Rig::new(shape);
            rig.down(x, y);
            assert_eq!(rig.real.state(), InteractionState::Pressed);
            rig.run(120, &format!("{shape:?} {f:?}"));
        }
    }
}

#[test]
fn a_move_while_pressed_follows_the_finger_also_outside() {
    let targets = [
        (-1e9, 0.0),
        (1e9, 1e9),
        (0.0, -5000.0),
        (130.0, 45.0),
        (f32::NAN, 10.0),
        (10.0, f32::NAN),
        (f32::INFINITY, f32::NEG_INFINITY),
        (f32::MAX, -f32::MAX),
    ];
    for shape in SHAPES {
        let (cx, cy) = centre(shape);
        let mut rig = Rig::new(shape);
        rig.down(cx, cy);
        for (x, y) in targets {
            rig.drag(x, y);
            assert_eq!(rig.real.state(), InteractionState::Pressed);
            rig.run(5, &format!("{shape:?} drag ({x}, {y})"));
        }
    }
}

#[test]
fn up_and_leave_release_back_to_the_unleaned_lens() {
    for shape in SHAPES {
        let (x, y) = point(shape, [0.8, 0.3]);
        for release in [up(x, y), up(1e6, 1e6), PointerEvent::Leave] {
            // Released at rest and mid-flight, then pressed again before settling.
            for held in [1, 4, 120] {
                let what = format!("{shape:?} {release:?} after {held}");
                let mut rig = Rig::new(shape);
                rig.down(x, y);
                rig.run(held, &what);
                rig.release(release);
                rig.run(3, &what);
                let (x2, y2) = point(shape, [-0.5, -0.5]);
                rig.down(x2, y2);
                rig.run(10, &what);
                rig.release(release);
                rig.run(400, &what);
                assert!(!rig.real.step(DT), "{what} still moving");
                assert_eq!(rig.real.lens_spec(), rig.twin.lens_spec(), "{what}");
            }
        }
    }
}

#[test]
fn a_press_near_the_right_edge_moves_the_lens_right_and_keeps_stepping() {
    let shape = SHAPES[0];
    let mut btn = button(shape);
    btn.on_pointer(down(60.0, 20.0));
    for _ in 0..400 {
        btn.step(DT);
    }
    assert!(!btn.step(DT));
    let before = btn.lens_spec();

    // Scale and rim are settled: only the lean moves now.
    btn.on_pointer(moved(115.0, 20.0));
    assert!(btn.step(DT));
    for _ in 0..400 {
        btn.step(DT);
    }
    assert!(!btn.step(DT));
    let after = btn.lens_spec();
    let shift = (after.x + 0.5 * after.width) - (before.x + 0.5 * before.width);
    assert!((2.0..=6.0).contains(&shift), "shift {shift}");
    assert_eq!(after.y, before.y);
}

#[test]
fn idle_hovered_and_centre_pressed_lenses_are_unchanged() {
    for shape in SHAPES {
        let (cx, cy) = centre(shape);
        let cases = [
            (vec![], 1.0, 1.15, 1.0),
            (vec![moved(cx + 0.3 * shape.2, cy)], 1.04, 1.35, 1.45),
            (vec![down(cx, cy)], 0.95, 1.50, 1.75),
        ];
        for (events, scale, refraction, rim) in cases {
            let mut btn = button(shape);
            for e in events {
                btn.on_pointer(e);
            }
            for _ in 0..400 {
                btn.step(DT);
            }
            let got = btn.lens_spec();
            let want = [
                cx - 0.5 * shape.2 * scale,
                cy - 0.5 * shape.3 * scale,
                shape.2 * scale,
                shape.3 * scale,
                (shape.4 * scale).min(0.5 * scale * shape.2.min(shape.3)),
                1.0,
                refraction,
                rim,
            ];
            let have = [
                got.x,
                got.y,
                got.width,
                got.height,
                got.corner_radius,
                got.opacity,
                got.refraction_boost,
                got.rim_boost,
            ];
            for (w, h) in want.iter().zip(have) {
                assert!((w - h).abs() < 0.01, "{shape:?} {want:?} {have:?}");
            }
        }
    }
}

#[test]
fn no_lean_without_a_press_inside() {
    for shape in SHAPES {
        let (x, y) = point(shape, [0.8, 0.3]);
        let corner = (shape.0 + 0.05, shape.1 + 0.05);
        let cases: [Vec<PointerEvent>; 5] = [
            vec![down(shape.0 - 5.0, y)],
            // Outside the rounded corner, inside the box.
            if shape.4 > 0.0 {
                vec![down(corner.0, corner.1)]
            } else {
                vec![down(f32::NAN, y)]
            },
            vec![moved(x, y)],
            vec![moved(x, y), moved(-1e6, y), moved(x, y)],
            vec![down(-1e6, y), moved(x, y), up(x, y), moved(x, y)],
        ];
        for events in cases {
            let what = format!("{shape:?} {events:?}");
            let mut btn = button(shape);
            for e in events {
                btn.on_pointer(e);
                for _ in 0..3 {
                    btn.step(DT);
                    let lens = btn.lens_spec();
                    // A scaled but unleaned lens stays centred.
                    assert!(
                        (lens.x + 0.5 * lens.width - centre(shape).0).abs() < 1e-3,
                        "{what}"
                    );
                    assert!(
                        (lens.y + 0.5 * lens.height - centre(shape).1).abs() < 1e-3,
                        "{what}"
                    );
                }
            }
        }
        // Move after Leave must not press again.
        let mut rig = Rig::new(shape);
        rig.down(x, y);
        rig.run(10, "leave");
        rig.release(PointerEvent::Leave);
        rig.real.on_pointer(moved(x, y));
        rig.twin.on_pointer(moved(x, y));
        rig.run(200, "move after leave");
        assert_eq!(rig.real.lens_spec(), rig.twin.lens_spec());
    }
}

#[test]
fn a_button_of_no_size_cannot_be_pressed() {
    for (w, h) in [(0.0, 0.0), (0.0, 40.0), (40.0, 0.0), (f32::NAN, 40.0)] {
        let mut btn = GlassButton::new(UiRect::new(5.0, 5.0, w, h), 4.0);
        btn.on_pointer(down(5.0, 5.0));
        btn.on_pointer(moved(50.0, 50.0));
        assert!(!btn.on_pointer(up(5.0, 5.0)));
        assert_eq!(btn.state(), InteractionState::Idle);
        btn.step(DT);
        assert_finite(btn.lens_spec(), "empty");
    }
}

#[test]
fn clicks_and_states_follow_the_old_rules() {
    let shape = SHAPES[0];
    let bounds = UiRect::new(shape.0, shape.1, shape.2, shape.3);
    let points = [(60.0, 20.0), (1.0, 1.0), (115.0, 20.0), (500.0, 20.0)];
    let mut seed = 7u32;
    let mut btn = button(shape);
    let mut state = InteractionState::Idle;
    for i in 0..4000 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let (x, y) = points[(seed >> 8) as usize % points.len()];
        let inside = bounds.hit_test(x, y, shape.4);
        let rest = if inside {
            InteractionState::Hovered
        } else {
            InteractionState::Idle
        };
        let pressed = state == InteractionState::Pressed;
        let (event, next, click) = match (seed >> 24) % 4 {
            0 => (moved(x, y), if pressed { state } else { rest }, false),
            1 => (
                down(x, y),
                if inside {
                    InteractionState::Pressed
                } else {
                    state
                },
                false,
            ),
            2 => (up(x, y), rest, pressed && inside),
            _ => (PointerEvent::Leave, InteractionState::Idle, false),
        };
        assert_eq!(btn.on_pointer(event), click, "{i} {event:?}");
        assert_eq!(btn.state(), next, "{i} {event:?}");
        state = next;
        btn.step(DT);
        assert_finite(btn.lens_spec(), "random");
    }
}

/// The button before it could lean, restated: state machine, two springs and lens.
struct Old {
    bounds: UiRect,
    radius: f32,
    state: InteractionState,
    scale: Spring1D,
    rim: Spring1D,
}

impl Old {
    fn pointer(&mut self, event: PointerEvent) -> bool {
        use InteractionState::{Hovered, Idle, Pressed};
        let (bounds, radius) = (self.bounds, self.radius);
        let inside = |x, y| bounds.hit_test(x, y, radius);
        let mut click = false;
        match event {
            PointerEvent::Move { x, y } => {
                if self.state != Pressed {
                    self.state = if inside(x, y) { Hovered } else { Idle };
                }
            }
            PointerEvent::Down { x, y } => {
                if inside(x, y) {
                    self.state = Pressed;
                }
            }
            PointerEvent::Up { x, y } => {
                click = self.state == Pressed && inside(x, y);
                self.state = if inside(x, y) { Hovered } else { Idle };
            }
            PointerEvent::Leave => self.state = Idle,
        }
        let (scale, rim) = match self.state {
            Idle => (1.0, 1.0),
            Hovered => (1.04, 1.45),
            Pressed => (0.95, 1.75),
        };
        self.scale.set_target(scale);
        self.rim.set_target(rim);
        click
    }

    fn lens(&self) -> LensSpec {
        let r = self.bounds.scaled_centered(self.scale.value);
        LensSpec {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
            corner_radius: (self.radius * self.scale.value).min(0.5 * r.width.min(r.height)),
            opacity: 1.0,
            refraction_boost: match self.state {
                InteractionState::Idle => 1.15,
                InteractionState::Hovered => 1.35,
                InteractionState::Pressed => 1.50,
            },
            rim_boost: self.rim.value,
            tint_rgba: [0.0; 4],
        }
    }
}

#[test]
fn random_sequences_match_the_old_button_plus_a_lean() {
    let mut shapes = SHAPES.to_vec();
    shapes.extend([
        (0.0, 0.0, 1.0, 1.0, 0.0),
        (0.0, 0.0, f32::from_bits(1), 40.0, 0.0),
        (0.0, 0.0, 1e-20, 1e-20, 0.0),
        (-1e7, 1e7, 1e7, 1e7, 1e6),
        (0.0, 0.0, f32::MAX, f32::MAX, f32::MAX),
        (f32::MAX, f32::MAX, 100.0, 40.0, 20.0),
        (3.0, 4.0, 0.0, 0.0, 9.0),
    ]);
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        -f32::MAX,
        -0.0,
    ];
    let steps = [DT, DT, DT, 1.0 / 240.0, 0.2, 10.0, 0.0, -1.0, f32::NAN];
    let mut seed = 1u32;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 12) as usize % n
    };
    let (mut cases, mut leaned) = (0, 0);
    for shape in shapes {
        let bounds = UiRect::new(shape.0, shape.1, shape.2, shape.3);
        let [cx, cy] = bounds.center();
        let mut real = button(shape);
        let mut old = Old {
            bounds,
            radius: shape.4,
            state: InteractionState::Idle,
            scale: Spring1D::new(1.0, 28.0),
            rim: Spring1D::new(1.0, 24.0),
        };
        let mut shadow = PressDeform::new();
        for i in 0..3000 {
            let mut coord = |centre: f32, size: f32| match next(8) {
                0 => odd[next(odd.len())],
                // Just past either edge, where only a leaned lens would reach.
                1 => centre + 0.52 * size,
                2 => centre - 0.52 * size,
                _ => centre + (next(21) as f32 - 10.0) / 22.0 * size,
            };
            let (x, y) = (coord(cx, bounds.width), coord(cy, bounds.height));
            let event = match next(8) {
                0..=2 => moved(x, y),
                3..=4 => down(x, y),
                5..=6 => up(x, y),
                _ => PointerEvent::Leave,
            };
            let what = format!("{shape:?} step {i} {event:?}");
            assert_eq!(real.on_pointer(event), old.pointer(event), "{what}");
            assert_eq!(real.state(), old.state, "{what}");
            let pressing = match event {
                PointerEvent::Move { .. } => old.state == InteractionState::Pressed,
                PointerEvent::Down { x, y } => bounds.hit_test(x, y, shape.4),
                _ => false,
            };
            if pressing {
                shadow.press(at(
                    (bounds.x, bounds.y, bounds.width, bounds.height, 0.0),
                    x,
                    y,
                ));
            } else if matches!(event, PointerEvent::Up { .. } | PointerEvent::Leave) {
                shadow.release();
            }
            for _ in 0..next(4) {
                let dt = steps[next(steps.len())];
                let moving = old.scale.step(dt) | old.rim.step(dt) | shadow.step(dt);
                assert_eq!(real.step(dt), moving, "{what} dt {dt}");
            }
            let want = shadow.apply(old.lens());
            assert_eq!(
                format!("{:?}", real.lens_spec()),
                format!("{want:?}"),
                "{what}"
            );
            cases += 1;
            leaned += usize::from(want != old.lens());
        }
    }
    assert_eq!(cases, 11 * 3000);
    assert!(leaned > 3000, "only {leaned} leaned cases");
}

#[test]
fn the_media_card_play_button_leans_and_returns() {
    // The play button covers (16..56, 64..104).
    let mut card = GlassMediaCard::new(UiRect::new(0.0, 0.0, 320.0, 120.0));
    let centre_x = |c: &GlassMediaCard| c.lenses()[0].x + 0.5 * c.lenses()[0].width;
    card.on_pointer(down(52.0, 84.0));
    for _ in 0..400 {
        card.step(DT);
    }
    assert!(centre_x(&card) > 38.0);
    assert!(card.on_pointer(up(52.0, 84.0)).is_some());
    for _ in 0..400 {
        card.step(DT);
    }
    assert!(!card.step(DT));
    assert!((centre_x(&card) - 36.0).abs() < 0.01);
}
