//! `vitrum`: real-time liquid and frosted glass backdrop engine for Windows.
//!
//! Combines Windows Graphics Capture (`WGC`) with per-window exclusion, D3D11 Kawase
//! dual-pass blur, physically-based Schlick Fresnel + Beer-Lambert shader optics,
//! waitable DirectComposition presentation, and Windows-native theme/HDR helpers.
//!
//! ## Quick Examples
//!
//! Configure a glass look preset, compute PBR optical reflection, and deduplicate
//! shared capture sessions across windows on the same monitor:
//!
//! ```
//! use vitrum::{
//!     CapturePoolRegistry, GlassOptions, GlassPreset, Hwnd, LookParams, PresetRegistry,
//!     QualityTier, aces_tonemap_rgb, fresnel_schlick, ior_to_f0,
//! };
//!
//! let mut presets = PresetRegistry::with_builtins();
//! let vision = presets.get("vision_glass").unwrap();
//! assert_eq!(presets.names().len(), 23);
//!
//! let options = GlassOptions {
//!     look: vision,
//!     quality: QualityTier::Balanced,
//!     ..GlassOptions::default()
//! };
//! assert_eq!(options.look, LookParams::from_preset(GlassPreset::VisionGlass));
//!
//! let f0 = ior_to_f0(1.52);
//! assert!(fresnel_schlick(0.1, f0) > fresnel_schlick(1.0, f0));
//!
//! let tone_mapped = aces_tonemap_rgb([2.5, 1.2, 0.4], 1000.0);
//! assert!(tone_mapped.iter().all(|c| c.is_finite() && (0.0..=1.0).contains(c)));
//!
//! let mut pool = CapturePoolRegistry::new();
//! let hwnd = Hwnd(0x1234);
//! assert!(pool.register_window(1, hwnd));
//! ```

mod access;
mod access_actions;
mod access_choices;
mod access_compound;
mod access_containers;
mod access_navigation;
mod access_values;
mod access_window;
mod backdrop;
mod backdrop_feed;
mod backdrop_grid;
mod blur;
mod calm;
mod capture_pool;
mod color;
pub mod components;
mod config;
mod contrast;
mod d3d;
mod dcomp;
mod dirty;
mod dpi;
mod easing;
mod effects;
mod engine;
mod focus;
mod frame_bounds;
mod glass_shader;
mod gpu_timer;
mod grid_reader;
mod hdr;
mod hit_region;
mod hlsl_sources;
mod interop;
mod keybind;
mod keyframes;
mod layout;
mod lens;
mod liquid;
mod look;
mod luma;
mod metrics;
mod momentum;
mod monitor;
mod optics;
mod power;
mod presenter;
mod preset_registry;
mod press;
mod quality;
mod recovery;
mod renderer;
mod same_pixels;
mod scroll;
mod sensor;
mod shader;
mod shape;
mod snapshot;
mod solid_backdrop;
mod spring;
mod still_source;
mod surface;
mod system_prefs;
mod text_edit;
mod theme;
mod transition;
mod types;
mod vibrancy;
mod visibility;
mod wallpaper;
mod wgc;
mod win_chrome;

pub use access::{AccessTree, Accessible};
pub use access_window::{AccessAction, AccessError, AccessWindow};
pub use accesskit;
pub use backdrop::{BackdropArea, BackdropImage, cover_rect};
pub use backdrop_grid::{BackdropGrid, GridCell, Ink};
pub use blur::{MAX_BLUR_LEVELS, compute_mip_dimensions};
pub use calm::CalmParams;
pub use capture_pool::{CapturePoolRegistry, SharedCaptureKey};
pub use color::{Oklab, mix_srgb_oklab, oklab_to_srgb, srgb_to_oklab};
pub use config::{format_look_config, parse_look_config};
pub use contrast::{
    AdaptivePalette, adaptive_palette, ensure_readable_rgb, relative_luminance, wcag_contrast_ratio,
};
pub use dcomp::{MAX_SURFACE_DIM, clamp_surface_size, sanitize_dirty_rect};
pub use dirty::{DEFAULT_BLUR_HALO_PX, dirty_regions_intersect_window, union_window_dirty_rect};
pub use dpi::{BASE_DPI, dpi_to_scale, scale_lens, scale_rect, window_scale_factor};
pub use easing::{Easing, Tween};
pub use effects::{GlassEffects, GpuEffects};
pub use engine::GlassEngine;
pub use focus::{FocusId, FocusManager};
pub use frame_bounds::{visible_frame_inset, visible_window_bounds};
pub use glass_shader::GlassConstants;
pub use hdr::{
    DisplayColorInfo, SDR_WHITE_NITS, aces_tonemap_rgb, query_monitor_hdr_info,
    reinhard_tonemap_rgb,
};
pub use hit_region::{HitRegion, HitRegionMap};
pub use interop::HasRawHwnd;
#[cfg(feature = "raw-window-handle")]
pub use interop::WindowOf;
pub use keybind::{KeyCode, Modifiers, Shortcut, ShortcutRegistry};
pub use keyframes::{Keyframe, Keyframes, StaggerFrom, stagger_delay};
pub use layout::{CrossAlign, StackAxis, layout_stack};
pub use lens::{GpuLens, LensBank, LensSpec, MAX_LENSES};
pub use liquid::{FrostFade, GpuLiquid, LiquidParams};
pub use look::{GlassPreset, LookParams, ResolvedLook, ToneMode};
pub use luma::{BackdropReading, BackdropTracker, extract_dominant_rgb};
pub use metrics::{GlassMetrics, MetricsCollector, WindowStatus};
pub use momentum::{Deceleration, Momentum, VelocityTracker, rubber_band};
pub use monitor::{MonitorSnapshot, MonitorTracker, query_window_monitor};
pub use optics::{beer_lambert_transmittance, fresnel_schlick, ior_to_f0};
pub use power::{PowerPolicy, PowerSource, query_power_source};
pub use presenter::{BlurBackdrop, window_uv_rect};
pub use preset_registry::PresetRegistry;
pub use press::PressDeform;
pub use quality::{QualityTier, scaled_blur_dimensions};
pub use recovery::{
    RecoveryBackoff, SLEEP_RESUME_GAP, detect_sleep_resume, is_device_lost, is_recoverable_error,
};
pub use renderer::{GlassOptions, GlassRenderer};
pub use scroll::Scroller;
pub use sensor::{
    BackdropEvent, BackdropEventKind, Changed, Watch, WatchId, WatchRect, WatchState,
};
pub use shape::{CornerStyle, DropShadow, GlassShape, ResolvedShape, sdf_rounded_box};
pub use snapshot::{encode_bgra_as_bmp, save_bgra_as_bmp};
pub use spring::{Spring1D, SpringRect};
pub use surface::{GlassPattern, SurfaceRelief};
pub use system_prefs::{
    SystemGlassPrefs, decode_argb_colorization, effective_look_for_prefs, query_system_glass_prefs,
    query_window_rgb, solid_backdrop_for_prefs,
};
pub use text_edit::{TextEdit, TextEvent};
pub use theme::GlassTheme;
pub use transition::LookTransition;
pub use types::{
    CaptureConfig, CaptureError, CaptureMode, Hwnd, RegionStats, ScreenRect, TextureRegion,
    compute_bgra_stats, crop_screen_rect_to_texture, split_horizontal_bgra_stats,
};
pub use vibrancy::apply_vibrancy;
pub use visibility::{WindowVisibility, inspect_window_visibility, rect_fully_covers};
pub use wgc::{CapturedFrame, MonitorCapture, clamp_min_update_interval};
pub use win_chrome::{
    WindowCornerPref, set_immersive_dark_mode, set_window_border_none, set_window_corner_preference,
};
