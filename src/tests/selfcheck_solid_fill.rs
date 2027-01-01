//! Checks that the flat middle of a solid pane is exactly its solid colour.

use super::*;
use crate::liquid::LiquidParams;
use crate::surface::{GlassPattern, SurfaceRelief};
use crate::system_prefs::{SystemGlassPrefs, effective_look_for_prefs, solid_backdrop_for_prefs};
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SW_SHOWNOACTIVATE, ShowWindow, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows_core::{Interface, w};

const WIDTH: i32 = 240;
const HEIGHT: i32 = 200;

/// Every preset, and hand-made looks with everything that could shade the middle.
fn looks() -> Vec<LookParams> {
    let mut looks: Vec<LookParams> = GlassPreset::ALL.map(LookParams::from_preset).into();
    for pattern in GlassPattern::ALL {
        let mut look = LookParams::from_preset(GlassPreset::Crystal);
        look.surface = SurfaceRelief::new(pattern, 13.0, 1.0, 30.0);
        look.grain = 0.25;
        look.saturation = 2.0;
        look.tint = 0.0;
        look.rim_light = 0.8;
        looks.push(look);
    }
    looks
}

#[test]
fn a_screen_pane_gets_the_options_and_look_unchanged() {
    let empty = SolidBackdrop::default();
    for look in looks() {
        for luma in [0.0, 0.4, 0.5, 1.0] {
            let options = GlassOptions {
                look,
                cursor_sheen: 1.0,
                ..GlassOptions::default()
            };
            assert_eq!(empty.pane(options, luma), (options, look.resolve(luma)));
        }
    }
}

#[test]
fn a_solid_pane_keeps_what_does_not_cover_its_colour() {
    let mut flat = SolidBackdrop::default();
    flat.set(Some([0.2, 2.0, f32::NAN]));
    for look in looks() {
        let options = GlassOptions {
            look,
            ..GlassOptions::default()
        };
        let (got, resolved) = flat.pane(options, 0.9);
        let want = look.resolve(flat.luma(0.9));
        assert_eq!(
            (resolved.tint_rgb, resolved.tint_alpha),
            ([0.2, 1.0, 0.0], 1.0)
        );
        assert_eq!((resolved.grain, got.cursor_sheen), (0.0, 0.0));
        assert_eq!(got.look.surface, SurfaceRelief::SMOOTH);
        assert_eq!(resolved.rim_light, want.rim_light);
        assert_eq!(resolved.light_weight, want.light_weight);
        assert_eq!(resolved.blur_passes, want.blur_passes);
        assert_eq!(
            (got.shape, got.shadow, got.quality),
            (options.shape, options.shadow, options.quality)
        );
    }
}

struct TestWindow(HWND);

impl TestWindow {
    fn new() -> Self {
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("vitrum-selfcheck-solid-fill"),
                WS_POPUP,
                160,
                160,
                WIDTH,
                HEIGHT,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        // SAFETY: Owned window, shown without activating.
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Self(hwnd)
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Draws and reads the back buffer as BGRA.
fn drawn(renderer: &mut GlassRenderer) -> (Vec<u8>, usize) {
    renderer.dirty = true;
    assert!(
        renderer
            .render_frame(Some(Duration::from_secs(2)))
            .expect("render")
    );
    // The flip model hands out the next buffer, so draw until all hold this picture.
    for _ in 0..3 {
        renderer.dirty = true;
        renderer.render_frame(None).expect("render");
    }
    let rtv = renderer.dcomp.backbuffer_rtv().expect("rtv").clone();
    // SAFETY: `rtv` is a live view of the swap chain's 2D back buffer.
    let buffer: ID3D11Texture2D = unsafe { rtv.GetResource() }
        .expect("resource")
        .cast()
        .expect("2D texture");
    let (width, height) = renderer.dcomp.size();
    let region = crate::types::TextureRegion {
        x: 0,
        y: 0,
        width,
        height,
    };
    let pixels = renderer
        .capture
        .readback_texture_region(&buffer, region)
        .expect("readback");
    (pixels, width as usize)
}

/// A renderer on `window` that has drawn once, or `None` without live capture.
fn live(window: &TestWindow) -> Option<GlassRenderer> {
    let hwnd = Hwnd::new(window.0.0 as isize).expect("non-null HWND");
    let options = GlassOptions {
        cursor_sheen: 1.0,
        ..GlassOptions::default()
    };
    let attached = GlassRenderer::attach(hwnd, CaptureConfig::default(), options);
    let started = attached.and_then(|mut renderer| {
        renderer.render_frame(Some(Duration::from_secs(2)))?;
        Ok(renderer)
    });
    started
        .map_err(|err| println!("SKIP: no live capture: {err}"))
        .ok()
}

/// The most that any channel in the middle of the pane is off `rgb`.
fn levels_off(renderer: &mut GlassRenderer, rgb: [f32; 3]) -> u8 {
    let (pixels, stride) = drawn(renderer);
    let [r, g, b] = rgb.map(|v| (v * 255.0).round() as u8);
    let mut worst = 0;
    for y in 90..110 {
        for x in 110..130 {
            let got = &pixels[(y * stride + x) * 4..][..4];
            for (got, want) in got.iter().zip([b, g, r, 255]) {
                worst = worst.max(got.abs_diff(want));
            }
        }
    }
    worst
}

fn unit(rgb: [u8; 3]) -> [f32; 3] {
    rgb.map(|v| f32::from(v) / 255.0)
}

const COLOURS: [[u8; 3]; 5] = [
    [0, 0, 0],
    [255, 255, 255],
    [32, 32, 32],
    [255, 250, 239],
    [200, 30, 90],
];

#[test]
fn the_middle_of_a_solid_pane_is_the_solid_colour_for_every_look() {
    let window = TestWindow::new();
    let Some(mut renderer) = live(&window) else {
        return;
    };
    renderer.set_cursor(Some([WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0]));
    let mut wrong = Vec::new();
    for (n, look) in looks().into_iter().enumerate() {
        renderer.set_look(look);
        // Light and dark colours both meet every look's tone over the run.
        for rgb in [n, n + 1].map(|i| COLOURS[i % COLOURS.len()]) {
            renderer.set_solid_backdrop(Some(unit(rgb)));
            let off = levels_off(&mut renderer, unit(rgb));
            if off > 1 {
                wrong.push((n, rgb, off));
            }
        }
    }
    assert!(wrong.is_empty(), "(look, colour, levels off): {wrong:?}");
    assert_eq!(renderer.options.cursor_sheen, 1.0, "own options kept");
}

/// The way the engine gets there: high contrast and transparency off, light and
/// dark, so the solid colour is often far from the look's own tint.
#[test]
fn every_preset_shows_the_colour_the_windows_settings_ask_for() {
    let window = TestWindow::new();
    let Some(mut renderer) = live(&window) else {
        return;
    };
    let mut wrong = Vec::new();
    let mut cases = 0;
    for preset in GlassPreset::ALL {
        for bits in 0..8u8 {
            let [light, high_contrast, transparency] =
                std::array::from_fn(|i| bits & (1 << i) != 0);
            let prefs = SystemGlassPrefs {
                apps_use_light_theme: light,
                transparency_enabled: transparency,
                high_contrast,
                animations_enabled: true,
                accent_rgb: None,
            };
            let wished = LookParams::from_preset(preset);
            let window_rgb = unit(COLOURS[usize::from(bits) % COLOURS.len()]);
            let Some(solid) = solid_backdrop_for_prefs(wished, prefs, window_rgb) else {
                assert!(transparency && !high_contrast, "{preset:?} {bits}");
                continue;
            };
            if high_contrast {
                assert_eq!(solid, window_rgb);
            }
            renderer.set_look(effective_look_for_prefs(wished, prefs));
            renderer.set_solid_backdrop(Some(solid));
            let off = levels_off(&mut renderer, solid);
            if off > 1 {
                wrong.push((preset, bits, off));
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 23 * 6);
    assert!(
        wrong.is_empty(),
        "(preset, settings, levels off): {wrong:?}"
    );
}

#[test]
fn neither_presence_nor_liquid_values_nor_the_pointer_change_a_solid_pane() {
    let window = TestWindow::new();
    let Some(mut renderer) = live(&window) else {
        return;
    };
    let mut wrong = Vec::new();
    for (n, look) in looks().into_iter().enumerate().skip(GlassPreset::ALL.len()) {
        let rgb = unit(COLOURS[n % COLOURS.len()]);
        renderer.set_look(look);
        renderer.set_solid_backdrop(Some(rgb));
        for presence in [1.0, 0.99, 0.5, 0.01] {
            renderer.set_liquid(LiquidParams {
                presence,
                corner_radii: Some([0.0, 64.0, 8.0, 200.0]),
                merge_px: 32.0,
                ..LiquidParams::default()
            });
            renderer.finish_motion();
            let off = levels_off(&mut renderer, rgb);
            if off > 1 {
                wrong.push((n, presence, off));
            }
        }
    }
    assert!(wrong.is_empty(), "(look, presence, levels off): {wrong:?}");

    // Not one pixel of the whole pane follows the pointer.
    renderer.set_liquid(LiquidParams::default());
    renderer.finish_motion();
    renderer.set_preset(GlassPreset::Liquid);
    renderer.set_solid_backdrop(Some(unit([32, 32, 32])));
    renderer.set_cursor(None);
    let without = drawn(&mut renderer).0;
    for at in [[120.0, 100.0], [0.0, 0.0], [239.0, 3.0], [-50.0, 400.0]] {
        renderer.set_cursor(Some(at));
        assert!(drawn(&mut renderer).0 == without, "pointer at {at:?}");
    }
}

#[test]
fn a_lens_on_a_solid_pane_keeps_its_own_tint() {
    let window = TestWindow::new();
    let Some(mut renderer) = live(&window) else {
        return;
    };
    let rgb = unit([32, 32, 32]);
    renderer.set_solid_backdrop(Some(rgb));
    let lens = LensSpec::capsule(90.0, 80.0, 60.0, 40.0).with_tint(1.0, 0.2, 0.1, 0.4);
    renderer.set_lens_snapped(0, Some(lens));
    let mut pane = LookParams::from_preset(GlassPreset::Liquid);
    let first = {
        renderer.set_look(pane);
        assert!(levels_off(&mut renderer, rgb) > 20, "lens lost its tint");
        drawn(&mut renderer).0
    };
    // What only fills the pane reaches neither the lens nor the pane around it.
    pane.tint = 1.0;
    pane.tint_color = Some([0.0, 1.0, 0.0]);
    pane.saturation = 2.0;
    pane.grain = 0.25;
    renderer.set_look(pane);
    assert!(drawn(&mut renderer).0 == first);
}
