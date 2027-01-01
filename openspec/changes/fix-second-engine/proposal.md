# A second engine crashes the app

## Why
Each engine thread sets up WinRT for itself (`ensure_winrt_initialized`, src/wgc.rs). When the last such thread ends, Windows takes the multithreaded apartment down and unloads what lives in it, while the `windows` crate still holds its cached factories. The next engine calls into the unloaded code and the app dies with an access violation (0xc0000005) in `GraphicsCaptureSession::IsSupported`.

## What Changes
- The first capture keeps the multithreaded apartment alive for the rest of the process.

## Capabilities
### New Capabilities
- `engine-restart`: an app can stop an engine and start another.

## Impact
src/wgc.rs. No public API change.
