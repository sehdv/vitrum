//! End-to-end single-window glass renderer: WGC capture -> Dual-Kawase blur -> Vitrum glass
//! pixel shader -> lower-target DirectComposition swap chain.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::blur::BlurPyramid;
use crate::d3d::SrvCache;
use crate::dcomp::DirectCompPresenter;
use crate::dirty::{DEFAULT_BLUR_HALO_PX, dirty_regions_intersect_window, union_window_dirty_rect};
use crate::frame_bounds::visible_window_bounds;
use crate::glass_shader::{GlassConstants, GlassPipeline};
use crate::gpu_timer::GpuTimer;
use crate::lens::{LensBank, LensSpec};
use crate::look::{GlassPreset, LookParams};
use crate::presenter::window_uv_rect;
use crate::quality::{QualityTier, scaled_blur_dimensions};
use crate::same_pixels::SamePixels;
use crate::shape::{DropShadow, GlassShape};
use crate::types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, ScreenRect, TextureRegion,
    crop_screen_rect_to_texture,
};
use crate::wgc::{CapturedFrame, MonitorCapture};

/// Per-window glass configuration options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlassOptions {
    pub look: LookParams,
    pub shape: GlassShape,
    pub shadow: DropShadow,
    /// Interactive cursor specular sheen intensity (`0.0` = disabled, `1.0` = bright).
    pub cursor_sheen: f32,
    /// Blur pyramid resolution and pass-depth tier (`Balanced` by default).
    pub quality: QualityTier,
}

impl Default for GlassOptions {
    fn default() -> Self {
        Self {
            look: LookParams::default(),
            shape: GlassShape::default(),
            shadow: DropShadow::default(),
            cursor_sheen: 0.35,
            quality: QualityTier::default(),
        }
    }
}

/// Renders live liquid and frosted glass behind a single Win32 `HWND`.
pub struct GlassRenderer {
    hwnd: Hwnd,
    capture: MonitorCapture,
    blur: BlurPyramid,
    glass: GlassPipeline,
    dcomp: DirectCompPresenter,
    gpu_timer: GpuTimer,
    srv_cache: SrvCache,
    /// The backdrop of the last drawn frame; `None` draws every echo.
    same_pixels: Option<SamePixels>,
    options: GlassOptions,
    lenses: LensBank,
    backdrop_luma: f32,
    cursor_px: Option<[f32; 2]>,
    last_frame: Option<CapturedFrame>,
    last_window_rect: Option<ScreenRect>,
    has_rendered_once: bool,
    dirty: bool,
    started_at: Instant,
    last_tick: Instant,
}

impl GlassRenderer {
    /// Attaches a full liquid/frosted glass pipeline to `hwnd`'s lower DirectComposition target.
    pub fn attach(
        hwnd: Hwnd,
        mut capture_config: CaptureConfig,
        options: GlassOptions,
    ) -> Result<Self, CaptureError> {
        if !capture_config.excluded_windows.contains(&hwnd) {
            capture_config.excluded_windows.push(hwnd);
        }
        let win_rect = query_client_screen_rect(hwnd)?;
        let capture = MonitorCapture::start_for_window(Some(hwnd), capture_config)?;
        let device = capture.device();
        let dcomp = DirectCompPresenter::new(device, hwnd, win_rect.width(), win_rect.height())?;
        let gpu_timer = GpuTimer::new(device)?;
        let blur = BlurPyramid::new(device)?;
        let glass = GlassPipeline::new(device)?;
        let same_pixels = SamePixels::new(device)
            .inspect_err(|err| log::warn!("our own presents will redraw the glass: {err}"))
            .ok();
        let now = Instant::now();

        Ok(Self {
            hwnd,
            capture,
            blur,
            glass,
            dcomp,
            gpu_timer,
            srv_cache: SrvCache::new(6),
            same_pixels,
            options,
            lenses: LensBank::new(),
            backdrop_luma: 0.5,
            cursor_px: None,
            last_frame: None,
            last_window_rect: None,
            has_rendered_once: false,
            dirty: true,
            started_at: now,
            last_tick: now,
        })
    }

    /// Returns the active capture exclusion mode.
    #[must_use]
    pub fn mode(&self) -> CaptureMode {
        self.capture.mode()
    }

    /// Updates optical look parameters.
    pub fn set_look(&mut self, look: LookParams) {
        if self.options.look != look {
            self.options.look = look;
            self.dirty = true;
        }
    }

    /// Applies a curated [`GlassPreset`].
    pub fn set_preset(&mut self, preset: GlassPreset) {
        self.set_look(LookParams::from_preset(preset));
    }

    /// Updates full [`GlassOptions`] (look, shape, shadow, cursor sheen).
    pub fn set_options(&mut self, options: GlassOptions) {
        if self.options != options {
            self.options = options;
            self.dirty = true;
        }
    }

    /// Sets or fades out a dynamic refractive lens (`slot` in `0..MAX_LENSES`).
    pub fn set_lens(&mut self, slot: usize, spec: Option<LensSpec>) {
        self.lenses.set(slot, spec);
        self.dirty = true;
    }

    /// Snaps a dynamic refractive lens (`slot` in `0..MAX_LENSES`) immediately without spring lag.
    pub fn set_lens_snapped(&mut self, slot: usize, spec: Option<LensSpec>) {
        self.lenses.set_snapped(slot, spec);
        self.dirty = true;
    }

    /// Updates window-local cursor coordinates (in physical pixels) for interactive rim sheen.
    pub fn set_cursor(&mut self, cursor_px: Option<[f32; 2]>) {
        if self.cursor_px != cursor_px {
            self.cursor_px = cursor_px;
            self.dirty = true;
        }
    }

    /// Updates the estimated backdrop luminance (`0.0..=1.0`) used by `ToneMode::Auto`.
    pub fn set_backdrop_luma(&mut self, luma: f32) {
        if luma.is_finite() {
            let clamped = luma.clamp(0.0, 1.0);
            if (self.backdrop_luma - clamped).abs() > 0.005 {
                self.backdrop_luma = clamped;
                self.dirty = true;
            }
        }
    }

    /// Returns `true` if any lens spring animation is currently in motion.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.lenses.is_animating()
    }

    /// Returns `true` if the underlying WGC capture item was closed by a display power-off or sleep event.
    #[must_use]
    pub fn is_capture_closed(&self) -> bool {
        self.capture.is_closed()
    }

    /// Re-applies the window exclusion handle on the active WGC capture session.
    ///
    /// Windows 11 `SetWindowExclusionList` ignores windows that were hidden or cloaked when registered.
    pub fn sync_exclusions(&mut self) -> Result<(), CaptureError> {
        self.capture.set_excluded_windows(&[self.hwnd])
    }

    /// Requests a minimum WGC capture interval (`IGraphicsCaptureSession5`).
    pub fn set_min_update_interval(&self, interval: Duration) -> bool {
        self.capture.set_min_update_interval(interval)
    }

    /// Releases temporary DXGI driver-managed GPU allocations while idle.
    pub fn trim_vram(&self) {
        crate::d3d::trim_vram(self.capture.device());
    }

    /// Returns the most recently measured pure GPU shader execution time in microseconds.
    #[must_use]
    pub fn last_gpu_us(&self) -> Option<f64> {
        self.gpu_timer.last_gpu_us()
    }

    /// Polls any completed hardware GPU timestamp query without stalling the CPU.
    pub fn poll_gpu_us(&mut self) -> Option<f64> {
        self.gpu_timer.try_poll(self.capture.context())
    }

    /// Reads back a tiny 4x4 (64-byte) sample from the deepest blur mip (or, without blur, from
    /// the captured frame behind the window)
    /// for ultra-fast backdrop luminance and dominant-color estimation.
    pub fn sample_tiny_backdrop_bgra(&self) -> Option<Vec<u8>> {
        let (tex, region) = if let Some((tex, (width, height))) = self.blur.smallest_mip() {
            let level = TextureRegion {
                x: 0,
                y: 0,
                width,
                height,
            };
            (tex, centre_sample(level))
        } else {
            let frame = self.last_frame.as_ref()?;
            let region = reading_region(
                self.last_window_rect?,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
            )?;
            (frame.texture(), region)
        };
        self.capture.readback_texture_region(tex, region).ok()
    }

    /// Renders one glass frame if a new capture frame arrived, window bounds changed, or
    /// parameters/lenses changed. Returns `Ok(true)` if a frame was presented, `Ok(false)` if
    /// skipped (zero GPU work when idle).
    pub fn render_frame(&mut self, wait_timeout: Option<Duration>) -> Result<bool, CaptureError> {
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;

        let animating = self.lenses.step(dt);
        let win_rect = query_client_screen_rect(self.hwnd)?;
        let bounds_changed = self.last_window_rect != Some(win_rect);

        let mut got_new_frame = false;
        if let Some(frame) = self.capture.try_latest_frame()? {
            self.last_frame = Some(frame);
            got_new_frame = true;
        } else if self.last_frame.is_none()
            && let Some(timeout) = wait_timeout
        {
            self.last_frame = Some(self.capture.next_frame(timeout)?);
            got_new_frame = true;
        }

        if !got_new_frame && !bounds_changed && !self.dirty && !animating {
            return Ok(false);
        }

        let Some(frame) = self.last_frame.as_ref() else {
            return Ok(false);
        };

        let static_layout = !bounds_changed && !self.dirty && !animating && self.has_rendered_once;
        if got_new_frame
            && static_layout
            && !dirty_regions_intersect_window(
                frame.dirty_regions(),
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
                DEFAULT_BLUR_HALO_PX,
            )
        {
            return Ok(false);
        }
        let behind = behind_window(
            win_rect,
            frame.monitor_rect(),
            (frame.width(), frame.height()),
        );
        // Our own present brings a new frame; over an unchanged backdrop, drawing it again would
        // present and bring the next one.
        if got_new_frame
            && static_layout
            && may_be_echo(
                frame.dirty_regions(),
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
            )
            && let (Some(same_pixels), Some(region)) = (&self.same_pixels, behind)
            && same_pixels.same(self.capture.context(), frame.texture(), region)
        {
            return Ok(false);
        }
        let present_dirty_rect = if got_new_frame && static_layout {
            union_window_dirty_rect(
                frame.dirty_regions(),
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
                DEFAULT_BLUR_HALO_PX,
            )
        } else {
            None
        };

        let win_w = win_rect.width().max(1);
        let win_h = win_rect.height().max(1);
        let device = self.capture.device().clone();
        let context = self.capture.context().clone();
        self.dcomp.resize(&device, win_w, win_h)?;

        let uv_rect = window_uv_rect(
            win_rect,
            frame.monitor_rect(),
            (frame.width(), frame.height()),
        )
        .ok_or(CaptureError::EmptyRegion)?;

        let sharp_srv = self.srv_cache.get_or_create(&device, frame.texture())?;
        let resolved_look = self.options.look.resolve(self.backdrop_luma);
        let blur_passes = self.options.quality.clamp_passes(resolved_look.blur_passes);
        let blur_base = scaled_blur_dimensions(win_w, win_h, self.options.quality);

        self.gpu_timer.begin(&context);
        let blur_srv = if blur_passes == 0 {
            self.blur.clear_last_depth();
            sharp_srv.clone()
        } else {
            let (srv, _, _) = self.blur.run(
                &device,
                &context,
                &sharp_srv,
                (frame.width(), frame.height()),
                uv_rect,
                blur_base,
                blur_passes,
                resolved_look.blur_offset,
            )?;
            srv.clone()
        };

        let resolved_shape = self.options.shape.resolve(win_w, win_h);
        let (gpu_lenses, lens_count) = self.lenses.pack_gpu();
        let constants = GlassConstants::build(
            self.dcomp.size(),
            uv_rect,
            resolved_shape,
            self.options.shadow,
            resolved_look,
            gpu_lenses,
            lens_count,
            self.cursor_px,
            self.options.cursor_sheen,
            self.started_at.elapsed().as_secs_f32(),
        );

        let rtv = self.dcomp.backbuffer_rtv()?;
        self.dcomp.discard_backbuffer(&context);
        self.glass.draw(
            &context,
            rtv,
            &sharp_srv,
            &blur_srv,
            self.dcomp.size(),
            &constants,
        )?;
        self.gpu_timer.end(&context);
        let _ = self.gpu_timer.try_poll(&context);
        self.dcomp.present_dirty(present_dirty_rect)?;
        if let (Some(same_pixels), Some(region)) = (&mut self.same_pixels, behind) {
            same_pixels.keep(&context, frame.texture(), region);
        }

        self.last_window_rect = Some(win_rect);
        self.has_rendered_once = true;
        self.dirty = false;
        Ok(true)
    }
}

/// Whether a new frame may be only the echo of our present: every listed area in reach of the
/// window lies inside it. Without a list it may be one too.
fn may_be_echo(
    dirty: Option<&[TextureRegion]>,
    win_rect: ScreenRect,
    monitor_rect: ScreenRect,
    (width, height): (u32, u32),
) -> bool {
    let Some(areas) = dirty else {
        return true;
    };
    let Some(win) = crop_screen_rect_to_texture(win_rect, monitor_rect, width, height) else {
        return false;
    };
    areas.iter().all(|area| {
        let inside = area.x >= win.x
            && area.y >= win.y
            && area.x.saturating_add(area.width) <= win.x + win.width
            && area.y.saturating_add(area.height) <= win.y + win.height;
        inside
            || !dirty_regions_intersect_window(
                Some(std::slice::from_ref(area)),
                win_rect,
                monitor_rect,
                (width, height),
                DEFAULT_BLUR_HALO_PX,
            )
    })
}

/// The part of a captured frame the glass shows: behind the window and its blur margin.
fn behind_window(
    window: ScreenRect,
    monitor: ScreenRect,
    (width, height): (u32, u32),
) -> Option<TextureRegion> {
    let margin = DEFAULT_BLUR_HALO_PX as i32;
    let reach = ScreenRect {
        left: window.left.saturating_sub(margin),
        top: window.top.saturating_sub(margin),
        right: window.right.saturating_add(margin),
        bottom: window.bottom.saturating_add(margin),
    };
    crop_screen_rect_to_texture(reach, monitor, width, height)
}

/// The middle of `area`, at most 4x4 pixels.
fn centre_sample(area: TextureRegion) -> TextureRegion {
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
fn reading_region(
    window: ScreenRect,
    monitor: ScreenRect,
    (width, height): (u32, u32),
) -> Option<TextureRegion> {
    crop_screen_rect_to_texture(window, monitor, width, height).map(centre_sample)
}

fn client_rect_to_screen_rect(
    origin_x: i32,
    origin_y: i32,
    width: i32,
    height: i32,
) -> Option<ScreenRect> {
    if width <= 0 || height <= 0 {
        return None;
    }
    Some(ScreenRect {
        left: origin_x,
        top: origin_y,
        right: origin_x.saturating_add(width),
        bottom: origin_y.saturating_add(height),
    })
}

fn query_client_screen_rect(hwnd: Hwnd) -> Result<ScreenRect, CaptureError> {
    let raw = HWND(hwnd.0 as *mut c_void);
    let mut client = RECT::default();
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: `hwnd` is the attached window handle; both structs are stack-allocated out params.
    let client_ok = unsafe {
        GetClientRect(raw, &mut client).is_ok() && ClientToScreen(raw, &mut origin).as_bool()
    };
    if client_ok
        && let Some(rect) = client_rect_to_screen_rect(
            origin.x,
            origin.y,
            client.right - client.left,
            client.bottom - client.top,
        )
    {
        return Ok(rect);
    }

    if let Ok(ext) = visible_window_bounds(hwnd) {
        return Ok(ext);
    }

    let mut rc = RECT::default();
    // SAFETY: `hwnd` is the attached window handle.
    unsafe { GetWindowRect(raw, &mut rc) }.map_err(|e| CaptureError::win("GetWindowRect", e))?;
    Ok(ScreenRect {
        left: rc.left,
        top: rc.top,
        right: rc.right,
        bottom: rc.bottom,
    })
}

#[cfg(test)]
#[path = "tests/selfcheck_echo.rs"]
mod selfcheck_echo;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn may_be_echo_only_when_every_area_in_reach_lies_inside_the_window() {
        let xywh = ScreenRect::from_xywh;
        let a = region;
        let mon = xywh(0, 0, 1920, 1080);
        // Frame pixels 100..300 on both axes, in reach 68..332.
        let win = xywh(100, 100, 200, 200);
        let clipped = xywh(-50, 100, 200, 200);
        let left_mon = xywh(-1920, -100, 1920, 1080);
        let on_left = xywh(-1820, 0, 200, 200);
        #[rustfmt::skip]
        let cases: &[(ScreenRect, ScreenRect, &[TextureRegion], bool)] = &[
            (win, mon, &[], true),
            (win, mon, &[a(100, 100, 200, 200)], true),
            (win, mon, &[a(100, 100, 200, 50), a(100, 150, 200, 150)], true),
            (win, mon, &[a(150, 150, 1, 1)], true),
            (win, mon, &[a(100, 100, 1, 1), a(299, 299, 1, 1)], true),
            // Out of reach, also next to it.
            (win, mon, &[a(500, 500, 10, 10)], true),
            (win, mon, &[a(332, 150, 5, 5), a(63, 150, 5, 5)], true),
            (win, mon, &[a(100, 100, 200, 200), a(500, 500, 10, 10)], true),
            // One pixel over each edge.
            (win, mon, &[a(99, 150, 2, 1)], false),
            (win, mon, &[a(150, 99, 1, 2)], false),
            (win, mon, &[a(299, 150, 2, 1)], false),
            (win, mon, &[a(150, 299, 1, 2)], false),
            // Only in the margin.
            (win, mon, &[a(68, 150, 1, 1)], false),
            (win, mon, &[a(331, 150, 1, 1)], false),
            (win, mon, &[a(150, 68, 1, 1)], false),
            (win, mon, &[a(150, 331, 1, 1)], false),
            (win, mon, &[a(100, 100, 200, 200), a(80, 80, 1, 1)], false),
            (win, mon, &[a(0, 0, 1920, 1080)], false),
            (win, mon, &[a(150, 150, u32::MAX, u32::MAX)], false),
            // Cut by the monitor edge, and a monitor left of the primary one.
            (clipped, mon, &[a(0, 150, 150, 10)], true),
            (clipped, mon, &[a(149, 150, 2, 1)], false),
            (on_left, left_mon, &[a(100, 100, 200, 200)], true),
            (on_left, left_mon, &[a(99, 100, 1, 1)], false),
        ];
        for &(win, monitor, areas, expected) in cases {
            let got = may_be_echo(Some(areas), win, monitor, (1920, 1080));
            assert_eq!(got, expected, "{win:?} {areas:?}");
        }
        // A frame without a list, after a possible drop.
        assert!(may_be_echo(None, win, mon, (1920, 1080)));
    }

    /// Half-open spans on one axis, as plain integers.
    fn meet(a: (i64, i64), b: (i64, i64)) -> bool {
        a.0 < b.1 && b.0 < a.1
    }

    #[test]
    fn selfcheck_echo_rule_and_region_match_interval_arithmetic() {
        let (width, height) = (200u32, 160u32);
        let offsets = [-33i64, -32, -31, -1, 0, 1, 31, 32, 33];
        let mut checked = 0u32;
        for (left, top, w, h) in [
            (50, 40, 80, 60),
            (0, 0, 200, 160),
            (0, 0, 1, 1),
            (199, 159, 1, 1),
            (-20, 40, 50, 60),
            (170, 140, 80, 60),
            (40, -10, 60, 30),
        ] {
            // A monitor away from the origin.
            let monitor = ScreenRect::from_xywh(-500, 70, 200, 160);
            let win = ScreenRect::from_xywh(left - 500, top + 70, w, h);
            let (left, top, w, h) = (i64::from(left), i64::from(top), i64::from(w), i64::from(h));
            let inner = (
                (left.max(0), (left + w).min(200)),
                (top.max(0), (top + h).min(160)),
            );
            let reach = (
                ((left - 32).max(0), (left + w + 32).min(200)),
                ((top - 32).max(0), (top + h + 32).min(160)),
            );
            let got = behind_window(win, monitor, (width, height)).expect("on the monitor");
            let got_spans = (
                (i64::from(got.x), i64::from(got.x + got.width)),
                (i64::from(got.y), i64::from(got.y + got.height)),
            );
            assert_eq!(got_spans, reach, "{win:?}");
            // Starts and ends on and around each edge of the window.
            let spans = |(lo, hi): (i64, i64)| {
                let points: Vec<i64> = offsets
                    .iter()
                    .flat_map(|o| [lo + o, hi + o])
                    .filter(|&p| p >= 0)
                    .collect();
                let mut spans = Vec::new();
                for &start in &points {
                    spans.extend(
                        points
                            .iter()
                            .filter(|&&end| end > start)
                            .map(|&end| (start, end)),
                    );
                }
                spans.sort_unstable();
                spans.dedup();
                spans
            };
            let (xs, ys) = (spans(inner.0), spans(inner.1));
            for x in xs.iter().step_by(3) {
                for y in ys.iter().step_by(3) {
                    let area = region(
                        x.0 as u32,
                        y.0 as u32,
                        (x.1 - x.0) as u32,
                        (y.1 - y.0) as u32,
                    );
                    let inside = x.0 >= inner.0.0
                        && x.1 <= inner.0.1
                        && y.0 >= inner.1.0
                        && y.1 <= inner.1.1;
                    let expected = inside || !(meet(*x, reach.0) && meet(*y, reach.1));
                    // Alone, and after an area that is fine.
                    let good = region(
                        inner.0.0 as u32,
                        inner.1.0 as u32,
                        (inner.0.1 - inner.0.0) as u32,
                        (inner.1.1 - inner.1.0) as u32,
                    );
                    for areas in [vec![area], vec![good, area], vec![area, good]] {
                        let got = may_be_echo(Some(&areas), win, monitor, (width, height));
                        assert_eq!(got, expected, "{win:?} {areas:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert!(checked > 20_000, "{checked}");
    }

    #[test]
    fn behind_window_is_the_window_with_the_blur_margin_inside_the_frame() {
        let xywh = ScreenRect::from_xywh;
        let mon = xywh(0, 0, 1920, 1080);
        #[rustfmt::skip]
        let cases = [
            (xywh(100, 100, 200, 200), mon, Some(region(68, 68, 264, 264))),
            (xywh(0, 0, 200, 200), mon, Some(region(0, 0, 232, 232))),
            (xywh(1720, 880, 200, 200), mon, Some(region(1688, 848, 232, 232))),
            (mon, mon, Some(region(0, 0, 1920, 1080))),
            (xywh(-1820, 0, 200, 200), xywh(-1920, -100, 1920, 1080), Some(region(68, 68, 264, 264))),
            (xywh(5000, 0, 200, 200), mon, None),
        ];
        for (win, monitor, expected) in cases {
            let got = behind_window(win, monitor, (1920, 1080));
            assert_eq!(got, expected, "{win:?}");
        }
    }

    #[test]
    fn glass_options_defaults_to_liquid_preset_with_cursor_sheen() {
        let opts = GlassOptions::default();
        assert_eq!(opts.look, LookParams::from_preset(GlassPreset::Liquid));
        assert!(opts.cursor_sheen > 0.0 && opts.cursor_sheen <= 1.0);
    }

    #[test]
    fn client_rect_to_screen_rect_handles_negative_origins_and_empty_bounds() {
        assert_eq!(client_rect_to_screen_rect(100, 200, 0, 500), None);
        assert_eq!(client_rect_to_screen_rect(100, 200, 500, -1), None);
        let rect = client_rect_to_screen_rect(-1920, -24, 1280, 720).expect("valid client rect");
        assert_eq!(rect.left, -1920);
        assert_eq!(rect.top, -24);
        assert_eq!(rect.right, -640);
        assert_eq!(rect.bottom, 696);
        assert_eq!(rect.width(), 1280);
        assert_eq!(rect.height(), 720);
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
    fn reading_region_is_the_middle_of_the_part_behind_the_window() {
        let xywh = ScreenRect::from_xywh;
        let mon = xywh(0, 0, 1920, 1080);
        let left_mon = xywh(-1920, -100, 1920, 1080);
        let full = (1920, 1080);
        #[rustfmt::skip]
        let cases = [
            (xywh(0, 0, 100, 100), mon, full, region(48, 48, 4, 4)),
            (xywh(1820, 0, 100, 100), mon, full, region(1868, 48, 4, 4)),
            (xywh(0, 980, 100, 100), mon, full, region(48, 1028, 4, 4)),
            (xywh(1820, 980, 100, 100), mon, full, region(1868, 1028, 4, 4)),
            // Partly off each edge.
            (xywh(-60, 500, 100, 100), mon, full, region(18, 548, 4, 4)),
            (xywh(500, -60, 100, 100), mon, full, region(548, 18, 4, 4)),
            (xywh(1880, 500, 100, 100), mon, full, region(1898, 548, 4, 4)),
            (xywh(500, 1040, 100, 100), mon, full, region(548, 1058, 4, 4)),
            (xywh(-1820, 0, 100, 100), left_mon, full, region(148, 148, 4, 4)),
            // Smaller than the sample.
            (xywh(10, 20, 1, 100), mon, full, region(10, 68, 1, 4)),
            (xywh(10, 20, 100, 1), mon, full, region(58, 20, 4, 1)),
            (xywh(10, 20, 3, 2), mon, full, region(10, 20, 3, 2)),
            (xywh(10, 20, 4, 4), mon, full, region(10, 20, 4, 4)),
            (xywh(-99, 500, 100, 100), mon, full, region(0, 548, 1, 4)),
            // Window filling the monitor, or covering it.
            (mon, mon, full, region(958, 538, 4, 4)),
            (xywh(-50, -50, 2020, 1180), mon, full, region(958, 538, 4, 4)),
            (xywh(0, 0, 1367, 769), xywh(0, 0, 1367, 769), (1367, 769), region(681, 382, 4, 4)),
            (xywh(0, 0, 3, 2), xywh(0, 0, 3, 2), (3, 2), region(0, 0, 3, 2)),
            // Frame size differs from the monitor: clamped, not scaled.
            (mon, mon, (1280, 720), region(638, 358, 4, 4)),
            (xywh(1200, 100, 200, 100), mon, (1280, 720), region(1238, 148, 4, 4)),
            (xywh(100, 100, 200, 100), mon, (3840, 2160), region(198, 148, 4, 4)),
        ];
        for (win, monitor, frame, expected) in cases {
            let got = reading_region(win, monitor, frame);
            assert_eq!(got, Some(expected), "{win:?} {monitor:?} {frame:?}");
            let part = crop_screen_rect_to_texture(win, monitor, frame.0, frame.1)
                .expect("window overlaps the frame");
            assert!(expected.x >= part.x && expected.y >= part.y);
            assert!(expected.x + expected.width <= part.x + part.width);
            assert!(expected.y + expected.height <= part.y + part.height);
            assert!(expected.x + expected.width <= frame.0);
            assert!(expected.y + expected.height <= frame.1);
        }
    }

    /// One axis, counted pixel by pixel: start and length of the sample, if any pixel is covered.
    fn counted_axis(origin: i32, frame: u32, start: i32, len: i32) -> Option<(u32, u32)> {
        let covered: Vec<u32> = (0..frame)
            .filter(|&i| {
                let screen = i64::from(origin) + i64::from(i);
                screen >= i64::from(start) && screen < i64::from(start) + i64::from(len)
            })
            .collect();
        let size = covered.len().min(4);
        let first = covered.get((covered.len() - size) / 2)?;
        Some((*first, size as u32))
    }

    #[test]
    fn selfcheck_reading_region_matches_pixel_counting_on_each_axis() {
        let mut checked = 0;
        for origin in [-9, 0, 5] {
            for frame in [0, 1, 2, 3, 4, 5, 6, 9] {
                for offset in -12..=12 {
                    for len in 0..=14 {
                        let start = origin + offset;
                        let part = counted_axis(origin, frame, start, len);
                        // The other axis is a fixed 6 pixel window in a 6 pixel frame.
                        let wide = reading_region(
                            ScreenRect::from_xywh(start, 0, len, 6),
                            ScreenRect::from_xywh(origin, 0, 9, 6),
                            (frame, 6),
                        );
                        let tall = reading_region(
                            ScreenRect::from_xywh(0, start, 6, len),
                            ScreenRect::from_xywh(0, origin, 6, 9),
                            (6, frame),
                        );
                        let case = (origin, frame, start, len);
                        assert_eq!(wide, part.map(|(x, w)| region(x, 1, w, 4)), "x {case:?}");
                        assert_eq!(tall, part.map(|(y, h)| region(1, y, 4, h)), "y {case:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 3 * 8 * 25 * 15);
    }

    #[test]
    fn selfcheck_reading_region_stays_inside_the_frame_for_extreme_rects() {
        let edges = [
            i32::MIN,
            i32::MIN + 1,
            -1920,
            -1,
            0,
            1,
            1920,
            i32::MAX - 1,
            i32::MAX,
        ];
        let frames = [0, 1, 4, 1920, u32::MAX];
        let mut checked = 0;
        for left in edges {
            for right in edges {
                for origin in edges {
                    for frame in frames {
                        let window = ScreenRect {
                            left,
                            top: left,
                            right,
                            bottom: right,
                        };
                        let monitor = ScreenRect::from_xywh(origin, origin, 1920, 1080);
                        if let Some(got) = reading_region(window, monitor, (frame, frame)) {
                            let case = (left, right, origin, frame);
                            assert!((1..=4).contains(&got.width), "{case:?} {got:?}");
                            assert!((1..=4).contains(&got.height), "{case:?} {got:?}");
                            assert!(u64::from(got.x) + u64::from(got.width) <= u64::from(frame));
                            assert!(u64::from(got.y) + u64::from(got.height) <= u64::from(frame));
                            assert!(right > left, "{case:?} {got:?}");
                        }
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 9 * 9 * 9 * 5);
    }

    #[test]
    fn selfcheck_reading_region_keeps_the_old_block_for_a_mip_or_a_filled_monitor() {
        let sides = || (1..=40).chain([135, 240, 1079, 1080, 1367, 1920, 3840]);
        let mut checked = 0;
        for w in sides() {
            for h in sides() {
                // The formula sample_tiny_backdrop_bgra used before this change.
                let (sw, sh) = (w.clamp(1, 4), h.clamp(1, 4));
                let old = region((w - sw) / 2, (h - sh) / 2, sw, sh);
                assert_eq!(centre_sample(region(0, 0, w, h)), old, "mip {w}x{h}");
                let mon = ScreenRect::from_xywh(-7, 11, w as i32, h as i32);
                assert_eq!(reading_region(mon, mon, (w, h)), Some(old), "full {w}x{h}");
                checked += 1;
            }
        }
        assert_eq!(checked, 47 * 47);
    }

    #[test]
    fn reading_region_is_none_without_overlap() {
        let xywh = ScreenRect::from_xywh;
        let mon = xywh(0, 0, 1920, 1080);
        let full = (1920, 1080);
        let cases = [
            (xywh(-100, 0, 100, 100), full),
            (xywh(1920, 0, 100, 100), full),
            (xywh(0, -100, 100, 100), full),
            (xywh(0, 1080, 100, 100), full),
            (xywh(-5000, -5000, 100, 100), full),
            (xywh(10, 10, 0, 100), full),
            (xywh(10, 10, 100, 0), full),
            (mon, (0, 1080)),
            (mon, (1920, 0)),
            (xywh(1500, 100, 100, 100), (1280, 720)),
        ];
        for (win, frame) in cases {
            assert_eq!(reading_region(win, mon, frame), None, "{win:?} {frame:?}");
        }
    }
}
