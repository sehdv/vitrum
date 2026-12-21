# Changelog

All notable milestones implemented in `vitrum` on Windows.

## Milestones 1–10: Core Engine & Component Suite

- **Capture & Readback (M1)**: Windows Graphics Capture (`MonitorCapture`) with per-session HWND exclusion (`IDisplayGraphicsCaptureSession` on Windows 11 24H2+ with `WDA_EXCLUDEFROMCAPTURE` fallback) and D3D11 staging readback.
- **DirectComposition Blur Pipeline (M2)**: Dual-pass Kawase mip pyramid down/upsampling and DirectComposition visual presentation (`DirectCompPresenter`).
- **Liquid & Frosted Shader (M3)**: Single-pass SDF rounded/squircle geometry (`CornerStyle::Squircle`), Snell refraction, RGB dispersion, micro-grain, cursor sheen, and 6 initial presets.
- **Cost & Adaptive Optics (M4–M5)**: Battery/AC frame pacing, occlusion culling, monitor-change tracking, async background `GlassEngine`, OKLab color math, WCAG adaptive palette, and backdrop luma smoothing.
- **UI Widget Suite & Tooling (M6–M10)**: 39 stateful glass component specs (`vitrum::components`), `PresetRegistry`, keybinds, spring physics, hit-testing, BMP snapshot capture, and full showcase examples (`m10_full_showcase`).

## Milestone 11: Performance, Alignment & Shader Precompilation

- Visible window frame alignment via `DWMWA_EXTENDED_FRAME_BOUNDS` (`frame_bounds.rs`), removing phantom DWM resize borders from UV alignment.
- Waitable DXGI swap chains (`SetMaximumFrameLatency(1)`) and dirty-rect `Present1` presentation (`dcomp.rs`).
- Idle `IDXGIDevice3::Trim()` VRAM release (`d3d.rs`) and hardware `D3D11_QUERY_TIMESTAMP` GPU frame timer (`gpu_timer.rs`).
- Quality tiers (`QualityTier::{Performance, Balanced, Ultra}`, `quality.rs`) and build-time DXBC shader precompilation (`build.rs`, `hlsl_sources.rs`).

## Milestone 12: PBR Liquid Optics & Curated Presets

- Schlick Fresnel reflection, IOR-to-$F_0$ conversion, and Beer-Lambert exponential absorption math (`optics.rs`).
- Upgraded `VITRUM_GLASS_PS_HLSL` with grazing Fresnel highlight boost, volumetric bevel absorption, and inner edge glow on both main glass and lens stack.
- 4 new curated presets (`VisionGlass`, `MidnightSmoke`, `Aurora`, `WarmAmber`), expanding built-ins to 10.

## Milestone 13: Windows Native Theme, HDR & Documentation Polish

- Live Windows Personalization & accessibility queries (`system_prefs.rs`) with automatic high-contrast and transparency-disabled adaptation.
- Per-monitor HDR10 / Advanced Color metadata via `IDXGIOutput6::GetDesc1` (`hdr.rs`) plus ACES and Reinhard tone mapping.
- Windows 11 DWM frame chrome helpers (`win_chrome.rs`) for corner preference, immersive dark titlebar, and border removal.
- Monitor-keyed multi-window capture deduplication (`capture_pool.rs`), crate-level doctests, High-DPI / negative-coordinate integration tests, and `Cargo.toml` package metadata.
