/// Shared fullscreen-triangle vertex shader (`SV_VertexID` 0..3, no vertex buffer required).
pub const FULLSCREEN_VS_HLSL: &str = r#"
struct VsOut {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

VsOut vs_main(uint id : SV_VertexID) {
    VsOut o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.uv = uv;
    o.pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}
"#;

/// Dual-Kawase downsample and upsample pixel shaders.
pub const KAWASE_HLSL: &str = r#"
cbuffer BlurParams : register(b0) {
    float4 uv_rect;    // xy = min uv, zw = uv size
    float2 texel_size; // 1.0 / src_w, 1.0 / src_h
    float  offset;
    float  _pad;
};

Texture2D    src_tex : register(t0);
SamplerState lin_smp : register(s0);

struct PsIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float2 map_uv(float2 uv) {
    return uv_rect.xy + uv * uv_rect.zw;
}

float4 ps_down(PsIn i) : SV_Target {
    float2 uv = map_uv(i.uv);
    float2 hp = texel_size * (0.5 + offset);
    float2 lo = uv_rect.xy + texel_size * 0.5;
    float2 hi = uv_rect.xy + uv_rect.zw - texel_size * 0.5;

    float4 sum = src_tex.Sample(lin_smp, clamp(uv, lo, hi)) * 4.0;
    sum += src_tex.Sample(lin_smp, clamp(uv + float2(-hp.x, -hp.y), lo, hi));
    sum += src_tex.Sample(lin_smp, clamp(uv + float2( hp.x, -hp.y), lo, hi));
    sum += src_tex.Sample(lin_smp, clamp(uv + float2(-hp.x,  hp.y), lo, hi));
    sum += src_tex.Sample(lin_smp, clamp(uv + float2( hp.x,  hp.y), lo, hi));
    return sum * 0.125;
}

float4 ps_up(PsIn i) : SV_Target {
    float2 uv = i.uv;
    float2 hp = texel_size * (0.5 + offset);

    float4 sum = src_tex.Sample(lin_smp, uv + float2(-hp.x * 2.0, 0.0));
    sum += src_tex.Sample(lin_smp, uv + float2(-hp.x,  hp.y)) * 2.0;
    sum += src_tex.Sample(lin_smp, uv + float2( 0.0,   hp.y * 2.0));
    sum += src_tex.Sample(lin_smp, uv + float2( hp.x,  hp.y)) * 2.0;
    sum += src_tex.Sample(lin_smp, uv + float2( hp.x * 2.0, 0.0));
    sum += src_tex.Sample(lin_smp, uv + float2( hp.x, -hp.y)) * 2.0;
    sum += src_tex.Sample(lin_smp, uv + float2( 0.0,  -hp.y * 2.0));
    sum += src_tex.Sample(lin_smp, uv + float2(-hp.x, -hp.y)) * 2.0;
    return sum / 12.0;
}
"#;

/// Simple fullscreen blit shader used by `BlurBackdrop`.
pub const BLIT_PS_HLSL: &str = r#"
Texture2D    blurred_tex : register(t0);
SamplerState lin_smp     : register(s0);

struct PsIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float4 ps_blit(PsIn i) : SV_Target {
    float3 rgb = blurred_tex.Sample(lin_smp, i.uv).rgb;
    return float4(rgb, 1.0);
}
"#;

/// HLSL pixel shader for Vitrum's single-pass liquid & frosted glass compositor.
pub const VITRUM_GLASS_PS_HLSL: &str = r#"
#define MAX_LENSES 8

struct GpuLens {
    float4 rect;   // xy = center_px, zw = half_size_px
    float4 params; // x = radius, y = opacity, z = refraction_boost, w = rim_boost
};

cbuffer GlassConstants : register(b0) {
    float4 win_size_and_uv_min; // xy = win_size_px, zw = capture_uv_min
    float4 capture_uv_size;     // xy = capture_uv_size, zw = cursor_px
    float4 shape_rect;          // xy = center_px, zw = half_size_px
    float4 shape_params;        // x = corner_radius, y = squircle_power, z = bevel_width, w = cursor_strength
    float4 shadow_params;       // x = opacity, y = blur_px, z = offset_y_px, w = lens_count
    float4 look_a;              // x = frost, y = tint_alpha, z = refraction, w = dispersion
    float4 look_b;              // x = saturation, y = rim_light, z = grain, w = light_weight
    float4 tint_rgb_and_time;   // xyz = tint_rgb, w = time_secs
    GpuLens lenses[MAX_LENSES];
};

Texture2D    sharp_tex : register(t0);
Texture2D    blur_tex  : register(t1);
SamplerState lin_smp   : register(s0);

struct PsIn {
    float4 pos : SV_Position;
    float2 uv  : TEXCOORD0;
};

float sdf_box(float2 p, float2 half_size, float radius, float power) {
    float2 q = abs(p) - (half_size - radius);
    float2 o = max(q, 0.0);
    float outside;
    if (abs(power - 2.0) < 0.05) {
        outside = length(o);
    } else {
        outside = pow(pow(o.x, power) + pow(o.y, power), 1.0 / power);
    }
    float inside = min(max(q.x, q.y), 0.0);
    return outside + inside - radius;
}

float2 sdf_normal(float2 p, float2 half_size, float radius, float power) {
    const float eps = 1.0;
    float dx = sdf_box(p + float2(eps, 0.0), half_size, radius, power)
             - sdf_box(p - float2(eps, 0.0), half_size, radius, power);
    float dy = sdf_box(p + float2(0.0, eps), half_size, radius, power)
             - sdf_box(p - float2(0.0, eps), half_size, radius, power);
    float2 g = float2(dx, dy);
    float len = max(length(g), 1e-4);
    return g / len;
}

// Interleaved gradient noise (Jimenez 2014) for subtle, zero-banding frosted micro-grain.
float ign(float2 px) {
    return frac(52.9829189 * frac(dot(px, float2(0.06711056, 0.00583715))));
}

float3 sample_backdrop(float2 local_uv, float frost) {
    float2 clamped_local = clamp(local_uv, float2(0.001, 0.001), float2(0.999, 0.999));
    float2 cap_uv = win_size_and_uv_min.zw + clamped_local * capture_uv_size.xy;
    float3 sharp = sharp_tex.SampleLevel(lin_smp, cap_uv, 0).rgb;
    if (frost <= 0.01) {
        return sharp;
    }
    float3 blurred = blur_tex.SampleLevel(lin_smp, clamped_local, 0).rgb;
    float blend = smoothstep(0.0, 0.35, frost);
    return lerp(sharp, blurred, blend);
}

float3 apply_saturation(float3 c, float sat) {
    float luma = dot(c, float3(0.2126, 0.7152, 0.0722));
    return saturate(lerp(float3(luma, luma, luma), c, sat));
}

// Schlick Fresnel grazing reflectance (dielectric glass F0 = 0.04 for IOR ~ 1.5).
float fresnel_schlick(float cos_theta) {
    float c = saturate(cos_theta);
    return 0.04 + 0.96 * pow(1.0 - c, 5.0);
}

// Beer-Lambert volumetric edge absorption along curved squircle/pill bevels.
float3 beer_lambert_absorb(float3 col, float3 tint_rgb, float tint_alpha, float edge_t) {
    float3 absorption = max(float3(1.0, 1.0, 1.0) - tint_rgb, float3(0.05, 0.05, 0.05));
    float optical_depth = edge_t * tint_alpha * 0.85;
    return col * exp(-absorption * optical_depth);
}

float3 shade_refract(
    float2 local_uv,
    float2 inv_win,
    float2 normal,
    float dist,
    float bevel,
    float frost,
    float refraction,
    float dispersion
) {
    float edge_t = saturate(1.0 + dist / max(bevel, 1.0));
    // Cubic meniscus curve concentrates optical bending along the rim without stretching interior text.
    float bend = edge_t * edge_t * edge_t;
    float rim_frost = saturate(frost + edge_t * edge_t * 0.25);
    float2 base_shift = -normal * (bend * refraction * bevel * 0.18) * inv_win;

    if (dispersion <= 0.01 || edge_t <= 0.01) {
        return sample_backdrop(local_uv + base_shift, rim_frost);
    }

    float disp = dispersion * 0.10 * edge_t * edge_t;
    float r = sample_backdrop(local_uv + base_shift * (1.0 + disp), rim_frost).r;
    float g = sample_backdrop(local_uv + base_shift, rim_frost).g;
    float b = sample_backdrop(local_uv + base_shift * (1.0 - disp), rim_frost).b;
    return float3(r, g, b);
}

float4 ps_glass(PsIn i) : SV_Target {
    float2 win_size = max(win_size_and_uv_min.xy, float2(1.0, 1.0));
    float2 inv_win = 1.0 / win_size;
    float2 px = i.uv * win_size;

    float2 p = px - shape_rect.xy;
    float d = sdf_box(p, shape_rect.zw, shape_params.x, shape_params.y);
    float shape_alpha = smoothstep(0.75, -0.75, d);

    // Analytical soft drop shadow outside the main glass shape.
    float shadow_alpha = 0.0;
    if (shadow_params.x > 0.001 && shape_alpha < 0.999) {
        float2 sp = px - (shape_rect.xy + float2(0.0, shadow_params.z));
        float sd = sdf_box(sp, shape_rect.zw, shape_params.x, shape_params.y);
        float blur = max(shadow_params.y, 1.0);
        float t = max(sd, 0.0) / blur;
        shadow_alpha = exp(-t * t * 2.5) * shadow_params.x * (1.0 - shape_alpha);
    }

    if (shape_alpha <= 0.001 && shadow_alpha <= 0.001) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float3 out_rgb = float3(0.0, 0.0, 0.0);
    float out_alpha = shadow_alpha;

    if (shape_alpha > 0.001) {
        float2 n = sdf_normal(p, shape_rect.zw, shape_params.x, shape_params.y);
        float frost = look_a.x;
        float tint_alpha = look_a.y;
        float refraction = look_a.z;
        float dispersion = look_a.w;
        float saturation = look_b.x;
        float rim_light = look_b.y;
        float grain = look_b.z;
        float light_weight = look_b.w;

        float3 col = shade_refract(
            i.uv, inv_win, n, d, shape_params.z, frost, refraction, dispersion
        );
        float edge_t = saturate(1.0 + d / max(shape_params.z, 1.0));
        float ndotv = saturate(1.0 - edge_t * 0.78);
        float fresnel = fresnel_schlick(ndotv);
        col = beer_lambert_absorb(col, tint_rgb_and_time.xyz, tint_alpha, edge_t);
        col = apply_saturation(col, saturation);
        col = lerp(col, tint_rgb_and_time.xyz, tint_alpha);

        // Directional top-left warm key + subtle bottom-right cool bounce rim + Schlick Fresnel.
        float rim_band = smoothstep(-2.2, 0.0, d) * smoothstep(0.8, -0.4, d);
        float bevel_glow = smoothstep(-shape_params.z * 0.65, 0.0, d);
        float inner_glow = pow(1.0 - ndotv, 3.0) * 0.22;
        float dir_key = saturate(dot(n, normalize(float2(-0.55, -0.83))) * 0.5 + 0.5);
        float dir_bounce = saturate(dot(n, normalize(float2(0.55, 0.83))) * 0.5 + 0.5);
        float spec = (rim_band * (0.45 + 0.55 * dir_key) + (bevel_glow * 0.10 + inner_glow) * dir_key + fresnel * 0.14) * rim_light;
        float bounce_spec = (rim_band * 0.22 + inner_glow * 0.35) * dir_bounce * rim_light;
        float3 spec_color = float3(1.0, 0.99, 0.97) * spec + float3(0.86, 0.94, 1.0) * bounce_spec;
        col = saturate(col + spec_color * lerp(0.55, 0.80, light_weight));

        // Interactive cursor specular sheen near the pointer.
        if (shape_params.w > 0.001) {
            float cdist = length(px - capture_uv_size.zw);
            float sheen = exp(-(cdist * cdist) / (130.0 * 130.0)) * shape_params.w;
            col = saturate(col + float3(1.0, 1.0, 1.0) * sheen * (0.09 + 0.25 * rim_band));
        }

        // Subtle zero-banding micro-grain for creamy frosted glass.
        if (grain > 0.001) {
            float noise = (ign(px) - 0.5) * grain;
            col = saturate(col + noise);
        }

        // Composite up to MAX_LENSES floating refractive glass pills in the same pass.
        int lens_count = (int)shadow_params.w;
        for (int idx = 0; idx < MAX_LENSES; idx++) {
            if (idx >= lens_count) {
                break;
            }
            GpuLens lens = lenses[idx];
            float op = lens.params.y;
            if (op <= 0.002) {
                continue;
            }
            float2 lp = px - lens.rect.xy;
            float ld = sdf_box(lp, lens.rect.zw, lens.params.x, 2.0);
            float l_alpha = smoothstep(0.75, -0.75, ld) * op;

            // Soft lens contact shadow on base glass.
            float l_shad = exp(-pow(max(ld, 0.0) / 10.0, 2.0) * 2.0) * 0.18 * op * (1.0 - l_alpha);
            col *= (1.0 - l_shad);

            if (l_alpha > 0.001) {
                float2 ln = sdf_normal(lp, lens.rect.zw, lens.params.x, 2.0);
                float l_bevel = min(min(lens.rect.z, lens.rect.w) * 0.65, 22.0);
                float3 l_col = shade_refract(
                    i.uv,
                    inv_win,
                    ln,
                    ld,
                    l_bevel,
                    frost * 0.35,
                    saturate(refraction * lens.params.z),
                    saturate(dispersion * 1.15)
                );
                float l_edge = saturate(1.0 + ld / max(l_bevel, 1.0));
                float l_ndotv = saturate(1.0 - l_edge * 0.80);
                float l_fresnel = fresnel_schlick(l_ndotv);
                l_col = beer_lambert_absorb(l_col, tint_rgb_and_time.xyz, tint_alpha * 0.55, l_edge);
                l_col = apply_saturation(l_col, saturation * 1.05);
                l_col = lerp(l_col, tint_rgb_and_time.xyz, tint_alpha * 0.55);

                float l_rim = smoothstep(-2.0, 0.0, ld) * smoothstep(0.75, -0.35, ld);
                float l_inner = pow(1.0 - l_ndotv, 3.0) * 0.20;
                float l_dir = saturate(dot(ln, normalize(float2(-0.5, -0.86))) * 0.5 + 0.5);
                float l_spec = (l_rim * (0.55 + 0.45 * l_dir) + l_inner + l_fresnel * 0.16 + 0.06) * rim_light * lens.params.w;
                l_col = saturate(l_col + float3(1.0, 1.0, 1.0) * l_spec * 0.65);

                col = lerp(col, l_col, l_alpha);
            }
        }

        // Premultiplied alpha compositing over drop shadow.
        float premul_a = shape_alpha + shadow_alpha * (1.0 - shape_alpha);
        out_rgb = col * shape_alpha;
        out_alpha = premul_a;
    }

    return float4(out_rgb, out_alpha);
}
"#;
