//! A frame with a list of changed areas changes only the watches whose listed pixels differ.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_SUBRESOURCE_DATA, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

use super::{WatchFeed, note_compared};
use crate::d3d::D3dContext;
use crate::sensor::BackdropEventKind::{self, Changed, Still};
use crate::sensor::{Changed as Listed, Watch, WatchId, WatchRect, WatchState};
use crate::types::{ScreenRect, TextureRegion};

const fn area(x: f32, y: f32, width: f32, height: f32) -> WatchRect {
    WatchRect {
        x,
        y,
        width,
        height,
    }
}

const fn region(x: u32, y: u32, width: u32, height: u32) -> TextureRegion {
    TextureRegion {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn only_watches_listed_and_different_hear_a_listed_frame() {
    // Left half, right half, all, outside a 120x80 window; with their thresholds.
    let watches = [
        (area(0.0, 0.0, 60.0, 80.0), 1),
        (area(60.0, 0.0, 60.0, 80.0), 1),
        (WatchRect::ALL, 16),
        (area(200.0, 0.0, 60.0, 80.0), 1),
    ];
    const ALL: &[WatchRect] = &[area(0.0, 0.0, 120.0, 80.0)];
    const HALF: &[WatchRect] = &[area(0.0, 0.0, 60.0, 80.0)];
    const SPOT: &[WatchRect] = &[area(10.0, 10.0, 2.0, 2.0)];
    const BESIDE: &[WatchRect] = &[area(130.0, 0.0, 10.0, 10.0)];
    // Areas, differing pixels as (place, number), the comparison that fails, who hears,
    // comparisons.
    type Case = (
        &'static [WatchRect],
        &'static [((f64, f64), u64)],
        Option<usize>,
        &'static [u32],
        usize,
    );
    const L: ((f64, f64), u64) = ((11.0, 11.0), 16);
    const R: ((f64, f64), u64) = ((90.0, 40.0), 16);
    let cases: [Case; 13] = [
        (&[], &[L], None, &[], 0),
        (BESIDE, &[L], None, &[], 0),
        (ALL, &[], None, &[], 3),
        (ALL, &[L], None, &[0, 2], 3),
        (ALL, &[R], None, &[1, 2], 3),
        // One differing pixel is under the threshold of the watch on all.
        (ALL, &[((11.0, 11.0), 1)], None, &[0], 3),
        (HALF, &[L, R], None, &[0, 2], 2),
        // The count decides, not the listed area.
        (SPOT, &[L], None, &[0, 2], 2),
        (SPOT, &[], None, &[], 2),
        // Without an answer the listed pixels count, and no more is asked.
        (ALL, &[], Some(0), &[0, 1, 2], 1),
        (ALL, &[L], Some(1), &[0, 1, 2], 2),
        (ALL, &[R], Some(2), &[1, 2], 3),
        (SPOT, &[], Some(0), &[0], 1),
    ];
    for (areas, differing, fail_at, woke, compared) in cases {
        let start = Instant::now();
        let mut state = WatchState::default();
        for (id, (rect, min)) in (0..).zip(watches) {
            let mut watch = Watch::new(rect, Duration::from_millis(20));
            watch.min_change_px = min;
            assert!(state.set(WatchId(id), Some(watch), start));
        }
        let rested = start + Duration::from_millis(30);
        state.poll(rested);
        let mut calls = 0;
        note_compared(
            &mut state,
            rested,
            (120, 80),
            Listed::Areas(areas),
            |_, [l, t, r, b]| {
                calls += 1;
                let count = differing
                    .iter()
                    .filter(|&&((x, y), _)| x >= l && x < r && y >= t && y < b)
                    .map(|&(_, n)| n)
                    .sum();
                (fail_at != Some(calls - 1)).then_some(count)
            },
        );
        let heard: Vec<_> = state.poll(rested).iter().map(|e| e.id.0).collect();
        let case = (areas, differing, fail_at);
        assert_eq!(heard, woke, "{case:?}");
        assert_eq!(calls, compared, "{case:?}");
    }
}

/// A 200x120 monitor as a texture, black but for `white` pixels.
fn screen(d3d: &D3dContext, white: &[(u32, u32)]) -> ID3D11Texture2D {
    let mut pixels = vec![0u8; 200 * 120 * 4];
    for &(x, y) in white {
        pixels[(y * 200 + x) as usize * 4..][..4].fill(255);
    }
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 200,
        Height: 120,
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
        SysMemPitch: 200 * 4,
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

type Heard = Vec<(u32, BackdropEventKind)>;

/// A watch feed over made up frames of a 120x80 window at (40, 20).
struct Feed {
    d3d: D3dContext,
    feed: WatchFeed,
    now: Instant,
    window: ScreenRect,
}

impl Feed {
    /// Notes a listed frame showing `white`, `millis` after the last one.
    fn step(
        &mut self,
        millis: u64,
        white: &[(u32, u32)],
        dirty: &[TextureRegion],
        with_pixels: bool,
    ) -> Heard {
        let texture = screen(&self.d3d, white);
        let monitor = ScreenRect::from_xywh(0, 0, 200, 120);
        let pixels = with_pixels.then_some((&self.d3d.device, &self.d3d.context, &texture));
        self.now += Duration::from_millis(millis);
        let frame = Some((Some(dirty), monitor, (200, 120)));
        self.feed.note_with(self.now, self.window, frame, pixels);
        self.heard()
    }

    fn heard(&mut self) -> Heard {
        let events = self.feed.poll(self.now);
        events.iter().map(|e| (e.id.0, e.kind)).collect()
    }

    fn rest(&mut self) -> Heard {
        self.now += Duration::from_secs(1);
        self.heard()
    }
}

#[test]
fn a_listed_frame_is_believed_only_where_pixels_differ() {
    let mut f = Feed {
        d3d: D3dContext::new().expect("D3D11 device"),
        feed: WatchFeed::default(),
        now: Instant::now(),
        window: ScreenRect::from_xywh(40, 20, 120, 80),
    };
    // Left and right, with a gap of 20 pixels between them.
    let rects = [area(0.0, 0.0, 50.0, 80.0), area(70.0, 0.0, 50.0, 80.0)];
    for (id, rect) in (0..).zip(rects) {
        let mut watch = Watch::new(rect, Duration::from_millis(100));
        watch.min_change_px = 1;
        assert!(f.feed.state.set(WatchId(id), Some(watch), f.now));
    }
    let whole = [region(40, 20, 120, 80)];
    let half = [region(40, 20, 60, 80)];
    let gap = [region(92, 20, 16, 80)];
    let left = (50, 30);
    let right = (130, 30);
    let none: Heard = vec![];

    f.step(0, &[], &whole, true);
    f.rest();
    for _ in 0..3 {
        assert_eq!(f.step(1000, &[], &whole, true), none, "nothing changed");
    }

    // The left half moves, first listed with the whole window, then with its half.
    for (listed, lit) in [(&whole, &[left][..]), (&half, &[])] {
        assert_eq!(f.step(1000, lit, listed, true), [(0, Changed)]);
        let other: &[(u32, u32)] = if lit.is_empty() { &[left] } else { &[] };
        assert_eq!(f.step(50, other, listed, true), none, "still moving");
        assert_eq!(f.step(50, lit, listed, true), none, "still moving");
        // The movement stops; the list goes on.
        let mut heard = none.clone();
        for _ in 0..4 {
            heard.extend(f.step(50, lit, listed, true));
        }
        assert_eq!(heard, [(0, Still)], "stops");
    }

    // A listed change between the two watches, and one outside the window.
    assert_eq!(f.step(1000, &[(100, 30)], &gap, true), none, "between");
    let beside = [region(0, 0, 30, 10)];
    assert_eq!(f.step(1000, &[(5, 5)], &beside, true), none, "beside");
    // The right half, while the copy still holds the frame before those two.
    assert_eq!(f.step(1000, &[right], &whole, true), [(1, Changed)]);
    f.rest();

    // Without pixels the list counts, and so it does without a copy after a move.
    let both = [(0, Changed), (1, Changed)];
    assert_eq!(f.step(1000, &[right], &whole, false), both, "no pixels");
    f.rest();
    f.window = ScreenRect::from_xywh(41, 20, 120, 80);
    f.now += Duration::from_secs(1);
    f.feed.note_with(f.now, f.window, None, None);
    assert_eq!(f.heard(), both, "moved");
    f.rest();
    assert_eq!(f.step(1000, &[right], &whole, true), both, "no copy yet");
    f.rest();
    assert_eq!(f.step(1000, &[right], &whole, true), none, "new copy");
}

/// A fixed xorshift sequence.
struct Rng(u32);

impl Rng {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 % n
    }

    /// A watch rect in quarter pixels, on and around a 120x80 window.
    fn watch(&mut self) -> Watch {
        let mut quarters = |from: i32, n: u32| (from + self.below(n) as i32) as f32 / 4.0;
        let rect = area(
            quarters(-80, 560),
            quarters(-80, 360),
            quarters(1, 200),
            quarters(1, 160),
        );
        let rect = [rect, rect, rect, WatchRect::ALL][self.below(4) as usize];
        let mut watch = Watch::new(rect, Duration::from_millis(100));
        watch.min_change_px = [1, 2, 16, 300][self.below(4) as usize];
        watch
    }
}

fn has(a: TextureRegion, (x, y): (u32, u32)) -> bool {
    x >= a.x && x < a.x + a.width && y >= a.y && y < a.y + a.height
}

/// Places of a picture, as the test draws them.
type Spots<'a> = &'a [(u32, u32)];

/// The pixels `[left, top, right, bottom]` a watch's copy covers, and the white ones then.
type Seen = Option<([i32; 4], Vec<(u32, u32)>)>;

/// Who has to hear a frame, from the pixels counted one by one: a watch whose rect the frame
/// lists (without a list: any) counts the pixels of its part, rounded out to whole ones and on the
/// monitor, that differ from its copy; without a copy the listed (whole) area.
fn oracle(
    watches: &[Watch],
    window: (i32, i32, i32, i32),
    now: Spots,
    dirty: Option<&[TextureRegion]>,
    seen: &mut [Seen],
) -> Vec<u32> {
    let (x, y, width, height) = window;
    let mut heard = Vec::new();
    for ((id, watch), seen) in (0..).zip(watches).zip(seen) {
        let r = watch.rect;
        let (l, t) = (f64::from(r.x).max(0.0), f64::from(r.y).max(0.0));
        let right = (f64::from(r.x) + f64::from(r.width)).min(f64::from(width));
        let bottom = (f64::from(r.y) + f64::from(r.height)).min(f64::from(height));
        if l >= right || t >= bottom {
            *seen = None;
            continue;
        }
        let part = [
            (x + l.floor() as i32).max(0),
            (y + t.floor() as i32).max(0),
            (x + right.ceil() as i32).min(200),
            (y + bottom.ceil() as i32).min(120),
        ];
        let empty = part[0] >= part[2] || part[1] >= part[3];
        let mut listed = 0.0;
        for wy in t.floor() as i32..bottom.ceil() as i32 {
            for wx in l.floor() as i32..right.ceil() as i32 {
                let (fx, fy) = (x + wx, y + wy);
                let on = (0..200).contains(&fx) && (0..120).contains(&fy);
                let at = (fx.max(0) as u32, fy.max(0) as u32);
                // Listed areas are in the frame, so only pixels on the monitor can be in one.
                if on && dirty.is_some_and(|d| d.iter().any(|&a| has(a, at))) {
                    let across = right.min(f64::from(wx + 1)) - l.max(f64::from(wx));
                    let down = bottom.min(f64::from(wy + 1)) - t.max(f64::from(wy));
                    listed += across * down;
                }
            }
        }
        if dirty.is_none() {
            listed = (right - l) * (bottom - t);
        }
        let held = seen.as_ref().filter(|(at, _)| *at == part);
        let px = match held {
            _ if listed == 0.0 || empty => 0.0,
            Some((_, before)) => {
                let mut count = 0;
                for py in part[1] as u32..part[3] as u32 {
                    for px in part[0] as u32..part[2] as u32 {
                        count += u32::from(before.contains(&(px, py)) != now.contains(&(px, py)));
                    }
                }
                f64::from(count)
            }
            None => listed,
        };
        let counted = px >= f64::from(watch.min_change_px);
        if counted {
            heard.push(id);
        }
        if empty {
            *seen = None;
        } else if counted || held.is_none() {
            *seen = Some((part, now.to_vec()));
        }
    }
    heard
}

/// Random watches, also set anew on the way, against lists that name more than changed.
#[test]
fn attack_over_listed_frames_against_counted_pixels() {
    let windows = [
        (40, 20, 120, 80),
        (-60, 20, 120, 80),
        (140, 20, 120, 80),
        (40, -30, 120, 80),
        (40, 90, 120, 80),
        (-20, -20, 260, 180),
        (300, 20, 120, 80),
        (41, 21, 1, 1),
    ];
    let d3d = D3dContext::new().expect("D3D11 device");
    let monitor = ScreenRect::from_xywh(0, 0, 200, 120);
    let mut rng = Rng(0x2545_F491);
    // Few places, so that pixels often go back to what they were.
    let spots: Vec<(u32, u32)> = (0..40).map(|_| (rng.below(200), rng.below(120))).collect();
    let (mut frames, mut heard_some, mut silent_listed) = (0, 0, 0);
    for (x, y, width, height) in windows {
        let window = ScreenRect::from_xywh(x, y, width, height);
        let mut feed = WatchFeed::default();
        let mut now = Instant::now();
        let mut watches: Vec<Watch> = (0..6).map(|_| rng.watch()).collect();
        for (id, &watch) in (0..).zip(&watches) {
            assert!(feed.state.set(WatchId(id), Some(watch), now));
        }
        let mut white: Vec<(u32, u32)> = Vec::new();
        let mut seen: Vec<Seen> = vec![None; 6];
        for step in 0..120 {
            if step > 0 && rng.below(8) == 0 {
                let id = rng.below(6);
                watches[id as usize] = rng.watch();
                assert!(feed.state.set(WatchId(id), Some(watches[id as usize]), now));
                now += Duration::from_secs(1);
                feed.poll(now);
            }
            let before = white.clone();
            for _ in 0..if step == 0 { 0 } else { rng.below(4) } {
                let spot = spots[rng.below(40) as usize];
                match white.iter().position(|&w| w == spot) {
                    Some(i) => {
                        white.remove(i);
                    }
                    None => white.push(spot),
                }
            }
            // Every changed pixel in a list, in areas larger than it, and areas without one.
            let mut dirty = Vec::new();
            let changed = spots
                .iter()
                .filter(|s| before.contains(s) != white.contains(s));
            for &(sx, sy) in changed {
                let (l, t) = (
                    sx.saturating_sub(rng.below(8)),
                    sy.saturating_sub(rng.below(8)),
                );
                let (r, b) = (
                    (sx + 1 + rng.below(8)).min(200),
                    (sy + 1 + rng.below(8)).min(120),
                );
                dirty.push(region(l, t, r - l, b - t));
            }
            for _ in 0..rng.below(3) {
                let (l, t) = (rng.below(190), rng.below(110));
                let (w, h) = (1 + rng.below(200 - l), 1 + rng.below(120 - t));
                dirty.push(region(l, t, w, h));
            }
            let dirty = (rng.below(4) != 0).then_some(&dirty[..]);
            let texture = screen(&d3d, &white);
            now += Duration::from_secs(1);
            feed.note_with(
                now,
                window,
                Some((dirty, monitor, (200, 120))),
                Some((&d3d.device, &d3d.context, &texture)),
            );
            let heard: Vec<u32> = feed
                .poll(now)
                .iter()
                .filter(|e| e.kind == Changed)
                .map(|e| e.id.0)
                .collect();
            now += Duration::from_secs(1);
            feed.poll(now);
            // The first note counts everything, wakes no watch that has not rested and takes the
            // copies.
            let listed = if step == 0 { Some(&[][..]) } else { dirty };
            let expected = oracle(&watches, (x, y, width, height), &white, listed, &mut seen);
            let case = (x, y, width, height, step, dirty, &before, &white, &watches);
            assert_eq!(heard, expected, "{case:?}");
            frames += 1;
            heard_some += u32::from(!expected.is_empty());
            silent_listed += u32::from(expected.is_empty() && dirty.is_some_and(|d| !d.is_empty()));
        }
    }
    assert_eq!(frames, 8 * 120);
    assert!(
        heard_some > 100 && silent_listed > 100,
        "{heard_some} {silent_listed}"
    );
}

/// Lists that name nothing of the window, and a texture that cannot be compared.
#[test]
fn attack_lists_of_nothing_and_a_stalled_comparison() {
    let nothing: [&[WatchRect]; 5] = [
        &[],
        &[area(0.0, 0.0, 0.0, 80.0)],
        &[area(f32::NAN, 0.0, 120.0, 80.0)],
        &[area(-10.0, -10.0, 10.0, 10.0)],
        &[area(120.0, 0.0, 10.0, 80.0), area(0.0, 80.0, 120.0, 10.0)],
    ];
    let lefts = [0.0, 30.0, 60.0, 90.0];
    let fresh = |start| {
        let mut state = WatchState::default();
        for (id, &left) in (0..).zip(&lefts) {
            let rect = area(left, 0.0, 10.0, 10.0);
            let watch = Watch::new(rect, Duration::from_millis(20));
            assert!(state.set(WatchId(id), Some(watch), start));
        }
        state.poll(start + Duration::from_millis(30));
        state
    };
    let mut cases = 0;
    for areas in nothing {
        let start = Instant::now();
        let mut state = fresh(start);
        let rested = start + Duration::from_millis(30);
        note_compared(
            &mut state,
            rested,
            (120, 80),
            Listed::Areas(areas),
            |_, _| unreachable!("nothing listed: {areas:?}"),
        );
        assert!(state.poll(rested).is_empty(), "{areas:?}");
        cases += 1;
    }
    // Every set of touched watches, every differing set, a failure at every comparison.
    for (touched, differing, fail_at) in
        (1..16u32).flat_map(|t| (0..16u32).flat_map(move |d| (0..6usize).map(move |f| (t, d, f))))
    {
        let start = Instant::now();
        let mut state = fresh(start);
        let rested = start + Duration::from_millis(30);
        let areas: Vec<_> = (0..4)
            .filter(|id| touched & (1 << id) != 0)
            .map(|id| area(lefts[id], 0.0, 10.0, 10.0))
            .collect();
        let mut asked: Vec<[f64; 4]> = Vec::new();
        note_compared(
            &mut state,
            rested,
            (120, 80),
            Listed::Areas(&areas),
            |_, seen| {
                asked.push(seen);
                let differs = differing & (1 << (seen[0] as u32 / 30)) != 0;
                (asked.len() - 1 != fail_at).then_some(if differs { 100 } else { 0 })
            },
        );
        let case = (touched, differing, fail_at);
        let heard: Vec<u32> = state.poll(rested).iter().map(|e| e.id.0).collect();
        if fail_at < asked.len() {
            assert_eq!(asked.len(), fail_at + 1, "asked after no answer: {case:?}");
        }
        for id in 0..4 {
            let listed = touched & (1 << id) != 0;
            // Only what differs; nothing is taken as unchanged without an answer.
            let answered = asked.iter().take(fail_at).any(|s| s[0] as u32 / 30 == id);
            let unchanged = differing & (1 << id) == 0 && answered;
            assert_eq!(
                heard.contains(&id),
                listed && !unchanged,
                "watch {id}: {case:?}"
            );
        }
        cases += 1;
    }
    assert_eq!(cases, 5 + 15 * 16 * 6);
}
