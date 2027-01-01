//! Integration tests for Milestone 12: PBR optical primitives, updated shader precompilation,
//! and the 23 built-in glass presets.

use vitrum::{
    GlassPreset, LookParams, PresetRegistry, beer_lambert_transmittance, fresnel_schlick,
    ior_to_f0, parse_look_config,
};

#[test]
fn m12_pbr_optics_and_builtin_presets_work_together() {
    assert!((ior_to_f0(1.5) - 0.04).abs() < 1e-5);
    assert!(fresnel_schlick(0.1, 1.5) > fresnel_schlick(0.9, 1.5));

    let trans = beer_lambert_transmittance([0.1, 0.3, 0.6], 1.5);
    assert!(trans[0] > trans[1] && trans[1] > trans[2]);

    let reg = PresetRegistry::with_builtins();
    assert_eq!(reg.names().len(), 23);
    for name in ["vision_glass", "midnight_smoke", "aurora", "warm_amber"] {
        assert!(reg.get(name).is_some(), "missing preset {name}");
    }

    assert_eq!(
        parse_look_config("preset = \"aurora\""),
        LookParams::from_preset(GlassPreset::Aurora)
    );
}
