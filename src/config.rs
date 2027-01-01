//! Zero-dependency key=value / TOML-compatible serializer and parser for [`LookParams`].

use crate::look::{GlassPreset, LookParams, ToneMode};
use crate::surface::GlassPattern;

/// Serializes [`LookParams`] into a human-readable `key = value` configuration block.
#[must_use]
pub fn format_look_config(look: &LookParams) -> String {
    let tone = match look.tone {
        ToneMode::Dark => "dark",
        ToneMode::Light => "light",
        ToneMode::Auto => "auto",
    };
    let mut out = format!(
        "frost = {:.3}\ntint = {:.3}\nrefraction = {:.3}\ndispersion = {:.3}\nsaturation = {:.3}\nrim_light = {:.3}\ngrain = {:.3}\ntone = \"{tone}\"\n",
        look.frost,
        look.tint,
        look.refraction,
        look.dispersion,
        look.saturation,
        look.rim_light,
        look.grain,
    );
    if let Some([r, g, b]) = look.tint_color {
        out.push_str(&format!("tint_color = [{r:.3}, {g:.3}, {b:.3}]\n"));
    }
    let surface = look.surface;
    if surface.pattern != GlassPattern::Smooth {
        out.push_str(&format!(
            "pattern = \"{}\"\npattern_scale = {:.3}\npattern_depth = {:.3}\npattern_angle = {:.3}\n",
            surface.pattern.name(),
            surface.scale_px,
            surface.depth,
            surface.angle_deg,
        ));
    }
    out
}

/// Parses a `key = value` / TOML-style configuration string into [`LookParams`].
///
/// Supports an optional `preset = "name"` base key, naming any [`GlassPreset`] in snake_case or
/// without underscores, followed by per-field overrides. The relief keys are `pattern` (a
/// [`GlassPattern::name`]), `pattern_scale`, `pattern_depth` and `pattern_angle`.
/// Unknown keys and comments (`#`) are ignored cleanly.
#[must_use]
pub fn parse_look_config(text: &str) -> LookParams {
    let mut look = LookParams::default();
    for raw_line in text.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"');
        match key {
            "preset" => {
                if let Some(p) = parse_preset(val) {
                    look = LookParams::from_preset(p);
                }
            }
            "frost" => parse_f32(val, &mut look.frost),
            "tint" => parse_f32(val, &mut look.tint),
            "refraction" => parse_f32(val, &mut look.refraction),
            "dispersion" => parse_f32(val, &mut look.dispersion),
            "saturation" => parse_f32(val, &mut look.saturation),
            "rim_light" => parse_f32(val, &mut look.rim_light),
            "grain" => parse_f32(val, &mut look.grain),
            "tone" => match val.to_ascii_lowercase().as_str() {
                "dark" => look.tone = ToneMode::Dark,
                "light" => look.tone = ToneMode::Light,
                "auto" => look.tone = ToneMode::Auto,
                _ => {}
            },
            "tint_color" => {
                if let Some(rgb) = parse_rgb_array(val) {
                    look.tint_color = Some(rgb);
                }
            }
            "pattern" => {
                if let Some(p) = GlassPattern::from_name(val) {
                    look.surface.pattern = p;
                }
            }
            "pattern_scale" => parse_f32(val, &mut look.surface.scale_px),
            "pattern_depth" => parse_f32(val, &mut look.surface.depth),
            "pattern_angle" => parse_f32(val, &mut look.surface.angle_deg),
            _ => {}
        }
    }
    look
}

fn parse_preset(name: &str) -> Option<GlassPreset> {
    match name.to_ascii_lowercase().as_str() {
        "liquid" => Some(GlassPreset::Liquid),
        "frosted" => Some(GlassPreset::Frosted),
        "crystal" => Some(GlassPreset::Crystal),
        "obsidian" => Some(GlassPreset::Obsidian),
        "acrylic" => Some(GlassPreset::Acrylic),
        "light_frost" | "lightfrost" => Some(GlassPreset::LightFrost),
        "vision_glass" | "visionglass" => Some(GlassPreset::VisionGlass),
        "midnight_smoke" | "midnightsmoke" => Some(GlassPreset::MidnightSmoke),
        "aurora" => Some(GlassPreset::Aurora),
        "warm_amber" | "warmamber" => Some(GlassPreset::WarmAmber),
        "fluted" => Some(GlassPreset::Fluted),
        "reeded" => Some(GlassPreset::Reeded),
        "cross_reeded" | "crossreeded" => Some(GlassPreset::CrossReeded),
        "prismatic" => Some(GlassPreset::Prismatic),
        "diamond" => Some(GlassPreset::Diamond),
        "hammered" => Some(GlassPreset::Hammered),
        "pebbled" => Some(GlassPreset::Pebbled),
        "seeded" => Some(GlassPreset::Seeded),
        "rain" => Some(GlassPreset::Rain),
        "antique" => Some(GlassPreset::Antique),
        "opal" => Some(GlassPreset::Opal),
        "sea_glass" | "seaglass" => Some(GlassPreset::SeaGlass),
        "cobalt" => Some(GlassPreset::Cobalt),
        _ => None,
    }
}

fn parse_f32(s: &str, target: &mut f32) {
    if let Ok(v) = s.parse::<f32>()
        && v.is_finite()
    {
        *target = v;
    }
}

fn parse_rgb_array(s: &str) -> Option<[f32; 3]> {
    let inner = s.strip_prefix('[')?.strip_suffix(']')?;
    let mut parts = inner.split(',').map(|p| p.trim().parse::<f32>().ok());
    let r = parts.next()??;
    let g = parts.next()??;
    let b = parts.next()??;
    if parts.next().is_some() || !r.is_finite() || !g.is_finite() || !b.is_finite() {
        return None;
    }
    Some([r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_config_round_trips_all_fields() {
        let mut orig = LookParams::from_preset(GlassPreset::Frosted);
        orig.tone = ToneMode::Auto;
        orig.tint_color = Some([0.125, 0.25, 0.5]);

        let text = format_look_config(&orig);
        let parsed = parse_look_config(&text);

        assert!((parsed.frost - orig.frost).abs() < 0.002);
        assert!((parsed.refraction - orig.refraction).abs() < 0.002);
        assert_eq!(parsed.tone, ToneMode::Auto);
        let rgb = parsed.tint_color.expect("tint_color preserved");
        assert!((rgb[0] - 0.125).abs() < 0.002);
        assert!((rgb[2] - 0.5).abs() < 0.002);
    }

    #[test]
    fn parse_look_config_applies_preset_then_overrides_and_ignores_comments() {
        let text = r#"
            # Custom zmux frosted preset
            preset = "obsidian"
            frost = 0.85
            unknown_key = 999
        "#;
        let parsed = parse_look_config(text);
        assert!((parsed.frost - 0.85).abs() < 1e-4);
        assert_eq!(parsed.tint_color, Some([0.04, 0.05, 0.07]));
    }
}
