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
use crate::effects::{EffectClock, GlassEffects, GpuEffects};
use crate::frame_bounds::visible_window_bounds;
use crate::glass_shader::{GlassConstants, GlassPipeline};
use crate::gpu_timer::GpuTimer;
use crate::lens::{LensBank, LensSpec};
use crate::liquid::{GpuLiquid, LiquidParams};
use crate::look::{GlassPreset, LookParams};
use crate::presenter::window_uv_rect;
use crate::quality::{QualityTier, scaled_blur_dimensions};
use crate::shape::{DropShadow, GlassShape};
use crate::spring::Spring1D;
use crate::types::{CaptureConfig, CaptureError, CaptureMode, Hwnd, ScreenRect};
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

/// The window's liquid values with the spring that moves presence, kept apart so
/// tests can drive them without a window.
struct LiquidState {
    params: LiquidParams,
    presence: Spring1D,
}

impl LiquidState {
    fn new() -> Self {
        let params = LiquidParams::default();
        Self {
            params,
            presence: Spring1D::new(params.presence, 18.0),
        }
    }

    /// Returns `true` if anything changed. `snap` skips the spring.
    fn set(&mut self, liquid: LiquidParams, snap: bool) -> bool {
        let liquid = liquid.sanitized();
        if self.params == liquid {
            return false;
        }
        self.params = liquid;
        if snap {
            self.presence.snap(liquid.presence);
        } else {
            self.presence.set_target(liquid.presence);
        }
        true
    }

    /// Faded away and at rest, so nothing on the pane can be seen.
    fn is_gone(&self) -> bool {
        !self.is_animating() && self.presence.value <= 0.0
    }

    fn is_animating(&self) -> bool {
        self.presence.value != self.presence.target || self.presence.velocity != 0.0
    }

    /// Returns `true` if a new frame is due, the one that reaches the target included.
    fn step(&mut self, dt_secs: f32) -> bool {
        let moving = self.is_animating();
        self.presence.step(dt_secs);
        moving
    }

    fn gpu(&self, lenses: &LensBank) -> GpuLiquid {
        // `to_gpu` clamps an overshooting presence.
        LiquidParams {
            presence: self.presence.value,
            ..self.params
        }
        .to_gpu(lenses.packed_mask(self.params.merge_slots))
    }
}

/// The window's effects with their clock and the values the shader buffer
/// holds, kept apart like [`LiquidState`].
struct EffectState {
    effects: GlassEffects,
    clock: EffectClock,
    written: GpuEffects,
}

impl EffectState {
    fn new() -> Self {
        Self {
            effects: GlassEffects::default(),
            clock: EffectClock::default(),
            // A new pipeline's buffer holds the default.
            written: GpuEffects::default(),
        }
    }

    /// Returns `true` if anything changed.
    fn set(&mut self, effects: GlassEffects) -> bool {
        let effects = effects.sanitized();
        let changed = self.effects != effects;
        self.effects = effects;
        changed
    }

    /// Returns `true` if a new picture is due. A glass that is `gone` keeps time
    /// without one.
    fn step(&mut self, dt_secs: f32, gone: bool) -> bool {
        self.clock.step(self.effects, dt_secs) && !gone
    }

    /// The values to write before the next draw, if the buffer holds others.
    fn pending_write(&self) -> Option<GpuEffects> {
        Some(self.clock.gpu(self.effects)).filter(|v| *v != self.written)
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
    options: GlassOptions,
    lenses: LensBank,
    liquid: LiquidState,
    effects: EffectState,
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
        let now = Instant::now();

        Ok(Self {
            hwnd,
            capture,
            blur,
            glass,
            dcomp,
            gpu_timer,
            srv_cache: SrvCache::new(6),
            options,
            lenses: LensBank::new(),
            liquid: LiquidState::new(),
            effects: EffectState::new(),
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

    /// Sets the window's liquid values. Presence springs to its new value, or
    /// snaps to it while no frame has been drawn yet.
    pub fn set_liquid(&mut self, liquid: LiquidParams) {
        if self.liquid.set(liquid, !self.has_rendered_once) {
            self.dirty = true;
        }
    }

    /// Sets the window's effects. Moving ones redraw at their own slow pace.
    pub fn set_effects(&mut self, effects: GlassEffects) {
        if self.effects.set(effects) {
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

    /// Returns `true` if a lens spring or the presence spring is in motion.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.lenses.is_animating() || self.liquid.is_animating()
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

    /// Reads back a tiny 4x4 (64-byte) sample from the deepest blur mip (or captured frame)
    /// for ultra-fast backdrop luminance and dominant-color estimation.
    pub fn sample_tiny_backdrop_bgra(&self) -> Option<Vec<u8>> {
        let (tex, (w, h)) = if let Some((tex, dim)) = self.blur.smallest_mip() {
            (tex, dim)
        } else {
            let frame = self.last_frame.as_ref()?;
            (frame.texture(), (frame.width(), frame.height()))
        };
        let sw = w.clamp(1, 4);
        let sh = h.clamp(1, 4);
        let region = crate::types::TextureRegion {
            x: (w.saturating_sub(sw)) / 2,
            y: (h.saturating_sub(sh)) / 2,
            width: sw,
            height: sh,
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
        // Stays set until a frame is drawn, so the settled value is never lost.
        if self.liquid.step(dt) {
            self.dirty = true;
        }
        if self.effects.step(dt, self.liquid.is_gone()) {
            self.dirty = true;
        }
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
        )
        .with_surface(self.options.look.surface.to_gpu())
        .with_liquid(self.liquid.gpu(&self.lenses));

        let rtv = self.dcomp.backbuffer_rtv()?;
        self.dcomp.discard_backbuffer(&context);
        if let Some(value) = self.effects.pending_write() {
            self.glass.set_effects(&context, &value)?;
            self.effects.written = value;
        }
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

        self.last_window_rect = Some(win_rect);
        self.has_rendered_once = true;
        self.dirty = false;
        Ok(true)
    }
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
#[path = "tests/selfcheck_liquid_state.rs"]
mod selfcheck_liquid_state;

#[cfg(test)]
#[path = "tests/selfcheck_effect_state.rs"]
mod selfcheck_effect_state;

#[cfg(test)]
mod tests {
    use super::*;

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
}
