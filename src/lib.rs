//! `vitrum`: real-time liquid and frosted glass backdrop engine for Windows.
//!
//! Milestone 1 provides monitor capture with per-session window exclusion
//! (`IDisplayGraphicsCaptureSession` on Windows 11 24H2+, with `WDA_EXCLUDEFROMCAPTURE`
//! fallback) and BGRA8 region readback.

mod blur;
mod color;
pub mod components;
mod config;
mod contrast;
mod d3d;
mod dcomp;
mod dpi;
mod easing;
mod engine;
mod frame_bounds;
mod glass_shader;
mod gpu_timer;
mod hit_region;
mod hlsl_sources;
mod interop;
mod keybind;
mod layout;
mod lens;
mod look;
mod luma;
mod metrics;
mod monitor;
mod optics;
mod power;
mod presenter;
mod preset_registry;
mod quality;
mod recovery;
mod renderer;
mod shader;
mod shape;
mod snapshot;
mod spring;
mod theme;
mod transition;
mod types;
mod vibrancy;
mod visibility;
mod wgc;

pub use blur::{MAX_BLUR_LEVELS, compute_mip_dimensions};
pub use color::{Oklab, mix_srgb_oklab, oklab_to_srgb, srgb_to_oklab};
pub use config::{format_look_config, parse_look_config};
pub use contrast::{AdaptivePalette, adaptive_palette, relative_luminance, wcag_contrast_ratio};
pub use dcomp::{MAX_SURFACE_DIM, clamp_surface_size, sanitize_dirty_rect};
pub use dpi::{BASE_DPI, dpi_to_scale, scale_lens, scale_rect, window_scale_factor};
pub use easing::{Easing, Tween};
pub use engine::GlassEngine;
pub use frame_bounds::{visible_frame_inset, visible_window_bounds};
pub use glass_shader::GlassConstants;
pub use hit_region::{HitRegion, HitRegionMap};
pub use interop::HasRawHwnd;
pub use keybind::{KeyCode, Modifiers, Shortcut, ShortcutRegistry};
pub use layout::{CrossAlign, StackAxis, layout_stack};
pub use lens::{GpuLens, LensBank, LensSpec, MAX_LENSES};
pub use look::{GlassPreset, LookParams, ResolvedLook, ToneMode};
pub use luma::{BackdropReading, BackdropTracker, extract_dominant_rgb};
pub use metrics::{GlassMetrics, MetricsCollector, WindowStatus};
pub use monitor::{MonitorSnapshot, MonitorTracker, query_window_monitor};
pub use optics::{beer_lambert_transmittance, fresnel_schlick, ior_to_f0};
pub use power::{PowerPolicy, PowerSource, query_power_source};
pub use presenter::{BlurBackdrop, window_uv_rect};
pub use preset_registry::PresetRegistry;
pub use quality::{QualityTier, scaled_blur_dimensions};
pub use recovery::{RecoveryBackoff, is_device_lost};
pub use renderer::{GlassOptions, GlassRenderer};
pub use shape::{CornerStyle, DropShadow, GlassShape, ResolvedShape, sdf_rounded_box};
pub use snapshot::{encode_bgra_as_bmp, save_bgra_as_bmp};
pub use spring::{Spring1D, SpringRect};
pub use theme::GlassTheme;
pub use transition::LookTransition;
pub use types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, RegionStats, ScreenRect, TextureRegion,
    compute_bgra_stats, crop_screen_rect_to_texture, split_horizontal_bgra_stats,
};
pub use vibrancy::apply_vibrancy;
pub use visibility::{WindowVisibility, inspect_window_visibility, rect_fully_covers};
pub use wgc::{CapturedFrame, MonitorCapture};
