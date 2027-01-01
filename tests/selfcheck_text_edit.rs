use vitrum::{KeyCode, Modifiers, TextEdit, TextEvent};

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: true,
    meta: false,
};
const CS: Modifiers = Modifiers::CTRL_SHIFT;
const ALT: Modifiers = Modifiers {
    ctrl: false,
    alt: true,
    shift: false,
    meta: false,
};

const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";

/// Splits into units by walking forward, independently of the implementation.
fn units(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in s.chars() {
        let mark = matches!(c as u32,
            0x300..=0x36F | 0x1AB0..=0x1AFF | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF | 0x1F3FB..=0x1F3FF | 0x200D);
        match out.last_mut() {
            Some(last) if c != '\n' && last != "\n" && (mark || last.ends_with('\u{200D}')) => {
                last.push(c);
            }
            _ => out.push(c.to_string()),
        }
    }
    out
}

struct Model {
    units: Vec<String>,
    caret: usize,
    anchor: usize,
}

impl Model {
    fn offset(&self, i: usize) -> usize {
        self.units[..i].iter().map(String::len).sum()
    }
    fn range(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    /// Replaces units \`a..b\`; the caret lands on the first border at or after the new text.
    fn replace(&mut self, a: usize, b: usize, new: &str) {
        let (head, tail) = (self.units[..a].concat(), self.units[b..].concat());
        let at = head.len() + new.len();
        self.units = units(&format!("{head}{new}{tail}"));
        let mut i = 0;
        while self.offset(i) < at {
            i += 1;
        }
        (self.caret, self.anchor) = (i, i);
    }
    fn insert(&mut self, s: &str, max: usize, multiline: bool) {
        let clean: String = s
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .map(|c| if c == '\n' && !multiline { ' ' } else { c })
            .filter(|&c| c == '\n' || !c.is_control())
            .collect();
        let (a, b) = self.range();
        let kept = self.units[..a].concat() + &self.units[b..].concat();
        let room = max - kept.chars().count();
        let mut fit = String::new();
        for u in units(&clean) {
            if fit.chars().count() + u.chars().count() > room {
                break;
            }
            fit += &u;
        }
        if !fit.is_empty() {
            self.replace(a, b, &fit);
        }
    }
    fn step(&mut self, key: KeyCode, shift: bool) {
        let (a, b) = self.range();
        let line = |m: &Model, i: usize| m.units[..i].iter().rposition(|u| u == "\n");
        match key {
            KeyCode::Left => {
                self.caret = if a != b && !shift {
                    a
                } else {
                    self.caret.saturating_sub(1)
                };
            }
            KeyCode::Right => {
                self.caret = if a != b && !shift {
                    b
                } else {
                    (self.caret + 1).min(self.units.len())
                };
            }
            KeyCode::Home => {
                let from = if shift { self.caret } else { a };
                self.caret = line(self, from).map_or(0, |i| i + 1);
            }
            KeyCode::End => {
                let mut i = if shift { self.caret } else { b };
                while i < self.units.len() && self.units[i] != "\n" {
                    i += 1;
                }
                self.caret = i;
            }
            KeyCode::Backspace | KeyCode::Delete => {
                if a != b {
                    self.replace(a, b, "");
                } else if key == KeyCode::Backspace && a > 0 {
                    self.replace(a - 1, a, "");
                } else if key == KeyCode::Delete && a < self.units.len() {
                    self.replace(a, a + 1, "");
                }
                return;
            }
            _ => unreachable!(),
        }
        if !shift {
            self.anchor = self.caret;
        }
    }
}

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn check(t: &TextEdit, m: &Model, max: usize, ctx: &str) {
    let text = m.units.concat();
    assert_eq!(t.text(), text, "{ctx}");
    assert_eq!(t.caret(), m.offset(m.caret), "caret {ctx}");
    let (a, b) = m.range();
    assert_eq!(t.selection(), m.offset(a)..m.offset(b), "selection {ctx}");
    assert_eq!(t.selected(), m.units[a..b].concat(), "{ctx}");
    assert!(t.text().chars().count() <= max, "over the limit {ctx}");
}

#[test]
fn random_keys_and_inserts_match_the_model() {
    let pieces = [
        "a",
        "b",
        " ",
        ".",
        "\u{301}",
        "e\u{301}",
        "\u{200D}",
        FAMILY,
        "\u{1F44D}\u{1F3FD}",
        "\u{FE0F}",
        "\u{1F469}",
        "\n",
        "\r\n",
        "\r",
        "\t",
        "\u{7}",
        "xy z",
        "",
    ];
    for seed in 1..400u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let multiline = seed % 2 == 0;
        let max = [0, 3, 8, 30, 1000][rng.below(5)];
        let mut t = TextEdit::new("", max, multiline);
        let mut m = Model {
            units: Vec::new(),
            caret: 0,
            anchor: 0,
        };
        let mut texts = vec![String::new()];
        for op in 0..80 {
            let ctx = format!("seed {seed} op {op}");
            let shift = rng.below(2) == 0;
            match rng.below(10) {
                0..=2 => {
                    let s: String = (0..1 + rng.below(3))
                        .map(|_| pieces[rng.below(pieces.len())])
                        .collect();
                    t.insert(&s);
                    m.insert(&s, max, multiline);
                }
                3 => {
                    let s = pieces[rng.below(pieces.len())];
                    for c in s.chars() {
                        t.type_char(c);
                        if !c.is_control() {
                            m.insert(&c.to_string(), max, multiline);
                        }
                    }
                }
                4 => {
                    let offset = rng.below(t.text().len() + 3);
                    t.set_caret(offset, shift);
                    let mut i = 0;
                    while i < m.units.len() && m.offset(i + 1) <= offset {
                        i += 1;
                    }
                    m.caret = i;
                    if !shift {
                        m.anchor = i;
                    }
                }
                _ => {
                    let key = [
                        KeyCode::Left,
                        KeyCode::Right,
                        KeyCode::Home,
                        KeyCode::End,
                        KeyCode::Backspace,
                        KeyCode::Delete,
                    ][rng.below(6)];
                    t.on_key(if shift { SHIFT } else { NONE }, key);
                    m.step(key, shift);
                }
            }
            check(&t, &m, max, &ctx);
            if texts.last().unwrap() != t.text() {
                texts.push(t.text().to_owned());
            }
        }
        // Word keys and double-click keep offsets on borders.
        for _ in 0..30 {
            let key = [
                KeyCode::Left,
                KeyCode::Right,
                KeyCode::Backspace,
                KeyCode::Delete,
            ][rng.below(4)];
            if rng.below(4) == 0 {
                t.select_word_at(rng.below(t.text().len() + 2));
            } else {
                t.on_key(if rng.below(2) == 0 { CTRL } else { CS }, key);
            }
            let mut borders = vec![0];
            for u in units(t.text()) {
                borders.push(borders.last().unwrap() + u.len());
            }
            let r = t.selection();
            for o in [t.caret(), r.start, r.end] {
                assert!(
                    borders.contains(&o),
                    "seed {seed} offset {o} {:?}",
                    t.text()
                );
            }
        }
    }
}

#[test]
fn undo_to_the_start_and_redo_to_the_end_replay_the_texts() {
    for seed in 1..100u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut t = TextEdit::new("start", 500, true);
        let mut texts = vec![t.text().to_owned()];
        for _ in 0..60 {
            // Every operation here is its own undo step.
            match rng.below(5) {
                0 => {
                    t.insert(["a", "e\u{301}", FAMILY, "\n", "two words"][rng.below(5)]);
                }
                1 => {
                    t.on_key(NONE, KeyCode::Backspace);
                }
                2 => {
                    t.on_key(CTRL, KeyCode::Delete);
                }
                3 => {
                    t.on_key(SHIFT, KeyCode::Left);
                    t.cut();
                }
                _ => t.set_caret(rng.below(t.text().len() + 1), false),
            }
            if texts.last().unwrap() != t.text() {
                texts.push(t.text().to_owned());
            }
        }
        for want in texts.iter().rev().skip(1) {
            assert!(t.undo(), "seed {seed}");
            assert_eq!(t.text(), want, "seed {seed}");
        }
        assert!(!t.undo(), "seed {seed}");
        for want in texts.iter().skip(1) {
            assert!(t.redo(), "seed {seed}");
            assert_eq!(t.text(), want, "seed {seed}");
        }
        assert!(!t.redo(), "seed {seed}");
    }
}

/// \`|\` is the caret, \`^\` the anchor of a selection.
fn show(t: &TextEdit) -> String {
    let (caret, r) = (t.caret(), t.selection());
    let mut s = t.text().to_owned();
    if r.is_empty() {
        s.insert(caret, '|');
    } else {
        let anchor = if caret == r.start { r.end } else { r.start };
        let mut marks = [(caret, '|'), (anchor, '^')];
        marks.sort();
        s.insert(marks[1].0, marks[1].1);
        s.insert(marks[0].0, marks[0].1);
    }
    s
}

fn field(marked: &str) -> TextEdit {
    let plain = marked.replace(['|', '^'], "");
    let mut t = TextEdit::new(&plain, 100, true);
    let at = |mark: char, other: char| marked.replace(other, "").find(mark);
    let caret = at('|', '^').unwrap();
    t.set_caret(at('^', '|').unwrap_or(caret), false);
    t.set_caret(caret, true);
    assert_eq!(show(&t), marked);
    t
}

#[test]
fn keys_move_and_delete() {
    use KeyCode::{Backspace, Delete, Down, End, Enter, Home, Left, Right, Up};
    use TextEvent::{Edited, Moved, Unchanged};
    let cases = [
        ("|ab", NONE, Left, "|ab", Unchanged),
        ("ab|", NONE, Right, "ab|", Unchanged),
        ("ab|", NONE, Left, "a|b", Moved),
        ("^ab|c", NONE, Left, "|abc", Moved),
        ("|ab^c", NONE, Right, "ab|c", Moved),
        ("a^b|c", SHIFT, Right, "a^bc|", Moved),
        ("a^b|c", SHIFT, Left, "a|bc", Moved),
        ("foo bar|", CTRL, Left, "foo |bar", Moved),
        ("foo |bar", CTRL, Left, "|foo bar", Moved),
        ("|foo, bar", CTRL, Right, "foo|, bar", Moved),
        ("foo|, bar", CTRL, Right, "foo, |bar", Moved),
        ("fo|o  bar", CTRL, Right, "foo  |bar", Moved),
        ("a_1|.. b", CTRL, Right, "a_1.. |b", Moved),
        ("|a \n b", CTRL, Right, "a |\n b", Moved),
        ("a |\n b", CTRL, Right, "a \n |b", Moved),
        ("a \n |b", CTRL, Left, "a |\n b", Moved),
        ("foo bar|", CS, Left, "foo |bar^", Moved),
        ("foo ^bar| baz", CTRL, Left, "|foo bar baz", Moved),
        ("|foo^ bar baz", CTRL, Right, "foo |bar baz", Moved),
        ("ab\ncd|e\nf", NONE, Home, "ab\n|cde\nf", Moved),
        ("ab\nc|de\nf", NONE, End, "ab\ncde|\nf", Moved),
        ("ab\ncd|e\nf", CTRL, Home, "|ab\ncde\nf", Moved),
        ("ab\ncd|e\nf", CTRL, End, "ab\ncde\nf|", Moved),
        ("ab\ncd|e\nf", CS, Home, "|ab\ncd^e\nf", Moved),
        ("ab\n|cd", SHIFT, End, "ab\n^cd|", Moved),
        ("a|b^\ncd", NONE, End, "ab|\ncd", Moved),
        ("ab\n^cd|", NONE, Home, "ab\n|cd", Moved),
        ("ab|", NONE, Home, "|ab", Moved),
        ("ab|", NONE, Up, "ab|", Unchanged),
        ("ab|", NONE, Down, "ab|", Unchanged),
        ("|ab", NONE, Backspace, "|ab", Unchanged),
        ("ab|", NONE, Delete, "ab|", Unchanged),
        ("|ab", CTRL, Backspace, "|ab", Unchanged),
        ("ae\u{301}|", NONE, Backspace, "a|", Edited),
        ("|e\u{301}a", NONE, Delete, "|a", Edited),
        ("a^bc|d", NONE, Backspace, "a|d", Edited),
        ("a|bc^d", CTRL, Delete, "a|d", Edited),
        ("foo bar |baz", CTRL, Backspace, "foo |baz", Edited),
        ("foo |bar baz", CTRL, Delete, "foo |baz", Edited),
        ("ab|cd", NONE, Enter, "ab\n|cd", Edited),
        ("ab|cd", SHIFT, Enter, "ab\n|cd", Edited),
        ("ab|cd", CTRL, Enter, "ab|cd", Unchanged),
        ("ab|cd", ALT, Left, "ab|cd", Unchanged),
    ];
    for (from, mods, key, to, event) in cases {
        let mut t = field(from);
        assert_eq!(t.on_key(mods, key), event, "{from:?} {mods:?} {key:?}");
        assert_eq!(show(&t), to, "{from:?} {mods:?} {key:?}");
    }
    let family = format!("a{FAMILY}|");
    for from in [
        family.as_str(),
        "a\u{1F44D}\u{1F3FD}|",
        "a\u{2764}\u{FE0F}|",
    ] {
        let mut t = field(from);
        t.on_key(NONE, Backspace);
        assert_eq!(show(&t), "a|", "{from:?}");
    }
}

#[test]
fn unused_keys_change_nothing_and_keep_the_typing_step() {
    use KeyCode::{Char, Enter, Escape, PageDown, PageUp, Space, Tab};
    let mut t = TextEdit::new("", 100, false);
    assert!(t.type_char('a'));
    let meta = Modifiers { meta: true, ..CTRL };
    let altgr = Modifiers { alt: true, ..CTRL };
    for (mods, key) in [
        (NONE, Tab),
        (NONE, Escape),
        (NONE, Enter),
        (NONE, PageUp),
        (NONE, PageDown),
        (NONE, Char('x')),
        (SHIFT, Char('X')),
        (NONE, Space),
        (CTRL, Space),
        (CTRL, Char('x')),
        (CTRL, Char('c')),
        (CTRL, Char('v')),
        (CS, Char('z')),
        (CS, Char('a')),
        (meta, Char('a')),
        (altgr, Char('z')),
    ] {
        assert_eq!(
            t.on_key(mods, key),
            TextEvent::Unchanged,
            "{mods:?} {key:?}"
        );
        assert_eq!(show(&t), "a|", "{mods:?} {key:?}");
    }
    assert_eq!(t.copy(), None);
    assert_eq!(t.cut(), None);
    assert!(!t.type_char('\r') && !t.type_char('\t') && !t.type_char('\u{8}'));
    assert!(t.type_char('b'));
    assert!(t.undo());
    assert_eq!(t.text(), "");
}

#[test]
fn typing_is_one_step_until_the_caret_moves() {
    let mut t = TextEdit::new("one two", 100, true);
    t.on_key(CS, KeyCode::Left);
    t.type_char('x');
    t.type_char('y');
    t.on_key(NONE, KeyCode::Enter);
    t.type_char('z');
    assert_eq!(t.text(), "one xy\nz");
    // A move that changes nothing does not split the step.
    t.on_key(NONE, KeyCode::Right);
    t.type_char('!');
    t.on_key(NONE, KeyCode::Left);
    t.type_char('?');
    assert_eq!(t.on_key(CTRL, KeyCode::Char('Z')), TextEvent::Edited);
    assert_eq!(show(&t), "one xy\nz|!");
    assert!(t.undo());
    assert_eq!(show(&t), "one |two^");
    assert_eq!(t.on_key(CTRL, KeyCode::Char('z')), TextEvent::Unchanged);
    assert_eq!(t.on_key(CTRL, KeyCode::Char('y')), TextEvent::Edited);
    assert_eq!(t.text(), "one xy\nz!");
    t.type_char('n');
    assert!(!t.redo(), "a new edit clears redo");
    assert!(t.undo());
    assert_eq!(t.text(), "one xy\nz!", "typing after redo is a new step");

    // insert is always its own step.
    let mut t = TextEdit::new("", 100, false);
    t.type_char('a');
    t.insert("b");
    t.insert("c");
    t.type_char('d');
    for want in ["abc", "ab", "a", ""] {
        assert!(t.undo());
        assert_eq!(t.text(), want);
    }
}

#[test]
fn at_most_100_steps() {
    let mut t = TextEdit::new("", 1000, false);
    for _ in 0..101 {
        t.insert("a");
    }
    for _ in 0..100 {
        assert!(t.undo());
    }
    assert!(!t.undo());
    assert_eq!(t.text(), "a");
}

#[test]
fn insert_filters_and_cuts_at_a_unit_border() {
    // (start, max, multiline, inserted, result, returned)
    let cases = [
        ("", 0, false, "a", "|", false),
        ("", 3, false, "abc", "abc|", true),
        ("", 3, false, "abcd", "abc|", true),
        ("ab", 3, false, "cd", "abc|", true),
        ("abc", 3, false, "d", "abc|", false),
        ("", 3, false, "abe\u{301}", "ab|", true),
        ("a", 3, false, FAMILY, "a|", false),
        ("a|bc^", 3, false, "xyz", "axy|", true),
        ("a|bc^", 3, false, FAMILY, "a|bc^", false),
        ("a|bc^", 9, false, "", "a|bc^", false),
        ("a|bc^", 9, false, "\t\u{7}", "a|bc^", false),
        ("", 20, false, "a\tb\r\nc\rd\ne\u{9b}", "ab c d e|", true),
        ("", 20, true, "a\tb\r\nc\rd\ne\u{0}", "ab\nc\nd\ne|", true),
        // Text that merges with a neighbor leaves the caret after the merged unit.
        ("|\u{301}y", 9, false, "a", "a\u{301}|y", true),
        (
            "\u{1F468}|\u{1F469}",
            9,
            false,
            "\u{200D}",
            "\u{1F468}\u{200D}\u{1F469}|",
            true,
        ),
    ];
    for (from, max, multiline, inserted, to, returned) in cases {
        let marked = from.contains('|');
        let plain = from.replace(['|', '^'], "");
        let mut t = TextEdit::new(&plain, max, multiline);
        if marked {
            t.set_caret(from.find('|').unwrap(), false);
            if let Some(a) = from.replace('|', "").find('^') {
                t.set_caret(a, true);
            }
        }
        let ctx = format!("{from:?} + {inserted:?} max {max}");
        assert_eq!(t.insert(inserted), returned, "{ctx}");
        let got = show(&t);
        if returned {
            assert_eq!(got, to, "{ctx}");
        } else {
            assert_eq!(t.text(), plain, "{ctx}");
            assert!(!t.undo(), "{ctx}");
        }
    }
}

#[test]
fn new_and_set_text_filter_limit_and_reset() {
    let mut t = TextEdit::new("a\r\nbcdef", 4, false);
    assert_eq!(show(&t), "a bc|");
    assert!(!t.undo());
    t.on_key(NONE, KeyCode::Backspace);
    t.set_text("x\ty\nzzzz");
    assert_eq!(show(&t), "xy z|");
    assert!(!t.undo() && !t.redo());
}

#[test]
fn clipboard_and_selection_calls() {
    let mut t = TextEdit::new("hi there", 100, false);
    t.select_all();
    assert_eq!(t.copy().as_deref(), Some("hi there"));
    assert_eq!(t.on_key(CTRL, KeyCode::Char('a')), TextEvent::Unchanged);
    assert_eq!(t.cut().as_deref(), Some("hi there"));
    assert_eq!(show(&t), "|");
    assert!(t.undo());
    assert_eq!(show(&t), "^hi there|");
    t.set_caret(0, false);
    assert_eq!(t.on_key(CTRL, KeyCode::Char('A')), TextEvent::Moved);
    assert_eq!(show(&t), "^hi there|");
    t.set_caret(usize::MAX, false);
    assert_eq!(show(&t), "hi there|");
}

#[test]
fn double_click_selects_a_run() {
    let text = "ab_1  ..\ncd\n\ne\u{301}f";
    let cases = [
        (0, "ab_1"),
        (3, "ab_1"),
        (4, "  "),
        (6, ".."),
        (8, ".."), // line end takes the run before it
        (9, "cd"),
        (11, "cd"),
        (12, ""), // empty line
        (14, "e\u{301}f"),
        (99, "e\u{301}f"),
    ];
    let mut t = TextEdit::new(text, 100, true);
    for (offset, want) in cases {
        t.select_word_at(offset);
        assert_eq!(t.selected(), want, "offset {offset}");
        assert_eq!(t.caret(), t.selection().end, "offset {offset}");
    }
    let mut empty = TextEdit::new("", 5, false);
    empty.select_word_at(3);
    assert_eq!(show(&empty), "|");
}

/// Every text of up to three pieces, with the borders its units give.
fn texts() -> Vec<String> {
    let pieces = [
        "a",
        "_",
        " ",
        ".",
        "\n",
        "\u{301}",
        "\u{200D}",
        "\u{1F469}",
        "\u{1F3FD}",
        "\u{FE0F}",
    ];
    let mut all = vec![String::new()];
    let mut last = all.clone();
    for _ in 0..3 {
        last = last
            .iter()
            .flat_map(|s| pieces.iter().map(move |p| format!("{s}{p}")))
            .collect();
        all.extend(last.clone());
    }
    assert_eq!(all.len(), 1111);
    all
}

fn borders(text: &str) -> Vec<usize> {
    let mut out = vec![0];
    for u in units(text) {
        out.push(out.last().unwrap() + u.len());
    }
    out
}

fn class(unit: &str) -> u8 {
    match unit.chars().next().unwrap() {
        '\n' => 0,
        ' ' => 1,
        c if c.is_alphanumeric() || c == '_' => 2,
        _ => 3,
    }
}

#[test]
fn word_keys_stop_at_word_starts_from_every_offset() {
    let extra = [
        "ab  cd.. e\n  \n f_2 ",
        "  \n\n  x",
        "h\u{E9} \u{4E16}\u{754C}!",
    ];
    for text in texts().into_iter().chain(extra.map(String::from)) {
        let u = units(&text);
        let b = borders(&text);
        // A word starts where a unit that is no space differs in kind from the one before.
        let stops: Vec<usize> = (0..=u.len())
            .filter(|&i| {
                i == 0
                    || i == u.len()
                    || (class(&u[i]) != 1 && (u[i] == "\n" || class(&u[i]) != class(&u[i - 1])))
            })
            .map(|i| b[i])
            .collect();
        for &from in &b {
            let left = stops.iter().rfind(|&&s| s < from).copied().unwrap_or(0);
            let right = stops
                .iter()
                .find(|&&s| s > from)
                .copied()
                .unwrap_or(text.len());
            for (key, want) in [(KeyCode::Left, left), (KeyCode::Right, right)] {
                let mut t = TextEdit::new(&text, 100, true);
                t.set_caret(from, false);
                t.on_key(CTRL, key);
                assert_eq!(t.caret(), want, "{text:?} at {from} {key:?}");
            }
            for (key, range) in [
                (KeyCode::Backspace, left..from),
                (KeyCode::Delete, from..right),
            ] {
                let mut t = TextEdit::new(&text, 100, true);
                t.set_caret(from, false);
                t.on_key(CTRL, key);
                let mut want = text.clone();
                want.replace_range(range, "");
                assert_eq!(t.text(), want, "{text:?} at {from} {key:?}");
            }
        }
        // Double-click: the run of one kind around the unit, or before a line end.
        for offset in 0..=text.len() + 1 {
            let at = b.iter().rposition(|&x| x <= offset).unwrap();
            let in_line = |i: &usize| *i < u.len() && u[*i] != "\n";
            let unit = Some(at)
                .filter(in_line)
                .or(at.checked_sub(1).filter(in_line));
            let want = unit.map_or(b[at]..b[at], |i| {
                let (mut s, mut e) = (i, i + 1);
                while s > 0 && class(&u[s - 1]) == class(&u[i]) {
                    s -= 1;
                }
                while e < u.len() && class(&u[e]) == class(&u[i]) {
                    e += 1;
                }
                b[s]..b[e]
            });
            let mut t = TextEdit::new(&text, 100, true);
            t.select_word_at(offset);
            assert_eq!(t.selection(), want, "{text:?} double-click {offset}");
        }
    }
}

type Snapshot = (String, usize, std::ops::Range<usize>);

fn snapshot(t: &TextEdit) -> Snapshot {
    (t.text().to_owned(), t.caret(), t.selection())
}

#[test]
fn every_call_keeps_the_rules_on_every_text_and_selection() {
    use KeyCode::{Backspace, Char, Delete, End, Enter, Home, Left, Right};
    let keys = [
        Left,
        Right,
        Home,
        End,
        Backspace,
        Delete,
        Enter,
        Char('a'),
        Char('z'),
        Char('y'),
    ];
    let inserts = ["a", " ", "\r\n", "\u{301}", "\u{200D}", "\u{1F469}b", "\t"];
    let mut cases = 0;
    for (n, text) in texts().iter().enumerate() {
        let multiline = n % 2 == 0;
        let max = [0, 2, 3, 4, 100][n % 5];
        let base = TextEdit::new(text, max, multiline);
        let b = borders(base.text());
        let pairs: Vec<_> = b
            .iter()
            .flat_map(|&a| b.iter().map(move |&c| (a, c)))
            .collect();
        for (anchor, caret) in pairs {
            let mut t = base.clone();
            t.set_caret(anchor, false);
            t.set_caret(caret, true);
            let before = snapshot(&t);
            assert_eq!(before.1, caret, "{text:?}");
            assert_eq!(before.2, anchor.min(caret)..anchor.max(caret), "{text:?}");

            let check = |t: &mut TextEdit, edited: bool, ctx: &str| {
                let after = snapshot(t);
                let ctx = format!("{ctx} on {before:?} multiline {multiline} max {max}");
                let b = borders(&after.0);
                for o in [after.1, after.2.start, after.2.end] {
                    assert!(b.contains(&o), "offset {o} {ctx}");
                }
                assert!(after.0.chars().count() <= max, "{ctx}");
                assert!(
                    after
                        .0
                        .chars()
                        .all(|c| !c.is_control() || (multiline && c == '\n')),
                    "{ctx}"
                );
                if edited {
                    assert!(t.undo(), "{ctx}");
                    assert_eq!(snapshot(t), before, "undo {ctx}");
                    assert!(!t.undo(), "one step {ctx}");
                    assert!(t.redo(), "{ctx}");
                    assert_eq!(snapshot(t), after, "redo {ctx}");
                } else {
                    assert_eq!(after.0, before.0, "text {ctx}");
                    assert!(!t.undo(), "no step {ctx}");
                }
            };

            for mods in [NONE, SHIFT, CTRL, CS, ALT] {
                for key in keys {
                    let mut t = t.clone();
                    let ctx = format!("{mods:?} {key:?}");
                    let event = t.on_key(mods, key);
                    let after = snapshot(&t);
                    match event {
                        TextEvent::Unchanged => assert_eq!(after, before, "{ctx}"),
                        TextEvent::Moved => assert_ne!(after, before, "{ctx}"),
                        // Only Enter over a selected newline may leave the text equal.
                        TextEvent::Edited if key != Enter => {
                            assert_ne!(after.0, before.0, "{ctx}")
                        }
                        TextEvent::Edited => {}
                    }
                    check(&mut t, event == TextEvent::Edited, &ctx);
                    cases += 1;
                }
            }
            for s in inserts {
                let mut a = t.clone();
                let done = a.insert(s);
                check(&mut a, done, &format!("insert {s:?}"));
                let mut typed = t.clone();
                let c = s.chars().next().unwrap();
                let done = typed.type_char(c);
                check(&mut typed, done, &format!("type {c:?}"));
                cases += 2;
            }
            let mut a = t.clone();
            let cut = a.cut();
            assert_eq!(
                cut.as_deref().unwrap_or(""),
                &before.0[before.2.clone()],
                "{text:?}"
            );
            assert_eq!(cut, t.copy(), "{text:?}");
            check(&mut a, cut.is_some(), "cut");
            cases += 1;
        }
    }
    assert!(cases > 500_000, "{cases}");
}

#[test]
fn undo_cap_holds_for_typing_redo_and_long_text() {
    let mut t = TextEdit::new("", 100_000, false);
    for _ in 0..150 {
        t.type_char('a');
        t.on_key(NONE, KeyCode::Left);
    }
    let end = t.text().to_owned();
    let steps = std::iter::from_fn(|| t.undo().then_some(())).count();
    assert_eq!(steps, 100);
    assert_eq!(t.text().len(), 50);
    let steps = std::iter::from_fn(|| t.redo().then_some(())).count();
    assert_eq!(steps, 100);
    assert_eq!(t.text(), end);

    let mut t = TextEdit::new("", 100_000, false);
    for _ in 0..10_000 {
        t.type_char('a');
    }
    assert!(t.undo());
    assert_eq!(t.text(), "");
    assert!(!t.undo());
}

#[test]
fn exactly_the_listed_ranges_join_the_char_before() {
    let ranges = [
        (0x300, 0x36F),
        (0x1AB0, 0x1AFF),
        (0x20D0, 0x20FF),
        (0xFE00, 0xFE0F),
        (0xE0100, 0xE01EF),
        (0x1F3FB, 0x1F3FF),
    ];
    for (first, last) in ranges {
        for (code, joins) in [
            (first - 1, false),
            (first, true),
            (last, true),
            (last + 1, false),
        ] {
            let c = char::from_u32(code).unwrap();
            let mut t = TextEdit::new(&format!("a{c}"), 10, false);
            t.on_key(NONE, KeyCode::Backspace);
            assert_eq!(t.text(), if joins { "" } else { "a" }, "U+{code:04X}");
        }
    }
}
