# vitrum

Real-time liquid and frosted glass backdrop engine and interactive UI component toolkit for Windows.

`vitrum` captures the live desktop behind any Win32 window (with the window itself excluded via Windows 11 24H2 `IDisplayGraphicsCaptureSession`, keeping windows visible in screenshots and recordings), runs a 5-level Dual-Kawase GPU blur pyramid + custom single-pass HLSL refraction & frost shader, and presents behind your app's UI via DirectComposition's lower target (`topmost = false`).

## Performance

Measured on Windows 11 24H2 (`cargo run --release --example bench_glass`, 1280×720 Frosted + 2 active refractive lenses, `CaptureMode::Session`):

- **Median frame time (p50)**: `2.45 ms` (`2449 µs`)
- **Mean frame time**: `3.51 ms` (**285 FPS headroom**)
- **Backdrop luma readback**: `64 bytes` (`4×4` deepest blur mip)
- **Idle / occluded cost**: `0 GPU frames` (automatic visibility, DWM cloak, and Z-order occlusion skipping + `MinUpdateInterval` WGC pacing + process-wide DXBC bytecode cache)

## Highlights

- **Framework-agnostic**: attaches to any Win32 `HWND` (`gpui`, `winit`, Tauri, or raw Win32).
- **Border-free, screenshot-safe capture**: `IDisplayGraphicsCaptureSession::SetWindowExclusionList` on Windows 11 24H2+ with automatic RAII `WDA_EXCLUDEFROMCAPTURE` fallback.
- **Custom single-pass HLSL glass shader**:
  - Circular & continuous-curvature **Squircle** (superellipse) SDF geometry + soft analytical drop shadows.
  - Physical **Snell's-law rim refraction** and **RGB chromatic dispersion**.
  - 5-level **Dual-Kawase** blur pyramid with adaptive pass scaling (`0..5` passes) + zero-banding interleaved-gradient micro-grain.
  - Directional Fresnel rim lighting + interactive **cursor specular sheen**.
  - Up to **8 spring-animated refractive `Lens` pills** composited in the same single pass.
- **Balanced Dark, Light & Auto tones**: tuned light-mode translucency (no opaque white washout), 64-byte hysteresis luma tracker, wallpaper-adaptive **vibrancy**, and **WCAG 2.1 adaptive foreground text palette**.
- **12 Interactive Liquid Glass UI Components** (`vitrum::components`):
  - `GlassButton`, `GlassSegmentedTabs`, `GlassSwitch`, `GlassSlider`, `GlassDock`, `GlassNavbar`, `GlassCard`, `GlassSearchPill`, `GlassToast`, `GlassPopover`, `GlassTooltip`, `GlassBadge`, and `GlassScene`.

## Quick Start

```rust
use vitrum::{GlassEngine, GlassOptions, GlassPreset, Hwnd, LensSpec, PowerPolicy};

let engine = GlassEngine::start(PowerPolicy::default());
let hwnd = Hwnd::new(raw_hwnd as isize).unwrap();

engine.attach(hwnd, GlassOptions::default());
engine.set_preset(GlassPreset::Frosted);
engine.set_lens(hwnd, 0, Some(LensSpec::capsule(24.0, 24.0, 140.0, 40.0)));

let reading = engine.backdrop_reading(hwnd);
println!("luma={:.2}, prefers_light_ui={}", reading.luma, reading.prefers_light_ui);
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

## Verification Examples

```powershell
cargo run --example m1_capture_verify      # Window-excluded red/green backdrop readback
cargo run --example m2_blur_present_verify # Dual-Kawase blur + DirectComposition present
cargo run --example m3_glass_showcase      # Liquid/Frosted/LightFrost + animated lens
cargo run --example m4_engine_verify       # GlassEngine background runtime + luma + metrics
cargo run --release --example bench_glass  # 1280x720 GPU frame-time benchmark
```

## License

MIT — see [LICENSE](LICENSE).
