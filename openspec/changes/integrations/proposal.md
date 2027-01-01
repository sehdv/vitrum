# Integrations

## Why
vitrum works with any window handle, but an app has to dig the handle out itself, and apps not written in Rust cannot use it.

## What changes
- Optional feature `raw-window-handle`: any window type that implements `HasWindowHandle` (winit, tao, Tauri, eframe, SDL, Slint) works with `HasRawHwnd`.
- New crate `vitrum-capi`: a DLL with a C interface, a C header and a C# file, plus a small example for each.

## Not in this change
- Components, keyboard and accessibility over the C interface; a NuGet package.
