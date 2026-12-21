//! Integration tests for Milestone 9: layout engine, themes, keybindings, interop, and 10 new widgets.

use std::num::NonZeroIsize;

use vitrum::components::{
    GlassAvatarRing, GlassColorSwatch, GlassContextBar, GlassNotificationStack, GlassRadialMenu,
    GlassRangeSlider, GlassSheetTabs, GlassStatusBar, GlassTabStrip, GlassVolumeHud, PointerEvent,
    PresenceState, StatusSlot, TabStripEvent, UiRect,
};
use vitrum::{
    BackdropReading, CrossAlign, GlassTheme, HasRawHwnd, Hwnd, KeyCode, Modifiers, Shortcut,
    ShortcutRegistry, StackAxis, layout_stack,
};

#[test]
fn layout_theme_keybind_and_interop_work_together() {
    let rects = layout_stack(
        UiRect::new(0.0, 0.0, 400.0, 48.0),
        StackAxis::Horizontal,
        CrossAlign::Center,
        0.0,
        8.0,
        &[(100.0, 32.0), (120.0, 32.0)],
    );
    assert_eq!(rects.len(), 2);
    assert!((rects[1].x - 108.0).abs() < 1e-4);

    let theme = GlassTheme::dark_frosted();
    let opts = theme.to_options();
    assert!(opts.look.frost > 0.3);
    let dark_reading = BackdropReading {
        luma: 0.2,
        dominant_rgb: [0.1, 0.1, 0.15],
        prefers_light_ui: false,
    };
    assert!(theme.palette_for(dark_reading).text_primary[0] > 0.8);

    let mut reg = ShortcutRegistry::new();
    let sc = Shortcut::new(Modifiers::CTRL_SHIFT, KeyCode::Char('F'));
    reg.bind(sc, "toggle_frost");
    assert_eq!(
        reg.resolve(Modifiers::CTRL_SHIFT, KeyCode::Char('f')),
        Some(&"toggle_frost")
    );

    let nz = NonZeroIsize::new(0x1234).unwrap();
    assert_eq!(nz.raw_hwnd(), Some(Hwnd(0x1234)));
}

#[test]
fn all_m9_widgets_respond_to_pointer_and_emit_lenses() {
    let mut ctx = GlassContextBar::new(3);
    ctx.show_above(
        UiRect::new(100.0, 120.0, 80.0, 20.0),
        160.0,
        36.0,
        UiRect::new(0.0, 0.0, 800.0, 600.0),
    );
    ctx.step(0.15);
    assert!(ctx.bar_lens().is_some());

    let mut hud = GlassVolumeHud::new(UiRect::new(300.0, 20.0, 44.0, 180.0), 0.5);
    hud.set_level(0.7, 1.5);
    hud.step(0.1);
    assert!(hud.pill_lens().is_some());

    let mut tabs = GlassTabStrip::new(UiRect::new(0.0, 0.0, 500.0, 36.0), 2, 160.0);
    assert_eq!(tabs.add_tab(), 2);
    assert_eq!(
        tabs.on_pointer(PointerEvent::Down { x: 40.0, y: 18.0 }),
        Some(TabStripEvent::Selected(0))
    );

    let mut status = GlassStatusBar::new(UiRect::new(0.0, 0.0, 600.0, 32.0));
    status.push_pill(StatusSlot::Left, 80.0);
    assert_eq!(
        status.on_pointer(PointerEvent::Down { x: 30.0, y: 16.0 }),
        Some(0)
    );

    let mut avatar = GlassAvatarRing::new(50.0, 50.0, 20.0);
    avatar.set_presence(PresenceState::Online);
    assert!(avatar.lens().width > 0.0);

    let swatch = GlassColorSwatch::new([0.0, 0.0], 24.0, 8.0, vec![[1.0, 0.0, 0.0]]);
    assert_eq!(swatch.selected().0, 0);
    assert!(swatch.selection_lens().width > 24.0);

    let range = GlassRangeSlider::new(UiRect::new(0.0, 0.0, 200.0, 10.0), 0.25, 0.75, 0.1);
    assert_eq!(range.thumb_lenses().len(), 2);

    let mut notifs = GlassNotificationStack::new([10.0, 10.0], 280.0, 56.0, 4);
    notifs.push(3.0);
    notifs.step(0.1);
    assert_eq!(notifs.lenses().len(), 1);

    let mut radial = GlassRadialMenu::new(20.0, 90.0, 6);
    radial.open_at(200.0, 200.0);
    radial.step(0.15);
    assert!(!radial.lenses().is_empty());

    let mut rail = GlassSheetTabs::new(UiRect::new(0.0, 0.0, 160.0, 180.0), 34.0, 6.0, 3);
    rail.select(1);
    rail.step(0.1);
    assert!(rail.active_lens().y > 0.0);
}
