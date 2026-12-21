# vitrum

Real-time liquid and frosted glass backdrop engine and interactive UI component toolkit for Windows.

`vitrum` captures the live desktop behind any Win32 window (with the window itself excluded via Windows 11 24H2 `IDisplayGraphicsCaptureSession`, keeping windows visible in screenshots and recordings), runs a 5-level Dual-Kawase GPU blur pyramid + custom single-pass HLSL refraction & frost shader, and presents behind your app's UI via DirectComposition's lower target (`topmost = false`).

## Performance

Measured on Windows 11 24H2 (`cargo +stable run --release --example bench_glass`, 1280×720 Frosted + 2 active refractive lenses, `CaptureMode::Session`):

- **Performance tier**: `p50 = 2.21 ms` | `gpu = 1.65 ms` | **239 FPS headroom**
- **Balanced tier**: `p50 = 2.22 ms` | `gpu = 1.39 ms` | **296 FPS headroom**
- **Ultra tier**: `p50 = 1.73 ms` | `gpu = 1.37 ms` | **348 FPS headroom**
- **Startup shaders**: build-time precompiled DXBC bytecode (`build.rs`) eliminating runtime `D3DCompile` stalls
- **Presentation & alignment**: waitable DXGI swap chains + `Present1` dirty rects, `DWMWA_EXTENDED_FRAME_BOUNDS` visible-edge alignment, hardware `D3D11_QUERY_TIMESTAMP` telemetry
- **Idle / occluded cost**: `0 GPU frames` (visibility, DWM cloak, and Z-order occlusion skipping + `IDXGIDevice3::Trim()` VRAM release + `MinUpdateInterval` WGC pacing + monitor-keyed capture deduplication via `CapturePoolRegistry`)

## Highlights

- **Framework-agnostic**: attaches to any Win32 `HWND` via `HasRawHwnd` / `Hwnd` (`gpui`, `winit`, Tauri, or raw Win32).
- **Border-free, screenshot-safe capture**: `IDisplayGraphicsCaptureSession::SetWindowExclusionList` on Windows 11 24H2+ with automatic RAII `WDA_EXCLUDEFROMCAPTURE` fallback.
- **Custom single-pass HLSL glass shader**:
  - Circular & continuous-curvature **Squircle** (superellipse) SDF geometry + soft analytical drop shadows.
  - Physical **Snell's-law rim refraction**, **RGB chromatic dispersion**, **Schlick Fresnel grazing reflection**, and **Beer-Lambert volumetric bevel absorption**.
  - 5-level **Dual-Kawase** blur pyramid with `QualityTier::{Performance, Balanced, Ultra}` resolution scaling + zero-banding interleaved-gradient micro-grain.
  - Directional rim lighting + interactive **cursor specular sheen** + inner edge glow.
  - Up to **8 spring-animated refractive `Lens` pills** composited in the same single pass.
- **Windows 11 Native Integration, HDR & Resilience**: `SystemGlassPrefs` (live theme, transparency, high-contrast, animations, DWM accent), per-monitor HDR10 luminance via `IDXGIOutput6` + ACES/Reinhard tone mapping, DWM corner preference (`Win11` rounding) & immersive dark frame helpers, Oklab perceptual interpolation, WCAG 2.1 adaptive foreground text palette, Per-Monitor DPI helpers, `GlassTheme` bundles, and DXGI device-lost recovery.
- **39 Interactive Liquid Glass UI Components + `GlassScene` & Layout Helpers** (`vitrum::components`, `vitrum::layout_stack`, `vitrum::ShortcutRegistry`):
  - **Core Controls**: `GlassButton`, `GlassSegmentedTabs`, `GlassSwitch`, `GlassSlider`, `GlassRangeSlider`, `GlassStepper`, `GlassPillInput`, `GlassSearchPill`, `GlassColorSwatch`, `GlassBadge`, `GlassChipGroup`, `GlassProgress`, `GlassGauge`.
  - **Navigation & Chrome**: `GlassTitleBar`, `GlassDock`, `GlassNavbar`, `GlassSidebar`, `GlassTabStrip`, `GlassStatusBar`, `GlassSheetTabs`, `GlassBreadcrumb`, `GlassCommandBar`, `GlassSplitPane`.
  - **Overlays & Menus**: `GlassModal`, `GlassDrawer`, `GlassPopover`, `GlassContextBar`, `GlassRadialMenu`, `GlassTooltip`, `GlassToast`, `GlassNotificationStack`, `GlassVolumeHud`.
  - **Cards, Media & Scene**: `GlassCard`, `GlassMediaCard`, `GlassAvatarRing`, `GlassAccordion`, `GlassCarousel`, `GlassTimeline`, `GlassFab`, `GlassScene`.

## Quick Start

```rust
use vitrum::{GlassEngine, GlassPreset, GlassTheme, Hwnd, LensSpec, PowerPolicy};

let engine = GlassEngine::start(PowerPolicy::default());
let hwnd = Hwnd::new(raw_hwnd as isize).unwrap();
let theme = GlassTheme::dark_frosted();

engine.attach(hwnd, theme.to_options());
engine.set_vibrancy(theme.vibrancy);
engine.transition_preset(GlassPreset::Liquid);
engine.set_lens(hwnd, 0, Some(LensSpec::capsule(24.0, 24.0, 140.0, 40.0)));

let reading = engine.backdrop_reading(hwnd);
let palette = theme.palette_for(reading);
println!("luma={:.2}, contrast={:.1}", reading.luma, palette.contrast_ratio);
```

## Presets

| Preset | Frost | Tint | Refraction | Dispersion | Tone |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `Liquid` | 0.14 | 0.22 | 0.72 | 0.42 | Dark |
| `Frosted` | 0.72 | 0.32 | 0.38 | 0.18 | Dark |
| `Crystal` | 0.04 | 0.08 | 0.85 | 0.55 | Auto |
| `Obsidian` | 0.55 | 0.62 | 0.30 | 0.12 | Dark |
| `Acrylic` | 0.82 | 0.44 | 0.12 | 0.04 | Dark |
| `LightFrost` | 0.68 | 0.34 | 0.42 | 0.22 | Light |
| `VisionGlass` | 0.26 | 0.24 | 0.78 | 0.48 | Auto |
| `MidnightSmoke` | 0.48 | 0.72 | 0.28 | 0.14 | Dark |
| `Aurora` | 0.34 | 0.28 | 0.68 | 0.58 | Dark |
| `WarmAmber` | 0.62 | 0.34 | 0.36 | 0.20 | Dark |

## Verification & Benchmarks

```powershell
cargo run --example m1_capture_verify      # Window-excluded red/green backdrop readback
cargo run --example m2_blur_present_verify # Dual-Kawase blur + DirectComposition present
cargo run --example m3_glass_showcase      # Liquid/Frosted/LightFrost + animated lens
cargo run --example m4_engine_verify       # GlassEngine background runtime + luma + metrics
cargo run --example m10_full_showcase      # Live showcase combining GlassEngine, Theme & UI Scene
cargo run --release --example bench_glass  # 1280x720 GPU frame-time benchmark
```

## License

MIT — see [LICENSE](LICENSE).
