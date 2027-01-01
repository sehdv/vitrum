//! Home, End, PageUp, PageDown and Delete bind and resolve like any other key.

use vitrum::{KeyCode, Modifiers, Shortcut, ShortcutRegistry};

const NEW: [KeyCode; 5] = [
    KeyCode::Home,
    KeyCode::End,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::Delete,
];

const OLD: [KeyCode; 10] = [
    KeyCode::Char('a'),
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::Space,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Backspace,
];

fn all_modifiers() -> impl Iterator<Item = Modifiers> {
    (0..16u8).map(|bits| Modifiers {
        ctrl: bits & 1 != 0,
        alt: bits & 2 != 0,
        shift: bits & 4 != 0,
        meta: bits & 8 != 0,
    })
}

#[test]
fn new_keys_resolve_only_under_their_own_modifiers() {
    for key in NEW {
        for bound in all_modifiers() {
            let mut reg = ShortcutRegistry::new();
            reg.bind(Shortcut::new(bound, key), "hit");
            for held in all_modifiers() {
                let expected = (held == bound).then_some(&"hit");
                assert_eq!(
                    reg.resolve(held, key),
                    expected,
                    "{key:?} {bound:?} {held:?}"
                );
            }
        }
    }
}

#[test]
fn every_key_keeps_its_own_action() {
    let keys: Vec<KeyCode> = OLD.into_iter().chain(NEW).collect();
    let mut reg = ShortcutRegistry::new();
    for mods in all_modifiers() {
        for (i, &key) in keys.iter().enumerate() {
            reg.bind(Shortcut::new(mods, key), (mods, i));
        }
    }
    for mods in all_modifiers() {
        for (i, &key) in keys.iter().enumerate() {
            assert_eq!(reg.resolve(mods, key), Some(&(mods, i)), "{key:?}");
            assert_eq!(keys.iter().filter(|&&other| other == key).count(), 1);
        }
    }
}

#[test]
fn normalization_leaves_new_keys_alone() {
    for key in NEW {
        assert_eq!(Shortcut::new(Modifiers::NONE, key).key, key);
    }
    let upper = Shortcut::new(Modifiers::NONE, KeyCode::Char('K'));
    assert_eq!(upper.key, KeyCode::Char('k'));
}
