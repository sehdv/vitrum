//! Caret, selection and undo of the pill input.

use vitrum::KeyCode::{self, Backspace, Char, Delete, End, Enter, Escape, Home, Left, Right};
use vitrum::components::{GlassPillInput, PointerEvent, UiRect};
use vitrum::{Modifiers, TextEvent};

const NONE: Modifiers = Modifiers::NONE;
const CTRL: Modifiers = Modifiers::CTRL;
const CTRL_SHIFT: Modifiers = Modifiers::CTRL_SHIFT;
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ..Modifiers::NONE
};
const FAMILY: &str = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";

fn pill(max: usize) -> GlassPillInput {
    GlassPillInput::new(UiRect::new(20.0, 20.0, 240.0, 38.0), max)
}

fn focused(text: &str, max: usize) -> GlassPillInput {
    let mut p = pill(max);
    p.set_focused(true);
    if !text.is_empty() {
        assert!(p.insert(text));
    }
    p
}

/// Everything about the text that a refused call must leave alone.
fn state(p: &GlassPillInput) -> (String, usize, std::ops::Range<usize>) {
    (p.text().to_owned(), p.edit().caret(), p.edit().selection())
}

#[test]
fn typing_at_the_end_matches_a_plain_vec_of_chars() {
    for max in [0, 1, 4, 9] {
        let mut p = pill(max);
        assert!(!p.push_char('a'));
        assert!(!p.backspace());
        p.set_focused(true);
        let mut model: Vec<char> = Vec::new();
        let mut seed = 7u32;
        for _ in 0..600 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let pick = (seed >> 16) as usize % 8;
            let ch = ['a', ' ', '\u{e9}', '\u{1F600}', '\n', '\r', '\t', '\0'][pick];
            if (seed >> 8) % 3 == 0 {
                assert_eq!(p.backspace(), model.pop().is_some());
            } else {
                let fits = !ch.is_control() && model.len() < max.max(1);
                if fits {
                    model.push(ch);
                }
                assert_eq!(p.push_char(ch), fits, "max {max}, {ch:?}");
            }
            assert_eq!(p.text(), model.iter().collect::<String>());
            assert_eq!(p.edit().caret(), p.text().len());
        }
    }
}

#[test]
fn edits_act_at_the_caret_and_on_the_selection() {
    // (start, keys, then push_char or backspace, result)
    type Case<'a> = (&'a str, &'a [(Modifiers, KeyCode)], Option<char>, &'a str);
    let cases: &[Case] = &[
        ("abc", &[(NONE, Left)], Some('x'), "abxc"),
        ("abc", &[(NONE, Left)], None, "ac"),
        ("abc", &[(NONE, Home)], Some('x'), "xabc"),
        ("abc", &[(NONE, Home)], None, "abc"),
        ("abc", &[(SHIFT, Left), (SHIFT, Left)], Some('x'), "ax"),
        ("abc", &[(SHIFT, Home)], None, ""),
        ("abc", &[(CTRL, Char('a'))], Some('x'), "x"),
        ("one two", &[(CTRL_SHIFT, Left)], Some('x'), "one x"),
        ("ae\u{301}", &[], None, "a"),
        ("e\u{301}b", &[(NONE, Left)], None, "b"),
    ];
    for &(start, keys, ch, want) in cases {
        let mut p = focused(start, 32);
        for &(mods, key) in keys {
            assert_eq!(p.on_key(mods, key), TextEvent::Moved, "{start:?} {key:?}");
        }
        match ch {
            Some(ch) => assert!(p.push_char(ch)),
            None => assert_eq!(p.backspace(), start != want, "{start:?}"),
        }
        assert_eq!(p.text(), want, "{start:?} {keys:?}");
        assert!(p.text().is_char_boundary(p.edit().caret()));
    }
    let mut p = focused(FAMILY, 32);
    assert!(p.backspace());
    assert_eq!(p.text(), "");
}

#[test]
fn insert_replaces_cuts_at_the_limit_and_flattens_newlines() {
    // (start, max, Home presses, inserted, taken, result)
    let cases = [
        ("", 8, false, "a\r\nb\nc", true, "a b c"),
        ("ad", 8, true, "bc", true, "bcad"),
        ("ab", 4, false, "cdef", true, "abcd"),
        ("abcd", 4, false, "e", false, "abcd"),
        ("ab", 4, false, "", false, "ab"),
        ("ab", 8, false, "\t\0", false, "ab"),
        ("ab", 4, false, FAMILY, false, "ab"),
    ];
    for (start, max, home, text, taken, want) in cases {
        let mut p = focused(start, max);
        if home {
            p.on_key(NONE, Home);
        }
        assert_eq!(p.insert(text), taken, "{start:?} + {text:?}");
        assert_eq!(p.text(), want);
    }
    let mut p = focused("abcd", 4);
    p.on_key(SHIFT, Left);
    assert!(p.insert("xyz"));
    assert_eq!(p.text(), "abcx");
}

#[test]
fn keys_report_what_happened_and_undo_restores() {
    let mut p = focused("one two", 32);
    assert_eq!(p.on_key(CTRL_SHIFT, Left), TextEvent::Moved);
    assert!(p.push_char('x'));
    assert_eq!(p.text(), "one x");
    assert_eq!(p.on_key(CTRL, Char('z')), TextEvent::Edited);
    assert_eq!((p.text(), p.edit().selected()), ("one two", "two"));
    assert_eq!(p.on_key(CTRL, Char('y')), TextEvent::Edited);
    assert_eq!(p.text(), "one x");

    let mut p = focused("", 32);
    assert!("abc".chars().all(|c| p.push_char(c)));
    assert_eq!(p.on_key(CTRL, Char('z')), TextEvent::Edited);
    assert_eq!(p.text(), "", "a run of typing is one step");

    let mut p = focused("ab", 32);
    let unused = [
        (NONE, Char('q')),
        (NONE, KeyCode::Space),
        (NONE, KeyCode::Tab),
        (NONE, Escape),
        (NONE, Enter),
        (CTRL, Char('x')),
        (CTRL, Char('c')),
        (CTRL, Char('v')),
        (NONE, Right),
        (NONE, Delete),
        (NONE, End),
    ];
    for (mods, key) in unused {
        assert_eq!(p.on_key(mods, key), TextEvent::Unchanged, "{key:?}");
        assert_eq!(state(&p), ("ab".to_owned(), 2, 2..2));
    }
}

#[test]
fn without_focus_nothing_changes() {
    let outside = PointerEvent::Down { x: 500.0, y: 500.0 };
    for by_click in [false, true] {
        let mut p = focused("one two", 32);
        p.on_key(CTRL_SHIFT, Left);
        if by_click {
            assert!(!p.on_pointer(outside));
        } else {
            p.set_focused(false);
        }
        let before = state(&p);
        for key in [
            Left,
            Right,
            Home,
            End,
            Backspace,
            Delete,
            Char('a'),
            Char('z'),
        ] {
            for mods in [NONE, SHIFT, CTRL] {
                assert_eq!(p.on_key(mods, key), TextEvent::Unchanged);
            }
        }
        assert!(!p.insert("x"));
        assert!(!p.push_char('x'));
        assert!(!p.backspace());
        assert_eq!(p.cut(), None);
        p.set_caret(0, false);
        p.select_word_at(0);
        assert_eq!(p.copy().as_deref(), Some("two"));
        assert_eq!(state(&p), before);
        p.set_focused(true);
        assert_eq!(p.on_key(CTRL, Char('z')), TextEvent::Edited);
        assert_eq!(p.text(), "", "history was kept");
    }
}

#[test]
fn copy_and_cut_return_the_selection() {
    let mut p = focused("abc", 32);
    assert_eq!((p.copy(), p.cut()), (None, None));
    p.on_key(SHIFT, Left);
    assert_eq!(p.copy().as_deref(), Some("c"));
    assert_eq!(p.text(), "abc");
    assert_eq!(p.cut().as_deref(), Some("c"));
    assert_eq!(p.text(), "ab");
    assert_eq!(p.on_key(CTRL, Char('z')), TextEvent::Edited);
    assert_eq!(p.text(), "abc");
}

#[test]
fn pointer_offsets_place_the_caret_and_select_words() {
    let mut p = focused("one two", 32);
    p.set_caret(1, false);
    assert_eq!(state(&p).2, 1..1);
    p.set_caret(5, true);
    assert_eq!((p.edit().caret(), p.edit().selection()), (5, 1..5));
    p.select_word_at(5);
    assert_eq!(p.edit().selected(), "two");
    p.set_caret(999, false);
    assert_eq!(state(&p).2, 7..7);
    let mut p = focused("e\u{301}", 32);
    p.set_caret(1, false);
    assert_eq!(p.edit().caret(), 0, "offsets snap to unit borders");
}

#[test]
fn the_caret_shows_at_once_only_after_a_move_or_edit() {
    type Act = fn(&mut GlassPillInput);
    let changes: [Act; 11] = [
        |p| assert_eq!(p.on_key(NONE, Left), TextEvent::Moved),
        |p| assert_eq!(p.on_key(NONE, Backspace), TextEvent::Edited),
        |p| assert_eq!(p.on_key(CTRL, Char('z')), TextEvent::Edited),
        |p| assert!(p.push_char('x')),
        |p| assert!(p.backspace()),
        |p| assert!(p.insert("x")),
        |p| assert!(p.cut().is_some()),
        |p| p.set_caret(0, false),
        |p| p.set_caret(0, true),
        |p| p.select_word_at(0),
        |p| p.set_focused(true),
    ];
    let keeps: [Act; 6] = [
        |p| assert_eq!(p.on_key(NONE, Escape), TextEvent::Unchanged),
        |p| assert!(!p.insert("")),
        |p| assert!(!p.push_char('\n')),
        |p| assert!(p.copy().is_some()),
        |p| p.set_caret(p.edit().caret(), true),
        |p| p.select_word_at(8),
    ];
    // The text "one two three", with "three" selected, in the hidden half.
    let hidden = || {
        let mut p = focused("one two three", 32);
        p.on_key(CTRL_SHIFT, Left);
        p.step(0.25);
        p.step(0.25);
        p.step(0.1);
        assert!(!p.caret_visible());
        p
    };
    for (i, act) in changes.iter().enumerate().take(10) {
        let mut p = hidden();
        act(&mut p);
        assert!(p.caret_visible(), "change {i}");
    }
    // Focusing a focused pill again is not a change.
    let mut p = hidden();
    changes[10](&mut p);
    assert!(!p.caret_visible());
    for (i, act) in keeps.iter().enumerate() {
        let mut p = hidden();
        if i == 5 {
            p.select_word_at(8);
            p.step(0.25);
            p.step(0.25);
            p.step(0.1);
        }
        act(&mut p);
        assert!(!p.caret_visible(), "keep {i}");
    }
}

#[test]
fn focus_lens_and_step_stay_as_they_were() {
    let mut p = pill(8);
    assert!(!p.step(0.1));
    let at = |x, y| PointerEvent::Down { x, y };
    assert!(p.on_pointer(at(39.0, 39.0)));
    assert!(
        !p.on_pointer(at(20.0, 20.0)),
        "the capsule corner is outside"
    );
    assert!(p.on_pointer(at(140.0, 21.0)));
    let before = p.lens();
    assert!(p.insert("text"));
    assert_eq!(p.lens(), before);
    for _ in 0..40 {
        assert!(p.step(0.1));
    }
    let lit = p.lens();
    assert!((lit.rim_boost - 1.8).abs() < 0.01 && (lit.refraction_boost - 1.55).abs() < 0.01);
    assert_eq!(
        (lit.x, lit.y, lit.width, lit.height),
        (20.0, 20.0, 240.0, 38.0)
    );
    assert_eq!(lit.corner_radius, 19.0);
}

#[test]
fn random_sequences_keep_every_rule() {
    const CHARS: [char; 10] = [
        'a',
        ' ',
        '.',
        '\u{e9}',
        '\u{301}',
        '\u{200D}',
        '\u{1F600}',
        '\n',
        '\r',
        '\t',
    ];
    const PIECES: [&str; 8] = [
        "a", " ", "x.y z", "e\u{301}", FAMILY, "\u{200D}", "a\r\nb\t", "",
    ];
    const KEYS: [KeyCode; 12] = [
        Left,
        Right,
        Home,
        End,
        Backspace,
        Delete,
        Enter,
        Escape,
        Char('a'),
        Char('z'),
        Char('y'),
        Char('x'),
    ];
    let mods = [NONE, SHIFT, CTRL, CTRL_SHIFT];
    let mut ran = 0;
    for run in 0..400u64 {
        let max: usize = [0, 1, 5, 40][run as usize % 4];
        let mut seed = run;
        let mut next = move |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % n
        };
        let mut p = pill(max);
        for step in 0..90 {
            let has_focus = next(5) != 0;
            p.set_focused(false);
            p.set_focused(has_focus);
            // Into the hidden half of the blink.
            p.step(0.25);
            p.step(0.25);
            p.step(0.1);
            let before = state(&p);
            let reported = match next(7) {
                0 => p.push_char(CHARS[next(CHARS.len())]),
                1 => p.backspace(),
                2 => p.insert(PIECES[next(PIECES.len())]),
                3 => p.cut().is_some(),
                4 => p.on_key(mods[next(4)], KEYS[next(KEYS.len())]) != TextEvent::Unchanged,
                5 => {
                    let at = next(p.text().len() + 3);
                    let extend = next(2) == 0;
                    p.set_caret(at, extend);
                    state(&p) != before
                }
                _ => {
                    let at = next(p.text().len() + 3);
                    p.select_word_at(at);
                    state(&p) != before
                }
            };
            let case = format!("run {run} step {step}");
            assert!(has_focus || !reported, "{case}");
            assert_eq!(p.caret_visible(), reported, "{case}");
            if !reported {
                assert_eq!(state(&p), before, "{case}");
            }
            let (text, caret, selection) = state(&p);
            assert!(text.chars().count() <= max.max(1), "{case}: {text:?}");
            assert!(!text.chars().any(char::is_control), "{case}: {text:?}");
            assert!(text.is_char_boundary(selection.start), "{case}");
            assert!(text.is_char_boundary(selection.end), "{case}");
            assert!(caret == selection.start || caret == selection.end, "{case}");
        }
        // Fewer changes than the history holds, so undo reaches the empty start.
        p.set_focused(true);
        let last = p.text().to_owned();
        let mut undone = 0;
        while p.on_key(CTRL, Char('z')) == TextEvent::Edited {
            undone += 1;
        }
        assert_eq!(p.text(), "", "run {run}");
        for _ in 0..undone {
            assert_eq!(p.on_key(CTRL, Char('y')), TextEvent::Edited, "run {run}");
        }
        assert_eq!(p.text(), last, "run {run}");
        ran += 1;
    }
    assert_eq!(ran, 400);
}
