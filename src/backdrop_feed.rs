//! What the watches and calm glass learn from captured frames, apart from the renderer that feeds them.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, ID3D11Device,
    ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11Texture2D,
};

use crate::backdrop_grid::BackdropGrid;
use crate::calm::{CalmParams, CalmPass};
use crate::dirty::DEFAULT_BLUR_HALO_PX;
use crate::grid_reader::GridReader;
use crate::same_pixels::SamePixels;
use crate::sensor::{BackdropEvent, Changed, WatchRect, WatchState, changed_px};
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
// shortcut: a real change of exactly such a rectangle looks the same and is
// missed; only Windows could tell the two apart.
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
    /// What lay behind the window at the last look, for the frames without a list.
    pub(crate) looked: Option<SamePixels>,
    /// The copy in `looked` is from before a move or not made yet.
    stale: bool,
}

/// The device, context and texture of a new frame.
type Pixels<'a> = (
    &'a ID3D11Device,
    &'a ID3D11DeviceContext,
    &'a ID3D11Texture2D,
);

/// Notes a frame without a list: each watch hears a change unless `same` says that its part of
/// the window, `[left, top, right, bottom]`, looks as before. See [`note_compared`].
pub(crate) fn note_unlisted(
    state: &mut WatchState,
    now: Instant,
    window: (u32, u32),
    same: impl FnMut([f64; 4]) -> Option<bool>,
) -> bool {
    note_compared(state, now, window, Changed::Everything, same)
}

/// Notes a frame of which `changed` is listed; Windows also lists pixels that stayed as they were.
/// A watch that the list touches hears a change unless `same` says that the window as a whole or
/// the watch's part of it looks as before. After one `None` it is not asked again, so a stalled
/// GPU costs one wait. Returns `true` if the window as a whole may differ: the copy that `same`
/// compares with is then renewed, also for what no watch covers yet.
pub(crate) fn note_compared(
    state: &mut WatchState,
    now: Instant,
    (width, height): (u32, u32),
    changed: Changed<'_>,
    mut same: impl FnMut([f64; 4]) -> Option<bool>,
) -> bool {
    let all = [0.0, 0.0, f64::from(width), f64::from(height)];
    if changed_px(changed, all) == 0.0 {
        return false;
    }
    let whole = same(all);
    let mut stalled = whole.is_none();
    state.note_by(now, (width, height), |seen| {
        let px = changed_px(changed, seen);
        if px == 0.0 || whole == Some(true) {
            return 0.0;
        }
        let answer = if stalled { None } else { same(seen) };
        stalled |= answer.is_none();
        if answer == Some(true) { 0.0 } else { px }
    });
    whole != Some(true)
}

/// Whether `seen`, a part of the window as `[left, top, right, bottom]`, has the pixels of `looked`.
fn same_behind(
    looked: &SamePixels,
    (context, texture): (&ID3D11DeviceContext, &ID3D11Texture2D),
    window: ScreenRect,
    monitor: ScreenRect,
    (width, height): (u32, u32),
) -> impl FnMut([f64; 4]) -> Option<bool> {
    let whole = crop_screen_rect_to_texture(window, monitor, width, height);
    move |[l, t, r, b]| {
        let x = |v: f64| window.left.saturating_add(v as i32);
        let y = |v: f64| window.top.saturating_add(v as i32);
        let part = ScreenRect {
            left: x(l.floor()),
            top: y(t.floor()),
            right: x(r.ceil()),
            bottom: y(b.ceil()),
        };
        let part = crop_screen_rect_to_texture(part, monitor, width, height);
        // Off the monitor nothing is captured, so nothing differs.
        whole.zip(part).map_or(Some(true), |(whole, part)| {
            let at = (part.x - whole.x, part.y - whole.y);
            looked.same_part(context, texture, part, at)
        })
    }
}

/// The changed areas of a new frame, if known, its monitor rect and its size.
type NewFrame<'a> = (Option<&'a [TextureRegion]>, ScreenRect, (u32, u32));

impl WatchFeed {
    /// Takes in the window rect and a new frame, if one arrived.
    #[cfg(test)]
    pub(crate) fn note(&mut self, now: Instant, window: ScreenRect, frame: Option<NewFrame>) {
        self.note_with(now, window, frame, None);
    }

    /// Like [`Self::note`]; with the frame's `pixels`, a frame changes only the watches whose
    /// pixels differ.
    pub(crate) fn note_with(
        &mut self,
        now: Instant,
        window: ScreenRect,
        frame: Option<NewFrame>,
        pixels: Option<Pixels>,
    ) {
        self.paused = false;
        if self.state.is_empty() {
            self.looked = None;
            return;
        }
        let moved = self.noted != Some(window);
        self.noted = Some(window);
        self.stale |= moved;
        if let Some((device, ..)) = pixels
            && self.looked.is_none()
        {
            self.looked = SamePixels::new(device).ok();
            self.stale = true;
        }
        let areas = frame.and_then(|(dirty, monitor, size)| {
            let presented = Echo::take(&mut self.echo, monitor, size);
            changed_in_window(dirty, window, monitor, &presented)
        });
        let size = (window.width(), window.height());
        // The part of the frame behind the window.
        let behind = |monitor, (width, height): (u32, u32)| {
            crop_screen_rect_to_texture(window, monitor, width, height)
        };
        let mut differs = false;
        match (&areas, frame) {
            _ if moved => self.state.note(now, size, Changed::Everything),
            (Some(areas), _) => {
                // A copy from before a move says nothing about this place.
                if let Some((_, monitor, frame_size)) = frame
                    && let Some((_, context, texture)) = pixels
                    && let Some(looked) = &self.looked
                    && !self.stale
                {
                    let pixels = (context, texture);
                    let same = same_behind(looked, pixels, window, monitor, frame_size);
                    let changed = Changed::Areas(areas);
                    differs = note_compared(&mut self.state, now, size, changed, same);
                } else {
                    self.state.note(now, size, Changed::Areas(areas));
                }
            }
            (None, Some((_, monitor, frame_size))) => {
                if let (Some((_, context, texture)), Some(looked)) = (pixels, &self.looked) {
                    let pixels = (context, texture);
                    let same = same_behind(looked, pixels, window, monitor, frame_size);
                    differs = note_unlisted(&mut self.state, now, size, same);
                } else {
                    self.state.note(now, size, Changed::Everything);
                }
            }
            // No frame at all.
            (None, None) => return,
        }
        if (self.stale || differs)
            && let Some((_, context, texture)) = pixels
            && let Some(looked) = &mut self.looked
            && let Some((_, monitor, frame_size)) = frame
            && let Some(region) = behind(monitor, frame_size)
        {
            looked.keep(context, texture, region);
            self.stale = false;
        }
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

    pub(crate) fn poll(&mut self, now: Instant) -> Vec<BackdropEvent> {
        if self.paused {
            return Vec::new();
        }
        self.state.poll(now)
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
    pub(crate) fn changed(
        &mut self,
        dirty: Option<&[TextureRegion]>,
        window: ScreenRect,
        monitor: ScreenRect,
        size: (u32, u32),
    ) -> bool {
        changed_behind(&mut self.echo, dirty, window, monitor, size)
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
