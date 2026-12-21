//! `vitrum`: real-time liquid and frosted glass backdrop engine for Windows.
//!
//! Milestone 1 provides monitor capture with per-session window exclusion
//! (`IDisplayGraphicsCaptureSession` on Windows 11 24H2+, with `WDA_EXCLUDEFROMCAPTURE`
//! fallback) and BGRA8 region readback.

mod d3d;
mod types;
mod wgc;

pub use types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, RegionStats, ScreenRect, TextureRegion,
    compute_bgra_stats, crop_screen_rect_to_texture, split_horizontal_bgra_stats,
};
pub use wgc::{CapturedFrame, MonitorCapture};
