#ifndef VITRUM_H
#define VITRUM_H

/* Made from the source by tests/selfcheck_bindings.rs. Do not edit. */

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

/**
 * The result of a call. Anything but `Ok` means the call did nothing.
 */
enum VitrumResult
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : int32_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  /**
   * Done.
   */
  VITRUM_RESULT_OK = 0,
  /**
   * A required pointer was null.
   */
  VITRUM_RESULT_NULL = 1,
  /**
   * The window handle was null.
   */
  VITRUM_RESULT_BAD_WINDOW = 2,
  /**
   * The name is unknown or not UTF-8.
   */
  VITRUM_RESULT_UNKNOWN_NAME = 3,
  /**
   * A struct has a size this version does not know.
   */
  VITRUM_RESULT_BAD_SIZE = 4,
  /**
   * A value is out of range.
   */
  VITRUM_RESULT_BAD_VALUE = 5,
  /**
   * The library failed internally.
   */
  VITRUM_RESULT_PANIC = 6,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum VitrumResult VitrumResult;
#else
typedef int32_t VitrumResult;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * What the engine does with a window.
 */
typedef enum VitrumWindowStatus {
  /**
   * Not attached, or the engine has not taken the attach yet.
   */
  VITRUM_WINDOW_STATUS_NOT_ATTACHED = 0,
  /**
   * Drawing glass.
   */
  VITRUM_WINDOW_STATUS_RUNNING = 1,
  /**
   * Paused while the window cannot be seen.
   */
  VITRUM_WINDOW_STATUS_PAUSED = 2,
  /**
   * Recovering after a lost device or a monitor change.
   */
  VITRUM_WINDOW_STATUS_RECOVERING = 3,
  /**
   * Failed and detached.
   */
  VITRUM_WINDOW_STATUS_FALLBACK = 4,
} VitrumWindowStatus;

/**
 * How the glass adapts to the backdrop, for [`VitrumLook::tone`].
 */
enum VitrumTone
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint32_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  VITRUM_TONE_DARK = 0,
  VITRUM_TONE_LIGHT = 1,
  VITRUM_TONE_AUTO = 2,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum VitrumTone VitrumTone;
#else
typedef uint32_t VitrumTone;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * The relief pressed into the glass, for [`VitrumLook::pattern`].
 */
enum VitrumPattern
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint32_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  VITRUM_PATTERN_SMOOTH = 0,
  VITRUM_PATTERN_FLUTED = 1,
  VITRUM_PATTERN_REEDED = 2,
  VITRUM_PATTERN_CROSS_REEDED = 3,
  VITRUM_PATTERN_PRISMATIC = 4,
  VITRUM_PATTERN_DIAMOND = 5,
  VITRUM_PATTERN_HAMMERED = 6,
  VITRUM_PATTERN_PEBBLED = 7,
  VITRUM_PATTERN_SEEDED = 8,
  VITRUM_PATTERN_RAIN = 9,
  VITRUM_PATTERN_ANTIQUE = 10,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum VitrumPattern VitrumPattern;
#else
typedef uint32_t VitrumPattern;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * The kind of a [`VitrumShape`].
 */
enum VitrumShapeKind
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint32_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  /**
   * The whole window; `x`, `y`, `width` and `height` are ignored.
   */
  VITRUM_SHAPE_KIND_FULL_WINDOW = 0,
  VITRUM_SHAPE_KIND_ROUNDED_RECT = 1,
  /**
   * A pill; `corner_radius` and `squircle_power` are ignored.
   */
  VITRUM_SHAPE_KIND_CAPSULE = 2,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum VitrumShapeKind VitrumShapeKind;
#else
typedef uint32_t VitrumShapeKind;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * The blur quality, for [`VitrumOptions::quality`].
 */
enum VitrumQuality
#if defined(__cplusplus) || __STDC_VERSION__ >= 202311L
  : uint32_t
#endif // defined(__cplusplus) || __STDC_VERSION__ >= 202311L
 {
  VITRUM_QUALITY_PERFORMANCE = 0,
  VITRUM_QUALITY_BALANCED = 1,
  VITRUM_QUALITY_ULTRA = 2,
};
#ifndef __cplusplus
#if __STDC_VERSION__ >= 202311L
typedef enum VitrumQuality VitrumQuality;
#else
typedef uint32_t VitrumQuality;
#endif // __STDC_VERSION__ >= 202311L
#endif // __cplusplus

/**
 * A running engine. C only holds pointers to it.
 */
typedef struct VitrumEngine VitrumEngine;

/**
 * The optical values of the glass, as `LookParams`.
 */
typedef struct VitrumLook {
  uint32_t size;
  float frost;
  float tint;
  float refraction;
  float dispersion;
  float saturation;
  float rim_light;
  float grain;
  /**
   * Not 0: use `tint_color` instead of the tone's colour.
   */
  uint32_t has_tint_color;
  float tint_color[3];
  /**
   * A [`VitrumTone`].
   */
  uint32_t tone;
  /**
   * A [`VitrumPattern`].
   */
  uint32_t pattern;
  float pattern_scale;
  float pattern_depth;
  float pattern_angle;
} VitrumLook;

/**
 * Where the glass sits in its window.
 */
typedef struct VitrumShape {
  uint32_t size;
  /**
   * A [`VitrumShapeKind`].
   */
  uint32_t kind;
  float x;
  float y;
  float width;
  float height;
  float corner_radius;
  /**
   * 0 for circular corners, else the squircle exponent.
   */
  float squircle_power;
} VitrumShape;

/**
 * A floating lens, as `LensSpec`.
 */
typedef struct VitrumLens {
  uint32_t size;
  float x;
  float y;
  float width;
  float height;
  float corner_radius;
  float opacity;
  float refraction_boost;
  float rim_boost;
  float tint_rgba[4];
} VitrumLens;

/**
 * Everything about one window's glass.
 */
typedef struct VitrumOptions {
  uint32_t size;
  float cursor_sheen;
  /**
   * Null for the default look.
   */
  const struct VitrumLook *look;
  /**
   * Null for the default shape.
   */
  const struct VitrumShape *shape;
  float shadow_opacity;
  float shadow_blur;
  float shadow_offset_y;
  /**
   * A [`VitrumQuality`].
   */
  uint32_t quality;
} VitrumOptions;

#ifdef __cplusplus
extern "C" {
#endif // __cplusplus

/**
 * The version of this interface.
 *
 * # Safety
 * Always safe to call.
 */
uint32_t vitrum_abi_version(void);

/**
 * Starts an engine and writes it to `out`. Free it with [`vitrum_engine_free`].
 *
 * # Safety
 * `out` is null or valid for writing one pointer.
 */
VitrumResult vitrum_engine_start(struct VitrumEngine **out);

/**
 * Stops the engine and frees it. Null is ignored.
 *
 * # Safety
 * `engine` is null or from [`vitrum_engine_start`], not freed before, and not used by any
 * call during or after this one.
 */
void vitrum_engine_free(struct VitrumEngine *engine);

/**
 * Attaches glass to a window. `preset` is a name from [`vitrum_preset_name`] (any case), or
 * null for the default look.
 *
 * # Safety
 * `engine` is null or a live engine; `preset` is null or text ending in 0.
 */
VitrumResult vitrum_attach(struct VitrumEngine *engine, void *hwnd, const char *preset);

/**
 * Removes the glass from a window.
 *
 * # Safety
 * `engine` is null or a live engine.
 */
VitrumResult vitrum_detach(struct VitrumEngine *engine, void *hwnd);

/**
 * Tells the engine where the cursor is, in physical pixels from the window's corner.
 *
 * # Safety
 * `engine` is null or a live engine.
 */
VitrumResult vitrum_set_cursor(struct VitrumEngine *engine, void *hwnd, float x, float y);

/**
 * Tells the engine the cursor has left the window.
 *
 * # Safety
 * `engine` is null or a live engine.
 */
VitrumResult vitrum_clear_cursor(struct VitrumEngine *engine, void *hwnd);

/**
 * Sets how strongly the tint follows the backdrop, from 0 (off) to 1, for all windows.
 *
 * # Safety
 * `engine` is null or a live engine.
 */
VitrumResult vitrum_set_vibrancy(struct VitrumEngine *engine, float strength);

/**
 * Writes the state of a window to `out`. The engine works in the background, so a window
 * can still be `NotAttached` right after [`vitrum_attach`].
 *
 * # Safety
 * `engine` is null or a live engine; `out` is null or valid for writing one status.
 */
VitrumResult vitrum_window_status(struct VitrumEngine *engine,
                                  void *hwnd,
                                  enum VitrumWindowStatus *out);

/**
 * How many presets there are.
 *
 * # Safety
 * Always safe to call.
 */
uint32_t vitrum_preset_count(void);

/**
 * The name of preset `index`, or null when out of range. The text is static: do not free it.
 *
 * # Safety
 * Always safe to call.
 */
const char *vitrum_preset_name(uint32_t index);

/**
 * Writes the default look.
 *
 * # Safety
 * `out` is null or valid for writing `size` bytes (or one `VitrumLook`, if that is less).
 */
VitrumResult vitrum_look_init(struct VitrumLook *out, uint32_t size);

/**
 * Writes the look of the preset called `name` (any case).
 *
 * # Safety
 * `name` is null or text ending in 0; `out` is null or valid for writing `size` bytes (or
 * one `VitrumLook`, if that is less).
 */
VitrumResult vitrum_look_preset(const char *name, struct VitrumLook *out, uint32_t size);

/**
 * Writes the default shape: the whole window.
 *
 * # Safety
 * `out` is null or valid for writing `size` bytes (or one `VitrumShape`, if that is less).
 */
VitrumResult vitrum_shape_init(struct VitrumShape *out, uint32_t size);

/**
 * Writes a clear lens of one pixel; set its place and size.
 *
 * # Safety
 * `out` is null or valid for writing `size` bytes (or one `VitrumLens`, if that is less).
 */
VitrumResult vitrum_lens_init(struct VitrumLens *out, uint32_t size);

/**
 * Writes the default options, with a null look and shape.
 *
 * # Safety
 * `out` is null or valid for writing `size` bytes (or one `VitrumOptions`, if that is less).
 */
VitrumResult vitrum_options_init(struct VitrumOptions *out, uint32_t size);

/**
 * Changes the look of all windows, smoothly if `animate` is not 0.
 *
 * # Safety
 * `engine` is null or a live engine; `look` is as in [`read_look`].
 */
VitrumResult vitrum_set_look(struct VitrumEngine *engine,
                             const struct VitrumLook *look,
                             uint32_t animate);

/**
 * Attaches glass to a window with its own look, shape and shadow.
 *
 * # Safety
 * `engine` is null or a live engine; `options` is as in [`read_options`].
 */
VitrumResult vitrum_attach_with(struct VitrumEngine *engine,
                                void *hwnd,
                                const struct VitrumOptions *options);

/**
 * Changes all options of an attached window.
 *
 * # Safety
 * `engine` is null or a live engine; `options` is as in [`read_options`].
 */
VitrumResult vitrum_set_window_options(struct VitrumEngine *engine,
                                       void *hwnd,
                                       const struct VitrumOptions *options);

/**
 * Puts a lens in `slot` (below 16) of a window, or removes it if `lens` is null. It moves
 * smoothly if `animate` is not 0, else at once.
 *
 * # Safety
 * `engine` is null or a live engine; `lens` is as in [`read_lens`].
 */
VitrumResult vitrum_set_lens(struct VitrumEngine *engine,
                             void *hwnd,
                             uint32_t slot,
                             const struct VitrumLens *lens,
                             uint32_t animate);

#ifdef __cplusplus
}  // extern "C"
#endif  // __cplusplus

#endif  /* VITRUM_H */
