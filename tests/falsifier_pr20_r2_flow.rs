//! Regression guard for a look on its way from text through the registry and a transition to the GPU.
#![allow(warnings, clippy::all)]

use vitrum::{
    LookParams, LookTransition, PresetRegistry, SurfaceRelief, SystemGlassPrefs,
    effective_look_for_prefs, format_look_config,
};

fn prefs(high_contrast: bool, transparency_enabled: bool) -> SystemGlassPrefs {
    SystemGlassPrefs {
        apps_use_light_theme: false,
        transparency_enabled,
        high_contrast,
        animations_enabled: true,
        accent_rgb: None,
    }
}

/// Every built-in look after a trip through its text form, stored under its own name again.
fn looks() -> Vec<(String, LookParams)> {
    let mut registry = PresetRegistry::with_builtins();
    let names: Vec<String> = registry.names().iter().map(|n| n.to_string()).collect();
    names
        .into_iter()
        .map(|name| {
            let built_in = registry.get(&name).expect("built-in");
            registry.register_from_config(&name, &format_look_config(&built_in));
            let stored = registry.get(&name).expect("stored");
            assert_eq!(
                stored.surface.to_gpu(),
                built_in.surface.to_gpu(),
                "relief of {name}"
            );
            (name, stored)
        })
        .collect()
}

#[test]
fn keeps_every_preset_change_free_of_relief_jumps() {
    let looks = looks();
    assert_eq!(looks.len(), 23);
    let flat = SurfaceRelief::SMOOTH.to_gpu();
    let (mut pairs, mut swaps) = (0, 0);
    for (from_name, from) in &looks {
        for (to_name, to) in &looks {
            let name = format!("{from_name} to {to_name}");
            let mut transition = LookTransition::new(*from);
            transition.transition_to(*to);
            let mut last = transition.current().surface.to_gpu();
            assert_eq!(last, from.surface.to_gpu(), "{name}: start");
            let mut steps = 0;
            while transition.is_active() {
                transition.step(0.001);
                let look = transition.current();
                let now = look.surface.to_gpu();
                assert!(
                    (now[2] - last[2]).abs() <= 0.03,
                    "{name} step {steps}: {last:?} to {now:?}"
                );
                if now[0] != last[0] {
                    assert!(
                        now[2] <= 0.03 && last[2] <= 0.03,
                        "{name} step {steps}: {last:?} to {now:?}"
                    );
                    swaps += 1;
                }
                for (contrast, transparency) in [(true, true), (true, false), (false, false)] {
                    let shown = effective_look_for_prefs(look, prefs(contrast, transparency));
                    assert_eq!(shown.surface.to_gpu(), flat, "{name} step {steps}");
                }
                let shown = effective_look_for_prefs(look, prefs(false, true));
                assert_eq!(shown.surface.to_gpu(), now, "{name} step {steps}");
                last = now;
                steps += 1;
                assert!(steps < 100_000, "{name} never ends");
            }
            assert_eq!(transition.current(), *to, "{name}: end");
            pairs += 1;
        }
    }
    assert_eq!(pairs, 23 * 23);
    // At least one swap for every pair of different patterns.
    assert!(swaps >= 10 * 9 + 2 * 10 * 13, "only {swaps} swaps");
}
