use vitrum::components::{GlassCombobox, PointerEvent, UiRect};
use vitrum::{KeyCode, Modifiers};

use KeyCode::{Backspace, Char, Down, End, Enter, Escape, Home, Left, PageDown, PageUp, Right, Up};

const NONE: Modifiers = Modifiers::NONE;
const FRUIT: [&str; 6] = ["Apple", "Banana", "Pineapple", "apricot", "Grape", "APPLE"];

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn combo(options: &[&str], rows: usize) -> GlassCombobox {
    let bounds = UiRect::new(10.0, 10.0, 200.0, 30.0);
    GlassCombobox::new(bounds, strings(options), 20.0, rows)
}

fn numbers(count: usize, rows: usize) -> GlassCombobox {
    let options = (0..count).map(|i| format!("item {i}")).collect();
    GlassCombobox::new(UiRect::new(10.0, 10.0, 200.0, 30.0), options, 20.0, rows)
}

fn type_text(c: &mut GlassCombobox, text: &str) {
    for ch in text.chars() {
        c.type_char(ch);
    }
}

fn key(c: &mut GlassCombobox, k: KeyCode) -> Option<usize> {
    c.on_key(NONE, k)
}

fn press(c: &mut GlassCombobox, x: f32, y: f32) -> Option<usize> {
    c.on_pointer(PointerEvent::Down { x, y })
}

/// The middle of row `i` of the matches.
fn row(c: &GlassCombobox, i: usize) -> (f32, f32) {
    let [x, y] = c.row_bounds(i).center();
    (x, y)
}

/// What the filter must give, written the simple way.
fn expected(options: &[&str], text: &str) -> Vec<usize> {
    let text = text.to_lowercase();
    let lower: Vec<String> = options.iter().map(|o| o.to_lowercase()).collect();
    let all = 0..options.len();
    let starts = all.clone().filter(|&i| lower[i].starts_with(&text));
    let rest = all.filter(|&i| !lower[i].starts_with(&text) && lower[i].contains(&text));
    starts.chain(rest).collect()
}

#[test]
fn filter_puts_prefix_matches_first() {
    let mut c = combo(&FRUIT, 4);
    type_text(&mut c, "aPp");
    assert_eq!(c.matches(), [0, 5, 2]);

    let options = ["Zoë", "ÉCLAIR", "éclair", "ΟΔΟΣ", "", "a b", "Ab", "Ab"];
    for text in ["", "a", "ab", "É", "ë", "οδοσ", "Σ", " ", "zz", "éclairs"] {
        let mut c = combo(&options, 3);
        assert!(c.insert(text) || text.is_empty());
        // Final sigma must not stop a match.
        let want = match text {
            "οδοσ" | "Σ" => vec![3],
            _ => expected(&options, text),
        };
        assert_eq!(c.matches(), want, "text {text:?}");
    }
    assert_eq!(combo(&[], 3).matches(), [0usize; 0]);
}

#[test]
fn set_options_refilters_and_clears_choice_and_highlight() {
    let mut c = combo(&FRUIT, 4);
    type_text(&mut c, "an");
    key(&mut c, Down);
    c.set_options(strings(&["Mango", "Plum", "Anise"]));
    assert_eq!(c.matches(), [2, 0]);
    assert_eq!((c.highlighted(), c.is_open()), (None, true));

    assert_eq!(key(&mut c, Down), None);
    assert_eq!(key(&mut c, Enter), Some(2));
    c.set_options(strings(&["Anise"]));
    assert_eq!((c.value(), c.is_open()), (None, false));
    assert_eq!(c.edit().text(), "Anise");
}

#[test]
fn every_text_change_opens_and_filters() {
    type Change = fn(&mut GlassCombobox);
    let changes: [(&str, Change, &str); 6] = [
        ("type", |c| assert!(c.type_char('e')), "Grapee"),
        ("insert", |c| assert!(c.insert("s")), "Grapes"),
        ("backspace", |c| _ = key(c, Backspace), "Grap"),
        ("undo", |c| _ = c.on_key(Modifiers::CTRL, Char('z')), "gr"),
        (
            "delete",
            |c| {
                c.set_caret(0, false);
                key(c, KeyCode::Delete);
            },
            "rape",
        ),
        (
            "cut",
            |c| {
                c.set_caret(2, true);
                assert_eq!(c.cut().as_deref(), Some("ape"));
            },
            "Gr",
        ),
    ];
    for (name, change, text) in changes {
        let mut c = combo(&FRUIT, 4);
        type_text(&mut c, "gr");
        key(&mut c, Down);
        assert_eq!(key(&mut c, Enter), Some(4));
        assert_eq!((c.is_open(), c.value()), (false, Some(4)), "{name}");

        change(&mut c);
        assert_eq!(c.edit().text(), text, "{name}");
        assert!(c.is_open(), "{name}");
        assert_eq!((c.value(), c.highlighted()), (None, None), "{name}");
        assert_eq!(c.matches(), expected(&FRUIT, text), "{name}");
    }
}

#[test]
fn what_changes_nothing_does_not_open() {
    let mut c = combo(&FRUIT, 4);
    assert!(!c.type_char('\r'));
    assert!(!c.insert(""));
    assert_eq!(c.cut(), None);
    for k in [
        Backspace,
        Left,
        Right,
        Home,
        End,
        PageUp,
        PageDown,
        Enter,
        Escape,
        KeyCode::Tab,
    ] {
        assert_eq!(key(&mut c, k), None);
        assert!(!c.is_open(), "{k:?}");
    }
    assert_eq!(c.visible_rows(), 0..0);
}

#[test]
fn highlight_moves_wraps_and_clamps() {
    for count in [0, 1, 3, 4, 9] {
        let mut c = numbers(count, 3);
        let at = |i: usize| (count > 0).then_some(i);
        let last = count.saturating_sub(1);
        key(&mut c, Down);
        assert!(c.is_open());
        assert_eq!(c.highlighted(), at(0), "{count}");
        key(&mut c, Up);
        assert_eq!(c.highlighted(), at(last), "{count}");
        key(&mut c, Down);
        assert_eq!(c.highlighted(), at(0), "{count}");
        key(&mut c, PageDown);
        assert_eq!(c.highlighted(), at(3.min(last)), "{count}");
        for _ in 0..4 {
            key(&mut c, PageDown);
        }
        assert_eq!(c.highlighted(), at(last), "{count}");
        for _ in 0..4 {
            key(&mut c, PageUp);
        }
        assert_eq!(c.highlighted(), at(0), "{count}");

        key(&mut c, Escape);
        key(&mut c, Up);
        assert_eq!(c.highlighted(), at(last), "{count}");

        for (k, start) in [(PageDown, 2.min(last)), (PageUp, 0)] {
            let mut c = numbers(count, 3);
            type_text(&mut c, "i");
            assert_eq!(c.highlighted(), None);
            key(&mut c, k);
            assert_eq!(c.highlighted(), at(start), "{count} {k:?}");
        }
    }
}

#[test]
fn caret_keys_clear_the_highlight_and_move_the_caret() {
    type Move = fn(&mut GlassCombobox);
    let moves: [(Move, usize); 5] = [
        (|c| _ = key(c, Left), 4),
        (|c| _ = key(c, Right), 5),
        (|c| _ = key(c, Home), 0),
        (|c| _ = key(c, End), 5),
        (|c| c.set_caret(2, false), 2),
    ];
    for (change, caret) in moves {
        let mut c = numbers(9, 3);
        type_text(&mut c, "item ");
        key(&mut c, Up);
        change(&mut c);
        assert_eq!((c.highlighted(), c.is_open()), (None, true), "{caret}");
        assert_eq!(c.edit().caret(), caret);
        assert_eq!(c.edit().text(), "item ");
    }
    let mut c = combo(&FRUIT, 3);
    type_text(&mut c, "app");
    c.set_caret(0, true);
    assert_eq!(c.edit().copy().as_deref(), Some("app"));
}

#[test]
fn alt_and_meta_change_nothing() {
    let alt = Modifiers { alt: true, ..NONE };
    let meta = Modifiers { meta: true, ..NONE };
    for mods in [alt, meta] {
        let mut c = combo(&FRUIT, 3);
        type_text(&mut c, "ap");
        key(&mut c, Down);
        for k in [Down, Up, PageDown, Enter, Escape, Backspace, Left] {
            assert_eq!(c.on_key(mods, k), None);
        }
        assert_eq!((c.highlighted(), c.is_open()), (Some(0), true));
        assert_eq!(c.edit().text(), "ap");
    }
}

#[test]
fn enter_chooses_the_highlight_or_the_equal_text() {
    // Text, presses of Down, the chosen option.
    let cases = [
        ("ap", 2, Some(3)),
        ("apple", 0, Some(0)),
        ("aPPlE", 0, Some(0)),
        ("apple", 3, Some(2)),
        ("ap", 0, None),
        ("apple ", 0, None),
        ("zzz", 1, None),
    ];
    for (text, downs, want) in cases {
        let mut c = combo(&FRUIT, 3);
        type_text(&mut c, text);
        for _ in 0..downs {
            key(&mut c, Down);
        }
        assert_eq!(key(&mut c, Enter), want, "{text:?} {downs}");
        assert_eq!(c.value(), want);
        assert_eq!(c.is_open(), want.is_none());
        assert_eq!(c.edit().text(), want.map_or(text, |i| FRUIT[i]));
        assert_eq!(c.matches(), expected(&FRUIT, c.edit().text()));
    }
}

#[test]
fn enter_on_a_closed_list_chooses_nothing() {
    let mut c = combo(&FRUIT, 3);
    type_text(&mut c, "grape");
    key(&mut c, Escape);
    assert_eq!(key(&mut c, Enter), None);
    assert_eq!(c.value(), None);
}

#[test]
fn escape_closes_then_empties_and_undo_restores() {
    let mut c = combo(&FRUIT, 3);
    type_text(&mut c, "gr");
    key(&mut c, Down);
    key(&mut c, Enter);
    press(&mut c, 20.0, 20.0);

    key(&mut c, Escape);
    assert_eq!((c.is_open(), c.edit().text()), (false, "Grape"));
    assert_eq!(c.value(), Some(4));
    key(&mut c, Escape);
    assert_eq!((c.is_open(), c.edit().text()), (false, ""));
    assert_eq!(c.value(), None);
    assert_eq!(c.matches().len(), FRUIT.len());

    c.on_key(Modifiers::CTRL, Char('z'));
    assert_eq!(c.edit().text(), "Grape");
    c.on_key(Modifiers::CTRL, Char('z'));
    assert_eq!(c.edit().text(), "gr", "choosing is one undo step");
}

#[test]
fn an_empty_option_can_be_chosen() {
    let mut c = combo(&["", "x"], 3);
    key(&mut c, Down);
    assert_eq!(key(&mut c, Enter), Some(0));
    type_text(&mut c, "x");
    c.set_options(strings(&[""]));
    key(&mut c, Escape);
    c.set_options(strings(&["y", ""]));
    key(&mut c, Down);
    key(&mut c, Down);
    assert_eq!(key(&mut c, Enter), None, "'x' matches nothing here");
}

#[test]
fn pointer_opens_chooses_and_closes() {
    let mut c = numbers(10, 3);
    assert_eq!(press(&mut c, 20.0, 20.0), None);
    assert!(c.is_open());
    press(&mut c, 20.0, 20.0);
    assert!(c.is_open(), "a second press on the field keeps it open");
    assert_eq!(c.row_bounds(0), UiRect::new(10.0, 44.0, 200.0, 20.0));
    assert_eq!(c.row_bounds(2), UiRect::new(10.0, 84.0, 200.0, 20.0));
    assert_eq!(c.row_bounds(3).height, 0.0);

    // Scrolled: rows 4..7 are shown.
    for _ in 0..7 {
        key(&mut c, Down);
    }
    assert_eq!(c.visible_rows(), 4..7);
    assert_eq!(c.row_bounds(3).height, 0.0);
    let (x, y) = row(&c, 4);
    c.on_pointer(PointerEvent::Move { x, y });
    assert_eq!(c.highlighted(), Some(4));
    c.on_pointer(PointerEvent::Leave);
    c.on_pointer(PointerEvent::Move { x: 500.0, y: 500.0 });
    assert_eq!(c.on_pointer(PointerEvent::Up { x, y }), None);
    assert_eq!(c.highlighted(), Some(4));
    assert_eq!(press(&mut c, x, y), Some(4));
    assert_eq!((c.value(), c.is_open()), (Some(4), false));
    assert_eq!(c.edit().text(), "item 4");
}

#[test]
fn a_press_elsewhere_closes_and_keeps_the_text() {
    // Outside, in the gap, past the last row, and right of a row.
    for (x, y) in [(500.0, 500.0), (20.0, 42.0), (20.0, 110.0), (215.0, 50.0)] {
        let mut c = numbers(10, 3);
        type_text(&mut c, "item");
        assert_eq!(press(&mut c, x, y), None);
        assert!(!c.is_open(), "{x} {y}");
        assert_eq!(c.edit().text(), "item");
    }
    let mut c = numbers(10, 3);
    type_text(&mut c, "item");
    for bad in [f32::NAN, f32::INFINITY] {
        assert_eq!(press(&mut c, bad, 50.0), None);
        assert_eq!(press(&mut c, 20.0, bad), None);
    }
    assert!(c.is_open());
    // A closed list has no rows to press.
    key(&mut c, Escape);
    assert_eq!(press(&mut c, 20.0, 50.0), None);
    assert_eq!(c.value(), None);
}

#[test]
fn lenses_are_field_panel_highlight() {
    let mut c = numbers(10, 3);
    assert_eq!(c.lenses().len(), 1);
    press(&mut c, 20.0, 20.0);
    assert_eq!(c.lenses().len(), 2);
    assert_eq!(c.lenses()[1].height, 60.0);
    key(&mut c, Down);
    let lenses = c.lenses();
    assert_eq!(lenses.len(), 3);
    assert_eq!(lenses[2].y, 44.0);

    key(&mut c, Down);
    assert!(c.step(0.016), "the highlight slides");
    for _ in 0..200 {
        c.step(0.016);
    }
    assert!(!c.step(0.016));
    assert!((c.lenses()[2].y - 64.0).abs() < 0.5);

    type_text(&mut c, "zzz");
    assert_eq!(c.lenses().len(), 1);
    assert!(c.is_open());
    assert_eq!(c.visible_rows(), 0..0);
}

#[test]
fn highlight_stays_visible_through_mixed_input() {
    let keys = [
        Down,
        Down,
        PageDown,
        Up,
        Up,
        Up,
        PageUp,
        Up,
        Char('x'),
        Down,
        Backspace,
        Up,
        PageDown,
        Left,
        Down,
        Escape,
        Up,
        Enter,
        Escape,
        Escape,
        PageDown,
        Down,
        Home,
        Up,
        Enter,
        Down,
    ];
    for rows in [1, 3, 7, usize::MAX] {
        let mut c = numbers(25, rows);
        for (n, &k) in keys.iter().cycle().take(400).enumerate() {
            match k {
                Char(_) => type_text(&mut c, "1"),
                _ => _ = key(&mut c, k),
            }
            c.step(0.016);
            let before = c.matches().to_vec();
            assert!(c.lenses().len() <= 3);
            assert_eq!(c.matches(), before);
            assert!(c.visible_rows().end <= before.len());
            assert!(c.visible_rows().len() <= rows);
            if let Some(h) = c.highlighted() {
                assert!(
                    c.visible_rows().contains(&h),
                    "rows {rows}, input {n} {k:?}"
                );
            }
        }
    }
}

#[test]
fn bad_arguments_give_finite_geometry() {
    let nan = f32::NAN;
    let wild = UiRect {
        x: nan,
        y: f32::INFINITY,
        width: -5.0,
        height: nan,
    };
    for row_height in [nan, 0.0, -3.0, f32::INFINITY, f32::MAX] {
        let mut c = GlassCombobox::new(wild, strings(&FRUIT), row_height, 0);
        key(&mut c, Down);
        key(&mut c, Down);
        c.step(nan);
        assert_eq!(c.visible_rows(), 1..2, "no rows means one row");
        assert!(c.row_bounds(1).height > 0.0 || row_height == f32::MAX);
        assert!(c.row_bounds(usize::MAX).height == 0.0);
        for l in c.lenses() {
            let all = [l.x, l.y, l.width, l.height, l.corner_radius];
            assert!(all.iter().all(|v| v.is_finite()), "{row_height} {l:?}");
        }
    }
}

/// Every string of up to three of these, as options and as the typed text.
#[test]
fn filter_agrees_with_the_simple_way() {
    let mut words = vec![String::new()];
    for start in 0..31 {
        for c in ['a', 'A', 'é', 'É', ' '] {
            let word = format!("{}{c}", words[start]);
            words.push(word);
        }
    }
    assert_eq!(words.len(), 156);
    let options: Vec<&str> = words.iter().map(String::as_str).collect();
    let empty = combo(&options, 3);
    for text in &options {
        let mut c = empty.clone();
        c.insert(text);
        assert_eq!(c.matches(), expected(&options, text), "text {text:?}");
    }
}

#[test]
fn choosing_the_text_as_it_stands_adds_no_undo_step() {
    let mut c = combo(&FRUIT, 3);
    type_text(&mut c, "Grape");
    assert_eq!(key(&mut c, Enter), Some(4));
    c.on_key(Modifiers::CTRL, Char('z'));
    assert_eq!(c.edit().text(), "");
}
