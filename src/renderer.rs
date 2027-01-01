//! End-to-end single-window glass renderer: WGC capture or a still source -> Dual-Kawase
//! blur -> Vitrum glass pixel shader -> lower-target DirectComposition swap chain.

use std::ffi::c_void;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Direct3D::D3D11_SRV_DIMENSION_TEXTURE2D;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC_0, D3D11_TEX2D_SRV,
    D3D11_TEXTURE2D_DESC, ID3D11Device, ID3D11DeviceContext, ID3D11ShaderResourceView,
    ID3D11Texture2D,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetWindowRect};

use crate::backdrop::{BackdropArea, BackdropImage};
use crate::backdrop_feed::{
    CalmGpu, CalmState, GridState, WatchFeed, centre_sample, changed_behind, reading_region,
};
use crate::blur::BlurPyramid;
use crate::d3d::SrvCache;
use crate::dcomp::DirectCompPresenter;
use crate::dirty::{DEFAULT_BLUR_HALO_PX, dirty_regions_intersect_window, union_window_dirty_rect};
use crate::effects::{EffectClock, GlassEffects, GpuEffects};
use crate::frame_bounds::visible_window_bounds;
use crate::glass_shader::{GlassConstants, GlassOutline, GlassPipeline};
use crate::gpu_timer::GpuTimer;
use crate::grid_reader::GridReader;
use crate::lens::{LensBank, LensSpec};
use crate::liquid::{GpuLiquid, LiquidParams};
use crate::look::{GlassPreset, LookParams};
use crate::presenter::window_uv_rect;
use crate::quality::{QualityTier, scaled_blur_dimensions};
use crate::same_pixels::SamePixels;
use crate::shape::{DropShadow, GlassShape};
use crate::solid_backdrop::{SolidBackdrop, backdrop_views, needs_redraw};
use crate::spring::Spring1D;
use crate::still_source::StillSource;
use crate::types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, ScreenRect, TextureRegion,
    crop_screen_rect_to_texture,
};
use crate::wgc::{CaptureDevice, CapturedFrame, MonitorCapture};

#[path = "renderer_sense.rs"]
mod renderer_sense;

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

    /// Jumps presence to its target. Returns `true` if the shown value changed.
    fn finish(&mut self) -> bool {
        let target = self.presence.target;
        // `gpu` shows an overshoot clamped.
        let changed = self.presence.value.clamp(0.0, 1.0) != target;
        self.presence.snap(target);
        changed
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
    /// A solid pane shows no effects; their clock runs on.
    solid: bool,
    /// The pane shows no grain, so moving it changes nothing.
    grainless: bool,
}

impl EffectState {
    fn new() -> Self {
        Self {
            effects: GlassEffects::default(),
            clock: EffectClock::default(),
            // A new pipeline's buffer holds the default.
            written: GpuEffects::default(),
            solid: false,
            grainless: false,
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
        let mut effects = self.effects;
        effects.grain_motion &= !self.grainless;
        self.clock.step(effects, dt_secs) && !gone && !self.solid
    }

    /// The values to write before the next draw, if the buffer holds others.
    fn pending_write(&self) -> Option<GpuEffects> {
        let shown = if self.solid {
            GpuEffects::default()
        } else {
            self.clock.gpu(self.effects)
        };
        Some(shown).filter(|v| *v != self.written)
    }
}

/// What the glass draws over.
enum Capture {
    Monitor(MonitorCapture),
    Still(StillSource),
}

impl Capture {
    fn device(&self) -> &ID3D11Device {
        match self {
            Self::Monitor(monitor) => monitor.device(),
            Self::Still(still) => still.device(),
        }
    }

    fn context(&self) -> &ID3D11DeviceContext {
        match self {
            Self::Monitor(monitor) => monitor.context(),
            Self::Still(still) => still.context(),
        }
    }

    fn readback_texture_region(
        &self,
        texture: &ID3D11Texture2D,
        region: crate::types::TextureRegion,
    ) -> Result<Vec<u8>, CaptureError> {
        match self {
            Self::Monitor(monitor) => monitor.readback_texture_region(texture, region),
            Self::Still(still) => still.readback_texture_region(texture, region),
        }
    }
}

/// A view of the top level alone: an app may never have filled the smaller ones.
fn top_level_view(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
) -> Result<ID3D11ShaderResourceView, CaptureError> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `texture` is a live D3D11 texture.
    unsafe { texture.GetDesc(&mut desc) };
    let top = D3D11_SHADER_RESOURCE_VIEW_DESC {
        Format: desc.Format,
        ViewDimension: D3D11_SRV_DIMENSION_TEXTURE2D,
        Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
            Texture2D: D3D11_TEX2D_SRV {
                MostDetailedMip: 0,
                MipLevels: 1,
            },
        },
    };
    let mut view = None;
    // SAFETY: a still source holds only single shader-readable 2D textures of typed formats.
    unsafe { device.CreateShaderResourceView(texture, Some(&top), Some(&mut view)) }
        .map_err(|e| CaptureError::win("CreateShaderResourceView(backdrop)", e))?;
    view.ok_or(CaptureError::Unsupported("backdrop SRV null"))
}

/// Renders live liquid and frosted glass behind a single Win32 `HWND`.
pub struct GlassRenderer {
    hwnd: Hwnd,
    capture: Capture,
    blur: BlurPyramid,
    glass: GlassPipeline,
    dcomp: DirectCompPresenter,
    gpu_timer: GpuTimer,
    srv_cache: SrvCache,
    /// The backdrop of the last drawn frame; `None` draws every echo.
    same_pixels: Option<SamePixels>,
    options: GlassOptions,
    lenses: LensBank,
    liquid: LiquidState,
    effects: EffectState,
    watches: WatchFeed,
    calm: CalmState,
    calm_gpu: Option<CalmGpu>,
    grid: GridState,
    solid: SolidBackdrop,
    outline: GlassOutline,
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
        let device = CaptureDevice::for_window(Some(hwnd))?;
        // The window is taken before the capture starts: a refused one makes no capture item. A
        // failed capture drops the presenter, which frees the window again.
        let (width, height) = (win_rect.width(), win_rect.height());
        let dcomp = DirectCompPresenter::new(device.device(), hwnd, width, height)?;
        let capture = device.start(capture_config)?;
        Self::presenting(hwnd, Capture::Monitor(capture), dcomp, options)
    }

    /// Draws the glass over a picture instead of the screen; nothing is captured.
    pub fn attach_image(
        hwnd: Hwnd,
        image: &BackdropImage,
        area: BackdropArea,
        options: GlassOptions,
    ) -> Result<Self, CaptureError> {
        let win_rect = query_client_screen_rect(hwnd)?;
        let still = StillSource::from_image(image, area)?;
        Self::over(hwnd, win_rect, Capture::Still(still), options)
    }

    /// Draws the glass over the app's own texture, on its device and immediate
    /// context, so call the renderer, and drop it, only from the thread that uses that context.
    /// The texture is never written; call [`Self::backdrop_changed`] after drawing
    /// into it. A frame that is drawn or a grid that is read (see [`Self::set_grid`])
    /// clears the context's state, so set yours again after [`Self::render_frame`]. Unusable textures are refused.
    pub fn attach_texture(
        hwnd: Hwnd,
        texture: &ID3D11Texture2D,
        area: BackdropArea,
        options: GlassOptions,
    ) -> Result<Self, CaptureError> {
        let win_rect = query_client_screen_rect(hwnd)?;
        let still = StillSource::from_texture(texture, area)?;
        Self::over(hwnd, win_rect, Capture::Still(still), options)
    }

    fn over(
        hwnd: Hwnd,
        win_rect: ScreenRect,
        capture: Capture,
        options: GlassOptions,
    ) -> Result<Self, CaptureError> {
        let (width, height) = (win_rect.width(), win_rect.height());
        let dcomp = DirectCompPresenter::new(capture.device(), hwnd, width, height)?;
        Self::presenting(hwnd, capture, dcomp, options)
    }

    fn presenting(
        hwnd: Hwnd,
        capture: Capture,
        dcomp: DirectCompPresenter,
        options: GlassOptions,
    ) -> Result<Self, CaptureError> {
        let device = capture.device();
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
            liquid: LiquidState::new(),
            effects: EffectState::new(),
            watches: WatchFeed::default(),
            calm: CalmState::default(),
            calm_gpu: None,
            grid: GridState::default(),
            solid: SolidBackdrop::default(),
            outline: GlassOutline::default(),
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

    /// Returns the active capture exclusion mode, `Still` for a picture or texture.
    #[must_use]
    pub fn mode(&self) -> CaptureMode {
        match &self.capture {
            Capture::Monitor(monitor) => monitor.mode(),
            Capture::Still(_) => CaptureMode::Still,
        }
    }

    /// Replaces the picture and its area. An error unless the glass is over a picture.
    pub fn set_backdrop_image(
        &mut self,
        image: &BackdropImage,
        area: BackdropArea,
    ) -> Result<(), CaptureError> {
        let Capture::Still(still) = &mut self.capture else {
            return Err(CaptureError::Unsupported("the backdrop is the screen"));
        };
        still.set_image(image, area)
    }

    /// Makes the next [`Self::render_frame`] draw again, as after drawing into the
    /// texture behind the glass.
    pub fn backdrop_changed(&mut self) {
        if let Capture::Still(still) = &mut self.capture {
            still.mark_changed();
        }
        self.dirty = true;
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

    /// The effects it holds, for the tests.
    #[cfg(test)]
    pub(crate) fn held_effects(&self) -> GlassEffects {
        self.effects.effects
    }

    /// The time the effects have reached.
    pub(crate) fn effect_clock(&self) -> EffectClock {
        self.effects.clock
    }

    /// Takes over the time from the renderer before this one.
    pub(crate) fn set_effect_clock(&mut self, clock: EffectClock) {
        self.effects.clock = clock;
    }

    /// Shows a flat colour (`0.0..=1.0`) in place of the screen, or the screen
    /// again with `None`.
    pub fn set_solid_backdrop(&mut self, rgb: Option<[f32; 3]>) {
        if self.solid.set(rgb) {
            self.effects.solid = rgb.is_some();
            self.dirty = true;
        }
    }

    /// Sets the solid outline along the pane's edge; a new renderer has none.
    pub(crate) fn set_outline(&mut self, outline: GlassOutline) {
        if self.outline != outline {
            self.outline = outline;
            self.glass.set_outline(outline);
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
                // A solid pane takes its tone from its own colour.
                self.dirty |= self.solid.rgb.is_none();
            }
        }
    }

    /// Returns `true` if a lens spring or the presence spring is in motion.
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.lenses.is_animating() || self.liquid.is_animating()
    }

    /// Jumps the lens and presence movements to their end; the next frame shows it.
    pub(crate) fn finish_motion(&mut self) {
        // Both must run, so no `||`.
        self.dirty |= self.lenses.finish() | self.liquid.finish();
    }

    /// Returns `true` if the underlying WGC capture item was closed by a display power-off or sleep event.
    #[must_use]
    pub fn is_capture_closed(&self) -> bool {
        matches!(&self.capture, Capture::Monitor(monitor) if monitor.is_closed())
    }

    /// Re-applies the window exclusion handle on the active WGC capture session.
    ///
    /// Windows 11 `SetWindowExclusionList` ignores windows that were hidden or cloaked when registered.
    pub fn sync_exclusions(&mut self) -> Result<(), CaptureError> {
        match &mut self.capture {
            Capture::Monitor(monitor) => monitor.set_excluded_windows(&[self.hwnd]),
            Capture::Still(_) => Ok(()),
        }
    }

    /// Requests a minimum WGC capture interval (`IGraphicsCaptureSession5`).
    pub fn set_min_update_interval(&self, interval: Duration) -> bool {
        match &self.capture {
            Capture::Monitor(monitor) => monitor.set_min_update_interval(interval),
            Capture::Still(_) => false,
        }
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
    /// Over a picture without blur it is the texels behind a 4x4 pixel square, more when shrunk.
    pub fn sample_tiny_backdrop_bgra(&self) -> Option<Vec<u8>> {
        let mip = self.blur.smallest_mip();
        if mip.is_none()
            && let Capture::Still(still) = &self.capture
        {
            // The middle of the picture need not be behind the window.
            let window = self.last_window_rect?;
            let middle = |start: i32, side: u32| start.saturating_add(side as i32 / 2 - 2);
            let centre = ScreenRect::from_xywh(
                middle(window.left, window.width()),
                middle(window.top, window.height()),
                4,
                4,
            );
            let frame = self.last_frame.as_ref()?;
            let (_, pixels) = still.readback_screen_rect(frame, centre).ok()?;
            return Some(pixels);
        }
        let (tex, region) = if let Some((tex, (width, height))) = mip {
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
        // Stays set until a frame is drawn, so the settled value is never lost.
        if self.liquid.step(dt) {
            self.dirty = true;
        }
        let grain = self.options.look.resolve(self.backdrop_luma).grain;
        // The shader's own test for drawing grain.
        self.effects.grainless = grain * self.liquid.presence.value.clamp(0.0, 1.0) <= 0.001;
        if self.effects.step(dt, self.liquid.is_gone()) {
            self.dirty = true;
        }
        // Calm follows at the pace of the effects: every tick is due until it has caught up.
        // shortcut: a long calm time redraws each tick until then (30 s: about 3 minutes), also
        // when the pass draws nothing; ask the pass whether a draw is due if that costs too much.
        let settling = self.calm_gpu.as_ref().is_some_and(|c| c.pass.is_settling());
        if settling {
            self.dirty = true;
        }
        let win_rect = query_client_screen_rect(self.hwnd)?;
        let bounds_changed = self.last_window_rect != Some(win_rect);

        let mut got_new_frame = false;
        // A still source's new picture: a change, but no captured frame with areas and an echo.
        let mut got_new_picture = false;
        match &mut self.capture {
            Capture::Monitor(monitor) => {
                if let Some(frame) = monitor.try_latest_frame()? {
                    self.last_frame = Some(frame);
                    got_new_frame = true;
                } else if self.last_frame.is_none()
                    && let Some(timeout) = wait_timeout
                {
                    self.last_frame = Some(monitor.next_frame(timeout)?);
                    got_new_frame = true;
                }
            }
            Capture::Still(still) => {
                let area = still.area_for(win_rect).ok_or(CaptureError::EmptyRegion)?;
                if let Some(frame) = still.try_latest_frame(win_rect)? {
                    self.last_frame = Some(frame);
                    got_new_picture = true;
                    // Stays set until drawn: a still source hands a change out once.
                    self.dirty |= self.solid.rgb.is_none();
                }
                // A moved window gets no new frame, but its area moves with it.
                if let Some(frame) = &mut self.last_frame {
                    frame.set_area(area);
                }
            }
        }

        // Before any early return: the watches also work while nothing is drawn.
        let new_frame = self
            .last_frame
            .as_ref()
            .filter(|_| got_new_frame || got_new_picture);
        // A still source's pictures are not compared: each new one is a change.
        let pixels = new_frame
            .filter(|_| got_new_frame)
            .map(|f| (self.capture.device(), self.capture.context(), f.texture()));
        self.watches.note_with(
            Instant::now(),
            win_rect,
            new_frame.map(|f| {
                let size = (f.width(), f.height());
                (f.dirty_regions(), f.monitor_rect(), size)
            }),
            pixels,
        );

        let solid = self.solid.rgb.is_some();
        if solid {
            // What the history shows is out of date once the screen comes back.
            self.calm.place = None;
        }
        let calm_on = self.calm.params.is_on() && !solid;
        let changed = calm_on
            && new_frame.is_some_and(|f| {
                let size = (f.width(), f.height());
                let (dirty, monitor) = (f.dirty_regions(), f.monitor_rect());
                self.calm.changed(dirty, win_rect, monitor, size)
                    // Frames without a list, or our present in other pieces, may change nothing.
                    && !(got_new_frame
                        && behind_window(win_rect, monitor, size)
                            .zip(self.same_pixels.as_ref())
                            .is_some_and(|(r, s)| s.same(self.capture.context(), f.texture(), r)))
            });
        if changed && let Some(calm) = &mut self.calm_gpu {
            calm.pass.note_new_backdrop();
        }

        self.read_grid(win_rect, got_new_frame || got_new_picture);

        if !needs_redraw(got_new_frame, solid, bounds_changed, self.dirty, animating) {
            return Ok(false);
        }

        let Some(frame) = self.last_frame.as_ref() else {
            return Ok(false);
        };

        let static_layout = !bounds_changed && !self.dirty && !animating && self.has_rendered_once;
        // Without a change behind the window, or while held, a new frame changes nothing.
        if calm_on && got_new_frame && static_layout && (!changed || self.calm.params.hold) {
            return Ok(false);
        }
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
        // A still source brings no frame of our own present, so there is nothing to compare.
        let behind = match &self.capture {
            Capture::Monitor(_) => behind_window(
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
            ),
            Capture::Still(_) => None,
        };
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
        // A calm picture changes all over, so it is presented whole.
        let present_dirty_rect = if got_new_frame && static_layout && !calm_on {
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
        if matches!(self.capture, Capture::Still(_)) {
            // The app's leftovers on its context must not reach our draws.
            // SAFETY: `context` is live.
            unsafe { context.ClearState() };
        }
        self.dcomp.resize(&device, win_w, win_h)?;

        // shortcut: no mipmaps, so a picture shrunk far more than 2x can alias, and
        // the blur's first pass steps by source texels; prefilter the picture if it shows.
        let uv_rect = match &self.capture {
            Capture::Monitor(_) => window_uv_rect(
                win_rect,
                frame.monitor_rect(),
                (frame.width(), frame.height()),
            ),
            Capture::Still(still) => still.uv_rect(win_rect),
        }
        .ok_or(CaptureError::EmptyRegion)?;

        let screen_srv = match &self.capture {
            Capture::Monitor(_) => self.srv_cache.get_or_create(&device, frame.texture())?,
            // Not cached, so a replaced picture's texture is let go at once.
            Capture::Still(_) => top_level_view(&device, frame.texture())?,
        };
        let (options, resolved_look) = self.solid.pane(self.options, self.backdrop_luma);
        let blur_passes = options.quality.clamp_passes(resolved_look.blur_passes);
        let blur_base = scaled_blur_dimensions(win_w, win_h, options.quality);

        self.gpu_timer.begin(&context);
        let (sharp_srv, blur_srv) = backdrop_views(
            &mut self.solid,
            &mut self.blur,
            &device,
            &context,
            &screen_srv,
            (frame.width(), frame.height()),
            uv_rect,
            blur_base,
            blur_passes,
            resolved_look.blur_offset,
        )?;
        let blur_size = self.blur.output_size();

        // Calm glass reads its history for both pictures. It holds only the window's part,
        // stretched over the window as the live pictures are, so the shader reads all of it.
        let (sharp_srv, blur_srv, uv_rect) = if calm_on {
            let calm = match &mut self.calm_gpu {
                Some(calm) => calm,
                none => none.insert(CalmGpu::new(&device)?),
            };
            let size = (frame.width(), frame.height());
            let place = match &self.capture {
                Capture::Monitor(_) => (win_rect, frame.monitor_rect(), size, blur_size.is_some()),
                // A new picture may differ in size and area: calm follows it, so neither counts.
                // shortcut: without blur the history is as large as the window's texels, so a picture
                // at another scale on screen still jumps; resample the history if that shows.
                Capture::Still(_) => (win_rect, win_rect, (0, 0), blur_size.is_some()),
            };
            // Another amount of blur is another picture to follow, also on a still backdrop.
            let blur = (blur_passes, resolved_look.blur_offset);
            if std::mem::replace(&mut self.calm.blur, blur) != blur {
                calm.pass.note_new_backdrop();
            }
            if self.calm.moved(place) {
                calm.pass.reset();
            }
            let (current, size) = match blur_size {
                Some(size) => (blur_srv, size),
                None => {
                    let monitor = frame.monitor_rect();
                    let part = crop_screen_rect_to_texture(win_rect, monitor, size.0, size.1)
                        .ok_or(CaptureError::EmptyRegion)?;
                    calm.copy_part(&device, &context, frame.texture(), part)?
                }
            };
            let dt = self.calm.dt(now, settling);
            let params = self.calm.params;
            let picture = calm
                .pass
                .run(&device, &context, &current, size, params, dt)?;
            #[cfg(test)]
            {
                calm.shown = Some(picture.clone());
            }
            (picture.clone(), picture, [0.0, 0.0, 1.0, 1.0])
        } else {
            (sharp_srv, blur_srv, uv_rect)
        };

        let resolved_shape = options.shape.resolve(win_w, win_h);
        let (gpu_lenses, lens_count) = self.lenses.pack_gpu();
        let constants = GlassConstants::build(
            self.dcomp.size(),
            uv_rect,
            resolved_shape,
            options.shadow,
            resolved_look,
            gpu_lenses,
            lens_count,
            self.cursor_px,
            options.cursor_sheen,
            self.started_at.elapsed().as_secs_f32(),
        )
        .with_surface(options.look.surface.to_gpu())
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
        self.watches.presented(win_rect, present_dirty_rect);
        self.calm.presented(win_rect);
        self.grid.presented(win_rect, present_dirty_rect);
        if let (Some(same_pixels), Some(region)) = (&mut self.same_pixels, behind) {
            same_pixels.keep(&context, frame.texture(), region);
        }

        self.last_window_rect = Some(win_rect);
        self.has_rendered_once = true;
        self.dirty = false;
        Ok(true)
    }

    /// Reads the screen behind the window for the grid when due, also on ticks that draw
    /// nothing.
    fn read_grid(&mut self, window: ScreenRect, got_new_frame: bool) {
        if !self.grid.on || window.width() == 0 || window.height() == 0 {
            return;
        }
        self.grid.poll(self.capture.context());
        let Some(frame) = &self.last_frame else {
            return;
        };
        let size = (frame.width(), frame.height());
        let (dirty, monitor) = (frame.dirty_regions(), frame.monitor_rect());
        let changed =
            got_new_frame && changed_behind(&mut self.grid.echo, dirty, window, monitor, size);
        // Not the tick's start: waiting for the first frame can take long.
        let now = Instant::now();
        // A failed poll has turned the grid off.
        if self.grid.on
            && self.grid.due(now, window, changed)
            && !self.grid.under_way
            && let Err(err) = self.request_grid(now, window)
        {
            self.grid.fail(&err);
        }
    }

    fn request_grid(&mut self, now: Instant, window: ScreenRect) -> Result<(), CaptureError> {
        let Some(frame) = &self.last_frame else {
            return Ok(());
        };
        let device = self.capture.device().clone();
        let context = self.capture.context().clone();
        let size = (frame.width(), frame.height());
        // Not cropped to the monitor, which would stretch what is left over the grid.
        let (source, uv_rect) = match &self.capture {
            Capture::Monitor(_) => {
                let monitor = frame.monitor_rect();
                let (w, h) = (size.0 as f32, size.1 as f32);
                let uv_rect = [
                    window.left.saturating_sub(monitor.left) as f32 / w,
                    window.top.saturating_sub(monitor.top) as f32 / h,
                    window.width() as f32 / w,
                    window.height() as f32 / h,
                ];
                let source = self.srv_cache.get_or_create(&device, frame.texture())?;
                (source, uv_rect)
            }
            Capture::Still(still) => {
                // The app's leftovers on its context must not reach our draw.
                // SAFETY: `context` is live.
                unsafe { context.ClearState() };
                let uv_rect = still.uv_rect(window).ok_or(CaptureError::EmptyRegion)?;
                (top_level_view(&device, frame.texture())?, uv_rect)
            }
        };
        let reader = match &mut self.grid.reader {
            Some(reader) => reader,
            none => none.insert(GridReader::new(&device)?),
        };
        if reader.request(&context, &source, size, uv_rect)? {
            self.grid.asked(now);
        }
        Ok(())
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
#[path = "tests/selfcheck_capture_handles.rs"]
mod selfcheck_capture_handles;

#[cfg(test)]
#[path = "tests/selfcheck_echo.rs"]
mod selfcheck_echo;

#[cfg(test)]
#[path = "tests/selfcheck_solid_backdrop.rs"]
mod selfcheck_solid_backdrop;

#[cfg(test)]
#[path = "tests/selfcheck_liquid_state.rs"]
mod selfcheck_liquid_state;

#[cfg(test)]
#[path = "tests/selfcheck_effect_state.rs"]
mod selfcheck_effect_state;

#[cfg(test)]
#[path = "tests/selfcheck_watch_feed.rs"]
mod selfcheck_watch_feed;

#[cfg(test)]
#[path = "tests/selfcheck_calm_renderer.rs"]
mod selfcheck_calm_renderer;

#[cfg(test)]
#[path = "tests/selfcheck_calm_renderer_rest.rs"]
mod selfcheck_calm_renderer_rest;

#[cfg(test)]
#[path = "tests/selfcheck_grid_renderer.rs"]
mod selfcheck_grid_renderer;

#[cfg(test)]
#[path = "tests/selfcheck_finish_motion.rs"]
mod selfcheck_finish_motion;

#[cfg(test)]
#[path = "tests/selfcheck_still_renderer.rs"]
mod selfcheck_still_renderer;

#[cfg(test)]
#[path = "tests/selfcheck_still_sense.rs"]
mod selfcheck_still_sense;

#[cfg(test)]
#[path = "tests/selfcheck_outline_renderer.rs"]
mod selfcheck_outline_renderer;

#[cfg(test)]
#[path = "tests/selfcheck_solid_fill.rs"]
mod selfcheck_solid_fill;

#[cfg(test)]
#[path = "tests/selfcheck_effects_solid.rs"]
mod selfcheck_effects_solid;

#[cfg(test)]
#[path = "tests/selfcheck_watch_without_list.rs"]
mod selfcheck_watch_without_list;

#[cfg(test)]
#[path = "tests/selfcheck_grain_due.rs"]
mod selfcheck_grain_due;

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
