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
#define MAX_LENSES 16

struct GpuLens {
    float4 rect;   // xy = center_px, zw = half_size_px
    float4 params; // x = radius, y = opacity, z = refraction_boost, w = rim_boost
    float4 tint;   // rgb = volumetric tint, a = tint strength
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
    float4 surface;             // x = pattern id, y = scale_px, z = depth, w = angle in radians
    float4 liquid;              // x = merge_px, y = merge mask, z = lens corner power, w = presence
    float4 corner_radii;        // tl, tr, br, bl; all -1 = shape_params.x
    float4 frost_fade;          // xy = start, zw = gradient; all 0 = none
    GpuLens lenses[MAX_LENSES];
};

cbuffer EffectConstants : register(b1) {
    float4 effect_film;  // x = strength, y = thickness in nm, z = variation, w = phase
    float4 effect_light; // x = caustics, y = scale_px, z = grain frame
};

cbuffer OutlineConstants : register(b2) {
    float4 outline; // rgb = colour, w = width in px; 0 = none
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

// The pane's radius in the quadrant of `p`; screen y points down.
float pane_radius(float2 p) {
    if (corner_radii.x < 0.0) {
        return shape_params.x;
    }
    float2 side = p.y < 0.0 ? corner_radii.xy : corner_radii.wz;
    return min(p.x < 0.0 ? side.x : side.y, min(shape_rect.z, shape_rect.w));
}

// Interleaved gradient noise (Jimenez 2014) for subtle, zero-banding frosted micro-grain.
float ign(float2 px) {
    return frac(52.9829189 * frac(dot(px, float2(0.06711056, 0.00583715))));
}

float3 sample_sharp_cubic(float2 cap_uv) {
    uint w, h;
    sharp_tex.GetDimensions(w, h);
    float2 tex_size = max(float2((float)w, (float)h), float2(1.0, 1.0));
    // Half a texel inside the capture, which may reach well beyond this window.
    float2 q = clamp(cap_uv * tex_size, 0.5, tex_size - 0.5);
    float2 c1 = floor(q - 0.5) + 0.5;
    float2 f = q - c1;
    float2 w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    float2 w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    float2 w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    float2 w3 = f * f * (-0.5 + 0.5 * f);
    float2 w12 = w1 + w2;
    float2 inv = 1.0 / tex_size;
    float2 t0 = (c1 - 1.0) * inv;
    float2 t3 = (c1 + 2.0) * inv;
    float2 t12 = (c1 + w2 / w12) * inv;
    float3 r = sharp_tex.SampleLevel(lin_smp, float2(t0.x, t0.y), 0).rgb * (w0.x * w0.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t12.x, t0.y), 0).rgb * (w12.x * w0.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t3.x, t0.y), 0).rgb * (w3.x * w0.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t0.x, t12.y), 0).rgb * (w0.x * w12.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t12.x, t12.y), 0).rgb * (w12.x * w12.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t3.x, t12.y), 0).rgb * (w3.x * w12.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t0.x, t3.y), 0).rgb * (w0.x * w3.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t12.x, t3.y), 0).rgb * (w12.x * w3.y);
    r += sharp_tex.SampleLevel(lin_smp, float2(t3.x, t3.y), 0).rgb * (w3.x * w3.y);
    return saturate(r);
}

// `clarity` (0..1) takes the blur away again, for the sharp rim.
// `fold` (0..1) fades to the blur where the relief folds the image, sharp rim or not.
float3 sample_backdrop(float2 local_uv, float frost, float clarity, float fold) {
    // The sharp capture extends past the window; the blur texture does not.
    float2 cap_uv = win_size_and_uv_min.zw + local_uv * capture_uv_size.xy;
    float3 sharp = sample_sharp_cubic(cap_uv);
    // The look's own frost, as for the blur passes: a gate on `frost` would let the
    // fold appear at once when presence or gradient take it past 0.01.
    if (look_a.x <= 0.01) {
        return sharp;
    }
    float2 clamped_local = clamp(local_uv, float2(0.001, 0.001), float2(0.999, 0.999));
    float3 blurred = blur_tex.SampleLevel(lin_smp, clamped_local, 0).rgb;
    float blend = smoothstep(0.0, 0.35, frost) * (1.0 - clarity);
    return lerp(sharp, blurred, max(blend, fold));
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

// Four values in 0..1 for an integer cell, from plain integer arithmetic.
float4 relief_hash(float2 cell) {
    uint2 c = (uint2)(int2)cell;
    uint4 v = (c.x * 73856093u) ^ (c.y * 19349663u);
    v += uint4(11u, 5039u, 700001u, 90000049u);
    v = (v ^ (v >> 16)) * 2654435769u;
    v = (v ^ (v >> 13)) * 1540483477u;
    v ^= v >> 16;
    return float4(v >> 8) / 16777216.0;
}

// A convex rod, steepest at its flanks, within -1..1.
float rod_slope(float v) {
    float t = frac(v) * 2.0 - 1.0;
    return -t * sqrt(0.19) / sqrt(1.0 - 0.81 * t * t);
}

// -1 and +1 faces with a smooth step 0.06 of a period wide at the ridge and the valley.
float ridge_slope(float v) {
    float f = abs(frac(v + 0.25) - 0.5) - 0.25;
    return smoothstep(-0.03, 0.03, f) * 2.0 - 1.0;
}

// 0 at 0, smooth up to 1 at `width`. Not `smoothstep`: with a width it knows, the compiler can
// lose a factor of t (at 0.25, say), so `surface.z`, above 0 wherever this runs, hides it.
float taper(float width, float v) {
    float w = width + min(surface.z, 0.0);
    float t = max(min(v, w), 0.0) / w;
    return t * t * (3.0 - 2.0 * t);
}

// Jittered cells: concave dents or convex bumps, both fading to flat at the cell border.
float2 cell_slope(float2 q, bool convex) {
    float2 base = floor(q);
    float2 nearest = float2(0.0, 0.0);
    float d1 = 8.0;
    float d2 = 8.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            float2 cell = base + float2(x, y);
            float2 off = q - (cell + 0.15 + 0.7 * relief_hash(cell).xy);
            float d = length(off);
            if (d < d1) {
                d2 = d1;
                d1 = d;
                nearest = off;
            } else {
                d2 = min(d2, d);
            }
        }
    }
    if (!convex) {
        // Wide enough to soften the seams.
        return nearest * taper(0.24, d2 - d1);
    }
    return -nearest * taper(0.25, d2 - d1);
}

// About one cell in three holds a bubble that stays inside it.
float2 bubble_slope(float2 q) {
    float4 h = relief_hash(floor(q));
    float radius = 0.10 + 0.18 * h.y;
    float2 s = (frac(q) - (radius + (1.0 - 2.0 * radius) * h.zw)) / radius;
    float r = length(s);
    // Flat again at the edge; a small bubble bends less, so none has a steeper step.
    float bend = sin(3.14159265 * r) * (radius / 0.28) / max(r, 1e-4);
    return (h.x < 1.0 / 3.0 && r < 1.0) ? s * bend : float2(0.0, 0.0);
}

// Gradient of smooth value noise.
float2 noise_slope(float2 q) {
    float2 c = floor(q);
    float2 f = q - c;
    float v00 = relief_hash(c).x;
    float v10 = relief_hash(c + float2(1.0, 0.0)).x;
    float v01 = relief_hash(c + float2(0.0, 1.0)).x;
    float v11 = relief_hash(c + float2(1.0, 1.0)).x;
    float2 u = f * f * (3.0 - 2.0 * f);
    float2 du = 6.0 * f * (1.0 - f);
    float k = v00 - v10 - v01 + v11;
    return du * float2(v10 - v00 + k * u.y, v01 - v00 + k * u.x);
}

// Surface slope of the pattern at `px` from the shape centre, at most 1 long.
float2 relief_slope(float2 px) {
    int id = (int)round(surface.x);
    float sn, cs;
    sincos(surface.w, sn, cs);
    float2 q = float2(cs * px.x + sn * px.y, cs * px.y - sn * px.x) / surface.y;
    float2 s = float2(0.0, 0.0);
    if (id == 1) {
        s.x = frac(q.x) * 2.0 - 1.0;
    } else if (id == 2) {
        s.x = rod_slope(q.x);
    } else if (id == 3) {
        s = float2(rod_slope(q.x), rod_slope(q.y));
    } else if (id == 4) {
        s.x = ridge_slope(q.x);
    } else if (id == 5) {
        float2 turned = float2(q.x + q.y, q.y - q.x) * 0.70710678;
        float2 r = float2(ridge_slope(turned.x), ridge_slope(turned.y));
        s = float2(r.x - r.y, r.x + r.y) * 0.70710678;
    } else if (id == 6 || id == 7) {
        s = cell_slope(q, id == 7);
    } else if (id == 8) {
        s = bubble_slope(q);
    } else if (id == 9) {
        s = noise_slope(q * float2(1.0, 1.0 / 6.0)) * float2(1.0, 1.0 / 6.0);
    } else if (id == 10) {
        // Second octave: half the height at twice the frequency.
        s = noise_slope(q) + noise_slope(q * 2.0 + 17.0);
    }
    s /= max(1.0, length(s));
    return float2(cs * s.x - sn * s.y, sn * s.x + cs * s.y);
}

// Shortens a sample shift to the 24 px that stay inside the dirty-region halo.
float2 cap_shift(float2 shift_px) {
    return shift_px / max(1.0, length(shift_px) / 24.0);
}

// `relief` is the extra sample shift of the surface pattern, in px.
float3 shade_refract(
    float2 local_uv,
    float2 inv_win,
    float2 normal,
    float dist,
    float bevel,
    float frost,
    float refraction,
    float dispersion,
    float2 relief,
    float fold
) {
    float edge_t = saturate(1.0 + dist / max(bevel, 1.0));
    // Snell deviation (IOR = 1.5) over a squircle meniscus, bending outward along the rim.
    float x = min(edge_t, 0.999);
    float slope = x * x * x / pow(1.0 - x * x * x * x, 0.75);
    float cos1 = 1.0 / sqrt(1.0 + slope * slope);
    float sin1 = slope * cos1;
    float sin2 = sin1 / 1.5;
    float cos2 = sqrt(1.0 - sin2 * sin2);
    // tan(incident - refracted), over its limit sqrt(IOR^2 - 1).
    float bend = (sin1 * cos2 - cos1 * sin2) / (cos1 * cos2 + sin1 * sin2) / sqrt(1.25)
        * smoothstep(0.0, 0.25, edge_t);
    // Capped below the dirty-region halo, so what the rim shows always triggers a redraw.
    float shift_px = min(bend * refraction * bevel * 1.4, 24.0);
    float2 shift = cap_shift(normal * shift_px + relief) * inv_win;
    float clarity = 0.9 * edge_t * edge_t * saturate(refraction * 2.2);

    if (dispersion <= 0.01 || (edge_t <= 0.01 && all(relief == float2(0.0, 0.0)))) {
        return sample_backdrop(local_uv + shift, frost, clarity, fold);
    }

    float disp = dispersion * 0.10 * edge_t * edge_t;
    // The relief splits the colours more than the rim does, and over the whole pane.
    float relief_disp = dispersion * 0.25;
    float2 red_shift = cap_shift(normal * shift_px * (1.0 - disp) + relief * (1.0 - relief_disp)) * inv_win;
    float2 blue_shift = cap_shift(normal * shift_px * (1.0 + disp) + relief * (1.0 + relief_disp)) * inv_win;
    float r = sample_backdrop(local_uv + red_shift, frost, clarity, fold).r;
    float g = sample_backdrop(local_uv + shift, frost, clarity, fold).g;
    float b = sample_backdrop(local_uv + blue_shift, frost, clarity, fold).b;
    return float3(r, g, b);
}

// What one lens, or one merged group, contributes at a pixel.
struct LensValues {
    float dist;
    float2 normal;
    float2 nd;        // dome coordinate, -1..1 across the lens
    float bevel;
    float opacity;
    float refraction; // boost
    float rim;        // boost
    float4 tint;
};

float lens_coverage(float dist) {
    return smoothstep(0.75, -0.75, dist);
}

float2 lens_normal(GpuLens lens, float2 px) {
    return sdf_normal(px - lens.rect.xy, lens.rect.zw, lens.params.x, liquid.z);
}

float contact_shadow(float dist, float opacity) {
    return exp(-pow(max(dist, 0.0) / 10.0, 2.0) * 2.0) * 0.18 * opacity;
}

// Everything but the normal, which is only worth computing where it counts.
LensValues lens_values(GpuLens lens, float2 px) {
    float2 lp = px - lens.rect.xy;
    LensValues v;
    v.dist = sdf_box(lp, lens.rect.zw, lens.params.x, liquid.z);
    v.normal = float2(0.0, 0.0);
    v.nd = clamp(lp / max(lens.rect.zw, float2(1.0, 1.0)), float2(-1.0, -1.0), float2(1.0, 1.0));
    v.bevel = min(min(lens.rect.z, lens.rect.w) * 0.72, 24.0);
    v.opacity = lens.params.y;
    v.refraction = lens.params.z;
    v.rim = lens.params.w;
    v.tint = lens.tint;
    return v;
}

// How far apart the outlines of two lenses are.
// shortcut: exact for circular corners only, so a diagonal pair of squircles counts as
// farther apart than it is; follow liquid.z if such a pair is seen to shrink too late.
float lens_gap(GpuLens a, GpuLens b) {
    float ra = min(a.params.x, min(a.rect.z, a.rect.w));
    float rb = min(b.params.x, min(b.rect.z, b.rect.w));
    float2 d = abs(a.rect.xy - b.rect.xy) - (a.rect.zw - ra) - (b.rect.zw - rb);
    return length(max(d, 0.0)) - ra - rb;
}

// A member fainter than one near it stands further out: it joins as a smaller droplet that
// grows. `top` is the strongest opacity of the group, near or far.
LensValues member_values(int idx, float2 px, int count, float top) {
    GpuLens lens = lenses[idx];
    LensValues v = lens_values(lens, px);
    float k = max(liquid.x, 2.0); // soft edges 1.5 px wide still touch below this
    float near_top = v.opacity; // what it grows towards
    if (v.opacity < top) {
        [loop]
        for (int j = 0; j < count; j++) {
            if (((uint)liquid.y & (1u << j)) != 0u) {
                // Fully near where equal lenses bridge, not at all from the merge distance.
                float near = smoothstep(k, 0.5 * k, lens_gap(lens, lenses[j]));
                near_top = max(near_top, lerp(v.opacity, lenses[j].params.y, near));
            }
        }
    }
    float reach = min(lens.rect.z, lens.rect.w) + liquid.x + 2.0;
    v.dist += (near_top - v.opacity) / near_top * reach; // exactly 0 at `near_top`
    return v;
}

// Polynomial smooth minimum of the two distances; every value follows its weight.
// `b` comes without its normal, which is read only if it has a weight.
LensValues fold_lens(LensValues a, LensValues b, GpuLens b_lens, float2 px, float k) {
    float h = k < 0.001
        ? (b.dist < a.dist ? 1.0 : 0.0)
        : saturate(0.5 + 0.5 * (a.dist - b.dist) / k);
    if (h <= 0.0) {
        return a;
    }
    // No blend: `a` may be a member parked far away, whose infinite distance and NaN
    // normal would survive a weight of 0 in `lerp`.
    if (h >= 1.0) {
        b.normal = lens_normal(b_lens, px);
        return b;
    }
    LensValues v;
    v.dist = lerp(a.dist, b.dist, h) - k * h * (1.0 - h);
    v.normal = lerp(a.normal, lens_normal(b_lens, px), h);
    v.nd = lerp(a.nd, b.nd, h);
    v.bevel = lerp(a.bevel, b.bevel, h);
    v.opacity = lerp(a.opacity, b.opacity, h);
    v.refraction = lerp(a.refraction, b.refraction, h);
    v.rim = lerp(a.rim, b.rim, h);
    // A colour counts as much as its lens shows it: weighted by strength.
    float s = lerp(a.tint.a, b.tint.a, h);
    v.tint = float4(lerp(a.tint.rgb, b.tint.rgb, h * b.tint.a / max(s, 1e-6)), s);
    return v;
}

// Draws a lens, or a merged group, over `col`.
float3 draw_lens(
    float3 col,
    LensValues v,
    float alpha,
    float2 local_uv,
    float2 inv_win,
    float frost,
    float refraction,
    float dispersion,
    float rim_light
) {
    float dome_z = sqrt(saturate(1.0 - dot(v.nd, v.nd) * 0.88));
    float3 n3 = normalize(float3(v.nd * 0.92, dome_z));

    float3 l_col = shade_refract(
        local_uv,
        inv_win,
        v.normal,
        v.dist,
        v.bevel,
        // A lens in a clear look reads the sharp picture only, at every presence.
        look_a.x * 0.18 <= 0.01 ? 0.0 : frost * 0.18,
        saturate(refraction * v.refraction),
        saturate(dispersion * 1.25),
        float2(0.0, 0.0),
        0.0
    );

    // Volumetric Beer-Lambert tint absorption for translucent stained crystal droplets.
    float l_tint_a = saturate(v.tint.a);
    if (l_tint_a > 0.001) {
        l_col = beer_lambert_absorb(l_col, v.tint.rgb, l_tint_a, 0.75);
        l_col = lerp(l_col, v.tint.rgb, l_tint_a * 0.42);
    }

    float l_ndotv = saturate(n3.z);
    float l_fresnel = fresnel_schlick(l_ndotv);

    float3 light_dir = normalize(float3(-0.48, -0.78, 0.40));
    float3 bounce_dir = normalize(float3(0.45, 0.76, 0.46));
    float spec_dome = pow(saturate(dot(n3, light_dir)), 28.0);
    float caustic = pow(saturate(dot(n3, bounce_dir)), 6.0) * 0.28;
    float l_rim = smoothstep(-2.2, 0.0, v.dist) * smoothstep(0.75, -0.35, v.dist);

    float l_spec = (spec_dome * 0.85 + l_rim * 0.55 + l_fresnel * 0.28 + caustic) * rim_light * v.rim;
    l_col = saturate(l_col + float3(1.0, 0.99, 0.97) * l_spec * 0.72);

    // `lerp` at 1 can round away from l_col and leak what lies under the lens.
    return alpha >= 1.0 ? l_col : lerp(col, l_col, alpha);
}

// Water light at `q`, in cells: it lies on the borders between moving cells.
float water_light(float2 q, float phase) {
    const float T = 6.2831853;
    // Bend the plane, so that the borders curve.
    q += 0.12 * sin(T * float2(q.y * 0.55 + 0.13, q.x * 0.5 + 0.41) + float2(phase, -phase))
        + 0.06 * sin(T * float2(q.y * 1.1 - q.x * 0.4, q.x * 1.2 + q.y * 0.3)
            + float2(-2.0 * phase, 2.0 * phase));
    // shortcut: 3 x 3 cells can miss a point two cells away, a rare step over 24 of 255 far out
    // on panes beyond 4K at scale 140; loop 5 x 5 if one shows.
    float2 base = floor(q);
    float sum = 0.0;
    float most = 0.0;
    for (int y = -1; y <= 1; y++) {
        for (int x = -1; x <= 1; x++) {
            float2 cell = base + float2(x, y);
            float3 h = relief_hash(cell).xyz;
            // Whole turns per phase close the loop.
            float turn = h.z < 0.5 ? phase : -phase;
            float2 at = cell + 0.5 + 0.4 * sin(T * h.xy + turn + float2(0.0, 1.3));
            float e = exp(-16.0 * distance(q, at));
            sum += e;
            most = max(most, e);
        }
    }
    // 0 at a point, largest where several cells are equally near.
    return pow(max(1.5 * (1.0 - most / sum), 0.0), 1.6);
}

float4 ps_glass(PsIn i) : SV_Target {
    // Presence scales the whole effect; the pane's alpha stays.
    float presence = liquid.w;
    if (presence <= 0.0) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float2 win_size = max(win_size_and_uv_min.xy, float2(1.0, 1.0));
    float2 inv_win = 1.0 / win_size;
    float2 px = i.uv * win_size;

    float2 p = px - shape_rect.xy;
    float radius = pane_radius(p);
    float d = sdf_box(p, shape_rect.zw, radius, shape_params.y);
    float shape_alpha = smoothstep(0.75, -0.75, d);

    // Analytical soft drop shadow outside the main glass shape.
    float shadow_alpha = 0.0;
    if (shadow_params.x > 0.001 && shape_alpha < 0.999) {
        float2 sp = px - (shape_rect.xy + float2(0.0, shadow_params.z));
        float sd = sdf_box(sp, shape_rect.zw, pane_radius(sp), shape_params.y);
        float blur = max(shadow_params.y, 1.0);
        float t = max(sd, 0.0) / blur;
        shadow_alpha = exp(-t * t * 2.5) * shadow_params.x * presence * (1.0 - shape_alpha);
    }

    // Ahead of the early return: `ddx` needs all four pixels of a quad to get here.
    float2 s = float2(0.0, 0.0);
    float2 relief = float2(0.0, 0.0);
    float fold = 0.0;
    [branch]
    if (surface.x > 0.5 && surface.z > 0.0) {
        s = relief_slope(p);
        // While presence flattens the relief, the fold reads it at least 0.55 deep, or at
        // its own depth if shallower, and fades by the factor below, so it falls once.
        float product = surface.z * presence;
        float depth = max(product, min(surface.z, 0.55));
        relief = s * depth * min(surface.y * 0.5, 24.0);
        // Where neighbours read far apart, sharp lines would break into dots.
        fold = smoothstep(0.8, 1.8, max(length(ddx(relief)), length(ddy(relief))));
        // At presence 1 the GPU's `product / depth` can miss 1 by a rounding step.
        relief *= presence < 1.0 ? product / depth : 1.0;
        // 1 at presence 1, and from a product of 0.45 up.
        fold *= smoothstep(0.0, 1.0, max(2.25 * product, presence));
    }

    if (shape_alpha <= 0.001 && shadow_alpha <= 0.001) {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float3 out_rgb = float3(0.0, 0.0, 0.0);
    float out_alpha = shadow_alpha;

    if (shape_alpha > 0.001) {
        float2 n = sdf_normal(p, shape_rect.zw, radius, shape_params.y);
        float frost = look_a.x * presence;
        float tint_alpha = look_a.y * presence;
        float refraction = look_a.z * presence;
        float dispersion = look_a.w;
        // Exactly look_b.x at presence 1, which a lerp need not be.
        float saturation = look_b.x * presence + (1.0 - presence);
        float rim_light = look_b.y * presence;
        float grain = look_b.z * presence;
        float light_weight = look_b.w;

        float relief_light = 0.0;
        [branch]
        if (surface.x > 0.5 && surface.z > 0.0) {
            float3 key = normalize(float3(-0.48, -0.78, 0.40));
            float facing = saturate(dot(normalize(float3(-s * surface.z, 1.0)), key));
            // Less what flat glass gets, so only slopes change the shade.
            relief_light = 0.35 * rim_light * surface.z * (pow(facing, 8.0) - pow(key.z, 8.0));
        }

        // The gradient frosts the pane only; lenses keep `frost`.
        float pane_frost = frost;
        if (any(frost_fade.zw != 0.0)) {
            pane_frost *= smoothstep(0.0, 1.0, dot(i.uv - frost_fade.xy, frost_fade.zw));
        }
        float3 col = shade_refract(
            i.uv, inv_win, n, d, shape_params.z, pane_frost, refraction, dispersion, relief, fold
        );
        float edge_t = saturate(1.0 + d / max(shape_params.z, 1.0));
        float ndotv = saturate(1.0 - edge_t * 0.78);
        float fresnel = fresnel_schlick(ndotv);
        col = beer_lambert_absorb(col, tint_rgb_and_time.xyz, tint_alpha, edge_t);
        col = apply_saturation(col, saturation);
        col = lerp(col, tint_rgb_and_time.xyz, tint_alpha);

        // Water light, around its mean of 0.104 over a large area.
        [branch]
        if (effect_light.x > 0.0) {
            float s = effect_light.x * liquid.w;
            float g = water_light(p / effect_light.y, effect_film.w) - 0.104;
            col = saturate(col * (1.0 + 0.9 * s * g) + 0.10 * s * max(g, 0.0));
        }

        // Thin film: R = sin^2(2 pi n d cos_t / lambda) over a slowly varying thickness d.
        [branch]
        if (effect_film.x > 0.0) {
            float ph = effect_film.w;
            // Waves of 110, 170 and 250 px; whole multiples of the phase close the loop.
            float wave = (sin(dot(p, float2(0.053675, 0.019536)) + ph)
                + sin(dot(p, float2(-0.028313, 0.023757)) - 2.0 * ph)
                + sin(dot(p, float2(-0.004364, -0.024751)) + 3.0 * ph)) / 3.0;
            float nm = effect_film.y * (1.0 + effect_film.z * wave);
            float sin_t = 0.9 * edge_t / 1.33;
            float3 r = sin(6.2831853 * 1.33 * nm * sqrt(1.0 - sin_t * sin_t)
                / float3(630.0, 532.0, 465.0));
            float a = effect_film.x * liquid.w * (0.18 + 0.62 * edge_t * edge_t);
            // Towards the film's own colours, so it shows on every backdrop, grey ones too.
            col = col + 0.75 * a * (r * r - col);
        }

        // Directional top-left warm key + subtle bottom-right cool bounce rim + Schlick Fresnel.
        float rim_band = smoothstep(-2.2, 0.0, d) * smoothstep(0.8, -0.4, d);
        float bevel_glow = smoothstep(-shape_params.z * 0.65, 0.0, d);
        float inner_glow = pow(1.0 - ndotv, 3.0) * 0.22;
        float dir_key = saturate(dot(n, normalize(float2(-0.55, -0.83))) * 0.5 + 0.5);
        float dir_bounce = saturate(dot(n, normalize(float2(0.55, 0.83))) * 0.5 + 0.5);
        float spec = (rim_band * (0.45 + 0.55 * dir_key) + (bevel_glow * 0.10 + inner_glow) * dir_key + fresnel * 0.14) * rim_light;
        float bounce_spec = (rim_band * 0.22 + inner_glow * 0.35) * dir_bounce * rim_light;
        float3 spec_color = float3(1.0, 0.99, 0.97) * spec + float3(0.86, 0.94, 1.0) * bounce_spec;
        col = saturate(col + spec_color * lerp(0.55, 0.80, light_weight) + relief_light);

        // Interactive cursor specular sheen near the pointer.
        if (shape_params.w > 0.001) {
            float cdist = length(px - capture_uv_size.zw);
            float sheen = exp(-(cdist * cdist) / (130.0 * 130.0)) * shape_params.w * presence;
            col = saturate(col + float3(1.0, 1.0, 1.0) * sheen * (0.09 + 0.25 * rim_band));
        }

        // Subtle zero-banding micro-grain for creamy frosted glass.
        if (grain > 0.001) {
            // shortcut: frame 0 keeps the finer `ign` texture, so one frame in 64 looks a little different.
            float n = effect_light.z > 0.5 ? relief_hash(px + float2(0.0, 4099.0 * effect_light.z)).x : ign(px);
            float noise = (n - 0.5) * grain;
            col = saturate(col + noise);
        }

        // Composite up to MAX_LENSES floating refractive glass pills in the same pass.
        // Lenses of the merge group are one shape, drawn where its first member stands.
        int lens_count = min((int)shadow_params.w, MAX_LENSES);
        uint merge_mask = liquid.x > 0.0 ? (uint)liquid.y : 0u;
        bool group_drawn = false;
        float top = 0.0; // the largest opacity in the group
        [loop]
        for (int m = 0; m < lens_count; m++) {
            if ((merge_mask & (1u << m)) != 0u) {
                top = max(top, lenses[m].params.y);
            }
        }
        for (int idx = 0; idx < MAX_LENSES; idx++) {
            if (idx >= lens_count) {
                break;
            }
            float op = lenses[idx].params.y;
            bool grouped = (merge_mask & (1u << idx)) != 0u;
            if (op <= 0.002 || (grouped && group_drawn)) {
                continue;
            }
            LensValues v;
            if (grouped) {
                v = member_values(idx, px, lens_count, top);
            } else {
                v = lens_values(lenses[idx], px);
            }
            // The strongest member by itself, so a fading one never thins another.
            float own_alpha = lens_coverage(v.dist) * op;
            float shade = contact_shadow(v.dist, op);
            if (grouped || own_alpha > 0.001) {
                v.normal = lens_normal(lenses[idx], px);
            }
            if (grouped) {
                group_drawn = true;
                int members = 1;
                [loop]
                for (int j = idx + 1; j < lens_count; j++) {
                    float other_op = lenses[j].params.y;
                    if (other_op > 0.002 && (merge_mask & (1u << j)) != 0u) {
                        LensValues other = member_values(j, px, lens_count, top);
                        own_alpha = max(own_alpha, lens_coverage(other.dist) * other_op);
                        shade = max(shade, contact_shadow(other.dist, other_op));
                        v = fold_lens(v, other, lenses[j], px, liquid.x);
                        members++;
                    }
                }
                // Left alone for one member, which must not change by rounding.
                if (members > 1) {
                    v.normal /= max(length(v.normal), 0.25);
                }
                shade = max(shade, contact_shadow(v.dist, v.opacity));
            }
            // Scaled here, so the merged outline does not depend on presence.
            float alpha = max(lens_coverage(v.dist) * v.opacity, own_alpha) * presence;
            shade *= presence;

            // Soft lens contact shadow on base glass.
            col *= (1.0 - shade * (1.0 - alpha));

            if (alpha > 0.001) {
                col = draw_lens(col, v, alpha, i.uv, inv_win, frost, refraction, dispersion, rim_light);
            }
        }

        // High-contrast outline: solid over everything, inwards from the pane's edge.
        if (outline.w > 0.0) {
            // `d` measures squircle corners in their own norm. Divided by its gradient
            // length it is close to px, so the width is the same all the way round.
            float power = shape_params.y;
            float2 o = max(abs(p) - (shape_rect.zw - radius), 0.0);
            // Scaled by the longer part, so that a tiny `o` keeps its direction.
            float2 u = o / max(max(o.x, o.y), 1e-20);
            float2 unit = u / pow(max(pow(u.x, power) + pow(u.y, power), 1.0), 1.0 / power);
            float slope = any(o > 0.0) && abs(power - 2.0) >= 0.05
                ? length(pow(unit, power - 1.0))
                : 1.0;
            // No point is further in than it is from a straight side's line.
            float2 side = abs(p) - shape_rect.zw;
            float depth = max(d / slope, max(side.x, side.y));
            float cover = saturate(depth + outline.w + 0.5) * presence;
            col = cover >= 1.0 ? outline.rgb : lerp(col, outline.rgb, cover);
        }

        // Premultiplied alpha compositing over drop shadow.
        float premul_a = shape_alpha + shadow_alpha * (1.0 - shape_alpha);
        out_rgb = col * shape_alpha;
        out_alpha = premul_a;
    }

    return float4(out_rgb, out_alpha);
}
"#;
