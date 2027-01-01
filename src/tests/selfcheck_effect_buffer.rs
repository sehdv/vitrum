//! The effect buffer at pixel slot 1, read back from the device after a draw.

use super::*;
use crate::d3d::D3dContext;
use crate::look::{GlassPreset, LookParams};
use crate::shape::GlassShape;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_READ,
    D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

const SIZE: u32 = 16;

fn draw(ctx: &D3dContext, pipeline: &GlassPipeline) {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: SIZE,
        Height: SIZE,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let out_desc = D3D11_TEXTURE2D_DESC {
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..desc
    };
    let (mut src, mut srv, mut dst, mut rtv) = (None, None, None, None);
    // SAFETY: each view matches the bind flag of its texture.
    unsafe {
        ctx.device
            .CreateTexture2D(&desc, None, Some(&mut src))
            .expect("source");
        ctx.device
            .CreateShaderResourceView(src.as_ref().expect("source"), None, Some(&mut srv))
            .expect("source view");
        ctx.device
            .CreateTexture2D(&out_desc, None, Some(&mut dst))
            .expect("target");
        ctx.device
            .CreateRenderTargetView(dst.as_ref().expect("target"), None, Some(&mut rtv))
            .expect("target view");
    }
    let srv = srv.expect("source view");
    let constants = GlassConstants::build(
        (SIZE, SIZE),
        [0.0, 0.0, 1.0, 1.0],
        GlassShape::RoundedRect {
            x: 0.0,
            y: 0.0,
            width: SIZE as f32,
            height: SIZE as f32,
            corner_radius_px: 4.0,
            corner_style: crate::shape::CornerStyle::Squircle(4.5),
        }
        .resolve(SIZE, SIZE),
        DropShadow {
            opacity: 0.0,
            blur_px: 0.0,
            offset_y_px: 0.0,
        },
        LookParams::from_preset(GlassPreset::Frosted).resolve(0.5),
        [GpuLens::default(); MAX_LENSES],
        0,
        None,
        0.0,
        0.0,
    );
    pipeline
        .draw(
            &ctx.context,
            &rtv.expect("target view"),
            &srv,
            &srv,
            (SIZE, SIZE),
            &constants,
        )
        .expect("draw");
}

/// The eight floats of the buffer bound at pixel slot 1.
fn slot_one(ctx: &D3dContext) -> [f32; 8] {
    let mut bound = [None];
    // SAFETY: one slot is asked for and `bound` holds one.
    unsafe { ctx.context.PSGetConstantBuffers(1, Some(&mut bound)) };
    let buffer = bound[0].take().expect("a buffer at slot 1");
    let mut desc = D3D11_BUFFER_DESC::default();
    // SAFETY: `desc` is a valid out pointer.
    unsafe { buffer.GetDesc(&mut desc) };
    assert_eq!(desc.ByteWidth, 32);
    let staging_desc = D3D11_BUFFER_DESC {
        ByteWidth: 32,
        Usage: D3D11_USAGE_STAGING,
        CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
        ..Default::default()
    };
    let mut staging = None;
    // SAFETY: `staging_desc` is a valid staging buffer of the same size as `buffer`.
    unsafe {
        ctx.device
            .CreateBuffer(&staging_desc, None, Some(&mut staging))
    }
    .expect("staging");
    let staging = staging.expect("staging");
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    let mut values = [0.0f32; 8];
    // SAFETY: `staging` is CPU readable and 32 bytes, as `values` is.
    unsafe {
        ctx.context.CopyResource(&staging, &buffer);
        ctx.context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        std::ptr::copy_nonoverlapping(mapped.pData.cast::<f32>(), values.as_mut_ptr(), 8);
        ctx.context.Unmap(&staging, 0);
    }
    values
}

fn floats(e: GpuEffects) -> [f32; 8] {
    let mut all = [0.0; 8];
    all[..4].copy_from_slice(&e.film);
    all[4..].copy_from_slice(&e.light);
    all
}

fn unbind_slot_one(ctx: &D3dContext) {
    // SAFETY: unbinding a constant buffer slot is always valid.
    unsafe { ctx.context.PSSetConstantBuffers(1, Some(&[None])) };
}

const DEFAULT: [f32; 8] = [0.0, 420.0, 0.35, 0.0, 0.0, 140.0, 0.0, 0.0];

#[test]
fn new_pipeline_binds_the_default() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    unbind_slot_one(&ctx);
    draw(&ctx, &pipeline);
    assert_eq!(slot_one(&ctx), DEFAULT);
    assert_eq!(floats(GpuEffects::default()), DEFAULT);
}

#[test]
#[allow(clippy::approx_constant)] // 6.28 is a plain value here.
fn draw_binds_the_values_last_set() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    let table = [
        GpuEffects {
            film: [1.0, 2.0, 3.0, 4.0],
            light: [5.0, 6.0, 7.0, 8.0],
        },
        GpuEffects {
            film: [-0.5, 1200.0, 1.0, 6.28],
            light: [1.0, 800.0, 63.0, 0.0],
        },
        GpuEffects {
            film: [0.0; 4],
            light: [0.0; 4],
        },
        GpuEffects::default(),
    ];
    for (i, effects) in table.iter().enumerate() {
        // An earlier value that was never drawn must leave no trace.
        pipeline
            .set_effects(&ctx.context, &table[(i + 1) % table.len()])
            .expect("set");
        pipeline.set_effects(&ctx.context, effects).expect("set");
        for _ in 0..2 {
            unbind_slot_one(&ctx);
            draw(&ctx, &pipeline);
            assert_eq!(slot_one(&ctx), floats(*effects), "row {i}");
        }
    }
}

#[test]
fn each_pipeline_binds_its_own_buffer() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let first = GlassPipeline::new(&ctx.device).expect("pipeline");
    let second = GlassPipeline::new(&ctx.device).expect("pipeline");
    let set = GpuEffects {
        film: [1.0, 2.0, 3.0, 4.0],
        light: [5.0, 6.0, 7.0, 8.0],
    };
    first.set_effects(&ctx.context, &set).expect("set");
    for (pipeline, expected) in [
        (&first, floats(set)),
        (&second, DEFAULT),
        (&first, floats(set)),
    ] {
        draw(&ctx, pipeline);
        assert_eq!(slot_one(&ctx), expected);
    }
}

/// Every bit pattern must arrive as it was set: the pipeline sanitizes nothing.
#[test]
fn any_bit_pattern_arrives_unchanged_behind_a_foreign_binding() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    let foreign = create_constant_buffer::<GpuEffects>(&ctx.device).expect("foreign");
    let special = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        f32::MIN_POSITIVE / 2.0,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        420.0,
        0.35,
        140.0,
    ];
    let mut rows = 0;
    for shift in 0..special.len() {
        for stride in [0, 1, 5] {
            let v: [f32; 8] =
                std::array::from_fn(|i| special[(shift + i * stride) % special.len()]);
            let effects = GpuEffects {
                film: [v[0], v[1], v[2], v[3]],
                light: [v[4], v[5], v[6], v[7]],
            };
            pipeline.set_effects(&ctx.context, &effects).expect("set");
            // SAFETY: `foreign` is a constant buffer of this device.
            unsafe {
                ctx.context
                    .PSSetConstantBuffers(1, Some(&[Some(foreign.clone())]));
            }
            draw(&ctx, &pipeline);
            assert_eq!(
                slot_one(&ctx).map(f32::to_bits),
                v.map(f32::to_bits),
                "shift {shift} stride {stride}: {v:?}"
            );
            rows += 1;
        }
    }
    assert_eq!(rows, 39);
}

#[test]
fn slot_zero_keeps_the_glass_constants() {
    let ctx = D3dContext::new().expect("D3D11 device");
    let pipeline = GlassPipeline::new(&ctx.device).expect("pipeline");
    pipeline
        .set_effects(&ctx.context, &GpuEffects::default())
        .expect("set");
    draw(&ctx, &pipeline);
    let mut bound = [None, None];
    // SAFETY: two slots are asked for and `bound` holds two.
    unsafe { ctx.context.PSGetConstantBuffers(0, Some(&mut bound)) };
    let widths = bound.map(|buffer| {
        let mut desc = D3D11_BUFFER_DESC::default();
        // SAFETY: `desc` is a valid out pointer.
        unsafe { buffer.expect("bound").GetDesc(&mut desc) };
        desc.ByteWidth
    });
    assert_eq!(widths, [960, 32]);
}
