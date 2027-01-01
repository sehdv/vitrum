# Notes for the later pull requests

Each becomes its own change, branched from the previous one. Facts below were read in the code or in the named source.

Rules learnt so far: in-crate GPU tests live in src/tests/selfcheck_*.rs behind a #[path] line; a new src module needs a line in ci.yml; tests never list every field of a public struct; GlassConstants::build keeps its signature, extra data goes through with_* methods; README claims land after the code they describe.

## 2 liquid shapes
- Smooth union of neighbouring lenses: smin(a, b, k): h = clamp(0.5 + 0.5(b - a)/k, 0, 1); lerp(b, a, h) - k h (1 - h). Never smin against the seed value; take the normal from the merged field. k = 0 keeps today's image. (liquidglass.shayxo.dev/research/optical-model)
- Lenses are circular only (sdf_box power 2.0 in the lens loop); LensSpec has one corner_radius.
- Materialize: one factor scales shift, blur, tint and highlights together; at 0 the glass equals the backdrop.
- Progressive blur: the pyramid returns only level 0 (src/blur.rs run); a gradient needs a second sampled level or a clarity ramp.

## 3 motion
- Momentum: velocity * rate^ms, rate 0.998 normal, 0.99 fast; projection = v/1000 * rate / (1 - rate). (preetsuthar.me/writing/the-maths-of-ios-scrolling)
- Spring1D and SpringRect exist (src/spring.rs); easing has 5 curves (src/easing.rs). No gesture, inertia, keyframe or stagger code exists.

## 4 keyboard and focus
- Keys reach only GlassCommandBar.on_key and GlassPillInput; there is no focus order. ShortcutRegistry (src/keybind.rs) has KeyCode and Modifiers to reuse.

## 5 accessibility
- accesskit_windows SubclassingAdapter::new must run on the window's thread before the window is first shown, and panics if it is visible; so the application creates it. Decide between a dependency behind a cargo feature and a plain tree the application forwards.
- effective_look_for_prefs (src/system_prefs.rs) is the one place that flattens looks.

## 6 backdrop sources
- Only MonitorCapture feeds GlassRenderer. The shader needs one SRV plus a uv rect, so an image or app texture can use the same path.

## 7 integrations
- HasRawHwnd (src/interop.rs) covers integers, pointers and HWND; raw-window-handle is not a dependency. No extern "C" exists.

## 8 components
- Absent by file name: dropdown menu, menubar, combobox, table, scroll area, text area, code input, spinner, toggle group. They follow GlassButton (new, on_pointer, step, lens_spec) and need units 3 and 4.

## 9 effects
- time_secs reaches the shader (tint_rgb_and_time.w) and is unused. Animated effects must keep the engine idle when they are off, and stop when animations are disabled in system preferences.

## Known faults outside this change
- window_uv_rect stretches the crop over the whole window when a window is partly off the monitor.
- LookTransition::transition_to restarts on every call when the target holds NaN.
- TransitionGlobalLook starts from the default look when no global look is set (src/engine.rs:564).
- Lenses are lost when a window changes monitor or its renderer is rebuilt: ManagedWindow keeps the options but not the lens bank (src/engine.rs:305, :327).
