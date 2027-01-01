#![allow(warnings, clippy::all)]
//! The new components across their units: scrolling before the next frame, lines of different
//! heights, repeated pointer moves, odd bounds, and the text fields side by side.

use std::panic::{AssertUnwindSafe, catch_unwind};
use vitrum::components::{
    GlassCodeInput, GlassCombobox, GlassMenu, GlassMenuBar, GlassPillInput, GlassScrollArea,
    GlassSpinner, GlassTable, GlassTextArea, GlassToggleGroup, MenuItem, PointerEvent, TextLayout,
    UiRect,
};
use vitrum::{KeyCode, LensSpec, Modifiers, TextEdit};

const VIEW: f32 = 200.0;
const CONTENT: f32 = 1000.0;
const MAX: f32 = CONTENT - VIEW;

fn mods(ctrl: bool, shift: bool) -> Modifiers {
    Modifiers {
        ctrl,
        shift,
        ..Modifiers::NONE
    }
}

// ---- Scrolling: input that arrives before the next frame ----

/// Lines of 20 px, one char each, so only the height matters.
struct Tall;
impl TextLayout for Tall {
    fn caret(&self, _: usize) -> UiRect {
        UiRect::new(0.0, 0.0, 1.0, 20.0)
    }
    fn offset_at(&self, _: [f32; 2]) -> usize {
        0
    }
    fn height(&self) -> f32 {
        CONTENT
    }
}

/// Everything public that takes a wheel: a 200 px view of 1000 px.
#[derive(Clone)]
enum Wheeled {
    Area(GlassScrollArea, usize),
    Table(GlassTable),
    Text(GlassTextArea),
}

impl Wheeled {
    fn all() -> Vec<(&'static str, Self)> {
        let square = UiRect::new(0.0, 0.0, VIEW, VIEW);
        let area = GlassScrollArea::new(square, [CONTENT; 2]);
        let mut text = GlassTextArea::new(square, 100);
        text.set_focused(true);
        text.edit_mut().set_text("some text");
        text.text_changed(&Tall);
        let table = GlassTable::new(
            UiRect::new(0.0, 0.0, VIEW, VIEW + 20.0),
            vec![100.0],
            50,
            20.0,
            20.0,
        );
        vec![
            ("area, across", Self::Area(area.clone(), 0)),
            ("area, down", Self::Area(area, 1)),
            ("table", Self::Table(table)),
            ("text area", Self::Text(text)),
        ]
    }

    fn wheel(&mut self, d: f32) -> bool {
        match self {
            Self::Area(a, 0) => a.on_wheel([d, 0.0]),
            Self::Area(a, _) => a.on_wheel([0.0, d]),
            Self::Table(t) => t.on_wheel([0.0, d]),
            Self::Text(t) => t.on_wheel([0.0, d]),
        }
    }

    fn offset(&self) -> f32 {
        match self {
            Self::Area(a, axis) => a.offset()[*axis],
            Self::Table(t) => 20.0 - t.row_bounds(0).y,
            Self::Text(t) => t.offset(),
        }
    }

    fn settle(&mut self) {
        for _ in 0..400 {
            match self {
                Self::Area(a, _) => a.step(0.02),
                Self::Table(t) => t.step(0.02),
                Self::Text(t) => t.step(0.02),
            };
        }
    }
}

#[test]
fn home_right_after_end_goes_home() {
    let mut area = GlassScrollArea::new(UiRect::new(0.0, 0.0, VIEW, VIEW), [VIEW, CONTENT]);
    assert!(area.on_key(KeyCode::End));
    assert!(area.on_key(KeyCode::Home), "Home was refused");
    for _ in 0..400 {
        area.step(0.02);
    }
    assert_eq!(area.offset(), [0.0, 0.0]);
}

#[test]
fn wheel_steps_between_two_frames_add_up_in_both_directions() {
    let deltas = [-2000.0, -130.0, -40.0, 40.0, 130.0, 2000.0];
    let (mut ran, mut wrong) = (0, Vec::new());
    for (name, fresh) in Wheeled::all() {
        for start in [0.0, 300.0, MAX] {
            let mut from = fresh.clone();
            if start > 0.0 {
                assert!(from.wheel(start), "{name}: cannot reach {start}");
                from.settle();
            }
            assert!((from.offset() - start).abs() < 0.1, "{name} at {start}");
            for a in deltas {
                for b in deltas {
                    for c in deltas {
                        let mut s = from.clone();
                        let mut want = start;
                        for d in [a, b, c] {
                            s.wheel(d);
                            want = (want + d).clamp(0.0, MAX);
                        }
                        s.settle();
                        ran += 1;
                        if (s.offset() - want).abs() > 0.1 {
                            wrong.push((name, start, [a, b, c], s.offset(), want));
                        }
                    }
                }
            }
            // At rest: refused only when there is no room that way.
            for d in deltas {
                let room = if d > 0.0 { start < MAX } else { start > 0.0 };
                assert_eq!(from.clone().wheel(d), room, "{name} at {start}, {d}");
            }
            assert!(!from.clone().wheel(0.0) && !from.clone().wheel(f32::NAN));
        }
    }
    assert_eq!(ran, 4 * 3 * 216);
    assert!(
        wrong.is_empty(),
        "{} of {ran} end in the wrong place, such as (name, start, steps, got, want) {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

// ---- Text area: lines of different heights ----

/// Lines of ten characters and a line break each, every line with its own height.
struct Lines(Vec<f32>);

impl Lines {
    fn text(&self) -> String {
        vec!["abcdefghij"; self.0.len()].join("\n")
    }
    fn top(&self, line: usize) -> f32 {
        self.0[..line].iter().sum()
    }
}

impl TextLayout for Lines {
    fn caret(&self, offset: usize) -> UiRect {
        let line = offset / 11;
        UiRect::new(
            (offset % 11) as f32 * 10.0,
            self.top(line),
            1.0,
            self.0[line],
        )
    }
    fn offset_at(&self, [x, y]: [f32; 2]) -> usize {
        let last = self.0.len() - 1;
        let line = (0..last).find(|&l| y < self.top(l + 1)).unwrap_or(last);
        line * 11 + ((x / 10.0).round().max(0.0) as usize).min(10)
    }
    fn height(&self) -> f32 {
        self.0.iter().sum()
    }
}

/// The caret after `key` from line `line`, column 4.
fn arrow(lines: &Lines, line: usize, key: KeyCode, shift: bool) -> usize {
    let mut a = GlassTextArea::new(UiRect::new(0.0, 0.0, 300.0, 400.0), 1000);
    a.set_focused(true);
    a.edit_mut().set_text(&lines.text());
    a.edit_mut().set_caret(line * 11 + 4, false);
    a.text_changed(lines);
    a.on_key(mods(false, shift), key, lines);
    a.edit().caret()
}

#[test]
fn down_from_a_tall_line_goes_to_the_next_line() {
    let lines = Lines(vec![40.0, 20.0, 20.0]);
    assert_eq!(arrow(&lines, 0, KeyCode::Down, false), 11 + 4);
}

#[test]
fn up_and_down_visit_every_line_whatever_the_heights() {
    let heights = [10.0, 16.0, 20.0, 40.0, 90.0];
    let (mut ran, mut wrong) = (0, Vec::new());
    for i in 0..heights.len().pow(4) {
        let n = heights.len();
        let lines = Lines(
            [i, i / n, i / n / n, i / n / n / n]
                .map(|k| heights[k % n])
                .to_vec(),
        );
        for line in 0..4_usize {
            for shift in [false, true] {
                // On the first and last line the keys go to the start and the end.
                let up = line.checked_sub(1).map_or(0, |l| l * 11 + 4);
                let down = if line == 3 { 43 } else { (line + 1) * 11 + 4 };
                for (key, want) in [(KeyCode::Up, up), (KeyCode::Down, down)] {
                    ran += 1;
                    let got = arrow(&lines, line, key, shift);
                    if got != want {
                        wrong.push((lines.0.clone(), line, key, got, want));
                    }
                }
            }
        }
    }
    assert_eq!(ran, 625 * 4 * 2 * 2);
    assert!(
        wrong.is_empty(),
        "{} of {ran} miss the line, such as (heights, line, key, got, want) {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

// ---- Combobox: a move to where the pointer already is ----

fn combobox(count: usize, max_rows: usize) -> GlassCombobox {
    let options = (0..count).map(|i| format!("option {i}")).collect();
    let mut c = GlassCombobox::new(UiRect::new(0.0, 0.0, 200.0, 30.0), options, 20.0, max_rows);
    c.on_pointer(PointerEvent::Down { x: 100.0, y: 15.0 });
    assert!(c.is_open());
    c
}

#[test]
fn a_repeated_move_does_not_undo_the_keys_in_the_combobox() {
    let mut c = combobox(5, 5);
    let r = c.row_bounds(0);
    let rest = PointerEvent::Move {
        x: r.x + 50.0,
        y: r.y + 10.0,
    };
    c.on_pointer(rest);
    assert_eq!(c.highlighted(), Some(0));
    c.on_key(Modifiers::NONE, KeyCode::Down);
    c.on_pointer(rest);
    assert_eq!(c.on_key(Modifiers::NONE, KeyCode::Enter), Some(1));
}

#[test]
fn only_a_real_move_takes_the_highlight_from_the_keys() {
    let keys = [
        KeyCode::Down,
        KeyCode::Up,
        KeyCode::PageDown,
        KeyCode::PageUp,
    ];
    let (mut ran, mut wrong) = (0, Vec::new());
    for (count, max_rows) in [(2, 5), (5, 5), (30, 4), (30, 1)] {
        for shown in 0..max_rows.min(count) {
            for a in keys {
                for b in keys {
                    let mut c = combobox(count, max_rows);
                    let r = c.row_bounds(shown);
                    let (x, y) = (r.x + 50.0, r.y + 10.0);
                    // The first move always counts.
                    c.on_pointer(PointerEvent::Move { x, y });
                    assert_eq!(c.highlighted(), Some(shown));
                    c.on_key(Modifiers::NONE, a);
                    c.on_key(Modifiers::NONE, b);
                    let by_keys = c.highlighted();
                    c.on_pointer(PointerEvent::Move { x, y });
                    ran += 1;
                    if c.highlighted() != by_keys {
                        wrong.push((count, max_rows, shown, a, b, c.highlighted(), by_keys));
                    }
                    // One pixel further is a move again: the row now under the pointer.
                    c.on_pointer(PointerEvent::Move { x: x + 1.0, y });
                    assert_eq!(c.highlighted(), Some(c.visible_rows().start + shown));
                }
            }
        }
    }
    assert_eq!(ran, (2 + 5 + 4 + 1) * 16);
    assert!(
        wrong.is_empty(),
        "{} of {ran} lost the keys' highlight, such as (options, rows, row, keys, got, want) {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}

// ---- Odd bounds ----

fn valid(l: &LensSpec) -> bool {
    let numbers = [
        l.x,
        l.y,
        l.width,
        l.height,
        l.corner_radius,
        l.opacity,
        l.refraction_boost,
        l.rim_boost,
    ];
    numbers.iter().all(|v| v.is_finite())
        && l.width >= 0.0
        && l.height >= 0.0
        && l.corner_radius >= 0.0
}

fn items() -> Vec<MenuItem> {
    let action = |id| MenuItem::Action {
        id,
        label: "a".into(),
        enabled: true,
    };
    vec![
        MenuItem::Submenu {
            label: "s".into(),
            items: vec![action(1)],
            enabled: true,
        },
        MenuItem::Separator,
        action(2),
    ]
}

const PRESS: PointerEvent = PointerEvent::Down { x: 5.0, y: 5.0 };

fn text_area_at(b: UiRect) -> Vec<LensSpec> {
    let mut text = GlassTextArea::new(b, 100);
    let mut lenses = text.lenses();
    text.set_focused(true);
    text.edit_mut().insert("text");
    text.text_changed(&Tall);
    text.on_key(Modifiers::NONE, KeyCode::PageDown, &Tall);
    text.on_pointer(PRESS, false, &Tall);
    text.step(0.02);
    lenses.extend(text.lenses());
    lenses
}

fn scroll_area_at(b: UiRect) -> Vec<LensSpec> {
    let mut area = GlassScrollArea::new(b, [500.0, 500.0]);
    area.on_wheel([10.0, 10.0]);
    area.step(0.02);
    area.on_pointer(PRESS);
    area.lenses()
}

fn moved_scroll_area_at(b: UiRect) -> Vec<LensSpec> {
    let mut area = GlassScrollArea::new(UiRect::new(0.0, 0.0, 100.0, 100.0), [500.0, 500.0]);
    area.on_wheel([10.0, 10.0]);
    area.step(0.02);
    area.set_bounds(b);
    area.step(0.02);
    area.on_pointer(PRESS);
    area.lenses()
}

fn table_at(b: UiRect) -> Vec<LensSpec> {
    let mut table = GlassTable::new(b, vec![50.0, 500.0], 100, 20.0, 20.0);
    table.on_key(Modifiers::NONE, KeyCode::End);
    table.step(0.02);
    table.on_pointer(Modifiers::NONE, PRESS);
    table.lenses()
}

fn combobox_at(b: UiRect) -> Vec<LensSpec> {
    let mut combobox = GlassCombobox::new(b, vec!["a".into(), "b".into()], 20.0, 5);
    combobox.on_pointer(PRESS);
    combobox.on_key(Modifiers::NONE, KeyCode::Down);
    combobox.on_key(Modifiers::NONE, KeyCode::Down);
    combobox.step(0.02);
    combobox.lenses()
}

fn menu_at(b: UiRect) -> Vec<LensSpec> {
    let mut menu = GlassMenu::new(items(), 20.0, 100.0);
    menu.open_at([5.0, 5.0], b);
    menu.on_key(KeyCode::Down);
    menu.on_key(KeyCode::Right);
    menu.step(0.02);
    assert_eq!(menu.panels().len(), 2);
    menu.lenses()
}

fn menu_bar_at(b: UiRect) -> Vec<LensSpec> {
    let mut bar = GlassMenuBar::new(b, vec![("t".into(), 40.0, items())], 20.0, 100.0);
    bar.on_pointer(PRESS, b);
    bar.on_key(KeyCode::Down, b);
    bar.on_key(KeyCode::Right, b);
    bar.step(0.02);
    bar.lenses()
}

fn toggle_group_at(b: UiRect) -> Vec<LensSpec> {
    let mut group = GlassToggleGroup::new(b, 3);
    group.on_key(KeyCode::Space);
    group.step(0.02);
    group.on_pointer(PRESS);
    group.on_pointer(PointerEvent::Up { x: 5.0, y: 5.0 });
    group.set_on(1, true);
    group.step(0.02);
    group.lenses()
}

fn code_input_at(b: UiRect) -> Vec<LensSpec> {
    let mut code = GlassCodeInput::new(b, 6, false);
    code.on_pointer(PRESS);
    code.reject();
    code.step(0.02);
    code.lenses()
}

fn spinner_at(b: UiRect) -> Vec<LensSpec> {
    let mut spinner = GlassSpinner::new(b);
    spinner.set_active(true);
    spinner.step(0.02);
    spinner.lenses().to_vec()
}

/// Each new component with its lenses at some bounds, after input and a frame.
const COMPONENTS: [(&str, fn(UiRect) -> Vec<LensSpec>); 10] = [
    ("text area", text_area_at),
    ("scroll area", scroll_area_at),
    ("moved scroll area", moved_scroll_area_at),
    ("table", table_at),
    ("combobox", combobox_at),
    ("menu", menu_at),
    ("menu bar", menu_bar_at),
    ("toggle group", toggle_group_at),
    ("code input", code_input_at),
    ("spinner", spinner_at),
];

#[test]
fn a_text_area_with_a_position_that_is_no_number_has_a_valid_lens() {
    // The fields are public, so a literal goes around the checks of `UiRect::new`.
    let area = GlassTextArea::new(
        UiRect {
            x: f32::NAN,
            y: 10.0,
            width: 100.0,
            height: 50.0,
        },
        100,
    );
    let lens = area.lenses()[0];
    assert!(valid(&lens), "{lens:?}");
    assert_eq!((lens.y, lens.width, lens.height), (10.0, 100.0, 50.0));
}

#[test]
fn a_press_on_a_text_area_without_a_real_size_does_not_panic() {
    let b = UiRect {
        x: 0.0,
        y: 0.0,
        width: f32::NAN,
        height: f32::NAN,
    };
    let mut area = GlassTextArea::new(b, 100);
    area.set_focused(true);
    area.on_pointer(PRESS, false, &Tall);
    // No point is inside it, so this press is outside.
    area.step(0.01);
    assert!(!area.caret_visible());
}

#[test]
fn a_click_on_a_toggle_group_without_a_real_size_does_not_panic() {
    let b = UiRect {
        x: 0.0,
        y: 0.0,
        width: f32::NAN,
        height: f32::NAN,
    };
    let mut group = GlassToggleGroup::new(b, 3);
    group.on_pointer(PRESS);
    assert_eq!(group.on_pointer(PointerEvent::Up { x: 5.0, y: 5.0 }), None);
    assert!((0..3).all(|i| !group.is_on(i)));
}

#[test]
fn keeps_presses_on_good_bounds_working() {
    for (x, y) in [(0.0, 0.0), (-50.0, 20.0), (300.0, -7.5)] {
        let b = UiRect::new(x, y, 300.0, 40.0);
        let at = |px: f32| PointerEvent::Down {
            x: x + px,
            y: y + 20.0,
        };
        let mut area = GlassTextArea::new(b, 100);
        area.on_pointer(at(150.0), false, &Tall);
        assert!(area.caret_visible(), "{b:?}");
        area.on_pointer(at(-50.0), false, &Tall);
        assert!(!area.caret_visible(), "{b:?}");
        let mut group = GlassToggleGroup::new(b, 3);
        for i in 0..3 {
            let px = 50.0 + 100.0 * i as f32;
            group.on_pointer(at(px));
            let up = PointerEvent::Up {
                x: x + px,
                y: y + 20.0,
            };
            assert_eq!(group.on_pointer(up), Some(i), "{b:?}");
            assert!(group.is_on(i));
        }
    }
}

#[test]
fn odd_bounds_never_give_an_invalid_lens() {
    let odd = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        -50.0,
        0.0,
        0.5,
        300.0,
    ];
    let (mut ran, mut wrong, mut panics) = (0, Vec::new(), Vec::new());
    for x in odd {
        for y in odd {
            for width in odd {
                for height in odd {
                    let b = UiRect {
                        x,
                        y,
                        width,
                        height,
                    };
                    ran += 1;
                    for (name, lenses_at) in COMPONENTS {
                        let Ok(lenses) = catch_unwind(AssertUnwindSafe(|| lenses_at(b))) else {
                            panics.push((name, format!("{b:?}")));
                            continue;
                        };
                        assert!(lenses.len() <= 16);
                        if let Some(l) = lenses.iter().find(|l| !valid(l)) {
                            wrong.push((name, format!("{b:?} {l:?}")));
                        }
                        // Good sizes come through as they are.
                        if name == "text area" && width == 300.0 && height == 300.0 {
                            let l = lenses[0];
                            assert_eq!((l.width, l.height), (300.0, 300.0), "{b:?}");
                            if x.is_finite() && y.is_finite() {
                                assert_eq!((l.x, l.y, l.corner_radius), (x, y, 12.0));
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(ran, 7 * 7 * 7 * 7);
    let names = |found: &[(&'static str, String)]| {
        let mut names: Vec<_> = found.iter().map(|w| w.0).collect();
        names.dedup();
        names.sort();
        names.dedup();
        names
    };
    assert!(
        wrong.is_empty() && panics.is_empty(),
        "invalid lenses in {:?}, panics in {:?}, such as {:?} and {:?}",
        names(&wrong),
        names(&panics),
        wrong.first(),
        panics.first()
    );
}

// ---- The text fields side by side ----

#[test]
fn keeps_every_text_field_equal_to_a_plain_text_edit_and_undo_exact() {
    let inserts = [
        "a",
        "e\u{301}",
        "\u{301}",
        "👩\u{200D}👦",
        "\u{200D}",
        "x\r\ny",
        "two words",
        "👍\u{1F3FD}!",
        "\n",
    ];
    let keys = [
        KeyCode::Left,
        KeyCode::Right,
        KeyCode::Home,
        KeyCode::End,
        KeyCode::Backspace,
        KeyCode::Delete,
    ];
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) as usize % n
    };
    let mut edits = 0;
    for run in 0..300 {
        let mut line = TextEdit::new("", 12, false);
        let mut open = TextEdit::new("", usize::MAX, false);
        let mut block = TextEdit::new("", 12, true);
        let mut pill = GlassPillInput::new(UiRect::new(0.0, 0.0, 100.0, 30.0), 12);
        pill.set_focused(true);
        let mut combo = combobox(3, 3);
        let mut area = GlassTextArea::new(UiRect::new(0.0, 0.0, 100.0, 100.0), 12);
        area.set_focused(true);
        // Texts before each undo step, by pasting and deleting only.
        let mut before = Vec::new();
        for _ in 0..40 {
            let old = line.text().to_owned();
            match pick(4) {
                0 | 1 => {
                    let s = inserts[pick(inserts.len())];
                    let did = line.insert(s);
                    assert_eq!(pill.insert(s), did);
                    assert_eq!(combo.insert(s), open.insert(s));
                    assert_eq!(area.edit_mut().insert(s), block.insert(s));
                    if did {
                        before.push(old);
                    }
                }
                2 => {
                    let m = mods(pick(3) == 0, pick(2) == 0);
                    let k = keys[pick(keys.len())];
                    let did = line.on_key(m, k);
                    assert_eq!(pill.on_key(m, k), did);
                    open.on_key(m, k);
                    combo.on_key(m, k);
                    if !matches!(k, KeyCode::Home | KeyCode::End) {
                        block.on_key(m, k);
                        area.on_key(m, k, &Tall);
                    }
                    if did == vitrum::TextEvent::Edited {
                        before.push(old);
                    }
                }
                _ => {
                    let did = line.cut();
                    assert_eq!(pill.cut(), did);
                    assert_eq!(combo.cut(), open.cut());
                    assert_eq!(area.edit_mut().cut(), block.cut());
                    if did.is_some() {
                        before.push(old);
                    }
                }
            }
            for (name, got, want) in [
                ("pill", pill.edit(), &line),
                ("combobox", combo.edit(), &open),
                ("area", area.edit(), &block),
            ] {
                assert_eq!(got.text(), want.text(), "{name}, run {run}");
                assert_eq!(got.caret(), want.caret(), "{name}, run {run}");
                assert_eq!(got.selection(), want.selection(), "{name}, run {run}");
            }
            assert!(line.text().chars().count() <= 12);
        }
        edits += before.len();
        for want in before.iter().rev() {
            pill.on_key(mods(true, false), KeyCode::Char('z'));
            assert_eq!(pill.text(), want, "run {run}");
        }
        assert!(!line.text().contains('\n'));
    }
    assert!(edits > 3000, "only {edits} edits");
}
