//! Tells on the graphics card whether a texture region still has the pixels of the last copy.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_QUERY_DESC,
    D3D11_QUERY_OCCLUSION_PREDICATE, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
    ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
    DXGI_FORMAT_B8G8R8X8_UNORM, DXGI_FORMAT_B8G8R8X8_UNORM_SRGB, DXGI_FORMAT_R8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_UNORM,
};
use windows_core::BOOL;

use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_pixel_shader, create_vertex_shader,
    update_constant_buffer,
};
use crate::types::{CaptureError, TextureRegion};

/// Discards every equal pixel, so a sample passes only where the two differ. `asuint` compares
/// bits, and each unorm or sRGB value loads as its own float.
const SAME_PS_HLSL: &str = r#"
Texture2D<float4> current : register(t0);
Texture2D<float4> kept : register(t1);
cbuffer Origin : register(b0) { uint2 origin; uint2 at; };

float4 ps_same(float4 pos : SV_Position) : SV_Target {
    uint2 p = uint2(pos.xy);
    float4 a = current.Load(int3(p + origin, 0));
    float4 b = kept.Load(int3(p + at, 0));
    if (all(asuint(a) == asuint(b))) discard;
    return 1.0;
}
"#;

/// The longest `same` waits for the graphics card in an app.
const APP_WAIT: Duration = Duration::from_millis(4);
/// Tests also run on slow software rendering, where a late answer would count as a change.
const WAIT: Duration = if cfg!(test) {
    Duration::from_millis(250)
} else {
    APP_WAIT
};

#[cfg(test)]
#[path = "tests/same_pixels_wait.rs"]
mod wait_tests;

struct Kept {
    format: DXGI_FORMAT,
    size: (u32, u32),
    texture: ID3D11Texture2D,
    srv: ID3D11ShaderResourceView,
    /// Never read. One sample for each compared pixel needs a target of the region's size.
    target: ID3D11RenderTargetView,
}

/// A copy of a texture region and the draw that compares a later frame with it.
pub(crate) struct SamePixels {
    device: ID3D11Device,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    origin: ID3D11Buffer,
    kept: Option<Kept>,
}

impl SamePixels {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            device: device.clone(),
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps: create_pixel_shader(device, SAME_PS_HLSL, "ps_same")?,
            origin: create_constant_buffer::<[u32; 4]>(device)?,
            kept: None,
        })
    }

    /// Copies `region` of `texture` for later comparisons. On failure nothing is kept.
    pub(crate) fn keep(
        &mut self,
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
    ) {
        let old = self.kept.take();
        let Some((format, r)) = clip(texture, region) else {
            return;
        };
        let size = (r.width, r.height);
        let Some(kept) = old
            .filter(|k| (k.format, k.size) == (format, size))
            .or_else(|| self.allocate(format, size))
        else {
            return;
        };
        let source = D3D11_BOX {
            left: r.x,
            top: r.y,
            front: 0,
            right: r.x + r.width,
            bottom: r.y + r.height,
            back: 1,
        };
        // SAFETY: Both textures are live and of one format; `source` lies inside `texture` and
        // has the size of `kept.texture`.
        unsafe {
            context.CopySubresourceRegion(&kept.texture, 0, 0, 0, 0, texture, 0, Some(&source));
        }
        self.kept = Some(kept);
    }

    /// True only when every pixel of `region` is bit-equal to the kept copy. No answer within
    /// 4 ms and any error give false.
    pub(crate) fn same(
        &self,
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
    ) -> bool {
        self.same_within(context, texture, region, WAIT)
    }

    fn same_within(
        &self,
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
        wait: Duration,
    ) -> bool {
        let whole = clip(texture, region).filter(|(_, r)| {
            let kept = self.kept.as_ref();
            kept.is_some_and(|k| (r.width, r.height) == k.size)
        });
        whole.is_some() && self.compare(context, texture, region, (0, 0), wait) == Some(true)
    }

    /// Like [`Self::same`] for a part of the copy: `region` of `texture` against the pixels of the
    /// same size from `at` on in it. `None`: no answer, by an error or a late one.
    pub(crate) fn same_part(
        &self,
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
        at: (u32, u32),
    ) -> Option<bool> {
        self.compare(context, texture, region, at, WAIT)
    }

    fn compare(
        &self,
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
        at: (u32, u32),
        wait: Duration,
    ) -> Option<bool> {
        let kept = self.kept.as_ref()?;
        let (format, r) = clip(texture, region)?;
        let inside = |at: u32, part: u32, all: u32| at.checked_add(part).is_some_and(|e| e <= all);
        if format != kept.format
            || !inside(at.0, r.width, kept.size.0)
            || !inside(at.1, r.height, kept.size.1)
        {
            return None;
        }
        let mut current = None;
        // SAFETY: `texture` is live; a texture without the bind flag gives an error.
        let viewed = unsafe {
            self.device
                .CreateShaderResourceView(texture, None, Some(&mut current))
        };
        if viewed.is_err()
            || current.is_none()
            || update_constant_buffer(context, &self.origin, &[r.x, r.y, at.0, at.1]).is_err()
        {
            return None;
        }
        // A new query each time: one asked again while its last answer is pending can hand out
        // that old answer.
        let query = D3D11_QUERY_DESC {
            Query: D3D11_QUERY_OCCLUSION_PREDICATE,
            MiscFlags: 0,
        };
        let mut any_passed = None;
        // SAFETY: `query` is a valid descriptor and `any_passed` a valid out-slot.
        let created = unsafe { self.device.CreateQuery(&query, Some(&mut any_passed)) };
        let (Ok(()), Some(any_passed)) = (created, any_passed) else {
            return None;
        };
        let viewport = D3D11_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: r.width as f32,
            Height: r.height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        // SAFETY: All resources belong to this device. State left by others could drop the draw,
        // which would read as "same", so it is cleared first. That also releases a `texture` still
        // bound as a target. Views and target are unbound after the draw.
        unsafe {
            context.ClearState();
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.RSSetViewports(Some(&[viewport]));
            context.OMSetRenderTargets(Some(&[Some(kept.target.clone())]), None);
            // Colour writes stay on (the cleared blend state): with an empty write mask, hardware
            // skips the pixel shader and its `discard`, so every sample passes.
            context.VSSetShader(&self.vs, None);
            context.PSSetShader(&self.ps, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.origin.clone())]));
            context.PSSetShaderResources(0, Some(&[current, Some(kept.srv.clone())]));
            context.Begin(&any_passed);
            context.Draw(3, 0);
            context.End(&any_passed);
            context.PSSetShaderResources(0, Some(&[None, None]));
            context.OMSetRenderTargets(None, None);
        }
        let start = Instant::now();
        loop {
            // A pending query succeeds too (S_FALSE) but leaves this untouched.
            let mut passed = BOOL(-1);
            // SAFETY: A predicate query writes one BOOL, and `passed` is one.
            let read = unsafe {
                context.GetData(
                    &any_passed,
                    Some((&raw mut passed).cast()),
                    size_of::<BOOL>() as u32,
                    0,
                )
            };
            if read.is_err() {
                return None;
            }
            match passed.0 {
                // A removed device may answer with zeros.
                // SAFETY: Plain status call on a live device.
                0 => {
                    return unsafe { self.device.GetDeviceRemovedReason() }
                        .is_ok()
                        .then_some(true);
                }
                -1 if start.elapsed() < wait => std::thread::yield_now(),
                -1 => return None,
                _ => return Some(false),
            }
        }
    }

    fn allocate(&self, format: DXGI_FORMAT, size: (u32, u32)) -> Option<Kept> {
        let make = |format, bind: i32| {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: bind as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut texture = None;
            // SAFETY: `desc` is a valid 2D texture descriptor and `texture` a valid out-slot.
            unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut texture)) }.ok()?;
            texture
        };
        let texture = make(format, D3D11_BIND_SHADER_RESOURCE.0)?;
        let blank = make(DXGI_FORMAT_R8_UNORM, D3D11_BIND_RENDER_TARGET.0)?;
        let (mut srv, mut target) = (None, None);
        // SAFETY: Each texture was created with the bind flag its view needs.
        unsafe {
            self.device
                .CreateShaderResourceView(&texture, None, Some(&mut srv))
                .ok()?;
            self.device
                .CreateRenderTargetView(&blank, None, Some(&mut target))
                .ok()?;
        }
        Some(Kept {
            format,
            size,
            texture,
            srv: srv?,
            target: target?,
        })
    }
}

/// The format of `texture` and `region` cut to its bounds; `None` when nothing is left or the
/// texture cannot be compared. Integer formats cannot be read as floats, and float formats load NaNs
/// of different bits as one value.
fn clip(texture: &ID3D11Texture2D, region: TextureRegion) -> Option<(DXGI_FORMAT, TextureRegion)> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `texture` is a valid live texture.
    unsafe { texture.GetDesc(&mut desc) };
    let comparable = [
        DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
        DXGI_FORMAT_B8G8R8X8_UNORM,
        DXGI_FORMAT_B8G8R8X8_UNORM_SRGB,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
        DXGI_FORMAT_R10G10B10A2_UNORM,
    ]
    .contains(&desc.Format);
    let width = region.width.min(desc.Width.saturating_sub(region.x));
    let height = region.height.min(desc.Height.saturating_sub(region.y));
    let usable = comparable && desc.ArraySize == 1 && desc.SampleDesc.Count == 1;
    (usable && width > 0 && height > 0).then_some((
        desc.Format,
        TextureRegion {
            width,
            height,
            ..region
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blur::BlurPyramid;
    use crate::d3d::D3dContext;
    use crate::glass_shader::{GlassConstants, GlassPipeline};
    use crate::lens::LensBank;
    use crate::look::{GlassPreset, LookParams};
    use crate::shape::{DropShadow, GlassShape};
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11_SUBRESOURCE_DATA,
        D3D11CreateDevice,
    };
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT_R8G8B8A8_UINT, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
    };

    /// Long enough that a false answer is never a timeout.
    const LONG: Duration = Duration::from_secs(20);
    const SRV: i32 = D3D11_BIND_SHADER_RESOURCE.0;

    /// Format, bytes per pixel, bits of a pixel that hold colour or alpha.
    const FORMATS: [(DXGI_FORMAT, usize, usize); 7] = [
        (DXGI_FORMAT_B8G8R8A8_UNORM, 4, 32),
        (DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, 4, 32),
        (DXGI_FORMAT_B8G8R8X8_UNORM, 4, 24),
        (DXGI_FORMAT_B8G8R8X8_UNORM_SRGB, 4, 24),
        (DXGI_FORMAT_R8G8B8A8_UNORM, 4, 32),
        (DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, 4, 32),
        (DXGI_FORMAT_R10G10B10A2_UNORM, 4, 32),
    ];

    fn warp() -> (ID3D11Device, ID3D11DeviceContext) {
        let (mut device, mut context) = (None, None);
        // SAFETY: Valid local out-slots; WARP needs no adapter.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
        }
        .expect("WARP device");
        (device.expect("device"), context.expect("context"))
    }

    fn desc(format: DXGI_FORMAT, w: u32, h: u32, bind: i32) -> D3D11_TEXTURE2D_DESC {
        D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: bind as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        }
    }

    fn create(
        device: &ID3D11Device,
        desc: D3D11_TEXTURE2D_DESC,
        pixels: Option<&[u8]>,
    ) -> ID3D11Texture2D {
        let init = pixels.map(|p| D3D11_SUBRESOURCE_DATA {
            pSysMem: p.as_ptr().cast(),
            SysMemPitch: (p.len() / desc.Height as usize) as u32,
            SysMemSlicePitch: 0,
        });
        let mut texture = None;
        // SAFETY: `pixels`, when given, holds every row of `desc`.
        unsafe {
            device.CreateTexture2D(
                &desc,
                init.as_ref().map(std::ptr::from_ref),
                Some(&mut texture),
            )
        }
        .expect("texture");
        texture.expect("non-null texture")
    }

    fn image(device: &ID3D11Device, format: DXGI_FORMAT, w: u32, p: &[u8]) -> ID3D11Texture2D {
        let h = (p.len() / 4) as u32 / w;
        create(device, desc(format, w, h, SRV), Some(p))
    }

    /// Seeded bytes.
    fn noise(len: usize) -> Vec<u8> {
        let mut x = 0x9E37_79B9u32;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 8) as u8
            })
            .collect()
    }

    fn rect(x: u32, y: u32, width: u32, height: u32) -> TextureRegion {
        TextureRegion {
            x,
            y,
            width,
            height,
        }
    }

    /// WARP, and the graphics card, which skips work that WARP does. CI has no graphics card,
    /// so both are WARP there and the hardware path is not used in CI.
    fn devices() -> [(ID3D11Device, ID3D11DeviceContext); 2] {
        let hardware = D3dContext::new().expect("D3D11 device");
        [warp(), (hardware.device, hardware.context)]
    }

    #[test]
    fn equal_pixels_are_the_same() {
        for (device, context) in devices() {
            let mut pixels = SamePixels::new(&device).expect("new");
            for (format, bpp, _) in FORMATS {
                for (w, h) in [(1, 1), (7, 5), (64, 64)] {
                    let data = noise((w + 3) as usize * (h + 2) as usize * bpp);
                    let first = image(&device, format, w + 3, &data);
                    let second = image(&device, format, w + 3, &data);
                    let region = rect(3, 2, w, h);
                    pixels.keep(&context, &first, region);
                    for texture in [&first, &second] {
                        assert!(
                            pixels.same_within(&context, texture, region, LONG),
                            "{format:?} {w}x{h}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn one_changed_bit_anywhere_in_the_region_is_found() {
        for (device, context) in devices() {
            let mut pixels = SamePixels::new(&device).expect("new");
            let region = rect(5, 4, 17, 11);
            let random = noise(16);
            let mut places = vec![(0, 0), (16, 0), (0, 10), (16, 10)];
            places.extend([(8, 0), (8, 10), (0, 5), (16, 5)]);
            places.extend(
                random
                    .chunks(2)
                    .map(|p| (u32::from(p[0]) % 17, u32::from(p[1]) % 11)),
            );
            for (format, bpp, bits) in FORMATS {
                let data = noise(40 * 30 * bpp);
                pixels.keep(&context, &image(&device, format, 40, &data), region);
                let found = |x: u32, y: u32, bit: usize| {
                    let mut changed = data.clone();
                    let at = ((region.y + y) * 40 + region.x + x) as usize * bpp;
                    changed[at + bit / 8] ^= 1 << (bit % 8);
                    let texture = image(&device, format, 40, &changed);
                    assert!(
                        !pixels.same_within(&context, &texture, region, LONG),
                        "{format:?} bit {bit} at {x},{y}"
                    );
                };
                for bit in 0..bits {
                    found(9, 6, bit);
                }
                for (i, &(x, y)) in places.iter().enumerate() {
                    found(x, y, i * 7 % bits);
                    found(x, y, 0);
                }
            }
        }
    }

    #[test]
    fn a_change_outside_the_region_keeps_it_the_same() {
        let (device, context) = warp();
        let mut pixels = SamePixels::new(&device).expect("new");
        let region = rect(5, 4, 17, 11);
        let data = noise(40 * 30 * 4);
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        pixels.keep(&context, &image(&device, format, 40, &data), region);
        for (x, y) in [
            (4, 4),
            (22, 14),
            (5, 3),
            (21, 15),
            (4, 3),
            (22, 15),
            (39, 29),
        ] {
            let mut changed = data.clone();
            changed[(y * 40 + x) * 4] ^= 1;
            let texture = image(&device, format, 40, &changed);
            assert!(
                pixels.same_within(&context, &texture, region, LONG),
                "{x},{y}"
            );
        }
    }

    #[test]
    fn keep_after_a_change_makes_it_the_same_again() {
        let (device, context) = warp();
        let mut pixels = SamePixels::new(&device).expect("new");
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let data = noise(16 * 16 * 4);
        let mut changed = data.clone();
        changed[100] ^= 1;
        let old = image(&device, format, 16, &data);
        let new = image(&device, format, 16, &changed);
        let region = rect(0, 0, 16, 16);
        pixels.keep(&context, &old, region);
        assert!(!pixels.same_within(&context, &new, region, LONG));
        pixels.keep(&context, &new, region);
        assert!(pixels.same_within(&context, &new, region, LONG));
        assert!(!pixels.same_within(&context, &old, region, LONG));
    }

    #[test]
    fn a_region_past_the_edge_is_clipped_the_same_way_in_both_calls() {
        let (device, context) = warp();
        let mut pixels = SamePixels::new(&device).expect("new");
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let texture = image(&device, format, 16, &noise(16 * 12 * 4));
        for region in [rect(10, 8, 100, 100), rect(10, 8, u32::MAX, u32::MAX)] {
            pixels.keep(&context, &texture, region);
            for again in [region, rect(10, 8, 6, 4)] {
                assert!(
                    pixels.same_within(&context, &texture, again, LONG),
                    "{again:?}"
                );
            }
        }
    }

    #[test]
    fn without_a_matching_copy_nothing_is_the_same() {
        let (device, context) = warp();
        let mut pixels = SamePixels::new(&device).expect("new");
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let zeros = vec![0u8; 16 * 16 * 4];
        let texture = image(&device, format, 16, &zeros);
        let region = rect(0, 0, 8, 8);
        assert!(!pixels.same_within(&context, &texture, region, LONG));

        pixels.keep(&context, &texture, region);
        for other in [
            rect(0, 0, 7, 8),
            rect(0, 0, 8, 9),
            rect(0, 0, 0, 8),
            rect(0, 0, 8, 0),
            rect(16, 0, 8, 8),
            rect(0, u32::MAX, 8, 8),
        ] {
            assert!(
                !pixels.same_within(&context, &texture, other, LONG),
                "{other:?}"
            );
        }
        let rgba = image(&device, DXGI_FORMAT_R8G8B8A8_UNORM, 16, &zeros);
        assert!(!pixels.same_within(&context, &rgba, region, LONG));

        let base = desc(format, 16, 16, SRV);
        let unusable = [
            create(
                &device,
                desc(format, 16, 16, D3D11_BIND_RENDER_TARGET.0),
                None,
            ),
            create(&device, desc(DXGI_FORMAT_R8G8B8A8_UINT, 16, 16, SRV), None),
            create(
                &device,
                desc(DXGI_FORMAT_R16G16B16A16_FLOAT, 16, 16, SRV),
                None,
            ),
            create(
                &device,
                D3D11_TEXTURE2D_DESC {
                    ArraySize: 2,
                    ..base
                },
                None,
            ),
            create(
                &device,
                D3D11_TEXTURE2D_DESC {
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 4,
                        Quality: 0,
                    },
                    ..base
                },
                None,
            ),
        ];
        for (i, bad) in unusable.iter().enumerate() {
            pixels.keep(&context, &texture, region);
            assert!(!pixels.same_within(&context, bad, region, LONG), "same {i}");
            // The first one has no view but can be copied, so only its comparison fails.
            if i > 0 {
                pixels.keep(&context, bad, region);
                assert!(
                    !pixels.same_within(&context, bad, region, LONG),
                    "itself {i}"
                );
                assert!(
                    !pixels.same_within(&context, &texture, region, LONG),
                    "keep {i}"
                );
            }
        }
        pixels.keep(&context, &texture, region);
        pixels.keep(&context, &texture, rect(0, 0, 0, 0));
        assert!(!pixels.same_within(&context, &texture, region, LONG));
    }

    #[test]
    fn a_texture_still_bound_as_target_is_compared_by_its_pixels() {
        let (device, context) = warp();
        let mut pixels = SamePixels::new(&device).expect("new");
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let region = rect(0, 0, 8, 8);
        let zeros = image(&device, format, 8, &[0u8; 8 * 8 * 4]);
        pixels.keep(&context, &zeros, region);
        for (fill, same) in [(0u8, true), (9, false)] {
            let both = SRV | D3D11_BIND_RENDER_TARGET.0;
            let texture = create(&device, desc(format, 8, 8, both), Some(&[fill; 8 * 8 * 4]));
            let mut rtv = None;
            // SAFETY: `texture` has the render-target bind flag.
            unsafe {
                device
                    .CreateRenderTargetView(&texture, None, Some(&mut rtv))
                    .expect("rtv");
                context.OMSetRenderTargets(Some(&[rtv]), None);
            }
            assert_eq!(pixels.same_within(&context, &texture, region, LONG), same);
        }
    }

    #[test]
    fn same_answers_within_its_own_wait() {
        let (device, context) = warp();
        let mut pixels = SamePixels::new(&device).expect("new");
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let texture = image(&device, format, 8, &[7u8; 8 * 8 * 4]);
        let other = image(&device, format, 8, &[8u8; 8 * 8 * 4]);
        let region = rect(0, 0, 8, 8);
        pixels.keep(&context, &texture, region);
        // WARP can pass 4 ms, at the first draws and while other tests load the processor.
        let start = Instant::now();
        while !pixels.same(&context, &texture, region) {
            assert!(start.elapsed() < LONG, "no answer within 4 ms in {LONG:?}");
            std::thread::sleep(WAIT);
        }
        assert!(!pixels.same(&context, &other, region));
        assert!(!pixels.same_within(&context, &other, region, Duration::ZERO));
    }

    #[test]
    fn blur_and_glass_draw_the_same_picture_after_a_comparison() {
        let (device, context) = warp();
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let (w, h) = (128u32, 128u32);
        let source = image(&device, format, w, &noise((w * h * 4) as usize));
        let mut source_srv = None;
        // SAFETY: `source` has the shader-resource bind flag.
        unsafe { device.CreateShaderResourceView(&source, None, Some(&mut source_srv)) }
            .expect("srv");
        let source_srv = source_srv.expect("srv");
        let mut blur = BlurPyramid::new(&device).expect("blur");
        let glass = GlassPipeline::new(&device).expect("glass");
        let look = LookParams::from_preset(GlassPreset::Frosted).resolve(0.5);
        let shape = GlassShape::RoundedRect {
            x: 8.0,
            y: 8.0,
            width: 112.0,
            height: 112.0,
            corner_radius_px: 18.0,
            corner_style: crate::shape::CornerStyle::Squircle(4.5),
        }
        .resolve(w, h);
        let shadow = DropShadow {
            opacity: 0.4,
            blur_px: 12.0,
            offset_y_px: 4.0,
        };
        let (lenses, lens_count) = LensBank::new().pack_gpu();
        let constants = GlassConstants::build(
            (w, h),
            [0.0, 0.0, 1.0, 1.0],
            shape,
            shadow,
            look,
            lenses,
            lens_count,
            None,
            0.5,
            0.0,
        );
        let mut picture = || {
            let target = create(
                &device,
                desc(format, w, h, D3D11_BIND_RENDER_TARGET.0),
                None,
            );
            let mut rtv = None;
            // SAFETY: `target` has the render-target bind flag.
            unsafe { device.CreateRenderTargetView(&target, None, Some(&mut rtv)) }.expect("rtv");
            let (blurred, _, _) = blur
                .run(
                    &device,
                    &context,
                    &source_srv,
                    (w, h),
                    [0.0, 0.0, 1.0, 1.0],
                    (w, h),
                    look.blur_passes,
                    look.blur_offset,
                )
                .expect("blur");
            glass
                .draw(
                    &context,
                    &rtv.expect("rtv"),
                    &source_srv,
                    blurred,
                    (w, h),
                    &constants,
                )
                .expect("glass");
            read_back(&device, &context, &target)
        };
        let before = picture();
        assert!(before.iter().any(|&b| b != 0));
        let mut pixels = SamePixels::new(&device).expect("new");
        let region = rect(0, 0, w, h);
        pixels.keep(&context, &source, region);
        assert!(pixels.same_within(&context, &source, region, LONG));
        assert!(picture() == before);
    }

    /// The BGRA bytes of a whole texture on any device.
    fn read_back(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        texture: &ID3D11Texture2D,
    ) -> Vec<u8> {
        let mut d3d = D3dContext::new().expect("D3D11 device");
        d3d.device = device.clone();
        d3d.context = context.clone();
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is live.
        unsafe { texture.GetDesc(&mut desc) };
        d3d.readback_region_bgra(texture, rect(0, 0, desc.Width, desc.Height))
            .expect("readback")
    }

    #[test]
    #[ignore = "prints a time on the hardware device; run with --ignored --nocapture"]
    fn time_of_one_comparison_at_1920x1200() {
        let d3d = D3dContext::new().expect("D3D11 device");
        let mut pixels = SamePixels::new(&d3d.device).expect("new");
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let texture = image(&d3d.device, format, 1920, &noise(1920 * 1200 * 4));
        let region = rect(0, 0, 1920, 1200);
        pixels.keep(&d3d.context, &texture, region);
        assert!(pixels.same_within(&d3d.context, &texture, region, LONG));
        let mut times: Vec<f64> = (0..101)
            .map(|_| {
                let start = Instant::now();
                assert!(pixels.same_within(&d3d.context, &texture, region, LONG));
                start.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("median {:.3} ms, worst {:.3} ms", times[50], times[100]);
        let answered = (0..100)
            .filter(|_| pixels.same(&d3d.context, &texture, region))
            .count();
        println!("{answered} of 100 answered within 4 ms");
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_same_pixels.rs"]
mod selfcheck_same_pixels;
