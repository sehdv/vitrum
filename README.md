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
  - Physical **Snell's-law rim refraction** that bends outward, pulling the surroundings into the rim, **RGB chromatic dispersion**, **Schlick Fresnel grazing reflection**, and **Beer-Lambert volumetric bevel absorption**.
  - 5-level **Dual-Kawase** blur pyramid with `QualityTier::{Performance, Balanced, Ultra}` resolution scaling + zero-banding interleaved-gradient micro-grain.
  - Directional rim lighting + interactive **cursor specular sheen** + inner edge glow.
  - Ten **textured surfaces** (`GlassPattern`: fluted, reeded, cross-reeded, prismatic, diamond, hammered, pebbled, seeded, rain, antique) on the pane; lenses stay smooth.
  - Up to **16 spring-animated refractive `Lens` pills** composited in the same single pass.
  - **Liquid shapes** (`GlassEngine::set_liquid` with `LiquidParams`): lenses that flow together when they come close, squircle lenses, a radius for each corner of the pane, a frost gradient (`FrostFade`) and a fade of the whole glass (`presence`). `cargo run --example m11_liquid` shows them.
  - **Moving light on the glass** (`GlassEngine::set_effects` with `GlassEffects`): a thin film with the colours of a soap bubble, light as on the floor of a pool, and grain that changes like film stock. Five ready-made sets (`PEARL`, `SOAP_FILM`, `OIL_SLICK`, `POOL`, `FILM_GRAIN`); at speed 0 film and water stand still and cost no redraw, while grain always moves where the look has grain. `cargo run --example m12_effects` shows them.
- **Motion**: touch-like movement without a UI framework: `Momentum` (flick, glide and stop), `rubber_band`, `VelocityTracker`, `Scroller` (one scrolling axis with drag, wheel and bounce), `PressDeform` (a lens that leans towards the touch), and `Keyframes` with `stagger_delay`. Buttons and the carousel use them.
- **Windows 11 Native Integration, HDR & Resilience**: `SystemGlassPrefs` (live theme, transparency, high-contrast, animations, DWM accent), per-monitor HDR10 luminance via `IDXGIOutput6` + ACES/Reinhard tone mapping, DWM corner preference (`Win11` rounding) & immersive dark frame helpers, Oklab perceptual interpolation, WCAG 2.1 adaptive foreground text palette, Per-Monitor DPI helpers, `GlassTheme` bundles, and DXGI device-lost recovery.
- **From C, C# and other languages**: the `vitrum-capi` crate builds a DLL with a C header (`crates/vitrum-capi/include/vitrum.h`) and a C# file, with looks, shapes, lenses, liquid corners and effects. Programs to copy from are in `examples/c` and `examples/csharp`.
- **Any Rust window**: with the feature `raw-window-handle`, glass attaches to every window type that implements `HasWindowHandle` (winit, tao and others).
- **Keyboard control**: `on_key(KeyCode)` on the controls that react to a pointer, with the keys users know from Windows. `FocusManager` keeps the Tab order, moves by arrow keys and draws the focus ring.
- **Glass over pictures and your own drawing**: the backdrop can be a picture (`BackdropImage`, from pixels, a file or the desktop wallpaper) or the app's own Direct3D 11 texture (`GlassRenderer::attach_texture`) in place of the captured screen. `GlassEngine::set_fallback_image` keeps the glass where Windows allows no capture. `cargo run --example m14_picture` shows it.
- **Reacts to what lies behind it**: `GlassEngine::set_watch` tells when an area behind a window changes and when it has come to rest. `set_calm` lets the glass follow a busy backdrop slowly or hold its picture. `set_grid` with `BackdropGrid` gives brightness, colour and unrest in 16 x 9 cells, the ink that reads best on an area, and the calmest spot for a label. All of it is off until asked for. `cargo run --example m15_sense` shows it.
- **Accessibility**: the glass follows the Windows settings unless `GlassEngine::set_follow_system_prefs(false)` is called: solid panes with transparency off or in high contrast, no movement with animations off. Every control describes itself to screen readers (`Accessible`), and `AccessWindow` offers an `AccessTree` of them through UI Automation (AccessKit). `cargo run --example m13_access` shows it.
- **73 Interactive Liquid Glass UI Components + `GlassScene` & Layout Helpers** (`vitrum::components`, `vitrum::layout_stack`, `vitrum::ShortcutRegistry`):
  - **Core Controls**: `GlassButton`, `GlassSegmentedTabs`, `GlassSwitch`, `GlassSlider`, `GlassRangeSlider`, `GlassStepper`, `GlassPillInput`, `GlassSearchPill`, `GlassColorSwatch`, `GlassBadge`, `GlassChipGroup`, `GlassProgress`, `GlassGauge`, `GlassCheckbox`, `GlassRadioGroup`, `GlassSelect`, `GlassTagInput`, `GlassDial`, `GlassRating`, `GlassCompareSlider`, `GlassContrastSlider`, `GlassToggleGroup`, `GlassCodeInput`, `GlassCombobox`, `GlassTextArea`, `GlassSpinner`. Text fields share `TextEdit`: caret, selection, undo and clipboard.
  - **Navigation & Chrome**: `GlassTitleBar`, `GlassDock`, `GlassNavbar`, `GlassSidebar`, `GlassTabStrip`, `GlassStatusBar`, `GlassSheetTabs`, `GlassBreadcrumb`, `GlassCommandBar`, `GlassSplitPane`, `GlassFloatingToolbar`, `GlassPagination`, `GlassTreeRow`, `GlassMenuBar`.
  - **Overlays & Menus**: `GlassModal`, `GlassDrawer`, `GlassPopover`, `GlassContextBar`, `GlassRadialMenu`, `GlassTooltip`, `GlassToast`, `GlassNotificationStack`, `GlassVolumeHud`, `GlassActionSheet`, `GlassBottomSheet`, `GlassAlertBanner`, `GlassSpotlight`, `GlassMenu` (with submenus).
  - **Cards, Media & Scene**: `GlassCard`, `GlassMediaCard`, `GlassAvatarRing`, `GlassAccordion`, `GlassCarousel`, `GlassTimeline`, `GlassFab`, `GlassCalendarPill`, `GlassChatBubble`, `GlassEmptyState`, `GlassKeycap`, `GlassMetricTile`, `GlassMiniPlayer`, `GlassShimmer`, `GlassStatPill`, `GlassStatusPill`, `GlassWaveform`, `GlassScrollArea`, `GlassTable`, `GlassScene`.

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

| Preset | Frost | Tint | Refraction | Dispersion | Tone | Pattern |
| :--- | :---: | :---: | :---: | :---: | :--- | :--- |
| `Liquid` | 0.14 | 0.22 | 0.72 | 0.42 | Dark | Smooth |
| `Frosted` | 0.72 | 0.32 | 0.38 | 0.18 | Dark | Smooth |
| `Crystal` | 0.04 | 0.08 | 0.85 | 0.55 | Auto | Smooth |
| `Obsidian` | 0.55 | 0.62 | 0.30 | 0.12 | Dark | Smooth |
| `Acrylic` | 0.82 | 0.44 | 0.12 | 0.04 | Dark | Smooth |
| `LightFrost` | 0.68 | 0.34 | 0.42 | 0.22 | Light | Smooth |
| `VisionGlass` | 0.26 | 0.24 | 0.78 | 0.48 | Auto | Smooth |
| `MidnightSmoke` | 0.48 | 0.72 | 0.28 | 0.14 | Dark | Smooth |
| `Aurora` | 0.34 | 0.28 | 0.68 | 0.58 | Dark | Smooth |
| `WarmAmber` | 0.62 | 0.34 | 0.36 | 0.20 | Dark | Smooth |
| `Fluted` | 0.18 | 0.16 | 0.60 | 0.20 | Auto | Fluted |
| `Reeded` | 0.10 | 0.14 | 0.55 | 0.24 | Auto | Reeded |
| `CrossReeded` | 0.16 | 0.16 | 0.50 | 0.18 | Auto | CrossReeded |
| `Prismatic` | 0.04 | 0.10 | 0.70 | 0.60 | Auto | Prismatic |
| `Diamond` | 0.06 | 0.12 | 0.62 | 0.36 | Auto | Diamond |
| `Hammered` | 0.14 | 0.18 | 0.55 | 0.20 | Auto | Hammered |
| `Pebbled` | 0.28 | 0.22 | 0.45 | 0.14 | Auto | Pebbled |
| `Seeded` | 0.04 | 0.10 | 0.60 | 0.22 | Auto | Seeded |
| `Rain` | 0.12 | 0.16 | 0.55 | 0.20 | Auto | Rain |
| `Antique` | 0.03 | 0.10 | 0.50 | 0.16 | Auto | Antique |
| `Opal` | 0.90 | 0.46 | 0.20 | 0.06 | Light | Smooth |
| `SeaGlass` | 0.66 | 0.50 | 0.34 | 0.12 | Auto | Smooth |
| `Cobalt` | 0.10 | 0.58 | 0.66 | 0.34 | Dark | Smooth |

Any look can carry a relief. `scale_px` is the size of one pattern period in physical pixels (`4..=400`), `depth` runs from `0.0` (flat) to `1.0`, and `angle_deg` rotates the pattern. High contrast or disabled transparency forces flat glass when a look goes through `effective_look_for_prefs`.

```rust
use vitrum::{GlassPattern, GlassPreset, LookParams, SurfaceRelief};

let mut look = LookParams::from_preset(GlassPreset::Crystal);
look.surface = SurfaceRelief::new(GlassPattern::Fluted, 28.0, 0.7, 45.0);
engine.set_look(look);
```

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
