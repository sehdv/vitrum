//! Behaviour of the one-time code input.

use vitrum::KeyCode::{
    self, Backspace, Char, Delete, End, Enter, Escape, Home, Left, Right, Space, Tab,
};
use vitrum::components::{GlassCodeInput, PointerEvent, UiRect};

const BOUNDS: UiRect = UiRect {
    x: 10.0,
    y: 20.0,
    width: 300.0,
    height: 48.0,
};

fn input(digits: usize, letters: bool) -> GlassCodeInput {
    GlassCodeInput::new(BOUNDS, digits, letters)
}

fn keys(c: &mut GlassCodeInput, keys: &[KeyCode]) -> Vec<String> {
    keys.iter().filter_map(|&k| c.on_key(k)).collect()
}

fn typed(c: &mut GlassCodeInput, text: &str) -> Vec<String> {
    text.chars().filter_map(|ch| c.on_key(Char(ch))).collect()
}

/// The boxes as text, with `_` for an empty one.
fn boxes(c: &GlassCodeInput) -> String {
    (0..c.lenses().len())
        .map(|i| c.cell(i).unwrap_or('_'))
        .collect()
}

#[test]
fn typing_fills_allowed_characters_only() {
    for (letters, text, want, focus) in [
        (false, "7", "7___", 1),
        (false, "1234", "1234", 3),
        (false, "12345", "1235", 3),
        (false, "ab -\u{e9}\u{b2}\u{663}\n", "____", 0),
        (true, "aZ9q", "AZ9Q", 3),
        (true, "\u{e9}\u{df}\u{ff21} -_!\t", "____", 0),
    ] {
        let mut c = input(4, letters);
        typed(&mut c, text);
        assert_eq!((boxes(&c).as_str(), c.focused()), (want, focus), "{text:?}");
    }
    let mut c = input(4, true);
    assert!(
        keys(
            &mut c,
            &[Space, Enter, Escape, Tab, KeyCode::Up, KeyCode::Down]
        )
        .is_empty()
    );
    assert_eq!((c.code(), c.focused()), (String::new(), 0));
}

#[test]
fn a_new_full_code_is_returned_once() {
    let mut c = input(4, false);
    assert_eq!(typed(&mut c, "123"), Vec::<String>::new());
    assert_eq!(typed(&mut c, "4"), ["1234"]);
    // The same code again, by key and by paste.
    assert_eq!(typed(&mut c, "4"), Vec::<String>::new());
    assert_eq!(c.paste("1234"), None);
    // A correction in place submits.
    assert_eq!(typed(&mut c, "5"), ["1235"]);
    keys(&mut c, &[Home]);
    assert_eq!(typed(&mut c, "9"), ["9235"]);
    assert_eq!(c.paste("0000"), Some("0000".into()));
    // Emptying and refilling submits again, even with the same code.
    keys(&mut c, &[End, Delete]);
    assert_eq!(typed(&mut c, "0"), ["0000"]);
    // Filling the last empty box counts wherever it is.
    let mut c = input(3, false);
    typed(&mut c, "123");
    keys(&mut c, &[Home, Delete, End]);
    assert_eq!(typed(&mut c, "7"), Vec::<String>::new());
    keys(&mut c, &[Home]);
    assert_eq!(typed(&mut c, "8"), ["827"]);
}

#[test]
fn editing_keys() {
    for (digits, start, pressed, want, focus) in [
        (4, "12", &[Backspace][..], "1___", 1),
        (4, "1234", &[Backspace], "123_", 3),
        (4, "1234", &[Backspace, Backspace], "12__", 2),
        (4, "", &[Backspace], "____", 0),
        (4, "12", &[Home, Backspace], "_2__", 0),
        (4, "123", &[Home, Right, Delete], "1_3_", 1),
        (4, "123", &[Home, Right, Delete, Delete], "1_3_", 1),
        (4, "", &[Left, Left], "____", 0),
        (4, "", &[Right, Right, Right, Right, Right], "____", 3),
        (4, "", &[End], "____", 3),
        (4, "12", &[End, Home], "12__", 0),
        (4, "12", &[Left], "12__", 1),
        (1, "5", &[Right, Left, End, Home], "5", 0),
        (1, "5", &[Backspace], "_", 0),
    ] {
        let mut c = input(digits, false);
        typed(&mut c, start);
        assert!(keys(&mut c, pressed).is_empty(), "{start} {pressed:?}");
        assert_eq!(
            (boxes(&c).as_str(), c.focused()),
            (want, focus),
            "{start} {pressed:?}"
        );
    }
}

#[test]
fn paste() {
    // (focused box, text, result, boxes, focused after)
    for (at, text, result, want, focus) in [
        (0, "1234", Some("1234"), "1234", 3),
        (2, "1234", Some("1234"), "1234", 3),
        (3, " 12-34\r\n", Some("1234"), "1234", 3),
        (0, "\t12\u{a0}3 4\n", Some("1234"), "1234", 3),
        (2, "123456", Some("1234"), "1234", 3),
        (0, "12", None, "12__", 2),
        (1, "12", None, "_12_", 3),
        (2, "12", None, "__12", 3),
        (3, "12", None, "___1", 3),
        (2, "", None, "____", 2),
        (2, " - \n", None, "____", 2),
        (1, "12a", None, "____", 1),
        (0, "1234x", None, "____", 0),
        (0, "12_4", None, "____", 0),
        (0, "12\u{200b}4", None, "____", 0),
    ] {
        let mut c = input(4, false);
        for _ in 0..at {
            c.on_key(Right);
        }
        assert_eq!(c.paste(text), result.map(String::from), "{text:?} at {at}");
        assert_eq!(
            (boxes(&c).as_str(), c.focused()),
            (want, focus),
            "{text:?} at {at}"
        );
    }
    let mut c = input(4, true);
    assert_eq!(c.paste("ab-cd"), Some("ABCD".into()));
    assert_eq!(c.paste("ABCD"), None);
    assert_eq!(c.paste("ab\u{e9}d"), None);
    assert_eq!(c.code(), "ABCD");
}

#[test]
fn pointer_focuses_a_box() {
    let mut c = input(4, false);
    for i in [2, 0, 3, 3] {
        let [x, y] = c.cell_bounds(i).center();
        assert!(c.on_pointer(PointerEvent::Down { x, y }));
        assert_eq!(c.focused(), i);
    }
    let [x, y] = c.cell_bounds(1).center();
    let gap = 0.5 * (c.cell_bounds(0).x + c.cell_bounds(0).width + c.cell_bounds(1).x);
    for event in [
        PointerEvent::Move { x, y },
        PointerEvent::Up { x, y },
        PointerEvent::Leave,
        PointerEvent::Down { x: gap, y },
        PointerEvent::Down { x, y: 0.0 },
        PointerEvent::Down { x: 500.0, y },
        PointerEvent::Down { x: f32::NAN, y },
    ] {
        assert!(!c.on_pointer(event), "{event:?}");
        assert_eq!(c.focused(), 3, "{event:?}");
    }
}

fn assert_boxes_within(c: &GlassCodeInput, outer: UiRect, margin: f32) {
    for lens in c.lenses() {
        assert!(lens.x >= outer.x - margin, "{lens:?}");
        assert!(
            lens.x + lens.width <= outer.x + outer.width + margin + 1e-3,
            "{lens:?}"
        );
        assert_eq!((lens.y, lens.height), (outer.y, outer.height.max(1.0)));
    }
}

#[test]
fn layout_and_box_count() {
    for (asked, got) in [(0, 1), (1, 1), (6, 6), (12, 12), (13, 12), (usize::MAX, 12)] {
        for width in [0.0, 5.0, 40.0, 300.0, 4000.0] {
            let outer = UiRect::new(3.0, 4.0, width, 40.0);
            let c = GlassCodeInput::new(outer, asked, false);
            assert_eq!(c.lenses().len(), got);
            let cells: Vec<UiRect> = (0..got).map(|i| c.cell_bounds(i)).collect();
            for r in &cells {
                assert!(r.width >= 0.0 && r.x >= outer.x);
                assert!(r.x + r.width <= outer.x + outer.width + 1e-3, "{r:?}");
                assert_eq!((r.y, r.height), (outer.y, outer.height));
            }
            for pair in cells.windows(2) {
                let gap = pair[1].x - (pair[0].x + pair[0].width);
                assert!((-1e-3..=8.001).contains(&gap), "{gap}");
            }
            assert_eq!(c.cell(got), None);
            assert_eq!(c.cell_bounds(got).width, 0.0);
            assert_eq!(c.cell_bounds(usize::MAX).height, 0.0);
        }
    }
    let nan = UiRect {
        x: f32::NAN,
        y: f32::INFINITY,
        width: f32::NAN,
        height: -1.0,
    };
    for lens in GlassCodeInput::new(nan, 6, false).lenses() {
        assert!(
            [lens.x, lens.y, lens.width, lens.height, lens.corner_radius]
                .iter()
                .all(|v| v.is_finite())
        );
    }
}

#[test]
fn only_the_focused_lens_stands_out() {
    let mut c = input(5, false);
    for focus in 0..5 {
        let lenses = c.lenses();
        for (i, lens) in lenses.iter().enumerate() {
            let r = c.cell_bounds(i);
            assert_eq!(
                (lens.x, lens.y, lens.width, lens.height),
                (r.x, r.y, r.width, r.height)
            );
            if i != focus {
                assert!(lenses[focus].rim_boost > lens.rim_boost);
                assert!(lenses[focus].refraction_boost > lens.refraction_boost);
            }
        }
        assert!(!c.step(0.016));
        c.on_key(Right);
    }
}

#[test]
fn reject_empties_and_shakes_briefly() {
    for dt in [0.001, 1.0 / 60.0, 0.1, 0.25, 0.5, 10.0] {
        let mut c = input(6, false);
        typed(&mut c, "123456");
        c.reject();
        assert_eq!((c.code(), c.focused()), (String::new(), 0));
        let (mut time, mut left, mut right) = (0.0, false, false);
        loop {
            let moving = c.step(dt);
            time += dt;
            assert_boxes_within(&c, BOUNDS, 8.0);
            let offset = c.lenses()[0].x - c.cell_bounds(0).x;
            left |= offset < -1.0;
            right |= offset > 1.0;
            if !moving {
                break;
            }
            assert!(time < 0.5, "still shaking after {time} s");
        }
        assert!(dt > 0.1 || (left && right), "no shake at dt {dt}");
        assert_eq!(c.lenses()[0].x, c.cell_bounds(0).x);
    }
}

#[test]
fn shake_ignores_bad_time_and_clear_stops_it() {
    let mut c = input(4, false);
    c.reject();
    c.step(0.05);
    let x = c.lenses()[0].x;
    assert_ne!(x, c.cell_bounds(0).x);
    for dt in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(c.step(dt), "{dt}");
        assert_eq!(c.lenses()[0].x, x, "{dt}");
    }
    // Input is accepted while shaking.
    assert_eq!(typed(&mut c, "4321"), ["4321"]);
    c.reject();
    assert!(c.step(0.3));
    assert!(!c.step(0.3));
    typed(&mut c, "12");
    c.reject();
    c.step(0.05);
    c.clear();
    assert!(!c.step(0.016));
    assert_eq!((c.code(), c.focused()), (String::new(), 0));
    assert_eq!(c.lenses()[0].x, c.cell_bounds(0).x);
}

#[test]
fn debug_never_shows_the_code() {
    let (mut a, mut b) = (input(6, true), input(6, true));
    for (x, y) in [("1", "Z"), ("23456", "YXWVU")] {
        typed(&mut a, x);
        typed(&mut b, y);
        assert_ne!(a.code(), b.code());
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
        assert_eq!(format!("{a:#?}"), format!("{b:#?}"));
    }
}

/// The editing rules written again from the spec, `_` for an empty box.
struct Model {
    cells: Vec<char>,
    at: usize,
    letters: bool,
}

impl Model {
    fn allowed(&self, c: char) -> bool {
        "0123456789".contains(c)
            || (self.letters && "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ".contains(c))
    }

    fn full(&self) -> Option<String> {
        (!self.cells.contains(&'_')).then(|| self.cells.iter().collect())
    }

    fn put(&mut self, i: usize, c: char) {
        self.cells[i] = c.to_ascii_uppercase();
    }

    fn key(&mut self, key: KeyCode) -> Option<String> {
        let (before, last) = (self.full(), self.cells.len() - 1);
        match key {
            Char(c) if self.allowed(c) => {
                self.put(self.at, c);
                self.at = last.min(self.at + 1);
            }
            Backspace => {
                if self.cells[self.at] == '_' && self.at > 0 {
                    self.at -= 1;
                }
                self.cells[self.at] = '_';
            }
            Delete => self.cells[self.at] = '_',
            Left if self.at > 0 => self.at -= 1,
            Right => self.at = last.min(self.at + 1),
            Home => self.at = 0,
            End => self.at = last,
            _ => {}
        }
        self.full().filter(|now| before.as_ref() != Some(now))
    }

    fn paste(&mut self, text: &str) -> Option<String> {
        let (before, len) = (self.full(), self.cells.len());
        let kept: Vec<char> = text.chars().filter(|c| !" -\t\r\n".contains(*c)).collect();
        if kept.is_empty() || kept.iter().any(|&c| !self.allowed(c)) {
            return None;
        }
        let mut i = if kept.len() >= len { 0 } else { self.at };
        for c in kept {
            if i < len {
                self.put(i, c);
                i += 1;
            }
        }
        self.at = i.min(len - 1);
        self.full().filter(|now| before.as_ref() != Some(now))
    }
}

#[test]
fn random_sessions_match_the_spec_rules() {
    let pressed = [
        Char('1'),
        Char('2'),
        Char('a'),
        Char('A'),
        Char('?'),
        Backspace,
        Delete,
        Left,
        Right,
        Home,
        End,
        Space,
        Enter,
    ];
    let pasted = [
        "",
        "1",
        "12",
        "a2",
        "21 ",
        "1-2-1\r\n",
        "111222111222111",
        "1?",
        "2222222222222?",
        "\t- ",
    ];
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let mut submitted = 0;
    for session in 0..6000 {
        let (digits, letters) = (1 + session % 6, session % 12 < 6);
        let mut c = input(digits, letters);
        let mut model = Model {
            cells: vec!['_'; digits],
            at: 0,
            letters,
        };
        let mut log = Vec::new();
        for _ in 0..40 {
            let op = next(pressed.len() + pasted.len() + 1);
            let (got, want) = if let Some(&key) = pressed.get(op) {
                log.push(format!("{key:?}"));
                (c.on_key(key), model.key(key))
            } else if let Some(&text) = pasted.get(op - pressed.len()) {
                log.push(format!("{text:?}"));
                (c.paste(text), model.paste(text))
            } else {
                log.push("clear".into());
                c.clear();
                model.cells.fill('_');
                model.at = 0;
                (None, None)
            };
            submitted += usize::from(want.is_some());
            let context = format!("digits {digits} letters {letters}: {log:?}");
            assert_eq!(got, want, "{context}");
            assert_eq!(
                boxes(&c),
                model.cells.iter().collect::<String>(),
                "{context}"
            );
            assert_eq!(c.focused(), model.at, "{context}");
        }
    }
    assert!(submitted > 1000, "only {submitted} codes were completed");
}

#[test]
fn every_character_there_is() {
    let (mut dropped, mut refused) = (0, 0);
    for ch in '\0'..=char::MAX {
        if ch.is_ascii_alphanumeric() {
            continue;
        }
        let mut c = input(4, true);
        assert_eq!(c.on_key(Char(ch)), None);
        assert_eq!(c.code(), "", "typed {ch:?}");
        // Dropped characters leave the rest to fill the boxes, others refuse all.
        let code = c.paste(&format!("{ch}ab{ch}cd{ch}"));
        match code {
            Some(code) => {
                assert_eq!(code, "ABCD", "{ch:?}");
                dropped += 1;
            }
            None => {
                assert_eq!(c.code(), "", "pasted {ch:?}");
                refused += 1;
            }
        }
        let blank = ch == '-'
            || "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}"
                .contains(ch)
            || ('\u{2000}'..='\u{200a}').contains(&ch);
        assert_eq!(c.code() == "ABCD", blank, "{ch:?}");
    }
    // 25 kinds of whitespace and the hyphen.
    assert_eq!(dropped, 26);
    assert_eq!(dropped + refused, 0x11_0000 - 0x800 - 62);
}

#[test]
fn no_lens_shakes_further_than_8_px_out_of_any_bounds() {
    let mut frames = 0;
    for width in [0.0, 0.5, 1.0, 7.0, 12.0, 100.0, 1000.0] {
        for height in [0.0, 1.0, 48.0] {
            for digits in [1, 2, 6, 12] {
                for dt in [0.0005, 0.004, 1.0 / 144.0, 1.0 / 30.0, 0.07] {
                    let outer = UiRect::new(100.0, 100.0, width, height);
                    let mut c = GlassCodeInput::new(outer, digits, false);
                    c.reject();
                    let mut time = 0.0;
                    while c.step(dt) {
                        time += dt;
                        assert!(time < 0.5);
                        for l in c.lenses() {
                            let context = format!("{outer:?} {digits} at {time}: {l:?}");
                            assert!(l.x >= outer.x - 8.0, "{context}");
                            assert!(l.x + l.width <= outer.x + width + 8.0, "{context}");
                            assert!(l.y >= outer.y - 8.0, "{context}");
                            assert!(l.y + l.height <= outer.y + height + 8.0, "{context}");
                        }
                        frames += 1;
                    }
                }
            }
        }
    }
    assert!(frames > 10_000, "{frames}");
}
