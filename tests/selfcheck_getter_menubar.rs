//! `GlassMenuBar` getters: `count` and `open_menu` tell what a screen reader node needs.

use vitrum::KeyCode::{self, Down, Enter, Escape, Left, Right, Up};
use vitrum::components::{GlassMenuBar, MenuItem, PointerEvent, UiRect};

#[derive(Debug, Clone, Copy)]
enum Act {
    Activate,
    Key(KeyCode),
    Pointer(PointerEvent),
}

const fn down(x: f32, y: f32) -> Act {
    Act::Pointer(PointerEvent::Down { x, y })
}

const fn over(x: f32, y: f32) -> Act {
    Act::Pointer(PointerEvent::Move { x, y })
}

fn screen() -> UiRect {
    UiRect::new(0.0, 0.0, 800.0, 600.0)
}

/// Menu `i` holds one action with id `i`.
fn bar(titles: u32, title_width: f32, bounds: UiRect, size: f32) -> GlassMenuBar {
    let menus = (0..titles)
        .map(|id| {
            let item = MenuItem::Action {
                id,
                label: "i".into(),
                enabled: true,
            };
            (format!("m{id}"), title_width, vec![item])
        })
        .collect();
    GlassMenuBar::new(bounds, menus, size, size)
}

fn run(bar: &mut GlassMenuBar, act: Act) {
    match act {
        Act::Activate => bar.activate(),
        Act::Key(key) => {
            bar.on_key(key, screen());
        }
        Act::Pointer(event) => {
            bar.on_pointer(event, screen());
        }
    }
}

/// The id of the only item of the menu `open_menu` returns.
fn open_id(bar: &GlassMenuBar) -> Option<u32> {
    let menu = bar.open_menu()?;
    assert!(menu.is_open());
    match menu.panels()[0].items {
        [MenuItem::Action { id, .. }] => Some(*id),
        ref other => panic!("unexpected items {other:?}"),
    }
}

fn check(bar: &GlassMenuBar, titles: usize, open: Option<u32>, context: &str) {
    assert_eq!(bar.count(), titles, "{context}");
    assert_eq!(open_id(bar), open, "{context}");
    assert_eq!(bar.open_index(), open.map(|id| id as usize), "{context}");
}

#[test]
fn getters_follow_keys_and_pointer() {
    // Titles at x 0, 60 and 120, each 60 wide; panels hang below y 30.
    let cases: &[(&[Act], Option<u32>)] = &[
        (&[], None),
        (&[Act::Activate], None),
        (&[Act::Activate, Act::Key(Right)], None),
        (&[Act::Key(Down)], None),
        (&[Act::Activate, Act::Key(Down)], Some(0)),
        (&[Act::Activate, Act::Key(Enter)], Some(0)),
        (&[Act::Activate, Act::Key(Up)], Some(0)),
        (&[Act::Activate, Act::Key(Down), Act::Key(Right)], Some(1)),
        (&[Act::Activate, Act::Key(Down), Act::Key(Left)], Some(2)),
        (&[Act::Activate, Act::Key(Down), Act::Key(Escape)], None),
        (&[Act::Activate, Act::Key(Down), Act::Key(Enter)], None),
        (&[Act::Activate, Act::Key(Down), Act::Activate], None),
        (&[down(70.0, 10.0)], Some(1)),
        (&[down(70.0, 10.0), over(130.0, 10.0)], Some(2)),
        (&[over(130.0, 10.0)], None),
        (&[down(70.0, 10.0), down(70.0, 10.0)], None),
        (&[down(70.0, 10.0), down(700.0, 500.0)], None),
        (
            &[down(70.0, 10.0), Act::Pointer(PointerEvent::Leave)],
            Some(1),
        ),
        (&[down(f32::NAN, 10.0)], None),
    ];
    for (acts, open) in cases {
        let mut b = bar(3, 60.0, UiRect::new(0.0, 0.0, 400.0, 30.0), 30.0);
        for &act in *acts {
            run(&mut b, act);
        }
        check(&b, 3, *open, &format!("{acts:?}"));
    }
}

#[test]
fn hostile_sizes_and_empty_bars() {
    let sizes = [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MAX];
    for size in sizes {
        for titles in [0, 1, 3] {
            let bounds = UiRect::new(size, size, size, size);
            let mut b = bar(titles, size, bounds, size);
            let count = titles as usize;
            let context = format!("{titles} titles of size {size}");
            check(&b, count, None, &context);
            run(&mut b, Act::Activate);
            run(&mut b, Act::Key(Down));
            check(&b, count, (titles > 0).then_some(0), &context);
            run(&mut b, Act::Key(Escape));
            check(&b, count, None, &context);
        }
    }
}
