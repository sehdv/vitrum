//! `GlassSelect::selected` gives the index that the label and the keys use.

use vitrum::KeyCode;
use vitrum::components::{GlassSelect, UiRect};

fn make(options: &[&str], selected: usize) -> GlassSelect {
    let options = options.iter().map(ToString::to_string).collect();
    GlassSelect::new(UiRect::new(0.0, 0.0, 160.0, 30.0), options, selected)
}

fn check(sel: &GlassSelect, want: usize, step: &str) {
    assert_eq!(sel.selected(), want, "{step}");
    assert_eq!(
        sel.selected_label(),
        sel.options()[sel.selected()],
        "{step}"
    );
}

#[test]
fn new_gives_the_clamped_index() {
    let abc: &[&str] = &["a", "b", "c"];
    for (options, selected, want) in [
        (abc, 0, 0),
        (abc, 1, 1),
        (abc, 2, 2),
        (abc, 3, 2),
        (abc, usize::MAX, 2),
        (&[], 0, 0),
        (&[], usize::MAX, 0),
    ] {
        check(
            &make(options, selected),
            want,
            &format!("{options:?} {selected}"),
        );
    }
}

#[test]
fn select_moves_only_to_an_index_in_range() {
    for (index, want) in [(0, 0), (2, 2), (3, 1), (usize::MAX, 1)] {
        let mut sel = make(&["a", "b", "c"], 1);
        sel.select(index);
        check(&sel, want, &format!("select {index}"));
    }
    let mut empty = make(&[], 0);
    empty.select(1);
    check(&empty, 0, "empty list");
}

#[test]
fn on_key_and_toggle_keep_the_getter_in_step() {
    let mut sel = make(&["apple", "banana", "cherry"], 0);
    for (key, want) in [
        (KeyCode::End, 0),  // closed: ignored
        (KeyCode::Down, 0), // opens
        (KeyCode::Down, 1),
        (KeyCode::End, 2),
        (KeyCode::Down, 2),
        (KeyCode::Home, 0),
        (KeyCode::Up, 0),
        (KeyCode::Char('C'), 2),
        (KeyCode::Char('z'), 2),
        (KeyCode::Escape, 0), // restores
        (KeyCode::Enter, 0),  // opens
        (KeyCode::Down, 1),
        (KeyCode::Space, 1), // closes and keeps
    ] {
        sel.on_key(key);
        check(&sel, want, &format!("{key:?}"));
    }
    sel.toggle_open();
    check(&sel, 1, "toggle open");
    sel.toggle_open();
    check(&sel, 1, "toggle shut");
}
