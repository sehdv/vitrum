//! Self-check of `GlassTextArea` against a fixed-width layout that wraps.

use vitrum::components::{GlassTextArea, PointerEvent, TextLayout, UiRect};
use vitrum::{KeyCode, Modifiers, TextEdit, TextEvent};

/// Where the caret starts, and where each key takes it.
type Walk<'a> = (f32, usize, &'a [(KeyCode, usize)]);

const COLS: usize = 10;
/// Wrapped rows: 0..10, 10..=20, "xy", an empty line, "uvwxyz" (25..=31).
const PARA: &str = "abcdefghijKLMNOpqrst\nxy\n\nuvwxyz";
const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: true,
    meta: false,
};
const ALT: Modifiers = Modifiers {
    ctrl: false,
    alt: true,
    shift: false,
    meta: false,
};

/// 10 px per char, 20 px per line. Each row lists the caret offsets drawn on it.
struct Grid(Vec<Vec<usize>>);

impl Grid {
    fn new(text: &str) -> Self {
        let (mut rows, mut row) = (Vec::new(), Vec::new());
        for (i, c) in text.char_indices() {
            if c == '\n' {
                row.push(i);
                rows.push(std::mem::take(&mut row));
                continue;
            }
            if row.len() == COLS {
                rows.push(std::mem::take(&mut row));
            }
            row.push(i);
        }
        row.push(text.len());
        rows.push(row);
        Self(rows)
    }
}

impl TextLayout for Grid {
    fn caret(&self, offset: usize) -> UiRect {
        for (r, row) in self.0.iter().enumerate() {
            if let Some(c) = row.iter().position(|&o| o == offset) {
                return UiRect::new(c as f32 * 10.0, r as f32 * 20.0, 1.0, 20.0);
            }
        }
        panic!("no caret at offset {offset}");
    }

    fn offset_at(&self, [x, y]: [f32; 2]) -> usize {
        let row = &self.0[((y / 20.0).floor().max(0.0) as usize).min(self.0.len() - 1)];
        row[((x / 10.0).round().max(0.0) as usize).min(row.len() - 1)]
    }

    fn height(&self) -> f32 {
        self.0.len() as f32 * 20.0
    }
}

/// A focused area at (100, 50), 200 px wide and `height` high, holding `text`.
fn area(text: &str, height: f32) -> (GlassTextArea, Grid) {
    let mut a = GlassTextArea::new(UiRect::new(100.0, 50.0, 200.0, height), 1000);
    a.set_focused(true);
    a.edit_mut().set_text(text);
    let grid = Grid::new(text);
    a.text_changed(&grid);
    (a, grid)
}

fn settle(a: &mut GlassTextArea) {
    for _ in 0..200 {
        a.step(0.02);
    }
}

fn put(a: &mut GlassTextArea, grid: &Grid, offset: usize) {
    a.edit_mut().set_caret(offset, false);
    a.text_changed(grid);
    settle(a);
}

fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.5, "{a} != {b}");
}

/// The pointer position of column `col`, row `row`, as scrolled now.
fn at(a: &GlassTextArea, col: f32, row: f32) -> (f32, f32) {
    (100.0 + col * 10.0, 50.0 + row * 20.0 + 5.0 - a.offset())
}

fn down(a: &mut GlassTextArea, grid: &Grid, (x, y): (f32, f32), extend: bool) -> TextEvent {
    a.on_pointer(PointerEvent::Down { x, y }, extend, grid)
}

fn drag(a: &mut GlassTextArea, grid: &Grid, (x, y): (f32, f32)) -> TextEvent {
    a.on_pointer(PointerEvent::Move { x, y }, false, grid)
}

fn up(a: &mut GlassTextArea, grid: &Grid, (x, y): (f32, f32)) {
    a.on_pointer(PointerEvent::Up { x, y }, false, grid);
}

fn click(a: &mut GlassTextArea, grid: &Grid, p: (f32, f32)) {
    down(a, grid, p, false);
    up(a, grid, p);
}

#[test]
fn vertical_keys_keep_the_first_x_and_stop_at_the_ends() {
    use KeyCode::{Down, PageDown, PageUp, Up};
    let cases: &[Walk] = &[
        (
            40.0,
            7,
            &[
                (Down, 17),
                (Down, 23),
                (Down, 24),
                (Down, 31),
                (Down, 31),
                (Up, 24),
                (Up, 23),
                (Up, 17),
                (Up, 7),
                (Up, 0),
                (Up, 0),
                (Down, 17),
            ],
        ),
        (40.0, 28, &[(Down, 31), (Up, 24)]),
        (40.0, 3, &[(Up, 0)]),
        (
            40.0,
            7,
            &[
                (PageDown, 23),
                (PageDown, 31),
                (PageDown, 31),
                (PageUp, 23),
                (PageUp, 7),
                (PageUp, 0),
            ],
        ),
        (60.0, 7, &[(PageDown, 24), (PageUp, 7)]),
        (20.0, 7, &[(PageDown, 17), (PageUp, 7)]),
        (0.0, 7, &[(PageDown, 17), (PageUp, 7)]),
    ];
    for &(height, start, keys) in cases {
        for mods in [Modifiers::NONE, SHIFT] {
            let (mut a, grid) = area(PARA, height);
            put(&mut a, &grid, start);
            for &(key, want) in keys {
                let before = a.edit().caret();
                let event = a.on_key(mods, key, &grid);
                assert_eq!(a.edit().caret(), want, "{height} {start} {key:?}");
                let anchor = if mods.shift { start } else { want };
                assert_eq!(a.edit().selection(), anchor.min(want)..anchor.max(want));
                if before != want {
                    assert_eq!(event, TextEvent::Moved);
                }
            }
        }
    }
}

#[test]
fn another_key_press_or_edit_drops_the_kept_x() {
    let breaks: [fn(&mut GlassTextArea, &Grid); 3] = [
        |a, g| {
            a.on_key(Modifiers::NONE, KeyCode::Left, g);
        },
        |a, g| {
            let p = at(a, 1.0, 2.0);
            click(a, g, p);
        },
        |a, g| {
            a.edit_mut().set_caret(22, false);
            a.text_changed(g);
        },
    ];
    for interrupt in breaks {
        let (mut a, grid) = area(PARA, 200.0);
        put(&mut a, &grid, 7);
        a.on_key(Modifiers::NONE, KeyCode::Down, &grid);
        a.on_key(Modifiers::NONE, KeyCode::Down, &grid);
        interrupt(&mut a, &grid);
        assert_eq!(a.edit().caret(), 22);
        a.on_key(Modifiers::NONE, KeyCode::Up, &grid);
        assert_eq!(a.edit().caret(), 11);
    }
}

#[test]
fn home_and_end_go_to_the_ends_of_the_visible_line() {
    for (start, home, end) in [
        (0, 0, 9),
        (5, 0, 9),
        (10, 10, 20),
        (15, 10, 20),
        (22, 21, 23),
        (24, 24, 24),
        (31, 25, 31),
    ] {
        for (key, want) in [(KeyCode::Home, home), (KeyCode::End, end)] {
            for mods in [Modifiers::NONE, SHIFT] {
                let (mut a, grid) = area(PARA, 40.0);
                put(&mut a, &grid, start);
                a.on_key(mods, key, &grid);
                a.on_key(mods, key, &grid);
                assert_eq!(a.edit().caret(), want, "{start} {key:?}");
                let anchor = if mods.shift { start } else { want };
                assert_eq!(a.edit().selection(), anchor.min(want)..anchor.max(want));
            }
        }
    }
}

#[test]
fn other_keys_act_as_on_a_plain_text_edit() {
    use KeyCode::{
        Backspace, Char, Delete, Down, End, Enter, Escape, Home, Left, Right, Space, Tab, Up,
    };
    let keys = [
        (Modifiers::CTRL, Home),
        (Modifiers::NONE, Right),
        (Modifiers::CTRL, Right),
        (Modifiers::CTRL_SHIFT, End),
        (Modifiers::NONE, Left),
        (Modifiers::NONE, Delete),
        (Modifiers::NONE, Enter),
        (Modifiers::NONE, Backspace),
        (Modifiers::CTRL, Char('z')),
        (Modifiers::CTRL, Char('y')),
        (Modifiers::CTRL, Char('a')),
        (Modifiers::NONE, Char('q')),
        (Modifiers::NONE, Space),
        (Modifiers::NONE, Tab),
        (Modifiers::NONE, Escape),
        (ALT, Home),
        (ALT, Up),
        (ALT, Down),
    ];
    let (mut a, mut grid) = area(PARA, 40.0);
    let mut plain = TextEdit::new(PARA, 1000, true);
    for (mods, key) in keys {
        let got = a.on_key(mods, key, &grid);
        assert_eq!(got, plain.on_key(mods, key), "{key:?}");
        assert_eq!(
            (a.edit().text(), a.edit().caret(), a.edit().selection()),
            (plain.text(), plain.caret(), plain.selection())
        );
        grid = Grid::new(plain.text());
        a.text_changed(&grid);
    }
    for key in [
        KeyCode::Up,
        KeyCode::Down,
        KeyCode::PageUp,
        KeyCode::PageDown,
    ] {
        assert_eq!(a.on_key(Modifiers::CTRL, key, &grid), TextEvent::Unchanged);
    }
    a.set_focused(false);
    for key in [
        KeyCode::Up,
        KeyCode::Home,
        KeyCode::Backspace,
        KeyCode::Enter,
    ] {
        assert_eq!(a.on_key(Modifiers::NONE, key, &grid), TextEvent::Unchanged);
    }
}

#[test]
fn press_sets_the_caret_and_moving_selects() {
    let (mut a, grid) = area(PARA, 100.0);
    a.set_focused(false);
    let from = at(&a, 3.0, 0.0);
    assert_eq!(down(&mut a, &grid, from, false), TextEvent::Moved);
    assert!(a.caret_visible());
    assert_eq!(a.edit().selection(), 3..3);
    let to = at(&a, 5.0, 1.0);
    assert_eq!(drag(&mut a, &grid, to), TextEvent::Moved);
    assert_eq!(a.edit().selection(), 3..15);
    up(&mut a, &grid, to);
    let p = at(&a, 1.0, 2.0);
    assert_eq!(drag(&mut a, &grid, p), TextEvent::Unchanged);
    assert_eq!(a.edit().selection(), 3..15);
    a.step(1.0);
    down(&mut a, &grid, p, true);
    assert_eq!(a.edit().selection(), 3..22);

    for outside in [(50.0, 60.0), (150.0, 500.0), (f32::NAN, 60.0)] {
        a.set_focused(true);
        assert_eq!(down(&mut a, &grid, outside, false), TextEvent::Unchanged);
        assert!(!a.caret_visible());
        assert_eq!(a.edit().selection(), 3..22);
    }
    // A press outside also ends the drag the last press began.
    a.set_focused(true);
    let start = at(&a, 0.0, 1.0);
    assert_eq!(drag(&mut a, &grid, start), TextEvent::Unchanged);
    a.on_pointer(PointerEvent::Leave, false, &grid);
    assert_eq!(a.edit().selection(), 3..22);
}

#[test]
fn quick_presses_select_the_word_then_the_line() {
    let (mut a, grid) = area("ab cd\nefg hi", 100.0);
    let p = at(&a, 3.0, 0.0);
    for (wait, shift, want) in [
        (0.0, 0.0, 3..3),
        (0.2, 3.0, 3..5),
        (0.4, 0.0, 0..5),
        (0.1, 0.0, 3..3),
        (0.6, 0.0, 3..3),
        (0.1, 20.0, 5..5),
    ] {
        a.step(wait);
        let p = (p.0 + shift, p.1);
        down(&mut a, &grid, p, false);
        // A shaking hand does not undo a word or line.
        drag(&mut a, &grid, (p.0 + 1.0, p.1));
        up(&mut a, &grid, p);
        assert_eq!(a.edit().selection(), want, "{wait} {shift}");
    }
    let p = at(&a, 1.0, 1.0);
    click(&mut a, &grid, p);
    click(&mut a, &grid, (10.0, 10.0));
    click(&mut a, &grid, p);
    assert_eq!(a.edit().selection(), 7..7);
}

#[test]
fn the_caret_line_is_scrolled_into_view_as_little_as_possible() {
    let text = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
    let (mut a, grid) = area(text, 40.0);
    settle(&mut a);
    near(a.offset(), 160.0);
    use KeyCode::{Down, End, Home, Up};
    for (mods, key, want) in [
        (Modifiers::CTRL, Home, 0.0),
        (Modifiers::NONE, Down, 0.0),
        (Modifiers::NONE, Down, 20.0),
        (Modifiers::NONE, Up, 20.0),
        (Modifiers::NONE, Up, 0.0),
        (Modifiers::CTRL, End, 160.0),
    ] {
        a.on_key(mods, key, &grid);
        settle(&mut a);
        near(a.offset(), want);
    }
    put(&mut a, &grid, 0);
    near(a.offset(), 0.0);

    // An edit waits for text_changed: the layout is of the old text until then.
    put(&mut a, &grid, text.len());
    assert_eq!(
        a.on_key(Modifiers::NONE, KeyCode::Enter, &Broken::nan()),
        TextEvent::Edited
    );
    settle(&mut a);
    near(a.offset(), 160.0);
    let grid = Grid::new(a.edit().text());
    a.text_changed(&grid);
    settle(&mut a);
    near(a.offset(), 180.0);

    a.edit_mut().set_text("a");
    a.text_changed(&Grid::new("a"));
    settle(&mut a);
    near(a.offset(), 0.0);
}

#[test]
fn the_wheel_and_the_bar_scroll_without_touching_the_text() {
    let long = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9";
    let (mut a, grid) = area(long, 40.0);
    put(&mut a, &grid, 0);
    assert!(!a.on_wheel([0.0, -40.0]));
    assert!(a.on_wheel([0.0, 40.0]));
    a.step(0.02);
    assert_eq!(a.lenses().len(), 2);
    settle(&mut a);
    near(a.offset(), 40.0);
    assert_eq!(a.edit().caret(), 0);

    // The right edge is the bar: a press low on the track pages down.
    put(&mut a, &grid, 0);
    let low = (295.0, 86.0);
    // Faded out, the bar leaves the press to the text.
    assert_eq!(down(&mut a, &grid, (295.0, 75.0), false), TextEvent::Moved);
    up(&mut a, &grid, (295.0, 75.0));
    put(&mut a, &grid, 0);
    // The pointer over the strip brings it back.
    drag(&mut a, &grid, low);
    assert_eq!(a.lenses().len(), 2);
    assert_eq!(down(&mut a, &grid, low, false), TextEvent::Unchanged);
    up(&mut a, &grid, low);
    settle(&mut a);
    assert!(a.offset() > 0.0);
    assert_eq!(a.edit().selection(), 0..0);

    // Dragging the thumb scrolls and selects nothing.
    put(&mut a, &grid, 0);
    drag(&mut a, &grid, (295.0, 55.0));
    assert_eq!(
        down(&mut a, &grid, (295.0, 55.0), false),
        TextEvent::Unchanged
    );
    assert_eq!(drag(&mut a, &grid, (150.0, 75.0)), TextEvent::Unchanged);
    up(&mut a, &grid, (150.0, 75.0));
    settle(&mut a);
    assert!(a.offset() > 0.0);
    assert_eq!(a.edit().selection(), 0..0);

    // A drag that began in the text selects, also over the bar, and scrolls along.
    put(&mut a, &grid, 0);
    let from = at(&a, 0.3, 0.0); // inside the rounded corner
    down(&mut a, &grid, from, false);
    assert_eq!(drag(&mut a, &grid, (295.0, 100.0)), TextEvent::Moved);
    up(&mut a, &grid, (295.0, 100.0));
    settle(&mut a);
    assert_eq!(a.edit().selection(), 0..5);
    near(a.offset(), 20.0);

    // Without a bar the right edge is text.
    let (mut a, grid) = area("abc", 40.0);
    put(&mut a, &grid, 0);
    assert!(!a.on_wheel([0.0, 40.0]));
    assert_eq!(a.lenses().len(), 1);
    assert_eq!(down(&mut a, &grid, (295.0, 55.0), false), TextEvent::Moved);
    assert_eq!(a.edit().caret(), 3);
}

/// A layout that answers the same nonsense to everything.
struct Broken {
    offset: usize,
    value: f32,
}

impl Broken {
    fn nan() -> Self {
        Self {
            offset: 0,
            value: f32::NAN,
        }
    }
}

impl TextLayout for Broken {
    fn caret(&self, _: usize) -> UiRect {
        let v = self.value;
        UiRect {
            x: v,
            y: v,
            width: v,
            height: v,
        }
    }
    fn offset_at(&self, _: [f32; 2]) -> usize {
        self.offset
    }
    fn height(&self) -> f32 {
        self.value
    }
}

#[test]
fn a_nonsense_layout_never_panics_or_splits_a_character() {
    use KeyCode::{Down, End, Home, PageDown, PageUp, Up};
    let text = "a\u{301}\u{1F469}\u{200D}\u{1F4BB}\n\u{e9}x";
    let plain = TextEdit::new(text, 100, true);
    let border = |i: usize| {
        let mut e = plain.clone();
        e.set_caret(i, false);
        e.caret() == i
    };
    for offset in (0..=text.len() + 1).chain([usize::MAX]) {
        for value in [f32::NAN, f32::INFINITY, -f32::INFINITY, f32::MAX, -5.0, 0.0] {
            let bad = Broken { offset, value };
            for height in [0.0, 40.0] {
                let mut a = GlassTextArea::new(UiRect::new(0.0, 0.0, 100.0, height), 100);
                a.set_focused(true);
                a.edit_mut().set_text(text);
                a.text_changed(&bad);
                for key in [Up, Down, PageUp, PageDown, Home, End] {
                    for mods in [Modifiers::NONE, SHIFT] {
                        a.on_key(mods, key, &bad);
                        a.step(0.02);
                    }
                }
                for (extend, y) in [(false, 1.0), (false, 1.0), (false, 1.0), (true, 1.0)] {
                    a.on_pointer(PointerEvent::Down { x: 1.0, y }, extend, &bad);
                    a.on_pointer(
                        PointerEvent::Move {
                            x: f32::NAN,
                            y: 9e9,
                        },
                        false,
                        &bad,
                    );
                    a.on_pointer(PointerEvent::Move { x: 3.0, y: -9e9 }, false, &bad);
                    a.on_pointer(PointerEvent::Up { x: 1.0, y }, false, &bad);
                    a.step(f32::NAN);
                }
                let selection = a.edit().selection();
                assert!(
                    border(selection.start) && border(selection.end),
                    "{offset} {selection:?}"
                );
                assert!(a.offset().is_finite());
                assert!(a.lenses().len() <= 2);
            }
        }
    }
}

#[test]
fn the_caret_blinks_and_shows_after_every_move_or_edit() {
    let (mut a, grid) = area(PARA, 100.0);
    let hide = |a: &mut GlassTextArea| {
        a.step(0.25);
        a.step(0.25);
        assert!(!a.caret_visible());
    };
    assert!(a.caret_visible());
    hide(&mut a);
    assert!(a.step(0.25) && a.step(0.25));
    assert!(a.caret_visible());
    hide(&mut a);
    a.on_key(Modifiers::NONE, KeyCode::Left, &grid);
    assert!(a.caret_visible());
    hide(&mut a);
    a.on_key(Modifiers::NONE, KeyCode::Backspace, &grid);
    assert!(a.caret_visible());
    hide(&mut a);
    a.text_changed(&Grid::new(a.edit().text()));
    assert!(a.caret_visible());
    hide(&mut a);
    let p = at(&a, 2.0, 1.0);
    let grid = Grid::new(a.edit().text());
    click(&mut a, &grid, p);
    assert!(a.caret_visible());
    a.set_focused(false);
    assert!(!a.caret_visible());
    settle(&mut a);
    assert!(!a.step(0.02));
}
