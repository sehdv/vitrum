//! Attack tests for the grid reader.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_FORMAT_R8G8B8A8_UNORM};

use super::*;
use crate::d3d::D3dContext;

const FULL: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
/// Far more source px than the shader reads at most: keeps the GPU busy for a while.
const HEAVY: [f32; 4] = [0.0, 0.0, 1000.0, 1000.0];

fn setup() -> (D3dContext, GridReader) {
    let d3d = D3dContext::new().expect("D3D11 device");
    let reader = GridReader::new(&d3d.device).expect("reader");
    (d3d, reader)
}

/// A texture of `format` whose px `(x, y)` holds the bytes `f(x, y)` and alpha 7.
fn texture(
    d3d: &D3dContext,
    (w, h): (u32, u32),
    format: DXGI_FORMAT,
    f: impl Fn(u32, u32) -> [u8; 3],
) -> (ID3D11Texture2D, ID3D11ShaderResourceView) {
    let bytes: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            let p = f(i % w, i / w);
            [p[0], p[1], p[2], 7]
        })
        .collect();
    let desc = D3D11_TEXTURE2D_DESC {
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
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: bytes.as_ptr().cast(),
        SysMemPitch: w * 4,
        SysMemSlicePitch: 0,
    };
    let mut tex = None;
    // SAFETY: `bytes` holds `w * h * 4` bytes matching `desc`.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&init), Some(&mut tex))
    }
    .expect("texture");
    let tex = tex.expect("texture");
    let mut srv = None;
    // SAFETY: `tex` has `D3D11_BIND_SHADER_RESOURCE`.
    unsafe {
        d3d.device
            .CreateShaderResourceView(&tex, None, Some(&mut srv))
    }
    .expect("srv");
    (tex, srv.expect("srv"))
}

fn bgra(
    d3d: &D3dContext,
    size: (u32, u32),
    f: impl Fn(u32, u32) -> [u8; 3],
) -> ID3D11ShaderResourceView {
    texture(d3d, size, DXGI_FORMAT_B8G8R8A8_UNORM, f).1
}

/// Polls until the pending result arrives; the deadline only ends a hang.
fn wait(d3d: &D3dContext, reader: &mut GridReader) -> Vec<u8> {
    let start = Instant::now();
    loop {
        if let Some(pixels) = reader.try_take_pixels(&d3d.context).expect("take") {
            return pixels;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no result");
        std::thread::yield_now();
    }
}

fn shrink(
    d3d: &D3dContext,
    reader: &mut GridReader,
    srv: &ID3D11ShaderResourceView,
    size: (u32, u32),
    uv: [f32; 4],
) -> Vec<u8> {
    assert!(reader.request(&d3d.context, srv, size, uv).expect("reader"));
    wait(d3d, reader)
}

fn assert_solid(pixels: &[u8], bgr: [u8; 3], case: &str) {
    assert_eq!(pixels.len(), 64 * 36 * 4);
    for (i, p) in pixels.chunks_exact(4).enumerate() {
        assert_eq!(p, [bgr[0], bgr[1], bgr[2], 255], "{case} px {i}");
    }
}

fn noise(x: u32, y: u32) -> [u8; 3] {
    let h =
        (x.wrapping_mul(2_246_822_519) ^ y.wrapping_mul(3_266_489_917)).wrapping_mul(668_265_263);
    [(h >> 8) as u8, (h >> 16) as u8, (h >> 24) as u8]
}

/// Share of each source px in output px `i`: overlap lengths, px outside counted as the edge.
fn shares(start: f32, len: f32, size: u32, cells: u32, i: u32) -> Vec<f64> {
    let step = f64::from(len) * f64::from(size) / f64::from(cells);
    let a = f64::from(start) * f64::from(size) + f64::from(i) * step;
    let b = a + step.max(0.01);
    let last = i64::from(size) - 1;
    let mut out = vec![0.0; size as usize];
    for p in a.floor() as i64..b.ceil() as i64 {
        out[p.clamp(0, last) as usize] += (b.min(p as f64 + 1.0) - a.max(p as f64)) / (b - a);
    }
    out
}

#[test]
fn random_crops_of_odd_sizes_match_the_area_mean() {
    let (d3d, mut reader) = setup();
    let mut seed = 0x2545_f491_u32;
    let mut random = |low: f32, high: f32| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        low + (seed % 10_000) as f32 / 10_000.0 * (high - low)
    };
    let sizes = [
        (1, 1),
        (1, 37),
        (37, 1),
        (63, 35),
        (65, 37),
        (640, 360),
        (1023, 577),
    ];
    let mut cases = 0;
    for size in sizes {
        let srv = bgra(&d3d, size, noise);
        for _ in 0..8 {
            let uv = [
                random(-1.2, 1.2),
                random(-1.2, 1.2),
                random(0.05, 1.8),
                random(0.05, 1.8),
            ];
            let got = shrink(&d3d, &mut reader, &srv, size, uv);
            let xs: Vec<_> = (0..64)
                .map(|i| shares(uv[0], uv[2], size.0, 64, i))
                .collect();
            let ys: Vec<_> = (0..36)
                .map(|i| shares(uv[1], uv[3], size.1, 36, i))
                .collect();
            for (i, p) in got.chunks_exact(4).enumerate() {
                let mut want = [0.0f64; 3];
                for (y, wy) in ys[i / 64].iter().enumerate().filter(|(_, w)| **w > 0.0) {
                    for (x, wx) in xs[i % 64].iter().enumerate().filter(|(_, w)| **w > 0.0) {
                        let source = noise(x as u32, y as u32);
                        for c in 0..3 {
                            want[c] += f64::from(source[c]) * wx * wy;
                        }
                    }
                }
                for c in 0..3 {
                    assert!(
                        (f64::from(p[c]) - want[c]).abs() <= 2.0,
                        "{size:?} {uv:?} px {i}: {p:?} != {want:?}"
                    );
                }
                assert_eq!(p[3], 255);
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 56);
}

#[test]
fn a_rect_outside_the_source_gives_the_edge_at_any_distance() {
    let (d3d, mut reader) = setup();
    let size = (640, 360);
    // Left edge red, right edge green, top row blue, bottom row white, inside grey.
    let srv = bgra(&d3d, size, |x, y| match (x, y) {
        (0, 1..=358) => [0, 0, 255],
        (639, 1..=358) => [0, 255, 0],
        (1..=638, 0) => [255, 0, 0],
        (1..=638, 359) => [255, 255, 255],
        (0, 0) => [1, 2, 3],
        (639, 359) => [4, 5, 6],
        _ => [90, 90, 90],
    });
    let mut cases = 0;
    for far in [2.0, 100.0, 1e4, 3e4, 1e6, 1e9, 1e30, f32::MAX] {
        for (uv, colour) in [
            ([-far - 1.0, 0.4, 0.5, 0.1], [0, 0, 255]),
            ([far, 0.4, 0.5, 0.1], [0, 255, 0]),
            ([0.4, -far - 1.0, 0.1, 0.5], [255, 0, 0]),
            ([0.4, far, 0.1, 0.5], [255, 255, 255]),
            ([-far - 1.0, -far - 1.0, 0.5, 0.5], [1, 2, 3]),
            ([far, far, 0.5, 0.5], [4, 5, 6]),
        ] {
            let got = shrink(&d3d, &mut reader, &srv, size, uv);
            assert_solid(&got, colour, &format!("{uv:?}"));
            cases += 1;
        }
    }
    assert_eq!(cases, 48);
}

#[test]
fn the_widest_possible_source_is_read_completely() {
    let (d3d, mut reader) = setup();
    let size = (16_384, 4);
    // Only the last quarter of each 256 px share is white, so every px must be read.
    let srv = bgra(&d3d, size, |x, _| [u8::from(x % 256 >= 192) * 255; 3]);
    let got = shrink(&d3d, &mut reader, &srv, size, FULL);
    for p in got.chunks_exact(4) {
        assert!(p[0].abs_diff(64) <= 1, "{p:?}");
    }
}

#[test]
fn a_busy_gpu_is_not_waited_for() {
    let (d3d, mut reader) = setup();
    let srv = bgra(&d3d, (64, 36), |_, _| [0, 0, 255]);
    for _ in 0..20 {
        assert!(
            reader
                .request(&d3d.context, &srv, (64, 36), HEAVY)
                .expect("reader")
        );
        if reader
            .try_take_pixels(&d3d.context)
            .expect("reader")
            .is_none()
        {
            assert!(
                !reader
                    .request(&d3d.context, &srv, (64, 36), FULL)
                    .expect("reader")
            );
            assert_solid(&wait(&d3d, &mut reader), [0, 0, 255], "heavy");
            return;
        }
    }
    eprintln!(
        "SKIP a_busy_gpu_is_not_waited_for: all 20 heavy requests were finished at the first \
         poll, so a very fast or synchronous device proves nothing here"
    );
}

#[test]
fn a_cancelled_result_still_on_the_gpu_never_appears() {
    let (d3d, mut reader) = setup();
    let red = bgra(&d3d, (64, 36), |_, _| [0, 0, 255]);
    let blue = bgra(&d3d, (64, 36), |_, _| [255, 0, 0]);
    for _ in 0..3 {
        assert!(
            reader
                .request(&d3d.context, &red, (64, 36), HEAVY)
                .expect("reader")
        );
        reader.cancel();
        assert!(
            reader
                .try_take_pixels(&d3d.context)
                .expect("reader")
                .is_none()
        );
        let got = shrink(&d3d, &mut reader, &blue, (64, 36), FULL);
        assert_solid(&got, [255, 0, 0], "after cancel");
    }
    for _ in 0..100 {
        assert!(
            reader
                .request(&d3d.context, &red, (64, 36), FULL)
                .expect("reader")
        );
        reader.cancel();
        reader.cancel();
    }
    assert!(reader.try_take(&d3d.context).expect("reader").is_none());
    let got = shrink(&d3d, &mut reader, &blue, (64, 36), FULL);
    assert_solid(&got, [255, 0, 0], "after many cancels");
}

#[test]
fn refused_input_leaves_the_pending_request_alone() {
    let (d3d, mut reader) = setup();
    let red = bgra(&d3d, (64, 36), |_, _| [0, 0, 255]);
    let blue = bgra(&d3d, (64, 36), |_, _| [255, 0, 0]);
    assert!(
        reader
            .request(&d3d.context, &red, (64, 36), FULL)
            .expect("reader")
    );
    assert!(reader.request(&d3d.context, &blue, (0, 0), FULL).is_err());
    let nan = [f32::NAN; 4];
    assert!(reader.request(&d3d.context, &blue, (64, 36), nan).is_err());
    assert_solid(&wait(&d3d, &mut reader), [0, 0, 255], "pending");
}

#[test]
fn a_source_still_bound_as_target_and_another_channel_order_work() {
    let (d3d, mut reader) = setup();
    let (tex, srv) = texture(&d3d, (64, 36), DXGI_FORMAT_R8G8B8A8_UNORM, |_, _| {
        [200, 100, 50]
    });
    let mut rtv = None;
    // SAFETY: `tex` has `D3D11_BIND_RENDER_TARGET`; binding it is what a previous pass leaves.
    unsafe {
        d3d.device
            .CreateRenderTargetView(&tex, None, Some(&mut rtv))
            .expect("rtv");
        d3d.context.OMSetRenderTargets(Some(&[rtv]), None);
    }
    let got = shrink(&d3d, &mut reader, &srv, (64, 36), FULL);
    assert_solid(&got, [50, 100, 200], "rgba source, bound as target");
}

#[test]
fn the_grid_keeps_left_right_top_and_bottom() {
    let (d3d, mut reader) = setup();
    let size = (1600, 900);
    let srv = bgra(&d3d, size, |x, y| {
        [u8::from(y >= 450) * 255, 0, u8::from(x >= 800) * 255]
    });
    assert!(
        reader
            .request(&d3d.context, &srv, size, FULL)
            .expect("reader")
    );
    let start = Instant::now();
    let grid = loop {
        if let Some(grid) = reader.try_take(&d3d.context).expect("reader") {
            break grid;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "no grid");
    };
    for (col, row, rgb) in [
        (0, 0, [0.0, 0.0, 0.0]),
        (15, 0, [1.0, 0.0, 0.0]),
        (0, 8, [0.0, 0.0, 1.0]),
        (15, 8, [1.0, 0.0, 1.0]),
    ] {
        assert_eq!(
            grid.cell(col, row).expect("cell").rgb,
            rgb,
            "cell {col},{row}"
        );
    }
}
