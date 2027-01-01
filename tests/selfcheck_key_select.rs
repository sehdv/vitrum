//! Keyboard operation of `GlassSelect`.

use vitrum::KeyCode::{
    self, Backspace, Char, Delete, Down, End, Enter, Escape, Home, Left, PageDown, PageUp, Right,
    Space, Tab, Up,
};
use vitrum::components::{GlassSelect, UiRect};

/// Every variant of `KeyCode`, with characters that match no option.
const ALL: [KeyCode; 17] = [
    Enter,
    Space,
    Escape,
    Down,
    Up,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Tab,
    Backspace,
    Delete,
    Char('z'),
    Char(' '),
    Char('\0'),
];

/// Labels are told apart by the text after the first letter.
const OPTIONS: [&str; 5] = ["Apple", "banana", "Avocado", "Éclair", "apricot"];

fn select(options: &[&str], selected: usize) -> GlassSelect {
    GlassSelect::new(
        UiRect::new(0.0, 0.0, 160.0, 30.0),
        options.iter().map(ToString::to_string).collect(),
        selected,
    )
}

fn open(options: &[&str], selected: usize) -> GlassSelect {
    let mut sel = select(options, selected);
    sel.toggle_open();
    sel
}

fn index(sel: &GlassSelect) -> usize {
    sel.options()
        .iter()
        .position(|o| o == sel.selected_label())
        .unwrap()
}

#[test]
fn closed_select_opens_on_activation_keys_only() {
    for start in [0, 2, 4] {
        for key in ALL.into_iter().chain([Char('a')]) {
            let mut sel = select(&OPTIONS, start);
            let opens = matches!(key, Enter | Space | Down | Up);
            assert_eq!(sel.on_key(key), None, "{key:?} from {start}");
            assert_eq!(sel.is_open(), opens, "{key:?} from {start}");
            assert_eq!(index(&sel), start, "{key:?} from {start}");
            assert_eq!(sel.step(0.016), opens, "{key:?} from {start}");
        }
    }
}

#[test]
fn open_select_moves_without_wrapping() {
    // (options, start, key, expected change)
    let table: [(usize, usize, KeyCode, Option<usize>); 14] = [
        (3, 0, Down, Some(1)),
        (3, 1, Down, Some(2)),
        (3, 2, Down, None),
        (3, 2, Up, Some(1)),
        (3, 0, Up, None),
        (3, 1, Home, Some(0)),
        (3, 0, Home, None),
        (3, 1, End, Some(2)),
        (3, 2, End, None),
        (1, 0, Down, None),
        (1, 0, Up, None),
        (1, 0, Home, None),
        (1, 0, End, None),
        (5, 0, End, Some(4)),
    ];
    for (len, start, key, expected) in table {
        let mut sel = open(&OPTIONS[..len], start);
        assert_eq!(sel.on_key(key), expected, "{key:?} from {start} of {len}");
        assert_eq!(index(&sel), expected.unwrap_or(start));
        assert!(sel.is_open(), "{key:?} from {start} of {len}");
    }
}

#[test]
fn typing_goes_to_the_next_option_with_that_first_letter() {
    let table: [(&[&str], usize, char, Option<usize>); 12] = [
        (&OPTIONS, 0, 'a', Some(2)),
        (&OPTIONS, 2, 'A', Some(4)),
        (&OPTIONS, 4, 'a', Some(0)),
        (&OPTIONS, 0, 'B', Some(1)),
        (&OPTIONS, 0, 'é', Some(3)),
        (&OPTIONS, 0, 'É', Some(3)),
        (&OPTIONS, 1, 'b', None),
        (&OPTIONS, 1, 'z', None),
        (&["", "", "x"], 0, 'x', Some(2)),
        (&["", ""], 0, 'x', None),
        (&["only"], 0, 'o', None),
        (&["ant", "Ant", "ant"], 0, 'a', Some(1)),
    ];
    for (options, start, c, expected) in table {
        let mut sel = open(options, start);
        assert_eq!(sel.on_key(Char(c)), expected, "{c} from {start}");
        if let Some(i) = expected {
            assert_eq!(sel.selected_label(), options[i]);
        }
        assert!(sel.is_open());
    }
}

#[test]
fn closing_keys_keep_or_restore_the_selection() {
    // (keys pressed while open, closing key, returned, selection afterwards)
    let table: [(&[KeyCode], KeyCode, Option<usize>, usize); 7] = [
        (&[Down], Enter, None, 2),
        (&[Down], Space, None, 2),
        (&[Down], Escape, Some(1), 1),
        (&[End], Escape, Some(1), 1),
        (&[Char('a'), Char('a')], Escape, Some(1), 1),
        (&[], Escape, None, 1),
        (&[Down, Up], Escape, None, 1),
    ];
    for (keys, closing, returned, after) in table {
        for by_key in [false, true] {
            let mut sel = select(&OPTIONS, 1);
            if by_key {
                sel.on_key(Enter);
            } else {
                sel.toggle_open();
            }
            for &key in keys {
                sel.on_key(key);
            }
            assert_eq!(sel.on_key(closing), returned, "{keys:?} {closing:?}");
            assert_eq!(index(&sel), after, "{keys:?} {closing:?}");
            assert!(!sel.is_open());
        }
    }
}

#[test]
fn escape_restores_the_selection_of_the_latest_opening() {
    let mut sel = open(&OPTIONS, 0);
    sel.on_key(Down);
    sel.on_key(Enter);
    sel.on_key(Down);
    sel.on_key(Down);
    assert_eq!(sel.on_key(Escape), Some(1));

    // A pointer pick closes; the next opening starts from that pick.
    sel.select(3);
    sel.on_key(Space);
    sel.on_key(Up);
    assert_eq!(sel.on_key(Escape), Some(3));
    assert_eq!(index(&sel), 3);
}

#[test]
fn unused_keys_change_nothing_while_open() {
    for key in ALL {
        if matches!(key, Enter | Space | Escape | Down | Up | Home | End) {
            continue;
        }
        let mut sel = open(&OPTIONS, 2);
        assert_eq!(sel.on_key(key), None, "{key:?}");
        assert_eq!(index(&sel), 2, "{key:?}");
        assert!(sel.is_open(), "{key:?}");
    }
}

#[test]
fn any_key_sequence_stays_in_range() {
    let keys: Vec<KeyCode> = ALL.into_iter().chain([Char('a'), Char('o')]).collect();
    let lists: [(&[&str], usize); 3] = [(&[], 0), (&[], 9), (&OPTIONS, usize::MAX)];
    for (options, start) in lists {
        let mut sel = select(options, start);
        let mut seed = 1_u32;
        for _ in 0..5000 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let before = index(&sel);
            let changed = sel.on_key(keys[(seed >> 16) as usize % keys.len()]);
            let after = index(&sel);
            assert_eq!(changed, (after != before).then_some(after));
        }
    }
}

/// Labels with their first letter folded to lower case, written out by hand.
const LABELS: [(&str, Option<char>); 13] = [
    ("", None),
    ("a", Some('a')),
    ("A1", Some('a')),
    ("b\r\n", Some('b')),
    (" a", Some(' ')),
    ("\r\n", Some('\r')),
    ("\u{e9}", Some('\u{e9}')),
    ("\u{c9}2", Some('\u{e9}')),
    ("e\u{301}", Some('e')),
    ("\u{df}", Some('\u{df}')),
    ("\u{3a3}", Some('\u{3c3}')),
    ("\u{3c3}", Some('\u{3c3}')),
    ("\u{65e5}\u{672c}", Some('\u{65e5}')),
];

const TYPED: [(char, char); 14] = [
    ('a', 'a'),
    ('A', 'a'),
    ('b', 'b'),
    ('e', 'e'),
    ('\u{e9}', '\u{e9}'),
    ('\u{c9}', '\u{e9}'),
    ('\u{df}', '\u{df}'),
    ('\u{1e9e}', '\u{df}'),
    ('\u{3a3}', '\u{3c3}'),
    ('\u{3c3}', '\u{3c3}'),
    ('\u{65e5}', '\u{65e5}'),
    (' ', ' '),
    ('\r', '\r'),
    ('1', '1'),
];

#[derive(Debug, Clone, Copy)]
struct Model {
    selected: usize,
    open: bool,
    at_opening: usize,
}

impl Model {
    fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.at_opening = self.selected;
        }
    }

    /// The "Keys" paragraph of the unit, over indices into `LABELS`.
    fn key(&mut self, list: &[usize], key: KeyCode) -> Option<usize> {
        if !self.open {
            if [Enter, Space, Down, Up].contains(&key) {
                self.toggle();
            }
            return None;
        }
        let before = self.selected;
        match key {
            Down if before + 1 < list.len() => self.selected += 1,
            Up if before > 0 => self.selected -= 1,
            Home => self.selected = 0,
            End => self.selected = list.len() - 1,
            Char(c) => {
                let folded = TYPED.iter().find(|t| t.0 == c).map(|t| t.1);
                let mut others = (before + 1..list.len()).chain(0..before);
                if let Some(i) = others.find(|&i| folded.is_some() && LABELS[list[i]].1 == folded) {
                    self.selected = i;
                }
            }
            Enter | Space => self.toggle(),
            Escape => {
                self.toggle();
                self.selected = self.at_opening;
            }
            _ => {}
        }
        (self.selected != before).then_some(self.selected)
    }
}

fn keys() -> Vec<KeyCode> {
    ALL.into_iter()
        .chain(TYPED.iter().map(|t| Char(t.0)))
        .collect()
}

/// Every list of one to three labels, repeats included.
fn lists() -> Vec<Vec<usize>> {
    let n = LABELS.len();
    (1..=3_u32)
        .flat_map(|len| {
            (0..n.pow(len)).map(move |code| (0..len).map(|p| code / n.pow(p) % n).collect())
        })
        .collect()
}

fn labelled(list: &[usize], start: usize) -> GlassSelect {
    let names: Vec<&str> = list.iter().map(|&i| LABELS[i].0).collect();
    select(&names, start)
}

/// Compares the state through public calls only; duplicate labels are told
/// apart by closing a copy with Escape and by the returned indices.
fn assert_same(sel: &GlassSelect, list: &[usize], model: Model, context: &str) {
    assert_eq!(sel.is_open(), model.open, "{context}");
    assert_eq!(
        sel.selected_label(),
        LABELS[list[model.selected]].0,
        "{context}"
    );
}

#[test]
fn every_short_list_and_key_matches_the_spec() {
    let keys = keys();
    let mut cases = 0;
    for list in lists() {
        for start in 0..list.len() {
            for opened in [false, true] {
                for &key in &keys {
                    let mut sel = labelled(&list, start);
                    let mut model = Model {
                        selected: start,
                        open: false,
                        at_opening: start,
                    };
                    if opened {
                        sel.toggle_open();
                        model.toggle();
                    }
                    let context = format!("{list:?} start {start} open {opened} {key:?}");
                    assert_eq!(sel.on_key(key), model.key(&list, key), "{context}");
                    assert_same(&sel, &list, model, &context);
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(
        cases,
        (13 + 13 * 13 * 2 + 13 * 13 * 13 * 3) * 2 * keys.len()
    );
}

#[test]
fn keys_and_pointer_actions_can_be_mixed() {
    let keys = keys();
    let mut seed = 7_u64;
    let mut next = move |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (seed >> 33) as usize % n
    };
    let mut steps = 0;
    for run in 0..2000 {
        let list: Vec<usize> = (0..=next(6)).map(|_| next(LABELS.len())).collect();
        let start = next(list.len());
        let mut sel = labelled(&list, start);
        // Driven by the pointer only: its animation is the one keys must give.
        let mut pointer = labelled(&list, start);
        let mut model = Model {
            selected: start,
            open: false,
            at_opening: start,
        };
        for step in 0..200 {
            let context = format!("run {run} step {step} {list:?}");
            let was_open = model.open;
            match next(8) {
                0 => {
                    sel.toggle_open();
                    pointer.toggle_open();
                    model.toggle();
                }
                1 => {
                    let i = next(list.len() + 2);
                    sel.select(i);
                    pointer.select(i);
                    if i < list.len() {
                        model.selected = i;
                        model.open = false;
                    }
                }
                _ => {
                    // Lean on the keys that move or restore.
                    let key = if next(2) == 0 {
                        keys[next(keys.len())]
                    } else {
                        [Enter, Escape, Down, Up, Home, End][next(6)]
                    };
                    assert_eq!(sel.on_key(key), model.key(&list, key), "{context} {key:?}");
                    if model.open != was_open {
                        pointer.toggle_open();
                    }
                }
            }
            assert_same(&sel, &list, model, &context);
            let dt = [0.0, 0.008, 0.016, 0.5][next(4)];
            assert_eq!(sel.step(dt), pointer.step(dt), "{context}");
            steps += 1;
        }
    }
    assert_eq!(steps, 400_000);
}

#[test]
fn very_long_lists_and_labels() {
    let long = "a".repeat(100_000);
    let mut names = vec!["b"; 10_000];
    names[0] = &long;
    names[9_999] = &long;
    let mut sel = open(&names, 0);
    assert_eq!(sel.on_key(Char('A')), Some(9_999));
    assert_eq!(sel.on_key(Char('a')), Some(0));
    assert_eq!(sel.on_key(End), Some(9_999));
    assert_eq!(sel.on_key(Down), None);
    assert_eq!(sel.on_key(Escape), Some(0));
}
