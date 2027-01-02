//! Watches count the pixels that differ from their own last counted look; an area that may be our
//! echo is decided by the pixels.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use super::{CalmState, GridState, WatchFeed};
use crate::calm::CalmParams;
use crate::d3d::D3dContext;
use crate::same_pixels::SamePixels;
use crate::sensor::BackdropEventKind::Changed;
use crate::sensor::{Watch, WatchId, WatchRect};
use crate::types::{ScreenRect, TextureRegion};

const WHOLE: TextureRegion = TextureRegion {
    x: 0,
    y: 0,
    width: 40,
    height: 20,
};

/// A 40x20 monitor, black but for the first `white` pixels of each range.
fn screen(d3d: &D3dContext, white: &[(usize, usize)]) -> ID3D11Texture2D {
    let mut pixels = vec![0u8; 40 * 20 * 4];
    for &(from, to) in white {
        pixels[from * 4..to * 4].fill(255);
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 40,
        Height: 20,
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
        pSysMem: pixels.as_ptr().cast(),
        SysMemPitch: 40 * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `pixels` holds every row of `desc`.
    unsafe {
        d3d.device
            .CreateTexture2D(&desc, Some(&init), Some(&mut texture))
    }
    .expect("texture");
    texture.expect("texture")
}

#[test]
fn differing_is_the_number_of_changed_pixels() {
    let d3d = D3dContext::new().expect("D3D11 device");
    let mut copy = SamePixels::new(&d3d.device).expect("new");
    copy.keep(&d3d.context, &screen(&d3d, &[]), WHOLE);
    for count in [0, 1, 2, 17, 799, 800] {
        let changed = screen(&d3d, &[(0, count)]);
        let got = copy.differing(&d3d.context, &changed, WHOLE);
        assert_eq!(got, Some(count as u64));
    }
}

#[test]
fn small_changes_add_up_for_each_watch_until_it_counts_them() {
    let d3d = D3dContext::new().expect("D3D11 device");
    let window = ScreenRect::from_xywh(0, 0, 40, 20);
    let mut feed = WatchFeed::default();
    let mut now = Instant::now();
    for (id, min) in [(0, 1), (1, 8), (2, 100)] {
        let mut watch = Watch::new(WatchRect::ALL, Duration::from_millis(100));
        watch.min_change_px = min;
        assert!(feed.state.set(WatchId(id), Some(watch), now));
    }
    // White pixels of the frame, who hears it.
    type Step = (&'static [(usize, usize)], &'static [u32]);
    let steps: [Step; 8] = [
        (&[], &[]),
        (&[(0, 4)], &[0]),
        // Blinking back: nothing differs from what the watch for 8 saw last.
        (&[], &[0]),
        (&[(0, 4)], &[0]),
        (&[], &[0]),
        // 4 and then 4 more elsewhere.
        (&[(0, 4)], &[0]),
        (&[(0, 4), (100, 104)], &[0, 1]),
        (&[(0, 4), (100, 104), (200, 292)], &[0, 1, 2]),
    ];
    for (step, (white, heard)) in steps.into_iter().enumerate() {
        let texture = screen(&d3d, white);
        now += Duration::from_secs(1);
        feed.note_with(
            now,
            window,
            Some((None, window, (40, 20))),
            Some((&d3d.device, &d3d.context, &texture)),
        );
        let got: Vec<_> = feed
            .poll(now)
            .iter()
            .filter(|e| e.kind == Changed)
            .map(|e| e.id.0)
            .collect();
        now += Duration::from_secs(1);
        feed.poll(now);
        assert_eq!(got, heard, "step {step}");
    }
}

#[test]
fn an_area_like_our_present_counts_when_its_pixels_differ() {
    let d3d = D3dContext::new().expect("D3D11 device");
    let window = ScreenRect::from_xywh(0, 0, 40, 20);
    let glass = [WHOLE];
    let mut feed = WatchFeed::default();
    let mut calm = CalmState::default();
    let mut grid = GridState::default();
    let mut now = Instant::now();
    let watch = Watch::new(WatchRect::ALL, Duration::from_millis(100));
    assert!(feed.state.set(WatchId(0), Some(watch), now));
    calm.set(CalmParams {
        seconds: 0.1,
        hold: false,
    });
    grid.set(true);
    // White pixels, and whether the frame changed anything.
    let steps = [(0, true), (0, false), (100, true), (100, false), (0, true)];
    for (step, (white, changed)) in steps.into_iter().enumerate() {
        let texture = screen(&d3d, &[(0, white)]);
        let pixels = Some((&d3d.device, &d3d.context, &texture));
        feed.presented(window, None);
        calm.presented(window);
        grid.presented(window, None);
        now += Duration::from_secs(1);
        let frame = Some((Some(&glass[..]), window, (40, 20)));
        feed.note_with(now, window, frame, pixels);
        let heard = !feed.poll(now).is_empty();
        now += Duration::from_secs(1);
        feed.poll(now);
        // The first look has nothing to compare with; for a new watch it is no event.
        assert_eq!(heard, changed && step > 0, "watch, step {step}");
        let got = calm.changed_seen(Some(&glass), window, window, (40, 20), pixels);
        assert_eq!(got, changed, "calm, step {step}");
        let got = grid.changed_seen(Some(&glass), window, window, (40, 20), pixels);
        assert_eq!(got, changed, "grid, step {step}");
    }
}
