//! Core geometry, pixel, and error types for `vitrum`.

use std::fmt;

/// Strongly-typed wrapper around a Win32 `HWND` value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hwnd(pub isize);

impl Hwnd {
    /// Creates a new `Hwnd` if the raw handle is non-zero.
    #[must_use]
    pub fn new(raw: isize) -> Option<Self> {
        (raw != 0).then_some(Self(raw))
    }

    /// Returns the raw handle as `u64` suitable for `Windows::UI::WindowId`.
    #[must_use]
    pub fn as_window_id_value(self) -> u64 {
        self.0 as usize as u64
    }
}

/// How excluded windows are kept out of the captured monitor frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureMode {
    /// Windows 11 24H2+ `IDisplayGraphicsCaptureSession::SetWindowExclusionList`.
    /// Excluded windows remain visible in user screenshots, recordings, and screen shares.
    Session,
    /// Fallback using `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`.
    /// Excluded windows are hidden from all system captures while active.
    Affinity,
    /// No capture runs: the backdrop is a picture or the app's own texture, and the window
    /// stays visible in screenshots.
    Still,
}

/// Configuration for [`crate::MonitorCapture`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureConfig {
    /// Windows to exclude from captured monitor frames.
    pub excluded_windows: Vec<Hwnd>,
    /// Whether to request borderless capture (`IsBorderRequired = false`).
    pub borderless: bool,
    /// Whether to exclude the mouse cursor from captured frames.
    pub exclude_cursor: bool,
    /// Allow falling back to `WDA_EXCLUDEFROMCAPTURE` if `IDisplayGraphicsCaptureSession`
    /// is unavailable on this OS build.
    pub allow_affinity_fallback: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            excluded_windows: Vec::new(),
            borderless: true,
            exclude_cursor: true,
            allow_affinity_fallback: true,
        }
    }
}

/// Screen-space integer rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    /// Constructs a rectangle from origin and dimensions.
    #[must_use]
    pub const fn from_xywh(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x.saturating_add(width),
            bottom: y.saturating_add(height),
        }
    }

    /// Width in pixels (clamped to >= 0).
    #[must_use]
    pub const fn width(self) -> u32 {
        if self.right > self.left {
            self.right.abs_diff(self.left)
        } else {
            0
        }
    }

    /// Height in pixels (clamped to >= 0).
    #[must_use]
    pub const fn height(self) -> u32 {
        if self.bottom > self.top {
            self.bottom.abs_diff(self.top)
        } else {
            0
        }
    }
}

/// Non-empty pixel rectangle local to a captured texture (`0..width`, `0..height`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Maps a screen-space rectangle into monitor-local texture coordinates, clamped to the
/// captured texture bounds. Returns `None` if there is no non-empty overlap.
#[must_use]
pub fn crop_screen_rect_to_texture(
    screen_rect: ScreenRect,
    monitor_rect: ScreenRect,
    texture_width: u32,
    texture_height: u32,
) -> Option<TextureRegion> {
    if texture_width == 0 || texture_height == 0 {
        return None;
    }

    let rel_left = screen_rect.left.saturating_sub(monitor_rect.left);
    let rel_top = screen_rect.top.saturating_sub(monitor_rect.top);
    let rel_right = screen_rect.right.saturating_sub(monitor_rect.left);
    let rel_bottom = screen_rect.bottom.saturating_sub(monitor_rect.top);

    let max_w = i32::try_from(texture_width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(texture_height).unwrap_or(i32::MAX);

    let clamped_left = rel_left.clamp(0, max_w);
    let clamped_top = rel_top.clamp(0, max_h);
    let clamped_right = rel_right.clamp(0, max_w);
    let clamped_bottom = rel_bottom.clamp(0, max_h);

    if clamped_right <= clamped_left || clamped_bottom <= clamped_top {
        return None;
    }

    Some(TextureRegion {
        x: clamped_left as u32,
        y: clamped_top as u32,
        width: (clamped_right - clamped_left) as u32,
        height: (clamped_bottom - clamped_top) as u32,
    })
}

/// Mean color and luminance statistics computed over a BGRA8 pixel buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionStats {
    pub mean_r: f32,
    pub mean_g: f32,
    pub mean_b: f32,
    pub mean_luma: f32,
    pub pixel_count: usize,
}

/// Computes mean RGB (0..=255) and Rec.709 normalized luminance (0.0..=1.0)
/// for a tightly-packed BGRA8 buffer. Returns `None` if the buffer has no full pixels.
#[must_use]
pub fn compute_bgra_stats(bgra: &[u8]) -> Option<RegionStats> {
    let pixel_count = bgra.len() / 4;
    if pixel_count == 0 {
        return None;
    }

    let mut sum_r = 0u64;
    let mut sum_g = 0u64;
    let mut sum_b = 0u64;

    for px in bgra.as_chunks::<4>().0 {
        sum_b += u64::from(px[0]);
        sum_g += u64::from(px[1]);
        sum_r += u64::from(px[2]);
    }

    let n = pixel_count as f64;
    let mean_r = (sum_r as f64 / n) as f32;
    let mean_g = (sum_g as f64 / n) as f32;
    let mean_b = (sum_b as f64 / n) as f32;
    let mean_luma = (0.2126 * mean_r + 0.7152 * mean_g + 0.0722 * mean_b) / 255.0;

    Some(RegionStats {
        mean_r,
        mean_g,
        mean_b,
        mean_luma,
        pixel_count,
    })
}

/// Splits a tightly-packed BGRA8 image (`width * height * 4` bytes) vertically into
/// left and right halves and computes [`RegionStats`] for each half.
#[must_use]
pub fn split_horizontal_bgra_stats(
    bgra: &[u8],
    width: u32,
    height: u32,
) -> Option<(RegionStats, RegionStats)> {
    let w = width as usize;
    let h = height as usize;
    if w < 2 || h == 0 || bgra.len() < w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }

    let mid = w / 2;
    let mut left_buf = Vec::with_capacity(mid * h * 4);
    let mut right_buf = Vec::with_capacity((w - mid) * h * 4);

    let row_bytes = w * 4;
    let mid_bytes = mid * 4;
    for y in 0..h {
        let row = &bgra[y * row_bytes..(y + 1) * row_bytes];
        left_buf.extend_from_slice(&row[..mid_bytes]);
        right_buf.extend_from_slice(&row[mid_bytes..]);
    }

    Some((
        compute_bgra_stats(&left_buf)?,
        compute_bgra_stats(&right_buf)?,
    ))
}

/// Errors returned by `vitrum` capture operations.
#[derive(Debug)]
pub enum CaptureError {
    /// Windows Graphics Capture is not supported on this OS / session.
    Unsupported(&'static str),
    /// The requested capture region does not intersect the captured monitor texture.
    EmptyRegion,
    /// Timed out waiting for a new captured frame.
    Timeout,
    /// Underlying Win32 / WinRT / D3D11 error.
    Windows {
        context: &'static str,
        source: windows_core::Error,
    },
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported(msg) => write!(f, "capture unsupported: {msg}"),
            Self::EmptyRegion => write!(f, "capture region does not overlap monitor"),
            Self::Timeout => write!(f, "timed out waiting for a captured frame"),
            Self::Windows { context, source } => write!(f, "{context}: {source}"),
        }
    }
}

impl std::error::Error for CaptureError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Windows { source, .. } => Some(source),
            Self::Unsupported(_) | Self::EmptyRegion | Self::Timeout => None,
        }
    }
}

impl CaptureError {
    pub(crate) fn win(context: &'static str, source: windows_core::Error) -> Self {
        Self::Windows { context, source }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hwnd_rejects_null_and_converts_window_id() {
        assert_eq!(Hwnd::new(0), None);
        let hwnd = Hwnd::new(0x1234).expect("non-zero handle");
        assert_eq!(hwnd.as_window_id_value(), 0x1234);
    }

    #[test]
    fn crop_screen_rect_maps_secondary_monitor_offset_and_clamps() {
        let monitor = ScreenRect::from_xywh(1920, 0, 2560, 1440);
        let window = ScreenRect::from_xywh(1820, 100, 400, 300);

        let region = crop_screen_rect_to_texture(window, monitor, 2560, 1440)
            .expect("overlapping rect should map");
        assert_eq!(
            region,
            TextureRegion {
                x: 0,
                y: 100,
                width: 300,
                height: 300,
            }
        );
    }

    #[test]
    fn crop_screen_rect_returns_none_when_disjoint_or_empty() {
        let monitor = ScreenRect::from_xywh(0, 0, 1920, 1080);
        let outside = ScreenRect::from_xywh(2000, 100, 200, 200);
        assert_eq!(
            crop_screen_rect_to_texture(outside, monitor, 1920, 1080),
            None
        );
        assert_eq!(
            crop_screen_rect_to_texture(ScreenRect::from_xywh(10, 10, 100, 100), monitor, 0, 1080),
            None
        );
    }

    #[test]
    fn split_horizontal_bgra_stats_distinguishes_red_and_green_halves() {
        let width = 4u32;
        let height = 2u32;
        let mut buf = Vec::with_capacity((width * height * 4) as usize);
        for _y in 0..height {
            for x in 0..width {
                if x < width / 2 {
                    // BGRA for pure red (240, 20, 10)
                    buf.extend_from_slice(&[10, 20, 240, 255]);
                } else {
                    // BGRA for pure green (10, 230, 20)
                    buf.extend_from_slice(&[20, 230, 10, 255]);
                }
            }
        }

        let (left, right) =
            split_horizontal_bgra_stats(&buf, width, height).expect("valid 4x2 buffer");
        assert_eq!(left.pixel_count, 4);
        assert_eq!(right.pixel_count, 4);
        assert!((left.mean_r - 240.0).abs() < 0.01);
        assert!((left.mean_g - 20.0).abs() < 0.01);
        assert!((left.mean_b - 10.0).abs() < 0.01);
        assert!((right.mean_r - 10.0).abs() < 0.01);
        assert!((right.mean_g - 230.0).abs() < 0.01);
        assert!((right.mean_b - 20.0).abs() < 0.01);
    }

    #[test]
    fn compute_bgra_stats_handles_empty_buffer() {
        assert_eq!(compute_bgra_stats(&[]), None);
        assert_eq!(compute_bgra_stats(&[1, 2, 3]), None);
    }
}
