//! A comparison that the graphics card answers late stays open until the answer: nothing counts
//! while it is open, and no frame that comes meanwhile is lost.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
    D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use super::{CalmState, GridState, WatchFeed};
use crate::calm::CalmParams;
use crate::same_pixels::SamePixels;
use crate::sensor::BackdropEventKind::{self, Changed, Still};
use crate::sensor::{Watch, WatchId, WatchRect};
use crate::types::{ScreenRect, TextureRegion};

const NEVER: u32 = u32::MAX;
const LATES: [u32; 4] = [0, 1, 3, NEVER];
const WHOLE: TextureRegion = TextureRegion {
    x: 0,
    y: 0,
    width: 40,
    height: 20,
};
const WINDOW: ScreenRect = ScreenRect {
    left: 0,
    top: 0,
    right: 40,
    bottom: 20,
};
/// Milliseconds after the late frame; an answer is given up after 1 s.
const TICKS: [u64; 8] = [0, 150, 300, 450, 600, 750, 1500, 1800];

/// A software adapter.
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

/// A 40x20 monitor, black but for its first `white` pixels.
fn screen(device: &ID3D11Device, white: usize) -> ID3D11Texture2D {
    let mut pixels = vec![0u8; 40 * 20 * 4];
    pixels[..white * 4].fill(255);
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
    unsafe { device.CreateTexture2D(&desc, Some(&init), Some(&mut texture)) }.expect("texture");
    texture.expect("texture")
}

/// A feed with one watch that has looked at a black screen.
struct Feed {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    feed: WatchFeed,
    start: Instant,
    /// The white pixels of the last frame.
    last: usize,
}

impl Feed {
    fn new() -> Self {
        let (device, context) = warp();
        // In the past, so that the times of [`Self::late`] never go back behind these.
        let start = Instant::now() - Duration::from_millis(1000);
        let mut feed = WatchFeed::default();
        let watch = Watch::new(WatchRect::ALL, Duration::from_millis(100));
        assert!(feed.state.set(WatchId(0), Some(watch), start));
        let mut this = Self {
            device,
            context,
            feed,
            start,
            last: 0,
        };
        this.frame(0, 0);
        this
    }

    /// The next comparisons are answered `ticks` late. A comparison takes its age from the real
    /// clock, so from here on 1000 ms is now.
    fn late(&mut self, ticks: u32) {
        self.start = Instant::now() - Duration::from_millis(1000);
        self.feed.copies[&WatchId(0)].1.late.set(ticks);
    }

    fn note(&mut self, at: u64) {
        let texture = screen(&self.device, self.last);
        self.feed.note_with(
            self.start + Duration::from_millis(at),
            WINDOW,
            Some((None, WINDOW, (40, 20))),
            Some((&self.device, &self.context, &texture)),
        );
    }

    fn frame(&mut self, at: u64, white: usize) {
        self.last = white;
        self.note(at);
    }

    /// One tick as the renderer makes it, without a new frame.
    fn tick(&mut self, at: u64) {
        let now = self.start + Duration::from_millis(at);
        if self.feed.answered(&self.context, now) {
            self.note(at);
        }
    }

    fn poll(&mut self, at: u64) -> Vec<BackdropEventKind> {
        let now = self.start + Duration::from_millis(at);
        self.feed.poll(now).iter().map(|e| e.kind).collect()
    }

    /// The events of the ticks from `from` on, each with its tick.
    fn run(&mut self, from: u64) -> Vec<(u64, BackdropEventKind)> {
        let mut heard = Vec::new();
        for at in TICKS {
            if at > 0 {
                self.tick(from + at);
            }
            heard.extend(self.poll(from + at).into_iter().map(|kind| (at, kind)));
        }
        heard
    }
}

/// When the answer of a comparison that is `late` ticks late is in.
fn answer_at(late: u32) -> u64 {
    if late == NEVER {
        1500
    } else {
        TICKS[late as usize]
    }
}

#[test]
fn a_late_answer_decides_and_counts_nothing_before() {
    for late in LATES {
        for white in [0, 100] {
            let mut f = Feed::new();
            assert_eq!(f.poll(500), [Still]);
            f.late(late);
            f.frame(1000, white);
            let heard = f.run(1000);
            let changed: Vec<_> = heard.iter().filter(|(_, k)| *k == Changed).collect();
            // An answer that never comes counts as a change, once.
            let counts = white > 0 || late == NEVER;
            let expected = counts.then_some((answer_at(late), Changed));
            assert_eq!(
                changed,
                expected.iter().collect::<Vec<_>>(),
                "{late} {white}"
            );
            let stills = heard.iter().filter(|(_, k)| *k == Still).count();
            assert_eq!(stills, usize::from(counts), "{late} {white}: {heard:?}");
        }
    }
}

#[test]
fn a_watch_is_not_still_while_an_answer_is_open() {
    for late in LATES {
        let mut f = Feed::new();
        f.late(late);
        // Past the watch's 100 ms of rest, so only the open answer holds `Still` back.
        f.frame(1000, 0);
        let first = f.run(1000)[0];
        // Given up at 1500, it counts as a change, so the rest starts anew.
        let expected = match late {
            NEVER => (1800, Still),
            _ => (answer_at(late), Still),
        };
        assert_eq!(first, expected, "{late}");
    }
}

/// A video on a slow graphics card: there is an open answer after every tick.
#[test]
fn a_change_is_reported_although_an_answer_is_always_open() {
    let mut f = Feed::new();
    assert_eq!(f.poll(500), [Still]);
    f.late(1);
    let mut heard = Vec::new();
    for i in 0..30 {
        let at = 1000 + 20 * i;
        // The answer to the last frame comes, and the next frame's is late too.
        f.tick(at);
        f.feed.copies[&WatchId(0)].1.late.set(1);
        f.frame(at, 100 + 20 * i as usize);
        assert!(f.feed.is_open(), "{i}");
        heard.extend(f.poll(at));
    }
    // No `Still` while it goes on.
    assert_eq!(heard, [Changed]);
}

#[test]
fn a_rest_that_an_answer_has_proven_is_still_although_the_next_is_open() {
    let mut f = Feed::new();
    f.late(1);
    f.frame(1000, 0);
    assert_eq!(f.poll(1000), [], "nothing is proven yet");
    f.tick(1020);
    f.feed.copies[&WatchId(0)].1.late.set(1);
    f.frame(1020, 0);
    assert!(f.feed.is_open());
    assert_eq!(f.poll(1020), [Still]);
}

/// Each case: the frame after a watch is added to a still screen, and what it hears.
#[test]
fn the_first_frame_after_a_watch_is_added_is_compared_with_the_one_before() {
    for (white, expected) in [(0, &[][..]), (100, &[Changed][..])] {
        let mut f = Feed::new();
        let watch = Watch::new(WatchRect::ALL, Duration::from_millis(100));
        f.feed.copies.clear();
        assert!(f.feed.state.set(WatchId(0), Some(watch), f.start));
        let texture = screen(&f.device, 0);
        let pixels = (&f.device, &f.context, &texture);
        f.feed.keep_missing(f.start, WINDOW, (40, 20), pixels);
        assert_eq!(f.poll(500), [Still]);
        f.frame(1000, white);
        assert_eq!(f.poll(1000), expected, "{white}");
    }
}

#[test]
fn a_frame_during_an_open_answer_is_compared_after_it() {
    // The white pixels of the compared frame and of the one that comes while it is open.
    for (first, second) in [(0, 100), (100, 0), (100, 200), (0, 0), (100, 100)] {
        let mut f = Feed::new();
        assert_eq!(f.poll(500), [Still]);
        f.late(2);
        f.frame(1000, first);
        f.tick(1010);
        f.frame(1020, second);
        assert_eq!(f.poll(1020), [], "{first} {second}");
        f.tick(1030);
        let heard = f.poll(1030);
        let expected: &[_] = if first + second > 0 { &[Changed] } else { &[] };
        assert_eq!(heard, expected, "{first} {second}");
        f.poll(2000);
        f.frame(2100, second);
        assert_eq!(f.poll(2100), [], "kept is the second, {first} {second}");
    }
}

#[test]
fn calm_and_grid_wait_for_the_answer() {
    let (device, context) = warp();
    let glass = [WHOLE];
    let (monitor, size) = (WINDOW, (40, 20));
    for late in LATES {
        for white in [0, 100] {
            let mut calm = CalmState::default();
            let mut grid = GridState::default();
            calm.set(CalmParams {
                seconds: 0.1,
                hold: false,
            });
            grid.set(true);
            let black = screen(&device, 0);
            let pixels = Some((&device, &context, &black));
            assert!(calm.changed_seen(Some(&glass), WINDOW, monitor, size, pixels));
            assert!(grid.changed_seen(Some(&glass), WINDOW, monitor, size, pixels));
            let next = screen(&device, white);
            let pixels = (&device, &context, &next);
            calm.presented(WINDOW);
            grid.presented(WINDOW, None);
            let copies = [&calm.kept.copy, &grid.kept.copy];
            for copy in copies {
                copy.as_ref().expect("copy").late.set(late);
            }
            let start = Instant::now();
            let mut heard = [Vec::new(), Vec::new()];
            for at in TICKS {
                let now = start + Duration::from_millis(at);
                let got = if at == 0 {
                    let frame = Some(pixels);
                    [
                        calm.changed_seen(Some(&glass), WINDOW, monitor, size, frame),
                        grid.changed_seen(Some(&glass), WINDOW, monitor, size, frame),
                    ]
                } else {
                    [
                        calm.answered(now, WINDOW, monitor, size, pixels),
                        grid.answered(now, WINDOW, monitor, size, pixels),
                    ]
                };
                for (heard, got) in heard.iter_mut().zip(got) {
                    heard.extend(got.then_some(at));
                }
            }
            let expected: Vec<_> = (white > 0 || late == NEVER)
                .then_some(answer_at(late))
                .into_iter()
                .collect();
            assert_eq!(heard, [expected.clone(), expected], "{late} {white}");
        }
    }
}

#[test]
fn the_redraw_comparison_keeps_what_it_compared_and_owes_the_frames_since() {
    let (device, context) = warp();
    let black = screen(&device, 0);
    let white = screen(&device, 4);
    let later = |ms| Instant::now() + Duration::from_millis(ms);
    let mut same = SamePixels::new(&device).expect("new");
    same.keep(&context, &black, WHOLE);

    // A frame drawn while open is compared after the answer.
    same.late.set(1);
    assert!(!same.changed(&context, &black, WHOLE), "open");
    same.keep_drawn(&context, &white, WHOLE);
    assert!(same.answered(&context, &white, WHOLE, later(0)), "owed");
    assert!(!same.changed(&context, &white, WHOLE), "kept the last");

    // A late difference makes the compared pixels the kept ones.
    same.late.set(1);
    assert!(!same.changed(&context, &black, WHOLE), "open");
    assert!(same.answered(&context, &black, WHOLE, later(0)));
    assert!(!same.changed(&context, &black, WHOLE), "kept the compared");

    // A new copy drops the open one, and a comparison that cannot be made counts at once.
    same.late.set(1);
    assert!(!same.changed(&context, &white, WHOLE), "open");
    same.keep(&context, &white, WHOLE);
    assert!(
        !same.answered(&context, &white, WHOLE, later(2000)),
        "dropped"
    );
    let half = TextureRegion { width: 20, ..WHOLE };
    assert!(same.changed(&context, &white, half), "other size");
    assert!(
        !same.answered(&context, &white, WHOLE, later(2000)),
        "closed"
    );

    // Given up after a second, once.
    same.late.set(NEVER);
    assert!(!same.changed(&context, &white, WHOLE), "open");
    assert!(!same.answered(&context, &white, WHOLE, later(500)), "waits");
    assert!(
        same.answered(&context, &white, WHOLE, later(1000)),
        "given up"
    );
    assert!(!same.answered(&context, &white, WHOLE, later(3000)), "once");
}
