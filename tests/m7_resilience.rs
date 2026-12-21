use vitrum::components::UiRect;
use vitrum::{
    Easing, GlassEngine, GlassPreset, HitRegionMap, LookParams, LookTransition, MonitorSnapshot,
    MonitorTracker, PresetRegistry, ScreenRect, Tween, mix_srgb_oklab,
};

#[test]
fn m7_transitions_color_presets_monitor_and_hit_regions_work_together() {
    let mut reg = PresetRegistry::with_builtins();
    reg.register_from_config("zen", "preset = \"frosted\"\ntint = 0.25\n");
    let zen = reg.get("zen").expect("zen preset");

    let mut tr = LookTransition::new(LookParams::from_preset(GlassPreset::Liquid));
    tr.transition_to(zen);
    for _ in 0..120 {
        tr.step(1.0 / 60.0);
    }
    assert_eq!(tr.current(), zen);

    let mid = mix_srgb_oklab([0.1, 0.2, 0.9], [0.9, 0.2, 0.1], 0.5);
    assert!(mid.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));

    let mut tw = Tween::new(0.0, 1.0, 0.2, Easing::EaseOutExpo);
    tw.step(0.2);
    assert!(tw.is_done());

    let mut mon = MonitorTracker::default();
    let s1 = MonitorSnapshot {
        handle: 10,
        rect: ScreenRect::from_xywh(0, 0, 1920, 1080),
    };
    let s2 = MonitorSnapshot {
        handle: 20,
        rect: ScreenRect::from_xywh(1920, 0, 2560, 1440),
    };
    assert!(!mon.update(s1));
    assert!(mon.update(s2));

    let mut hits = HitRegionMap::new();
    hits.push(1u32, UiRect::new(0.0, 0.0, 200.0, 200.0), 12.0, 1);
    hits.push(2u32, UiRect::new(20.0, 20.0, 80.0, 80.0), 12.0, 5);
    assert_eq!(hits.hit_test(40.0, 40.0), Some(&2));

    let engine = GlassEngine::default();
    engine.transition_preset(GlassPreset::Frosted);
    engine.set_vibrancy(0.5);
    drop(engine);
}

#[test]
fn m7_engine_detach_unknown_hwnd_is_noop() {
    let engine = GlassEngine::default();
    let bogus = vitrum::Hwnd::new(0x7FFF_0099).expect("non-zero");
    engine.detach(bogus);
    assert_eq!(engine.status(bogus), None);
}
