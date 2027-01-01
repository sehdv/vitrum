//! Windows Graphics Capture (WGC) monitor capture with per-session window exclusion.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Graphics::Capture::{
    Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureDirtyRegionMode,
    GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::UI::WindowId;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{D3D11_TEXTURE2D_DESC, ID3D11Texture2D};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow,
};
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
};
use windows_collections::{IIterable, IVectorView};
use windows_core::{HRESULT, IInspectable, IUnknown, IUnknown_Vtbl, Interface, interface};

use crate::d3d::D3dContext;
use crate::types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, ScreenRect, TextureRegion,
    crop_screen_rect_to_texture,
};

/// WinRT `Windows.Graphics.Capture.IDisplayGraphicsCaptureSession` introduced in Windows 11 24H2.
///
/// Verified against `Windows.Graphics.winmd` (`bb91f61b-218a-587d-8580-2701a74c0525`).
/// Inherits from `IInspectable` (3 vtable slots after `IUnknown`), followed by
/// `SetWindowExclusionList` and `GetWindowExclusionList`.
#[interface("bb91f61b-218a-587d-8580-2701a74c0525")]
unsafe trait IDisplayGraphicsCaptureSession: IUnknown {
    fn get_iids(&self, count: *mut u32, iids: *mut *mut windows_core::GUID) -> HRESULT;
    fn get_runtime_class_name(&self, class_name: *mut *mut c_void) -> HRESULT;
    fn get_trust_level(&self, trust_level: *mut i32) -> HRESULT;
    fn set_window_exclusion_list(
        &self,
        excluded_windows: *mut c_void,
        iteration: *mut u64,
    ) -> HRESULT;
    fn get_window_exclusion_list(&self, result: *mut *mut c_void) -> HRESULT;
}

/// Frames the capture pool holds. A caller keeps one of them between drains.
const POOL_SIZE: i32 = 3;

/// The changed areas to trust after a drain that took `taken` frames. With the frame the caller
/// still holds they may have filled the pool, and Windows then drops a new frame whose areas
/// appear in no later list: `None`, everything changed.
///
// shortcut: between the drain's end and the caller releasing its old frame, the pool has room
// for one frame only, and a second one is lost unnoticed; count the held frames if a change is
// still missed.
fn list_after_drain(taken: usize, list: Option<Vec<TextureRegion>>) -> Option<Vec<TextureRegion>> {
    list.filter(|_| taken < POOL_SIZE as usize - 1)
}

/// A D3D11 texture and the screen area it covers: a captured monitor frame or a still picture.
pub struct CapturedFrame {
    /// Keeps the pool's texture alive; `None` for a texture of our own.
    _frame: Option<Direct3D11CaptureFrame>,
    texture: ID3D11Texture2D,
    width: u32,
    height: u32,
    monitor_rect: ScreenRect,
    dirty_regions: Option<Vec<TextureRegion>>,
}

impl CapturedFrame {
    /// A frame over a texture that no capture pool owns, covering `area` on screen.
    pub(crate) fn from_texture(texture: ID3D11Texture2D, area: ScreenRect) -> Self {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is a valid live D3D11 texture.
        unsafe { texture.GetDesc(&mut desc) };
        Self {
            _frame: None,
            texture,
            width: desc.Width,
            height: desc.Height,
            monitor_rect: area,
            dirty_regions: None,
        }
    }

    /// Replaces the screen area the frame covers.
    pub(crate) fn set_area(&mut self, area: ScreenRect) {
        self.monitor_rect = area;
    }

    /// Width of the texture in physical pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height of the texture in physical pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Screen area the texture covers: the captured monitor, or where a still picture lies.
    #[must_use]
    pub fn monitor_rect(&self) -> ScreenRect {
        self.monitor_rect
    }

    /// Returns the underlying D3D11 texture for GPU consumption.
    #[must_use]
    pub fn texture(&self) -> &ID3D11Texture2D {
        &self.texture
    }

    /// Changed sub-rectangles since the prior WGC frame when supported by the OS; `None` when
    /// unknown, as for a still picture.
    #[must_use]
    pub fn dirty_regions(&self) -> Option<&[TextureRegion]> {
        self.dirty_regions.as_deref()
    }
}

/// RAII guard that restores `WDA_NONE` on all windows that had `WDA_EXCLUDEFROMCAPTURE` set.
struct AffinityGuard(Vec<Hwnd>);

impl AffinityGuard {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn apply(&mut self, hwnd: Hwnd) -> Result<(), CaptureError> {
        if self.0.contains(&hwnd) {
            return Ok(());
        }
        // SAFETY: Caller supplies valid HWNDs belonging to the current process.
        unsafe { SetWindowDisplayAffinity(HWND(hwnd.0 as *mut c_void), WDA_EXCLUDEFROMCAPTURE) }
            .map_err(|e| {
                CaptureError::win("SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)", e)
            })?;
        self.0.push(hwnd);
        Ok(())
    }

    fn sync(&mut self, desired: &[Hwnd]) -> Result<(), CaptureError> {
        self.0.retain(|hwnd| {
            if desired.contains(hwnd) {
                true
            } else {
                // SAFETY: Restoring display affinity to `WDA_NONE` is safe even if destroyed.
                let _ = unsafe { SetWindowDisplayAffinity(HWND(hwnd.0 as *mut c_void), WDA_NONE) };
                false
            }
        });
        for &hwnd in desired {
            self.apply(hwnd)?;
        }
        Ok(())
    }
}

impl Drop for AffinityGuard {
    fn drop(&mut self) {
        for hwnd in &self.0 {
            // SAFETY: Restoring display affinity to `WDA_NONE` is safe even if the window
            // has already been destroyed (Win32 simply returns FALSE).
            let _ = unsafe { SetWindowDisplayAffinity(HWND(hwnd.0 as *mut c_void), WDA_NONE) };
        }
    }
}

/// A D3D device for the monitor under a window, made before the capture starts on it, so that
/// a window that cannot take the glass is refused without a capture item.
pub(crate) struct CaptureDevice {
    d3d: D3dContext,
    hmonitor: HMONITOR,
    monitor_rect: ScreenRect,
}

impl CaptureDevice {
    /// The device of the monitor containing `reference_window` (or the primary one if `None`).
    pub(crate) fn for_window(reference_window: Option<Hwnd>) -> Result<Self, CaptureError> {
        ensure_winrt_initialized()?;

        let raw_hwnd = reference_window
            .map(|h| HWND(h.0 as *mut c_void))
            .unwrap_or_default();

        // SAFETY: `MonitorFromWindow` accepts null/valid HWND and returns a valid monitor handle
        // when `MONITOR_DEFAULTTOPRIMARY` is passed.
        let hmonitor = unsafe { MonitorFromWindow(raw_hwnd, MONITOR_DEFAULTTOPRIMARY) };
        if hmonitor.is_invalid() {
            return Err(CaptureError::Unsupported("no active monitor found"));
        }

        let monitor_rect = query_monitor_rect(hmonitor)?;
        let d3d = D3dContext::new_for_monitor(Some(hmonitor))?;

        Ok(Self {
            d3d,
            hmonitor,
            monitor_rect,
        })
    }

    pub(crate) fn device(&self) -> &windows::Win32::Graphics::Direct3D11::ID3D11Device {
        &self.d3d.device
    }

    /// Starts capturing the monitor on this device.
    pub(crate) fn start(self, config: CaptureConfig) -> Result<MonitorCapture, CaptureError> {
        let Self {
            d3d,
            hmonitor,
            monitor_rect,
        } = self;

        // shortcut: Windows keeps a handle for every support question and every item made, so each
        // successful attach costs two; cache the answer and the item per monitor if re-attaching
        // becomes frequent.
        if !GraphicsCaptureSession::IsSupported()
            .map_err(|e| CaptureError::win("GraphicsCaptureSession::IsSupported", e))?
        {
            return Err(CaptureError::Unsupported(
                "Windows.Graphics.Capture is not supported on this system",
            ));
        }

        let interop: IGraphicsCaptureItemInterop =
            windows_core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                .map_err(|e| CaptureError::win("IGraphicsCaptureItemInterop factory", e))?;

        // SAFETY: `hmonitor` is a valid HMONITOR returned by `MonitorFromWindow`.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(hmonitor) }
            .map_err(|e| CaptureError::win("CreateForMonitor", e))?;

        let size = item
            .Size()
            .map_err(|e| CaptureError::win("GraphicsCaptureItem::Size", e))?;

        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &d3d.winrt_device,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            POOL_SIZE,
            size,
        )
        .map_err(|e| CaptureError::win("Direct3D11CaptureFramePool::CreateFreeThreaded", e))?;

        let session = frame_pool
            .CreateCaptureSession(&item)
            .map_err(|e| CaptureError::win("CreateCaptureSession", e))?;

        if config.exclude_cursor
            && let Err(err) = session.SetIsCursorCaptureEnabled(false)
        {
            log::debug!("SetIsCursorCaptureEnabled(false) unsupported: {err}");
        }

        if config.borderless
            && let Err(err) = session.SetIsBorderRequired(false)
        {
            log::debug!("SetIsBorderRequired(false) unavailable: {err}");
        }

        if let Err(err) = session.SetDirtyRegionMode(GraphicsCaptureDirtyRegionMode::ReportOnly) {
            log::debug!("SetDirtyRegionMode(ReportOnly) unavailable: {err}");
        }

        let (mode, affinity_guard) = apply_window_exclusions(
            &session,
            &config.excluded_windows,
            config.allow_affinity_fallback,
        )?;

        let item_closed = Arc::new(AtomicBool::new(false));
        let closed_flag = Arc::clone(&item_closed);
        let closed_handler =
            TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                closed_flag.store(true, Ordering::Release);
                Ok(())
            });
        let closed_token = item.Closed(&closed_handler).ok();

        let capture = MonitorCapture {
            d3d,
            frame_pool,
            session,
            _item: item,
            monitor_rect,
            mode,
            _affinity_guard: affinity_guard,
            item_closed,
            closed_token,
        };

        capture
            .session
            .StartCapture()
            .map_err(|e| CaptureError::win("GraphicsCaptureSession::StartCapture", e))?;

        Ok(capture)
    }
}

/// Captures a Windows monitor with specific windows excluded from the captured frames.
pub struct MonitorCapture {
    d3d: D3dContext,
    frame_pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    _item: GraphicsCaptureItem,
    monitor_rect: ScreenRect,
    mode: CaptureMode,
    _affinity_guard: AffinityGuard,
    item_closed: Arc<AtomicBool>,
    closed_token: Option<i64>,
}

impl MonitorCapture {
    /// Starts capturing the monitor containing `reference_window` (or the primary monitor if `None`).
    pub fn start_for_window(
        reference_window: Option<Hwnd>,
        config: CaptureConfig,
    ) -> Result<Self, CaptureError> {
        CaptureDevice::for_window(reference_window)?.start(config)
    }

    /// Returns which exclusion mode is active for this capture session.
    #[must_use]
    pub fn mode(&self) -> CaptureMode {
        self.mode
    }

    /// Returns `true` if the OS raised `GraphicsCaptureItem::Closed` (e.g., monitor power-off or sleep).
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.item_closed.load(Ordering::Acquire)
    }

    /// Returns the window handles currently registered in `IDisplayGraphicsCaptureSession`,
    /// or `None` if the OS does not expose `IDisplayGraphicsCaptureSession`.
    #[must_use]
    pub fn session_exclusions(&self) -> Option<Vec<Hwnd>> {
        query_session_exclusions(&self.session)
    }

    /// Requests a minimum interval between captured frames (`IGraphicsCaptureSession5`).
    /// Clamps sub-millisecond intervals to `1 ms` to avoid Windows 11 24H2's `0 ms` ~60 Hz fallback bug.
    /// Returns `true` if the OS accepted the pacing interval.
    pub fn set_min_update_interval(&self, interval: Duration) -> bool {
        let safe_interval = clamp_min_update_interval(interval);
        self.session
            .SetMinUpdateInterval(duration_to_winrt_timespan(safe_interval))
            .is_ok()
    }

    /// Updates the set of excluded windows live without restarting the capture session.
    pub fn set_excluded_windows(&mut self, excluded: &[Hwnd]) -> Result<(), CaptureError> {
        match self.mode {
            CaptureMode::Session => {
                let display_session = self
                    .session
                    .cast::<IDisplayGraphicsCaptureSession>()
                    .map_err(|e| CaptureError::win("cast::<IDisplayGraphicsCaptureSession>", e))?;
                let iterable = build_window_id_iterable(excluded);
                let mut iteration = 0u64;
                // SAFETY: `iterable` is a live `IIterable<WindowId>` and `iteration` is valid.
                let hr = unsafe {
                    display_session.set_window_exclusion_list(iterable.as_raw(), &mut iteration)
                };
                hr.ok()
                    .map_err(|e| CaptureError::win("SetWindowExclusionList", e))
            }
            CaptureMode::Affinity => self._affinity_guard.sync(excluded),
            // A monitor capture never has this mode, and a still source excludes nothing.
            CaptureMode::Still => Ok(()),
        }
    }

    /// Non-blocking drain returning the newest available frame (dropping stale queued frames
    /// to keep glass latency minimal). Its changed areas include those of the dropped frames, and
    /// are `None` when the pool may have been full.
    pub fn try_latest_frame(&self) -> Result<Option<CapturedFrame>, CaptureError> {
        let mut latest = None;
        let mut skipped: Option<FrameAreas> = None;
        let mut taken = 0usize;
        while let Ok(frame) = self.frame_pool.TryGetNextFrame() {
            taken += 1;
            if let Some(older) = latest.replace(frame) {
                let areas = frame_areas(&older);
                skipped = Some(match skipped {
                    Some(sum) => join_frame_areas(sum, areas),
                    None => areas,
                });
            }
        }
        let Some(frame) = latest else {
            return Ok(None);
        };
        let texture = texture_from_frame(&frame)?;
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is a valid D3D11 texture backed by `frame`.
        unsafe { texture.GetDesc(&mut desc) };
        let mut dirty_regions = extract_dirty_regions(&frame, desc.Width, desc.Height);
        if let Some(older) = skipped {
            dirty_regions = join_frame_areas(older, ((desc.Width, desc.Height), dirty_regions)).1;
        }
        Ok(Some(CapturedFrame {
            _frame: Some(frame),
            texture,
            width: desc.Width,
            height: desc.Height,
            monitor_rect: self.monitor_rect,
            dirty_regions: list_after_drain(taken, dirty_regions),
        }))
    }

    /// Returns the screen-space bounds of the captured monitor.
    #[must_use]
    pub fn monitor_rect(&self) -> ScreenRect {
        self.monitor_rect
    }

    pub(crate) fn device(&self) -> &windows::Win32::Graphics::Direct3D11::ID3D11Device {
        &self.d3d.device
    }

    pub(crate) fn context(&self) -> &windows::Win32::Graphics::Direct3D11::ID3D11DeviceContext {
        &self.d3d.context
    }

    pub(crate) fn readback_texture_region(
        &self,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
    ) -> Result<Vec<u8>, CaptureError> {
        self.d3d.readback_region_bgra(texture, region)
    }

    /// Polls for the next captured frame until one arrives or `timeout` elapses.
    pub fn next_frame(&self, timeout: Duration) -> Result<CapturedFrame, CaptureError> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.frame_pool.TryGetNextFrame() {
                Ok(frame) => {
                    let texture = texture_from_frame(&frame)?;
                    let mut desc = D3D11_TEXTURE2D_DESC::default();
                    // SAFETY: `texture` is a valid D3D11 texture backed by `frame`.
                    unsafe { texture.GetDesc(&mut desc) };
                    let dirty_regions = extract_dirty_regions(&frame, desc.Width, desc.Height);
                    return Ok(CapturedFrame {
                        _frame: Some(frame),
                        texture,
                        width: desc.Width,
                        height: desc.Height,
                        monitor_rect: self.monitor_rect,
                        dirty_regions,
                    });
                }
                Err(_) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(4));
                }
                Err(_) => return Err(CaptureError::Timeout),
            }
        }
    }

    /// Reads back a screen-space rectangle from a captured frame as tightly-packed BGRA8 bytes.
    pub fn readback_screen_rect(
        &self,
        frame: &CapturedFrame,
        screen_rect: ScreenRect,
    ) -> Result<(TextureRegion, Vec<u8>), CaptureError> {
        let region =
            crop_screen_rect_to_texture(screen_rect, frame.monitor_rect, frame.width, frame.height)
                .ok_or(CaptureError::EmptyRegion)?;

        let pixels = self.d3d.readback_region_bgra(&frame.texture, region)?;
        Ok((region, pixels))
    }
}

impl Drop for MonitorCapture {
    fn drop(&mut self) {
        if let Some(token) = self.closed_token.take() {
            let _ = self._item.RemoveClosed(token);
        }
        let _ = self.session.Close();
        let _ = self.frame_pool.Close();
    }
}

fn ensure_winrt_initialized() -> Result<(), CaptureError> {
    // SAFETY: `RoInitialize` is safe to call multiple times per thread; `S_FALSE` and
    // `RPC_E_CHANGED_MODE` mean the apartment is already initialized.
    let hr = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    match hr {
        Ok(()) => {}
        Err(err) if err.code() == windows::Win32::Foundation::RPC_E_CHANGED_MODE => {}
        Err(err) => return Err(CaptureError::win("RoInitialize", err)),
    }
    keep_mta_alive()
}

/// Takes one reference on the multithreaded apartment and never gives it back.
///
/// Without it, Windows takes the apartment down when its last thread ends and unloads what lives
/// in it, while the `windows` crate still holds its cached factories: the next capture crashes.
fn keep_mta_alive() -> Result<(), CaptureError> {
    static KEPT: Mutex<bool> = Mutex::new(false);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if !*kept {
        // SAFETY: No preconditions. The cookie is dropped on purpose, so the apartment lives
        // until the process ends.
        unsafe { CoIncrementMTAUsage() }
            .map_err(|e| CaptureError::win("CoIncrementMTAUsage", e))?;
        *kept = true;
    }
    Ok(())
}

fn query_monitor_rect(hmonitor: HMONITOR) -> Result<ScreenRect, CaptureError> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: `info.cbSize` is initialized and `hmonitor` is a valid monitor handle.
    let ok = unsafe { GetMonitorInfoW(hmonitor, &mut info) }.as_bool();
    if !ok {
        return Err(CaptureError::Unsupported("GetMonitorInfoW failed"));
    }
    Ok(ScreenRect {
        left: info.rcMonitor.left,
        top: info.rcMonitor.top,
        right: info.rcMonitor.right,
        bottom: info.rcMonitor.bottom,
    })
}

fn texture_from_frame(frame: &Direct3D11CaptureFrame) -> Result<ID3D11Texture2D, CaptureError> {
    let surface = frame
        .Surface()
        .map_err(|e| CaptureError::win("Direct3D11CaptureFrame::Surface", e))?;
    let access: IDirect3DDxgiInterfaceAccess = surface.cast().map_err(|e| {
        CaptureError::win("IDirect3DSurface::cast::<IDirect3DDxgiInterfaceAccess>", e)
    })?;
    // SAFETY: `access` wraps a D3D11 capture surface whose underlying DXGI resource is ID3D11Texture2D.
    unsafe { access.GetInterface::<ID3D11Texture2D>() }
        .map_err(|e| CaptureError::win("IDirect3DDxgiInterfaceAccess::GetInterface", e))
}

fn build_window_id_iterable(excluded: &[Hwnd]) -> IIterable<WindowId> {
    let ids: Vec<WindowId> = excluded
        .iter()
        .map(|h| WindowId {
            Value: h.as_window_id_value(),
        })
        .collect();
    IIterable::from(ids)
}

fn apply_window_exclusions(
    session: &GraphicsCaptureSession,
    excluded: &[Hwnd],
    allow_affinity_fallback: bool,
) -> Result<(CaptureMode, AffinityGuard), CaptureError> {
    if excluded.is_empty() {
        return Ok((CaptureMode::Session, AffinityGuard::new()));
    }

    if let Ok(display_session) = session.cast::<IDisplayGraphicsCaptureSession>() {
        let iterable = build_window_id_iterable(excluded);
        let mut iteration = 0u64;
        // SAFETY: `iterable` is a live WinRT `IIterable<WindowId>` and `iteration` is a valid out-ptr.
        let hr =
            unsafe { display_session.set_window_exclusion_list(iterable.as_raw(), &mut iteration) };
        if hr.is_ok() {
            log::debug!(
                "applied session window exclusion list ({} window(s), iteration={})",
                excluded.len(),
                iteration
            );
            return Ok((CaptureMode::Session, AffinityGuard::new()));
        }
        log::warn!(
            "IDisplayGraphicsCaptureSession::SetWindowExclusionList failed ({hr:?}); falling back"
        );
    }

    if !allow_affinity_fallback {
        return Err(CaptureError::Unsupported(
            "IDisplayGraphicsCaptureSession unavailable and affinity fallback disabled",
        ));
    }

    let mut guard = AffinityGuard::new();
    for &hwnd in excluded {
        guard.apply(hwnd)?;
    }

    Ok((CaptureMode::Affinity, guard))
}

/// Queries the current exclusion list from a session if `IDisplayGraphicsCaptureSession` is supported.
fn query_session_exclusions(session: &GraphicsCaptureSession) -> Option<Vec<Hwnd>> {
    let display_session = session.cast::<IDisplayGraphicsCaptureSession>().ok()?;
    let mut raw: *mut c_void = std::ptr::null_mut();
    // SAFETY: `raw` receives an owning `IVectorView<WindowId>` pointer on success.
    let hr = unsafe { display_session.get_window_exclusion_list(&mut raw) };
    if hr.is_err() || raw.is_null() {
        return None;
    }
    // SAFETY: `raw` is a newly AddRef'd COM pointer returned by `get_window_exclusion_list`.
    let view = unsafe { IVectorView::<WindowId>::from_raw(raw) };
    let count = view.Size().ok()?;
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        if let Ok(id) = view.GetAt(i)
            && let Some(hwnd) = Hwnd::new(id.Value as isize)
        {
            out.push(hwnd);
        }
    }
    Some(out)
}

/// Clamps WGC `MinUpdateInterval` to at least `1 ms` to avoid Windows 11 24H2's 0 ms ~60 Hz fallback bug.
#[must_use]
pub fn clamp_min_update_interval(interval: Duration) -> Duration {
    interval.max(Duration::from_millis(1))
}

fn extract_dirty_regions(
    frame: &Direct3D11CaptureFrame,
    frame_w: u32,
    frame_h: u32,
) -> Option<Vec<TextureRegion>> {
    let regions = frame.DirtyRegions().ok()?;
    let mut out = Vec::new();
    for rect in regions {
        if rect.Width <= 0 || rect.Height <= 0 {
            continue;
        }
        let x0 = rect.X.max(0) as u32;
        let y0 = rect.Y.max(0) as u32;
        let x1 = rect.X.saturating_add(rect.Width).max(0) as u32;
        let y1 = rect.Y.saturating_add(rect.Height).max(0) as u32;
        let cx0 = x0.min(frame_w);
        let cy0 = y0.min(frame_h);
        let cx1 = x1.min(frame_w);
        let cy1 = y1.min(frame_h);
        if cx1 > cx0 && cy1 > cy0 {
            out.push(TextureRegion {
                x: cx0,
                y: cy0,
                width: cx1 - cx0,
                height: cy1 - cy0,
            });
        }
    }
    Some(out)
}

/// One frame's texture size and changed areas (`None`: everything changed).
type FrameAreas = ((u32, u32), Option<Vec<TextureRegion>>);

/// Reads the areas of a frame that a newer one is about to replace.
fn frame_areas(frame: &Direct3D11CaptureFrame) -> FrameAreas {
    let Ok(texture) = texture_from_frame(frame) else {
        return ((0, 0), None);
    };
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `texture` is a valid D3D11 texture backed by `frame`.
    unsafe { texture.GetDesc(&mut desc) };
    let regions = extract_dirty_regions(frame, desc.Width, desc.Height);
    ((desc.Width, desc.Height), regions)
}

/// Adds the areas of a skipped frame before those of the frame that replaced it. A missing
/// list or a size change means everything changed.
fn join_frame_areas(older: FrameAreas, newer: FrameAreas) -> FrameAreas {
    let (size, regions) = newer;
    let joined = match (older.1, regions) {
        (Some(mut all), Some(regions)) if older.0 == size => {
            all.extend(regions);
            Some(all)
        }
        _ => None,
    };
    (size, joined)
}

/// Converts a `Duration` into WinRT `TimeSpan` (100-nanosecond ticks), saturating at `i64::MAX`.
pub(crate) fn duration_to_winrt_timespan(duration: Duration) -> windows::Foundation::TimeSpan {
    let ticks_u128 = duration.as_nanos() / 100;
    let ticks = i64::try_from(ticks_u128).unwrap_or(i64::MAX);
    windows::Foundation::TimeSpan { Duration: ticks }
}

#[cfg(test)]
mod selfcheck_dirty;

#[cfg(test)]
#[path = "tests/selfcheck_full_pool.rs"]
mod selfcheck_full_pool;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dirty::dirty_regions_intersect_window;

    const SIZE: (u32, u32) = (1920, 1080);

    fn area(x: u32) -> TextureRegion {
        TextureRegion {
            x,
            y: 0,
            width: 10,
            height: 10,
        }
    }

    fn areas(size: (u32, u32), xs: Option<&[u32]>) -> FrameAreas {
        (size, xs.map(|xs| xs.iter().copied().map(area).collect()))
    }

    #[test]
    fn join_frame_areas_keeps_every_frame() {
        const L: (u32, u32) = (2560, 1080);
        const T: (u32, u32) = (1920, 1200);
        type Frame = ((u32, u32), Option<&'static [u32]>);
        fn s(xs: &'static [u32]) -> Frame {
            (SIZE, Some(xs))
        }
        let none: Frame = (SIZE, None);
        let cases: &[(&[Frame], Option<&[u32]>)] = &[
            (&[s(&[1, 2]), s(&[3])], Some(&[1, 2, 3])),
            (&[s(&[]), s(&[3])], Some(&[3])),
            (&[s(&[1]), s(&[])], Some(&[1])),
            (&[s(&[]), s(&[])], Some(&[])),
            (&[s(&[1]), s(&[2]), s(&[3])], Some(&[1, 2, 3])),
            (&[none, s(&[2])], None),
            (&[s(&[1]), none], None),
            (&[none, none], None),
            (&[none, s(&[2]), s(&[3])], None),
            (&[s(&[1]), none, s(&[3])], None),
            (&[s(&[1]), s(&[2]), none], None),
            (&[s(&[1]), (L, Some(&[2]))], None),
            (&[s(&[1]), (T, Some(&[2]))], None),
            (&[s(&[1]), (L, Some(&[2])), (L, Some(&[3]))], None),
            (&[s(&[1]), (L, Some(&[2])), s(&[3])], None),
        ];
        for (frames, expected) in cases {
            let joined = frames
                .iter()
                .map(|&(size, xs)| areas(size, xs))
                .reduce(join_frame_areas);
            let last_size = frames[frames.len() - 1].0;
            assert_eq!(joined, Some(areas(last_size, *expected)), "{frames:?}");
        }
    }

    #[test]
    fn joined_areas_keep_a_change_behind_the_window() {
        let monitor = ScreenRect::from_xywh(0, 0, 1920, 1080);
        let window = ScreenRect::from_xywh(0, 0, 100, 100);
        let hits = |dirty: Option<Vec<TextureRegion>>| {
            dirty_regions_intersect_window(dirty.as_deref(), window, monitor, SIZE, 0)
        };
        let behind = areas(SIZE, Some(&[0]));
        let elsewhere = areas(SIZE, Some(&[500]));

        // Keeping only the newer list, as before, misses the change behind the window.
        assert!(!hits(elsewhere.1.clone()));
        assert!(hits(join_frame_areas(behind, elsewhere.clone()).1));
        assert!(!hits(join_frame_areas(elsewhere.clone(), elsewhere).1));
    }

    #[test]
    fn duration_to_winrt_timespan_converts_and_saturates() {
        assert_eq!(
            duration_to_winrt_timespan(Duration::from_millis(16)).Duration,
            160_000
        );
        assert_eq!(duration_to_winrt_timespan(Duration::ZERO).Duration, 0);
        assert_eq!(duration_to_winrt_timespan(Duration::MAX).Duration, i64::MAX);
    }

    #[test]
    fn build_window_id_iterable_preserves_order_and_values() {
        let handles = [
            Hwnd::new(0x1001).expect("non-zero"),
            Hwnd::new(0x2002).expect("non-zero"),
        ];
        let iterable = build_window_id_iterable(&handles);
        let iter = iterable.First().expect("iterable First()");
        let mut collected = Vec::new();
        while iter.HasCurrent().unwrap_or(false) {
            collected.push(iter.Current().expect("Current()").Value);
            let _ = iter.MoveNext();
        }
        assert_eq!(collected, vec![0x1001, 0x2002]);
    }

    #[test]
    fn clamp_min_update_interval_prevents_zero_fallback_bug() {
        assert_eq!(
            clamp_min_update_interval(Duration::ZERO),
            Duration::from_millis(1)
        );
        assert_eq!(
            clamp_min_update_interval(Duration::from_micros(250)),
            Duration::from_millis(1)
        );
        assert_eq!(
            clamp_min_update_interval(Duration::from_millis(16)),
            Duration::from_millis(16)
        );
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_still_frame.rs"]
mod selfcheck_still_frame;
