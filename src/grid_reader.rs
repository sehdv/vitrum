//! Shrinks the backdrop behind a window to 64 x 36 px on the GPU and reads it back without
//! waiting.

use windows::Win32::Graphics::Direct3D::D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_CPU_ACCESS_READ, D3D11_MAP_FLAG_DO_NOT_WAIT, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_TEXTURE2D_DESC, D3D11_USAGE, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_STAGING, D3D11_VIEWPORT, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11ShaderResourceView, ID3D11Texture2D,
    ID3D11VertexShader,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::DXGI_ERROR_WAS_STILL_DRAWING;

use crate::backdrop_grid::BackdropGrid;
use crate::shader::{
    FULLSCREEN_VS_HLSL, create_constant_buffer, create_pixel_shader, create_vertex_shader,
    update_constant_buffer,
};
use crate::types::CaptureError;

const WIDTH: u32 = 64;
const HEIGHT: u32 = 36;

/// Each output px is the area mean of the source px it covers; `Load` with clamped coordinates
/// repeats the edge.
// shortcut: at most 256 source px per axis and output px, exact up to a crop of
// 16384 x 9216 px; halve the source first if a larger one is ever needed.
const AREA_MEAN_HLSL: &str = r#"
cbuffer AreaParams : register(b0) {
    float2 origin; // crop start in source px
    float2 step;   // source px per output px
    int2 last;     // last source px
    int2 _pad;
};
Texture2D src_tex : register(t0);

float4 ps_area(float4 pos : SV_Position) : SV_Target {
    float2 a = origin + floor(pos.xy) * step;
    float2 b = a + max(step, 0.01);
    float2 first = floor(a);
    uint2 n = uint2(min(ceil(b) - first, 256.0));
    float3 sum = 0.0;
    float total = 0.0;
    [loop] for (uint y = 0; y < n.y; y++) {
        float py = first.y + y;
        float wy = min(b.y, py + 1.0) - max(a.y, py);
        [loop] for (uint x = 0; x < n.x; x++) {
            float px = first.x + x;
            float w = wy * (min(b.x, px + 1.0) - max(a.x, px));
            sum += src_tex.Load(int3(clamp(int2(px, py), int2(0, 0), last), 0)).rgb * w;
            total += w;
        }
    }
    return float4(sum / max(total, 1e-6), 1.0);
}
"#;

#[repr(C)]
#[derive(Clone, Copy)]
struct AreaParams {
    origin: [f32; 2],
    step: [f32; 2],
    last: [i32; 2],
    _pad: [i32; 2],
}

const _: () = assert!(std::mem::size_of::<AreaParams>() == 32);

/// One backdrop readback at a time.
pub(crate) struct GridReader {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cbuffer: ID3D11Buffer,
    target: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    staging: ID3D11Texture2D,
    pending: bool,
}

impl GridReader {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        let target = create_texture(
            device,
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET.0 as u32,
            0,
        )?;
        let staging = create_texture(
            device,
            D3D11_USAGE_STAGING,
            0,
            D3D11_CPU_ACCESS_READ.0 as u32,
        )?;
        let mut rtv = None;
        // SAFETY: `target` has `D3D11_BIND_RENDER_TARGET`.
        unsafe { device.CreateRenderTargetView(&target, None, Some(&mut rtv)) }
            .map_err(|e| CaptureError::win("CreateRenderTargetView(grid)", e))?;
        Ok(Self {
            vs: create_vertex_shader(device, FULLSCREEN_VS_HLSL, "vs_main")?,
            ps: create_pixel_shader(device, AREA_MEAN_HLSL, "ps_area")?,
            cbuffer: create_constant_buffer::<AreaParams>(device)?,
            target,
            rtv: rtv.ok_or(CaptureError::Unsupported("grid RTV null"))?,
            staging,
            pending: false,
        })
    }

    /// Starts shrinking `uv_rect` = `[u0, v0, du, dv]` of `source`. Returns `false` without
    /// doing anything while an earlier request is under way.
    pub(crate) fn request(
        &mut self,
        context: &ID3D11DeviceContext,
        source: &ID3D11ShaderResourceView,
        source_size: (u32, u32),
        uv_rect: [f32; 4],
    ) -> Result<bool, CaptureError> {
        let [u, v, du, dv] = uv_rect;
        if source_size.0 == 0 || source_size.1 == 0 {
            return Err(CaptureError::Unsupported("grid source is empty"));
        }
        if !uv_rect.iter().all(|c| c.is_finite()) || du < 0.0 || dv < 0.0 {
            return Err(CaptureError::Unsupported("grid uv rect is invalid"));
        }
        if self.pending {
            return Ok(false);
        }
        let (w, h) = (source_size.0 as f32, source_size.1 as f32);
        let (span_w, span_h) = (du * w, dv * h);
        // A crop wholly outside the source shows the same edge from just beyond it, where
        // `f32` still tells one px from the next.
        let params = AreaParams {
            origin: [
                (u * w).clamp(-span_w - 1.0, w + 1.0),
                (v * h).clamp(-span_h - 1.0, h + 1.0),
            ],
            step: [span_w / WIDTH as f32, span_h / HEIGHT as f32],
            last: [source_size.0 as i32 - 1, source_size.1 as i32 - 1],
            _pad: [0; 2],
        };
        update_constant_buffer(context, &self.cbuffer, &params)?;
        let viewport = D3D11_VIEWPORT {
            Width: WIDTH as f32,
            Height: HEIGHT as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // SAFETY: All objects are live and from one device. The target is bound before the
        // source so that no earlier target can alias it, and both are unbound after the draw.
        // `staging` matches `target` in size and format. `Flush` submits the copy, so that
        // polling it finishes even if nothing else is drawn.
        unsafe {
            context.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            context.VSSetShader(&self.vs, None);
            context.PSSetShader(&self.ps, None);
            context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            context.RSSetViewports(Some(&[viewport]));
            context.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None);
            context.PSSetShaderResources(0, Some(&[Some(source.clone())]));
            context.Draw(3, 0);
            context.PSSetShaderResources(0, Some(&[None]));
            context.OMSetRenderTargets(Some(&[None]), None);
            context.CopyResource(&self.staging, &self.target);
            context.Flush();
        }
        self.pending = true;
        Ok(true)
    }

    /// The grid of the last request once the GPU is done with it; never waits.
    pub(crate) fn try_take(
        &mut self,
        context: &ID3D11DeviceContext,
    ) -> Result<Option<BackdropGrid>, CaptureError> {
        let Some(pixels) = self.try_take_pixels(context)? else {
            return Ok(None);
        };
        BackdropGrid::from_bgra(&pixels, WIDTH, HEIGHT)
            .ok_or(CaptureError::Unsupported("grid picture rejected"))
            .map(Some)
    }

    /// Forgets the request under way; its result is never returned.
    pub(crate) fn cancel(&mut self) {
        // The next copy into `staging` is ordered after this one and replaces it.
        self.pending = false;
    }

    fn try_take_pixels(
        &mut self,
        context: &ID3D11DeviceContext,
    ) -> Result<Option<Vec<u8>>, CaptureError> {
        if !self.pending {
            return Ok(None);
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: `staging` is a CPU-readable staging texture and is not mapped.
        let result = unsafe {
            context.Map(
                &self.staging,
                0,
                D3D11_MAP_READ,
                D3D11_MAP_FLAG_DO_NOT_WAIT.0 as u32,
                Some(&mut mapped),
            )
        };
        if let Err(e) = result {
            if e.code() == DXGI_ERROR_WAS_STILL_DRAWING {
                return Ok(None);
            }
            self.pending = false;
            return Err(CaptureError::win("Map(grid)", e));
        }
        self.pending = false;
        let row = WIDTH as usize * 4;
        let mut pixels = vec![0u8; row * HEIGHT as usize];
        for (y, out) in pixels.chunks_exact_mut(row).enumerate() {
            // SAFETY: The mapped texture has `HEIGHT` rows of `RowPitch` >= `row` bytes.
            let src = unsafe {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                std::slice::from_raw_parts(start, row)
            };
            out.copy_from_slice(src);
        }
        // SAFETY: `staging` was mapped above.
        unsafe { context.Unmap(&self.staging, 0) };
        Ok(Some(pixels))
    }
}

fn create_texture(
    device: &ID3D11Device,
    usage: D3D11_USAGE,
    bind: u32,
    cpu_access: u32,
) -> Result<ID3D11Texture2D, CaptureError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: WIDTH,
        Height: HEIGHT,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: usage,
        BindFlags: bind,
        CPUAccessFlags: cpu_access,
        MiscFlags: 0,
    };
    let mut texture = None;
    // SAFETY: `desc` is a valid BGRA8 descriptor.
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
        .map_err(|e| CaptureError::win("CreateTexture2D(grid)", e))?;
    texture.ok_or(CaptureError::Unsupported("grid texture null"))
}

#[cfg(test)]
#[path = "tests/selfcheck_grid_reader.rs"]
mod selfcheck_grid_reader;

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::Graphics::Direct3D11::{
        D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
    };

    use super::*;
    use crate::blur::BlurPyramid;
    use crate::d3d::D3dContext;

    const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
    const RED: [u8; 3] = [0, 0, 255];
    const BLUE: [u8; 3] = [255, 0, 0];

    /// A BGRA source and its pixels, `f(x, y)` = `[b, g, r]`.
    fn source(
        d3d: &D3dContext,
        (w, h): (u32, u32),
        f: impl Fn(u32, u32) -> [u8; 3],
    ) -> (ID3D11ShaderResourceView, Vec<[u8; 3]>) {
        let pixels: Vec<[u8; 3]> = (0..w * h).map(|i| f(i % w, i / w)).collect();
        let bytes: Vec<u8> = pixels
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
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
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr().cast(),
            SysMemPitch: w * 4,
            SysMemSlicePitch: 0,
        };
        let mut texture = None;
        // SAFETY: `bytes` holds `w * h * 4` bytes matching `desc`.
        unsafe {
            d3d.device
                .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
        }
        .expect("texture");
        let mut srv = None;
        // SAFETY: `texture` has `D3D11_BIND_SHADER_RESOURCE`.
        unsafe {
            d3d.device
                .CreateShaderResourceView(&texture.expect("texture"), None, Some(&mut srv))
        }
        .expect("srv");
        (srv.expect("srv"), pixels)
    }

    fn setup() -> (D3dContext, GridReader) {
        let d3d = D3dContext::new().expect("D3D11 device");
        let reader = GridReader::new(&d3d.device).expect("reader");
        (d3d, reader)
    }

    /// Polls until the pending result arrives.
    fn wait(d3d: &D3dContext, reader: &mut GridReader) -> Vec<u8> {
        let start = Instant::now();
        loop {
            if let Some(pixels) = reader.try_take_pixels(&d3d.context).expect("take") {
                return pixels;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "no result");
            std::thread::yield_now();
        }
    }

    fn solid(pixels: &[u8], bgr: [u8; 3]) -> bool {
        pixels.chunks_exact(4).all(|p| p[..3] == bgr)
    }

    /// The area mean computed on the CPU, with out-of-range px repeating the edge.
    fn cpu_mean(pixels: &[[u8; 3]], (w, h): (u32, u32), uv: [f32; 4]) -> Vec<[f64; 3]> {
        let span = |start: f32, len: f32, size: u32, cells: u32, i: u32| {
            let step = f64::from(len) * f64::from(size) / f64::from(cells);
            let a = f64::from(start) * f64::from(size) + f64::from(i) * step;
            let b = a + step.max(0.01);
            (a.floor() as i64..b.ceil() as i64)
                .map(|p| {
                    let weight = b.min(p as f64 + 1.0) - a.max(p as f64);
                    (p.clamp(0, i64::from(size) - 1) as usize, weight)
                })
                .collect::<Vec<_>>()
        };
        (0..WIDTH * HEIGHT)
            .map(|i| {
                let xs = span(uv[0], uv[2], w, WIDTH, i % WIDTH);
                let ys = span(uv[1], uv[3], h, HEIGHT, i / WIDTH);
                let (mut sum, mut total) = ([0.0; 3], 0.0);
                for &(y, wy) in &ys {
                    for &(x, wx) in &xs {
                        let p = pixels[y * w as usize + x];
                        for c in 0..3 {
                            sum[c] += f64::from(p[c]) * wx * wy;
                        }
                        total += wx * wy;
                    }
                }
                sum.map(|s| s / total)
            })
            .collect()
    }

    #[test]
    fn one_px_checkerboard_gives_mid_grey_everywhere() {
        let (d3d, mut reader) = setup();
        let size = (2560, 1440);
        let (srv, _) = source(&d3d, size, |x, y| [((x + y) % 2) as u8 * 255; 3]);
        for round in 0..5 {
            let start = Instant::now();
            assert!(reader.request(&d3d.context, &srv, size, FULL).unwrap());
            let requested = start.elapsed();
            let pixels = wait(&d3d, &mut reader);
            eprintln!(
                "round {round}: request {requested:?}, result {:?}",
                start.elapsed()
            );
            for (i, p) in pixels.chunks_exact(4).enumerate() {
                assert!(
                    p[..3].iter().all(|&c| c.abs_diff(127) <= 3),
                    "px {i}: {p:?}"
                );
            }
        }
    }

    #[test]
    fn matches_the_cpu_area_mean() {
        let (d3d, mut reader) = setup();
        type Picture = fn(u32, u32) -> [u8; 3];
        let pictures: [Picture; 3] = [
            |x, y| {
                let h = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663))
                    .wrapping_mul(2_654_435_761);
                [(h >> 8) as u8, (h >> 16) as u8, (h >> 24) as u8]
            },
            |x, y| [(x % 256) as u8, (y % 256) as u8, ((x + y) / 4 % 256) as u8],
            |x, y| [(x % 3) as u8 * 120, (y % 2) as u8 * 255, 40],
        ];
        let sizes = [(640, 360), (333, 191), (50, 20), (1, 1)];
        let rects = [
            FULL,
            [0.25, 0.25, 0.5, 0.5],
            [0.113, 0.207, 0.631, 0.519],
            [-0.25, -0.5, 1.5, 2.0],
            [0.8, 0.9, 0.4, 0.3],
            [2.0, 2.0, 0.5, 0.5],
            [-3.0, 0.2, 0.5, 0.5],
            [0.3, 0.6, 0.0, 0.0],
        ];
        for (which, picture) in pictures.iter().enumerate() {
            for size in sizes {
                let (srv, pixels) = source(&d3d, size, picture);
                for uv in rects {
                    assert!(reader.request(&d3d.context, &srv, size, uv).unwrap());
                    let got = wait(&d3d, &mut reader);
                    let want = cpu_mean(&pixels, size, uv);
                    for (i, (g, w)) in got.chunks_exact(4).zip(&want).enumerate() {
                        for c in 0..3 {
                            assert!(
                                (f64::from(g[c]) - w[c]).abs() <= 2.0,
                                "picture {which} {size:?} {uv:?} px {i}: {g:?} != {w:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn grid_channels_are_in_rgb_order() {
        let (d3d, mut reader) = setup();
        for (bgr, rgb) in [
            (RED, [1.0, 0.0, 0.0]),
            ([0, 255, 0], [0.0, 1.0, 0.0]),
            (BLUE, [0.0, 0.0, 1.0]),
        ] {
            let (srv, _) = source(&d3d, (128, 72), |_, _| bgr);
            assert!(reader.request(&d3d.context, &srv, (128, 72), FULL).unwrap());
            let start = Instant::now();
            let grid = loop {
                if let Some(grid) = reader.try_take(&d3d.context).unwrap() {
                    break grid;
                }
                assert!(start.elapsed() < Duration::from_secs(10), "no grid");
            };
            assert_eq!(grid.mean().rgb, rgb);
        }
    }

    #[test]
    fn one_request_at_a_time_and_cancel_drops_it() {
        let (d3d, mut reader) = setup();
        let size = (640, 360);
        let (red, _) = source(&d3d, size, |_, _| RED);
        let (blue, _) = source(&d3d, size, |_, _| BLUE);
        assert!(reader.try_take(&d3d.context).unwrap().is_none());
        reader.cancel();
        for _ in 0..20 {
            assert!(reader.request(&d3d.context, &red, size, FULL).unwrap());
            assert!(!reader.request(&d3d.context, &blue, size, FULL).unwrap());
            assert!(solid(&wait(&d3d, &mut reader), RED));
            assert!(reader.try_take(&d3d.context).unwrap().is_none());

            assert!(reader.request(&d3d.context, &red, size, FULL).unwrap());
            reader.cancel();
            assert!(reader.try_take(&d3d.context).unwrap().is_none());
            assert!(reader.request(&d3d.context, &blue, size, FULL).unwrap());
            assert!(solid(&wait(&d3d, &mut reader), BLUE));
        }
    }

    #[test]
    fn bad_input_is_refused_and_extreme_input_finishes() {
        let (d3d, mut reader) = setup();
        let (srv, _) = source(&d3d, (64, 36), |_, _| RED);
        let ok = (64, 36);
        for (size, uv) in [
            ((0, 36), FULL),
            ((64, 0), FULL),
            (ok, [f32::NAN, 0.0, 1.0, 1.0]),
            (ok, [0.0, f32::INFINITY, 1.0, 1.0]),
            (ok, [0.0, 0.0, f32::NEG_INFINITY, 1.0]),
            (ok, [0.0, 0.0, -1.0, 1.0]),
            (ok, [0.0, 0.0, 1.0, -0.1]),
        ] {
            let result = reader.request(&d3d.context, &srv, size, uv);
            assert!(
                matches!(result, Err(CaptureError::Unsupported(_))),
                "{size:?} {uv:?}"
            );
        }
        for uv in [
            [1e9, -1e9, 1e9, 1e9],
            [0.0, 0.0, 1e30, 1e30],
            [-f32::MAX, f32::MAX, f32::MAX, f32::MAX],
        ] {
            assert!(
                reader.request(&d3d.context, &srv, ok, uv).unwrap(),
                "{uv:?}"
            );
            wait(&d3d, &mut reader);
        }
        assert!(reader.request(&d3d.context, &srv, ok, FULL).unwrap());
        assert!(solid(&wait(&d3d, &mut reader), RED));
    }

    #[test]
    fn works_after_the_blur_and_leaves_nothing_bound() {
        let (d3d, mut reader) = setup();
        let (srv, _) = source(&d3d, (256, 144), |_, _| RED);
        let mut blur = BlurPyramid::new(&d3d.device).expect("blur");
        let (blurred, _, size) = blur
            .run(
                &d3d.device,
                &d3d.context,
                &srv,
                (256, 144),
                FULL,
                (256, 144),
                3,
                1.0,
            )
            .expect("blur run");
        assert!(reader.request(&d3d.context, blurred, size, FULL).unwrap());
        let mut bound_srv = [None];
        let mut bound_rtv = [None];
        // SAFETY: Reading one bound slot of each kind into local arrays.
        unsafe {
            d3d.context.PSGetShaderResources(0, Some(&mut bound_srv));
            d3d.context.OMGetRenderTargets(Some(&mut bound_rtv), None);
        }
        assert!(bound_srv[0].is_none() && bound_rtv[0].is_none());
        assert!(solid(&wait(&d3d, &mut reader), RED));
    }
}
