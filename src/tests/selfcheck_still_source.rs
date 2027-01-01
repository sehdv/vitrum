//! Attacks on `StillSource`: many inputs against rules that do not come from its code.

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BIND_UNORDERED_ACCESS,
    D3D11_CPU_ACCESS_WRITE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    D3D11_USAGE_DYNAMIC, D3D11_USAGE_IMMUTABLE, ID3D11Device, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};

use super::StillSource;
use crate::backdrop::{BackdropArea, BackdropImage};
use crate::d3d::D3dContext;
use crate::types::{CaptureError, ScreenRect, TextureRegion};

const MIN: i32 = i32::MIN;
const MAX: i32 = i32::MAX;

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

/// Every pixel differs from the others.
fn picture(width: u32, height: u32) -> BackdropImage {
    let bgra: Vec<u8> = (0..width * height)
        .flat_map(|i| [i as u8, (i >> 8) as u8, 0xc3, 255])
        .collect();
    BackdropImage::from_bgra(width, height, &bgra).expect("picture")
}

fn crop(image: &BackdropImage, r: TextureRegion) -> Vec<u8> {
    (r.y..r.y + r.height)
        .flat_map(|y| {
            let start = ((y * image.width() + r.x) * 4) as usize;
            image.bgra()[start..start + r.width as usize * 4].to_vec()
        })
        .collect()
}

fn desc_of(format: DXGI_FORMAT) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: 4,
        Height: 4,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

fn create(
    device: &ID3D11Device,
    desc: &D3D11_TEXTURE2D_DESC,
    data: Option<&[D3D11_SUBRESOURCE_DATA]>,
) -> Option<ID3D11Texture2D> {
    let mut texture = None;
    // SAFETY: `data`, when present, has one live entry per subresource.
    unsafe { device.CreateTexture2D(desc, data.map(<[_]>::as_ptr), Some(&mut texture)) }.ok()?;
    texture
}

/// Which texels of an axis a half-open screen span touches, by walking them all.
fn touched(low: i64, high: i64, start: i64, end: i64, texels: i64) -> Option<(u32, u32)> {
    let length = end - start;
    let (low, high) = (low.max(start), high.min(end));
    if high <= low {
        return None;
    }
    // Texel i spans [i, i + 1) * length / texels; compare in units of 1 / texels.
    let hit: Vec<i64> = (0..texels)
        .filter(|i| {
            i * length < (high - start) * texels && (i + 1) * length > (low - start) * texels
        })
        .collect();
    Some((hit[0] as u32, hit.len() as u32))
}

#[test]
fn readback_matches_a_texel_by_texel_walk() {
    let image = picture(10, 8);
    let mut ran = 0;
    let mut empty = 0;
    for (start, length) in [
        (0, 10),
        (-7, 1),
        (3, 3),
        (-20, 7),
        (5, 23),
        (0, 100),
        (-1, 16),
    ] {
        let end = start + length;
        // Square-ish areas: the other axis uses another length and origin.
        let (top, bottom) = (-start, -start + length + 3);
        let area = rect(start, top, end, bottom);
        let mut source =
            StillSource::from_image(&image, BackdropArea::Screen(area)).expect("source");
        let frame = source
            .try_latest_frame(rect(0, 0, 1, 1))
            .expect("alive")
            .expect("frame");
        let edges = |start: i32, end: i32| {
            let mid = start + (end - start) / 2;
            [start - 2, start, start + 1, mid, end - 1, end, end + 2]
        };
        for left in edges(start, end) {
            for right in edges(start, end) {
                // The vertical span runs through the same kinds of edges, shifted.
                for (t, b) in [
                    (top, bottom),
                    (top + 1, top + 2),
                    (top - 5, top),
                    (bottom - 1, bottom + 9),
                    (top + (bottom - top) / 2, bottom),
                ] {
                    let asked = rect(left, t, right, b);
                    let x = touched(left.into(), right.into(), start.into(), end.into(), 10);
                    let y = touched(t.into(), b.into(), top.into(), bottom.into(), 8);
                    let got = source.readback_screen_rect(&frame, asked);
                    ran += 1;
                    let (Some((x, width)), Some((y, height))) = (x, y) else {
                        empty += 1;
                        assert!(
                            matches!(got, Err(CaptureError::EmptyRegion)),
                            "{area:?} {asked:?}"
                        );
                        continue;
                    };
                    let want = TextureRegion {
                        x,
                        y,
                        width,
                        height,
                    };
                    let (region, pixels) = got.expect("read");
                    assert_eq!(region, want, "{area:?} {asked:?}");
                    assert_eq!(pixels, crop(&image, want), "{area:?} {asked:?}");
                }
            }
        }
    }
    assert_eq!(ran, 7 * 7 * 7 * 5);
    assert!(empty > 100 && ran - empty > 100, "{empty} of {ran}");
}

#[test]
fn uv_rect_maps_back_to_the_window_and_never_panics() {
    let edges = [MIN, MIN + 1, -4000, -1, 0, 1, 7, 1921, MAX - 1, MAX];
    let mut spans = Vec::new();
    for a in edges {
        for b in edges {
            spans.push((a, b));
        }
    }
    let areas = [(0, 0, 640, 480), (-300, 50, -299, 51), (MIN, MIN, MAX, MAX)];
    let mut ran = 0;
    for a in areas {
        let area = rect(a.0, a.1, a.2, a.3);
        let fixed =
            StillSource::from_image(&picture(3, 2), BackdropArea::Screen(area)).expect("source");
        let covering =
            StillSource::from_image(&picture(3, 2), BackdropArea::Window).expect("source");
        for &(left, right) in &spans {
            for &(top, bottom) in &spans {
                let window = rect(left, top, right, bottom);
                let hollow = right <= left || bottom <= top;
                ran += 1;
                for source in [&fixed, &covering] {
                    let Some([u, v, du, dv]) = source.uv_rect(window) else {
                        assert!(hollow, "{area:?} {window:?}");
                        continue;
                    };
                    assert!(!hollow, "{area:?} {window:?}");
                    let area = source.area_for(window).expect("area");
                    let (w, h) = (f64::from(area.width()), f64::from(area.height()));
                    // f32 keeps about 7 digits.
                    let near = |got: f32, want: f64| {
                        (f64::from(got) - want).abs() <= want.abs() * 1e-6 + 1e-9
                    };
                    assert!(
                        near(u, (f64::from(left) - f64::from(area.left)) / w),
                        "{window:?}"
                    );
                    assert!(
                        near(v, (f64::from(top) - f64::from(area.top)) / h),
                        "{window:?}"
                    );
                    assert!(near(du, f64::from(window.width()) / w), "{window:?}");
                    assert!(near(dv, f64::from(window.height()) / h), "{window:?}");
                }
                // A covering picture holds the whole window, unless edges saturated.
                if !hollow
                    && [left, top, right, bottom]
                        .iter()
                        .all(|e| e.unsigned_abs() <= 4000)
                {
                    let [u, v, du, dv] = covering.uv_rect(window).expect("uv");
                    assert!(u >= 0.0 && v >= 0.0, "{window:?}");
                    assert!(u + du <= 1.000_001 && v + dv <= 1.000_001, "{window:?}");
                }
            }
        }
    }
    assert_eq!(ran, 3 * 100 * 100);
}

#[test]
fn of_every_format_only_the_four_are_accepted_and_each_can_be_sampled() {
    let d3d = D3dContext::new().expect("device");
    let good = [
        DXGI_FORMAT_B8G8R8A8_UNORM,
        DXGI_FORMAT_R8G8B8A8_UNORM,
        DXGI_FORMAT_R10G10B10A2_UNORM,
        DXGI_FORMAT_R16G16B16A16_FLOAT,
    ];
    let binds = [
        0,
        D3D11_BIND_RENDER_TARGET.0 as u32,
        D3D11_BIND_UNORDERED_ACCESS.0 as u32,
    ];
    let (mut made, mut accepted) = (0, 0);
    for format in (0..=132).map(DXGI_FORMAT) {
        for extra in binds {
            let mut desc = desc_of(format);
            desc.BindFlags |= extra;
            let Some(texture) = create(&d3d.device, &desc, None) else {
                continue;
            };
            made += 1;
            let got = StillSource::from_texture(&texture, BackdropArea::Window);
            if !good.contains(&format) {
                assert!(
                    matches!(got, Err(CaptureError::Unsupported(_))),
                    "{format:?}"
                );
                continue;
            }
            assert!(got.is_ok(), "{format:?} bind {extra}");
            accepted += 1;
            let mut view = None;
            // SAFETY: `texture` is live and belongs to the device.
            unsafe {
                d3d.device
                    .CreateShaderResourceView(&texture, None, Some(&mut view))
            }
            .expect("view");
        }
    }
    assert!(made > 40, "only {made} textures made");
    assert!(accepted >= 10, "only {accepted} accepted");
}

#[test]
fn immutable_dynamic_and_mipped_textures_are_read_from_the_top_level() {
    let d3d = D3dContext::new().expect("device");
    let image = picture(4, 4);
    let level = |pixels: &[u8], width: u32| D3D11_SUBRESOURCE_DATA {
        pSysMem: pixels.as_ptr().cast(),
        SysMemPitch: width * 4,
        SysMemSlicePitch: 0,
    };
    let other = [9u8; 4 * 4 * 4];
    let base = desc_of(DXGI_FORMAT_B8G8R8A8_UNORM);
    let cases = [
        D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_IMMUTABLE,
            ..base
        },
        D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_DYNAMIC,
            CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
            ..base
        },
        D3D11_TEXTURE2D_DESC {
            MipLevels: 3,
            ..base
        },
    ];
    for desc in cases {
        let data = [level(image.bgra(), 4), level(&other, 2), level(&other, 1)];
        let texture =
            create(&d3d.device, &desc, Some(&data[..desc.MipLevels as usize])).expect("texture");
        let area = rect(0, 0, 4, 4);
        let mut source =
            StillSource::from_texture(&texture, BackdropArea::Screen(area)).expect("accepted");
        let frame = source
            .try_latest_frame(area)
            .expect("alive")
            .expect("frame");
        let (_, pixels) = source.readback_screen_rect(&frame, area).expect("read");
        assert_eq!(pixels, image.bgra(), "mips {}", desc.MipLevels);
    }
}

#[test]
fn bad_texture_regions_are_errors() {
    let source = StillSource::from_image(&picture(5, 3), BackdropArea::Window).expect("source");
    let values = [0, 1, 2, 3, 5, 6, u32::MAX];
    let (mut ran, mut ok) = (0, 0);
    for x in values {
        for y in values {
            for width in values {
                for height in values {
                    let region = TextureRegion {
                        x,
                        y,
                        width,
                        height,
                    };
                    let fits = |start: u32, len: u32, side: u64| {
                        len > 0 && u64::from(start) + u64::from(len) <= side
                    };
                    let got = source.readback_texture_region(&source.texture, region);
                    ran += 1;
                    if fits(x, width, 5) && fits(y, height, 3) {
                        ok += 1;
                        assert_eq!(
                            got.expect("read"),
                            crop(&picture(5, 3), region),
                            "{region:?}"
                        );
                    } else {
                        assert!(matches!(got, Err(CaptureError::EmptyRegion)), "{region:?}");
                    }
                }
            }
        }
    }
    assert_eq!(ran, 7 * 7 * 7 * 7);
    assert!(ok > 30, "{ok}");
}

#[test]
fn the_longest_pictures_and_an_old_frame_after_a_resize() {
    for (w, h) in [(16384, 1), (1, 16384), (4097, 3)] {
        let mut source =
            StillSource::from_image(&picture(3, 3), BackdropArea::Window).expect("source");
        let window = rect(0, 0, 30, 30);
        let old = source
            .try_latest_frame(window)
            .expect("alive")
            .expect("frame");

        let image = picture(w, h);
        let area = rect(0, 0, w as i32, h as i32);
        // Twice, so the second upload goes into the texture already there.
        for _ in 0..2 {
            source
                .set_image(&image, BackdropArea::Screen(area))
                .expect("set");
            let frame = source
                .try_latest_frame(window)
                .expect("alive")
                .expect("frame");
            assert_eq!(frame.monitor_rect(), area);
            let (_, pixels) = source.readback_screen_rect(&frame, area).expect("read");
            assert_eq!(pixels, image.bgra(), "{w}x{h}");
        }

        let (region, pixels) = source
            .readback_screen_rect(&old, old.monitor_rect())
            .expect("old frame");
        assert_eq!((region.width, region.height), (3, 3));
        assert_eq!(pixels, picture(3, 3).bgra());
    }
}

#[test]
fn a_change_waits_out_an_empty_window() {
    let area = rect(0, 0, 9, 9);
    for kind in [BackdropArea::Window, BackdropArea::Screen(area)] {
        let mut source = StillSource::from_image(&picture(2, 2), kind).expect("source");
        for hollow in [rect(0, 0, 0, 0), rect(5, 0, 5, 9), rect(0, 9, 9, 2)] {
            assert!(
                source.try_latest_frame(hollow).expect("alive").is_none(),
                "{kind:?} {hollow:?}"
            );
        }
        assert!(source.try_latest_frame(area).expect("alive").is_some());
        assert!(source.try_latest_frame(area).expect("alive").is_none());
    }
}
