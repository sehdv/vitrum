# vitrum

Real-time liquid and frosted glass backdrop engine for Windows.

`vitrum` captures the live desktop behind a window (with the window itself excluded from capture), blurs and refracts it with a custom D3D11 HLSL shader, and presents the result behind the application's UI via DirectComposition.

## Architecture

- **Framework-agnostic**: attaches to any Win32 `HWND` (works with GPUI, `winit`, Tauri, or plain Win32).
- **Capture**: Windows Graphics Capture (WGC) with per-session window exclusion on Windows 11 24H2+ (keeping windows visible in screenshots and recordings), with DXGI Desktop Duplication + `WDA_EXCLUDEFROMCAPTURE` fallback.
- **Rendering**: D3D11 mip/blur pyramid + custom signed-distance refraction & frost pixel shader presented on the lower DirectComposition target (`topmost = false`), leaving the upper target (`topmost = true`) for the host UI.

## Milestones

- **M1 — Capture**: Monitor capture with self-window exclusion and red/green backdrop verification.
- **M2 — Present & Blur**: D3D11 blur pipeline and lower-target DirectComposition presentation behind a transparent window.
- **M3 — Glass Shader**: Custom HLSL liquid and frosted glass shader (SDF rounded geometry, Snell refraction, dispersion, rim lighting, adaptive dark/light tint).
- **M4 — Cost Control**: Occlusion/visibility skipping, foreground/background/battery frame-rate caps, and backdrop luma readback.

## License

MIT — see [LICENSE](LICENSE).
