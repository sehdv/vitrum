//! What the watches and calm glass learn from captured frames, apart from the renderer that feeds them.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device,
    ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
};

use crate::backdrop_grid::BackdropGrid;
use crate::calm::{CalmParams, CalmPass};
use crate::dirty::DEFAULT_BLUR_HALO_PX;
use crate::grid_reader::GridReader;
use crate::same_pixels::{Compared, SamePixels, WAIT};
use crate::sensor::{BackdropEvent, Changed, WatchId, WatchRect, WatchState, changed_px};
use crate::types::{CaptureError, ScreenRect, TextureRegion, crop_screen_rect_to_texture};

/// New frames after a present that may carry its echo: a frame already queued
/// can come first.
const ECHO_FRAMES: u8 = 2;

/// The shortest time from one grid request to the next.
const GRID_PAUSE: Duration = Duration::from_millis(100);

/// The middle of `area`, at most 4x4 pixels.
pub(crate) fn centre_sample(area: TextureRegion) -> TextureRegion {
    let width = area.width.min(4);
    let height = area.height.min(4);
    TextureRegion {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    }
}

/// Where to read the brightness in a captured frame: the middle of the part behind the window.
pub(crate) fn reading_region(
    window: ScreenRect,
    monitor: ScreenRect,
    (width, height): (u32, u32),
) -> Option<TextureRegion> {
    crop_screen_rect_to_texture(window, monitor, width, height).map(centre_sample)
}

/// Whether `parts`, all inside `target`, leave no pixel of it uncovered.
pub(crate) fn covers(target: TextureRegion, parts: &[TextureRegion]) -> bool {
    // A gap starts at the top of `target` or where a part ends, so only those rows are checked.
    let rows = parts.iter().map(|p| p.y + p.height).chain([target.y]);
    rows.filter(|&y| y < target.y + target.height).all(|y| {
        let mut row: Vec<_> = parts
            .iter()
            .filter(|p| p.y <= y && y < p.y + p.height)
            .collect();
        row.sort_by_key(|p| p.x);
        let reach = row.iter().fold(target.x, |reach, p| {
            if p.x <= reach {
                reach.max(p.x + p.width)
            } else {
                reach
            }
        });
        reach >= target.x + target.width
    })
}

/// A frame's changed areas in window pixels, without those that are the echo of
/// presenting one of the `presented` rectangles (frame pixels). `None`: the
/// frame reports no areas.
///
/// Windows reports a present as a change of exactly that rectangle, or of pieces
/// that make it up when something else changed too.
// A real change of exactly such a rectangle looks the same here; where pixels can be
// compared, they tell the two apart.
pub(crate) fn changed_in_window(
    dirty: Option<&[TextureRegion]>,
    window: ScreenRect,
    monitor: ScreenRect,
    presented: &[TextureRegion],
) -> Option<Vec<WatchRect>> {
    let dirty = dirty?;
    let mut echo = vec![false; dirty.len()];
    for &rect in presented {
        let inside = |a: &TextureRegion| {
            a.x >= rect.x
                && a.y >= rect.y
                && a.x.saturating_add(a.width) <= rect.x + rect.width
                && a.y.saturating_add(a.height) <= rect.y + rect.height
        };
        let pieces: Vec<_> = dirty
            .iter()
            .copied()
            .filter(|a| *a != rect && inside(a))
            .collect();
        // Pieces that do not make it up are changes of their own, also beside the whole.
        let split = covers(rect, &pieces);
        for (echo, a) in echo.iter_mut().zip(dirty) {
            *echo |= *a == rect || split && inside(a);
        }
    }
    let left = window.left.saturating_sub(monitor.left);
    let top = window.top.saturating_sub(monitor.top);
    Some(
        dirty
            .iter()
            .zip(echo)
            .filter(|(_, echo)| !echo)
            .map(|(a, _)| WatchRect {
                x: (i64::from(a.x) - i64::from(left)) as f32,
                y: (i64::from(a.y) - i64::from(top)) as f32,
                width: a.width as f32,
                height: a.height as f32,
            })
            .collect(),
    )
}

/// The presents whose echo is still to come, in screen pixels.
pub(crate) struct Echo {
    pub(crate) glass: ScreenRect,
    pub(crate) partial: Option<ScreenRect>,
    pub(crate) frames_left: u8,
}

impl Echo {
    /// A present of the glass at `window`; `partial` is in window pixels.
    pub(crate) fn of(window: ScreenRect, partial: Option<ScreenRect>) -> Self {
        let partial = partial.map(|r| ScreenRect {
            left: r.left.saturating_add(window.left),
            top: r.top.saturating_add(window.top),
            right: r.right.saturating_add(window.left),
            bottom: r.bottom.saturating_add(window.top),
        });
        Self {
            glass: window,
            partial,
            frames_left: ECHO_FRAMES,
        }
    }

    /// The presented rectangles, in frame pixels, that the frame just arrived may repeat.
    pub(crate) fn take(
        echo: &mut Option<Self>,
        monitor: ScreenRect,
        size: (u32, u32),
    ) -> Vec<TextureRegion> {
        let Some(echo) = echo.as_mut().filter(|echo| echo.frames_left > 0) else {
            return Vec::new();
        };
        echo.frames_left -= 1;
        [Some(echo.glass), echo.partial]
            .into_iter()
            .flatten()
            .filter_map(|rect| crop_screen_rect_to_texture(rect, monitor, size.0, size.1))
            .collect()
    }
}

/// The window's watches with what is needed to feed them from captured frames,
/// kept apart from the renderer.
#[derive(Default)]
pub(crate) struct WatchFeed {
    pub(crate) state: WatchState,
    /// The window rect of the last note; `None` makes the next one count everything.
    pub(crate) noted: Option<ScreenRect>,
    pub(crate) echo: Option<Echo>,
    pub(crate) paused: bool,
    /// Each watch's part of the frame as it was when the watch last counted a change, and where
    /// that part was.
    // shortcut: a watch without a copy counts the listed area. That is only the frame of the
    // very tick in which it is first seen; keep the frame before it when that matters.
    pub(crate) copies: BTreeMap<WatchId, (TextureRegion, SamePixels)>,
    /// The listed areas of the frames that came while a comparison was open; `None` inside is
    /// everything.
    owed: Option<Option<Vec<WatchRect>>>,
}

/// The device, context and texture of a new frame.
pub(crate) type Pixels<'a> = (
    &'a ID3D11Device,
    &'a ID3D11DeviceContext,
    &'a ID3D11Texture2D,
);

/// Notes a frame of which `changed` is listed; Windows also lists pixels that stayed as they were.
/// A watch that the list touches counts the pixels that `differing` finds in its part of the
/// window, `[left, top, right, bottom]`, and without an answer the listed ones. After one `None`
/// it is not asked again, so a stalled GPU costs one wait. Returns each watch with its part and
/// whether it counted a change.
pub(crate) fn note_compared(
    state: &mut WatchState,
    now: Instant,
    window: (u32, u32),
    changed: Changed<'_>,
    mut differing: impl FnMut(WatchId, [f64; 4]) -> Option<u64>,
) -> Vec<(WatchId, [f64; 4], bool)> {
    let mut stalled = false;
    let mut looked = Vec::new();
    state.note_by(now, window, |id, min, seen| {
        let mut px = changed_px(changed, seen);
        if px > 0.0 {
            let answer = if stalled { None } else { differing(id, seen) };
            stalled |= answer.is_none();
            px = answer.map_or(px, |count| count as f64);
        }
        looked.push((id, seen, px >= f64::from(min.max(1))));
        px
    });
    looked
}

/// The part of the frame behind `seen`, a part of the window as `[left, top, right, bottom]`;
/// `None` off the monitor, where nothing is captured.
fn part_behind(
    window: ScreenRect,
    monitor: ScreenRect,
    (width, height): (u32, u32),
    [l, t, r, b]: [f64; 4],
) -> Option<TextureRegion> {
    let x = |v: f64| window.left.saturating_add(v as i32);
    let y = |v: f64| window.top.saturating_add(v as i32);
    let part = ScreenRect {
        left: x(l.floor()),
        top: y(t.floor()),
        right: x(r.ceil()),
        bottom: y(b.ceil()),
    };
    crop_screen_rect_to_texture(part, monitor, width, height)
}

/// The changed areas of a new frame, if known, its monitor rect and its size.
type NewFrame<'a> = (Option<&'a [TextureRegion]>, ScreenRect, (u32, u32));

impl WatchFeed {
    /// Takes in the window rect and a new frame, if one arrived.
    #[cfg(test)]
    pub(crate) fn note(&mut self, now: Instant, window: ScreenRect, frame: Option<NewFrame>) {
        self.note_with(now, window, frame, None);
    }

    /// Like [`Self::note`]; with the frame's `pixels`, a watch counts only those that differ.
    pub(crate) fn note_with(
        &mut self,
        now: Instant,
        window: ScreenRect,
        frame: Option<NewFrame>,
        pixels: Option<Pixels>,
    ) {
        self.paused = false;
        if self.state.is_empty() {
            self.copies.clear();
            self.owed = None;
            return;
        }
        let moved = self.noted != Some(window);
        self.noted = Some(window);
        let size = (window.width(), window.height());
        if moved {
            // A copy from before a move says nothing about this place.
            self.copies.clear();
            self.owed = None;
            self.state.note(now, size, Changed::Everything);
        }
        let Some((dirty, monitor, frame_size)) = frame else {
            return;
        };
        let mut presented = Echo::take(&mut self.echo, monitor, frame_size);
        // Our echo changes no pixel, so it is only filtered out where none can be compared.
        if pixels.is_some() {
            presented.clear();
        }
        let mut areas = changed_in_window(dirty, window, monitor, &presented);
        if let Some(owed) = self.owed.take() {
            areas = owed.zip(areas).map(|(mut owed, areas)| {
                owed.extend(areas);
                owed
            });
        }
        if pixels.is_some() && self.is_open() {
            self.owed = Some(areas);
            return;
        }
        let changed = match &areas {
            // Already noted; the watches are only visited for their copies.
            _ if moved => Changed::Areas(&[]),
            Some(areas) => Changed::Areas(areas),
            None => Changed::Everything,
        };
        let Some((device, context, texture)) = pixels else {
            self.state.note(now, size, changed);
            return;
        };
        let part = |seen| part_behind(window, monitor, frame_size, seen);
        let copies = &mut self.copies;
        // After one late answer the others are asked without waiting, so a tick waits once.
        let mut wait = WAIT;
        let looked = note_compared(&mut self.state, now, size, changed, |id, seen| {
            // Off the monitor nothing is captured, so nothing differs.
            let Some(region) = part(seen) else {
                return Some(0);
            };
            let Some((_, copy)) = copies.get_mut(&id).filter(|(at, _)| *at == region) else {
                // Nothing to compare with: the listed pixels count, and others are still asked.
                return Some(changed_px(changed, seen) as u64);
            };
            match copy.ask(context, texture, region, wait) {
                Compared::Count(count) => Some(count),
                // Nothing counts before the answer.
                Compared::Open => {
                    wait = Duration::ZERO;
                    Some(0)
                }
                Compared::Failed => None,
            }
        });
        self.copies
            .retain(|id, _| looked.iter().any(|(seen, ..)| seen == id));
        for (id, seen, counted) in looked {
            let Some(region) = part(seen) else {
                continue;
            };
            let held = self.copies.get(&id).is_some_and(|(at, _)| *at == region);
            if held && !counted {
                continue;
            }
            let copy = self.copies.remove(&id).map(|(_, copy)| copy);
            if let Some(mut copy) = copy.or_else(|| SamePixels::new(device).ok()) {
                copy.keep(context, texture, region);
                self.copies.insert(id, (region, copy));
            }
        }
    }

    /// Gives each watch without a copy of its part one of the last frame, so that the next frame,
    /// which may be our own present, has something to be compared with.
    pub(crate) fn keep_missing(
        &mut self,
        now: Instant,
        monitor: ScreenRect,
        frame_size: (u32, u32),
        (device, context, texture): Pixels,
    ) {
        let Some(window) = self.noted.filter(|_| !self.state.is_empty()) else {
            return;
        };
        let size = (window.width(), window.height());
        let copies = &mut self.copies;
        self.state.note_by(now, size, |id, _, seen| {
            if let Some(region) = part_behind(window, monitor, frame_size, seen)
                && copies.get(&id).is_none_or(|(at, _)| *at != region)
                && let Ok(mut copy) = SamePixels::new(device)
            {
                copy.keep(context, texture, region);
                copies.insert(id, (region, copy));
            }
            0.0
        });
    }

    /// Remembers a present of the glass at `window`; `partial` is in window pixels.
    pub(crate) fn presented(&mut self, window: ScreenRect, partial: Option<ScreenRect>) {
        if self.state.is_empty() {
            return;
        }
        self.echo = Some(Echo::of(window, partial));
    }

    /// The window is no longer looked at: say nothing until the next note, which
    /// counts everything.
    pub(crate) fn pause(&mut self) {
        self.paused = true;
        self.noted = None;
        self.echo = None;
    }

    /// Takes in late answers, also in ticks without a new frame. `true` if the last frame is
    /// then to be noted, for those that came while a comparison was open.
    pub(crate) fn answered(&mut self, context: &ID3D11DeviceContext, now: Instant) -> bool {
        let answers: BTreeMap<_, _> = self
            .copies
            .iter_mut()
            .filter_map(|(id, (_, copy))| match copy.poll(context, now)? {
                Compared::Count(count) => Some((*id, count as f64)),
                Compared::Failed => Some((*id, f64::INFINITY)),
                Compared::Open => None,
            })
            .collect();
        if let (false, Some(window)) = (answers.is_empty(), self.noted) {
            let size = (window.width(), window.height());
            let copies = &mut self.copies;
            self.state.note_by(now, size, |id, min, _| {
                let px = answers.get(&id).copied().unwrap_or(0.0);
                if px >= f64::from(min.max(1))
                    && let Some((_, copy)) = copies.get_mut(&id)
                {
                    copy.take_asked();
                }
                px
            });
        }
        self.owed.is_some() && !self.is_open()
    }

    fn is_open(&self) -> bool {
        self.copies.values().any(|(_, copy)| copy.is_open())
    }

    pub(crate) fn poll(&mut self, now: Instant) -> Vec<BackdropEvent> {
        if self.paused {
            return Vec::new();
        }
        let (copies, owed) = (&self.copies, &self.owed);
        // A watch is not still while an answer may yet say that it changed during its rest. What
        // came after that is another change: there may be an open answer in every tick.
        self.state.poll_unless(now, |id, rect, rested| {
            let copy = copies.get(&id).map(|(_, copy)| copy);
            if copy.is_some_and(|copy| copy.counted_at >= Some(rested)) {
                return false;
            }
            let open = copy.is_some_and(SamePixels::is_open);
            open || owed.as_ref().is_some_and(|areas| {
                let Some(areas) = areas else { return true };
                let seen = rect.edges();
                seen.is_some_and(|seen| changed_px(Changed::Areas(areas), seen) > 0.0)
            })
        })
    }
}

/// Whether a new frame changed something behind the window. Our own present, as remembered in
/// `echo`, does not: it would start the following or the reading anew for ever.
pub(crate) fn changed_behind(
    echo: &mut Option<Echo>,
    dirty: Option<&[TextureRegion]>,
    window: ScreenRect,
    monitor: ScreenRect,
    size: (u32, u32),
) -> bool {
    let presented = Echo::take(echo, monitor, size);
    let halo = DEFAULT_BLUR_HALO_PX as f32;
    let (width, height) = (window.width() as f32, window.height() as f32);
    changed_in_window(dirty, window, monitor, &presented).is_none_or(|areas| {
        areas.iter().any(|a| {
            a.x < width + halo
                && a.x + a.width > -halo
                && a.y < height + halo
                && a.y + a.height > -halo
        })
    })
}

/// The window's part of the last frame that changed it, for the areas that may be our echo.
#[derive(Default)]
pub(crate) struct Kept {
    copy: Option<SamePixels>,
    /// The window rect that `copy` was taken behind.
    of: Option<ScreenRect>,
}

/// [`changed_behind`], where an area that may be our echo counts if its pixels differ from
/// `kept`, or if there is nothing to compare them with.
fn changed_by_pixels(
    echo: &mut Option<Echo>,
    kept: &mut Kept,
    dirty: Option<&[TextureRegion]>,
    window: ScreenRect,
    monitor: ScreenRect,
    size: (u32, u32),
    pixels: Option<Pixels>,
) -> bool {
    let listed = changed_behind(echo, dirty, window, monitor, size);
    let region = crop_screen_rect_to_texture(window, monitor, size.0, size.1);
    let (Some((device, context, texture)), Some(region)) = (pixels, region) else {
        return listed;
    };
    let held = kept.of == Some(window);
    let mut differs = || {
        let copy = kept.copy.as_mut().filter(|_| held);
        copy.is_none_or(|copy| copy.changed(context, texture, region))
    };
    // Only the filter for our echo drops what this finds without one.
    let changed = listed || changed_behind(&mut None, dirty, window, monitor, size) && differs();
    if changed || !held {
        if kept.copy.is_none() {
            kept.copy = SamePixels::new(device).ok();
        }
        if let Some(copy) = &mut kept.copy {
            copy.keep(context, texture, region);
            kept.of = Some(window);
        }
    }
    changed
}

impl Kept {
    /// Whether a late answer has found a change behind `window`; `pixels` are the last frame's.
    fn answered(
        &mut self,
        now: Instant,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
        (_, context, texture): Pixels,
    ) -> bool {
        let region = crop_screen_rect_to_texture(window, monitor, size.0, size.1);
        let copy = self.copy.as_mut().filter(|_| self.of == Some(window));
        copy.zip(region)
            .is_some_and(|(copy, region)| copy.answered(context, texture, region, now))
    }
}

/// The window's brightness grid: when to read it and what has been read.
#[derive(Default)]
pub(crate) struct GridState {
    pub(crate) on: bool,
    /// A read failed; the grid stays off.
    failed: bool,
    /// Something changed that no request has seen.
    pending: bool,
    /// A request whose result has not arrived; another cannot start.
    pub(crate) under_way: bool,
    asked: Option<Instant>,
    /// The window rect of the last tick; `None` counts as moved.
    window: Option<ScreenRect>,
    pub(crate) echo: Option<Echo>,
    kept: Kept,
    /// Made on the first request.
    pub(crate) reader: Option<GridReader>,
    ready: Option<BackdropGrid>,
}

impl GridState {
    /// Off lets go of everything, also of a request under way and a grid not taken.
    pub(crate) fn set(&mut self, on: bool) {
        if self.on != on && !self.failed {
            *self = Self {
                on,
                ..Self::default()
            };
        }
    }

    /// See [`changed_by_pixels`].
    pub(crate) fn changed_seen(
        &mut self,
        dirty: Option<&[TextureRegion]>,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
        pixels: Option<Pixels>,
    ) -> bool {
        let (echo, kept) = (&mut self.echo, &mut self.kept);
        changed_by_pixels(echo, kept, dirty, window, monitor, size, pixels)
    }

    /// See [`Kept::answered`]. A change makes a request due.
    pub(crate) fn answered(
        &mut self,
        now: Instant,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
        pixels: Pixels,
    ) -> bool {
        let changed = self.kept.answered(now, window, monitor, size, pixels);
        self.pending |= changed;
        changed
    }

    /// Takes in one tick and returns `true` if a request is due.
    pub(crate) fn due(&mut self, now: Instant, window: ScreenRect, changed: bool) -> bool {
        let moved = self.window.replace(window) != Some(window);
        self.pending |= changed || moved;
        self.pending
            && self
                .asked
                .is_none_or(|asked| now.saturating_duration_since(asked) >= GRID_PAUSE)
    }

    pub(crate) fn asked(&mut self, now: Instant) {
        self.pending = false;
        self.under_way = true;
        self.asked = Some(now);
    }

    /// Keeps the result of the last request if the GPU is done with it.
    pub(crate) fn poll(&mut self, context: &ID3D11DeviceContext) {
        let Some(reader) = &mut self.reader else {
            return;
        };
        match reader.try_take(context) {
            Ok(Some(grid)) => {
                self.ready = Some(grid);
                self.under_way = false;
            }
            Ok(None) => {}
            Err(err) => self.fail(&err),
        }
    }

    /// The newest grid not taken yet.
    pub(crate) fn take(&mut self) -> Option<BackdropGrid> {
        self.ready.take()
    }

    /// Turns the grid off for good.
    pub(crate) fn fail(&mut self, err: &CaptureError) {
        log::warn!("the backdrop grid is off: {err}");
        *self = Self {
            failed: true,
            ..Self::default()
        };
    }

    /// A present of the glass at `window`; `partial` is in window pixels.
    pub(crate) fn presented(&mut self, window: ScreenRect, partial: Option<ScreenRect>) {
        if self.on {
            self.echo = Some(Echo::of(window, partial));
        }
    }
}

/// What a calm history shows: window rect, monitor rect, frame size and whether it is blurred.
pub(crate) type CalmPlace = (ScreenRect, ScreenRect, (u32, u32), bool);

/// The window's calm glass without its GPU parts, kept apart from the renderer.
#[derive(Default)]
pub(crate) struct CalmState {
    pub(crate) params: CalmParams,
    pub(crate) place: Option<CalmPlace>,
    /// Passes and offset of the blur the history last moved towards.
    pub(crate) blur: (usize, f32),
    pub(crate) last_run: Option<Instant>,
    pub(crate) echo: Option<Echo>,
    kept: Kept,
}

impl CalmState {
    /// Returns `true` if anything changed.
    pub(crate) fn set(&mut self, params: CalmParams) -> bool {
        // By bits, so that a NaN given twice is no change.
        let bits = |p: CalmParams| (p.seconds.to_bits(), p.hold);
        if bits(self.params) == bits(params) {
            return false;
        }
        if !params.is_on() {
            *self = Self::default();
        }
        self.params = params;
        true
    }

    /// Returns `true` if the history belongs to another place and has to go. A moved window
    /// counts: the history is as large as the window and would smear along.
    pub(crate) fn moved(&mut self, place: CalmPlace) -> bool {
        self.place.replace(place) != Some(place)
    }

    /// Seconds to move the history by. At rest it equals the backdrop, so the time since
    /// then must not count towards the next change.
    pub(crate) fn dt(&mut self, now: Instant, settling: bool) -> f32 {
        let last = self.last_run.replace(now);
        last.filter(|_| settling).map_or(0.0, |last| {
            now.saturating_duration_since(last).as_secs_f32()
        })
    }

    /// See [`changed_behind`].
    #[cfg(test)]
    pub(crate) fn changed(
        &mut self,
        dirty: Option<&[TextureRegion]>,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
    ) -> bool {
        changed_behind(&mut self.echo, dirty, window, monitor, size)
    }

    /// See [`changed_by_pixels`].
    pub(crate) fn changed_seen(
        &mut self,
        dirty: Option<&[TextureRegion]>,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
        pixels: Option<Pixels>,
    ) -> bool {
        let (echo, kept) = (&mut self.echo, &mut self.kept);
        changed_by_pixels(echo, kept, dirty, window, monitor, size, pixels)
    }

    /// See [`Kept::answered`].
    pub(crate) fn answered(
        &mut self,
        now: Instant,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
        pixels: Pixels,
    ) -> bool {
        self.kept.answered(now, window, monitor, size, pixels)
    }

    pub(crate) fn presented(&mut self, window: ScreenRect) {
        if self.params.is_on() {
            self.echo = Some(Echo::of(window, None));
        }
    }
}

/// The GPU parts of calm glass, made on the first calm draw.
pub(crate) struct CalmGpu {
    pub(crate) pass: CalmPass,
    /// The window's part of the captured frame, for a look without blur.
    pub(crate) part: Option<((u32, u32), ID3D11Texture2D, ID3D11ShaderResourceView)>,
    #[cfg(test)]
    pub(crate) shown: Option<ID3D11ShaderResourceView>,
}

impl CalmGpu {
    pub(crate) fn new(device: &ID3D11Device) -> Result<Self, CaptureError> {
        Ok(Self {
            pass: CalmPass::new(device)?,
            part: None,
            #[cfg(test)]
            shown: None,
        })
    }

    /// Copies `region` of `source` into a texture of its own.
    pub(crate) fn copy_part(
        &mut self,
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        source: &ID3D11Texture2D,
        region: TextureRegion,
    ) -> Result<(ID3D11ShaderResourceView, (u32, u32)), CaptureError> {
        let size = (region.width, region.height);
        if self.part.as_ref().is_none_or(|(held, ..)| *held != size) {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: `source` is a live texture.
            unsafe { source.GetDesc(&mut desc) };
            (desc.Width, desc.Height) = size;
            desc.Usage = D3D11_USAGE_DEFAULT;
            desc.BindFlags = D3D11_BIND_SHADER_RESOURCE.0 as u32;
            desc.CPUAccessFlags = 0;
            desc.MiscFlags = 0;
            let mut texture = None;
            // SAFETY: the captured frame's descriptor, resized, as a plain shader resource.
            unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture)) }
                .map_err(|e| CaptureError::win("CreateTexture2D(calm part)", e))?;
            let texture = texture.ok_or(CaptureError::Unsupported("calm part null"))?;
            let mut view = None;
            // SAFETY: `texture` has `D3D11_BIND_SHADER_RESOURCE`.
            unsafe { device.CreateShaderResourceView(&texture, None, Some(&mut view)) }
                .map_err(|e| CaptureError::win("CreateShaderResourceView(calm part)", e))?;
            let view = view.ok_or(CaptureError::Unsupported("calm part view null"))?;
            self.part = Some((size, texture, view));
        }
        let (_, texture, view) = self
            .part
            .as_ref()
            .ok_or(CaptureError::Unsupported("calm part missing"))?;
        let area = D3D11_BOX {
            left: region.x,
            top: region.y,
            front: 0,
            right: region.x + region.width,
            bottom: region.y + region.height,
            back: 1,
        };
        // SAFETY: both textures are on this device with one format; `region` lies inside
        // `source` and has the size of `texture`.
        unsafe {
            context.CopySubresourceRegion(texture, 0, 0, 0, 0, source, 0, Some(&area));
        }
        Ok((view.clone(), size))
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_watch_listed.rs"]
mod selfcheck_watch_listed;

#[cfg(test)]
#[path = "tests/selfcheck_watch_count.rs"]
mod selfcheck_watch_count;

#[cfg(test)]
#[path = "tests/selfcheck_late_answer.rs"]
mod selfcheck_late_answer;
