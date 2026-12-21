use vitrum::components::{
    CommandKey, DrawerEdge, GlassAccordion, GlassBreadcrumb, GlassChipGroup, GlassCommandBar,
    GlassDrawer, GlassFab, GlassMediaCard, GlassModal, GlassProgress, GlassSidebar, GlassSplitPane,
    GlassStepper, PointerEvent, SidebarMode, UiRect,
};

#[test]
fn m8_extended_components_compose_cleanly_without_panics() {
    let vp = UiRect::new(0.0, 0.0, 1280.0, 720.0);

    let mut sb = GlassSidebar::new(0.0, 0.0, 720.0, 48.0, 220.0);
    sb.toggle();
    sb.step(0.1);
    assert!(sb.lens_spec().is_some());
    sb.set_mode(SidebarMode::Compact);

    let mut modal = GlassModal::new(vp, 400.0, 240.0, 20.0);
    modal.set_open(true);
    modal.step(0.1);
    assert!(modal.lens_spec().is_some());

    let mut drawer = GlassDrawer::new(vp, DrawerEdge::Left, 240.0);
    drawer.set_open(true);
    drawer.step(0.1);
    assert!(drawer.lens_spec().is_some());

    let mut prog = GlassProgress::new(UiRect::new(20.0, 20.0, 200.0, 12.0), 0.4);
    prog.step(0.1);
    assert!(prog.fill_lens().is_some());

    let mut acc = GlassAccordion::new(0.0, 0.0, 200.0, 4.0, true, &[(32.0, 60.0)]);
    acc.toggle(0);
    acc.step(0.1);
    assert_eq!(acc.section_rects().len(), 1);

    let mut bc = GlassBreadcrumb::new(0.0, 0.0, 28.0, 8.0, &[40.0, 60.0]);
    bc.on_pointer(PointerEvent::Move { x: 20.0, y: 14.0 });
    bc.step(0.1);
    assert!(bc.hover_lens().is_some());

    let mut fab = GlassFab::new(100.0, 200.0, 48.0, 2);
    fab.toggle();
    fab.step(0.1);
    assert!(fab.is_expanded());

    let mut chips = GlassChipGroup::new(0.0, 0.0, 28.0, 6.0, &[50.0, 50.0], true);
    chips.toggle(0);
    assert_eq!(chips.selected_lenses().len(), 1);

    let mut st = GlassStepper::new(UiRect::new(0.0, 0.0, 80.0, 28.0), 1, 0, 5, 1);
    assert_eq!(
        st.on_pointer(PointerEvent::Down { x: 60.0, y: 14.0 }),
        Some(2)
    );

    let mut split = GlassSplitPane::new(vp, 0.5);
    split.on_pointer(PointerEvent::Move { x: 640.0, y: 360.0 });
    split.step(0.1);
    assert!(split.handle_lens().is_some());

    let player = GlassMediaCard::new(UiRect::new(20.0, 20.0, 300.0, 110.0));
    assert_eq!(player.lenses().len(), 2);

    let mut cmd = GlassCommandBar::new(200.0, 100.0, 400.0, 44.0, 32.0, 3);
    assert_eq!(cmd.on_key(CommandKey::Enter), Some(0));
}
