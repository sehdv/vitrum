# Glass that respects the user's settings and speaks to screen readers

## Why
- The settings for high contrast, transparency and animations are read by query_system_glass_prefs (src/system_prefs.rs:85), but nothing outside a test calls it. An app has to know about it, call it and react to changes by itself.
- With transparency switched off a pane still shows 12 % of the sharp screen behind it. Windows itself shows a solid surface.
- Controls drawn on glass are invisible to screen readers: vitrum knows their state but tells nobody.

## What Changes
- The engine reads the settings about once a second and applies them to every window. An app can switch that off.
- Transparency off or high contrast: panes are fully solid. High contrast uses the system's window colour.
- Animations off: look changes and lens movements are immediate.
- Every control describes itself as an accessibility node. A small tree type collects the nodes of a window, and an adapter offers them to Windows through AccessKit.

## Capabilities
### New Capabilities
- `system-preferences`: the engine follows the user's display settings.
- `screen-reader-tree`: controls are visible to assistive technology.

## Impact
New dependencies accesskit 0.25 and accesskit_windows 0.35 (same windows 0.62 as ours). Panes change for users who switched transparency off: they were see-through and become solid.
