//! A new picture of a still source is a change for the watches and for calm glass.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::Interface;

use super::{GlassOptions, GlassRenderer};
use crate::backdrop::{BackdropArea, BackdropImage};
use crate::calm::CalmParams;
use crate::d3d::D3dContext;
use crate::look::LookParams;
use crate::sensor::{BackdropEventKind, Watch, WatchId, WatchRect};
use crate::types::{Hwnd, ScreenRect};

const BLACK: u8 = 0;
const WHITE: u8 = 255;
const SIZE: (u32, u32) = (400, 200);
const AREA: BackdropArea = BackdropArea::Screen(ScreenRect::from_xywh(200, 200, 400, 200));

struct Window(HWND);

impl Window {
    /// A hidden 200 x 120 window over the middle of `AREA`.
    fn new() -> Self {
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        // SAFETY: The system `STATIC` class needs no registration; no handle is passed in.
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                windows_core::w!("STATIC"),
                windows_core::w!("vitrum-still-sense"),
                WS_POPUP,
                300,
                240,
                200,
                120,
                None,
                None,
                None,
                None,
            )
        }
        .expect("create test HWND");
        Self(hwnd)
    }

    fn hwnd(&self) -> Hwnd {
        Hwnd(self.0.0 as isize)
    }

    fn place(&self, x: i32, y: i32) {
        let flags = SWP_NOACTIVATE | SWP_NOZORDER;
        // SAFETY: Owned window.
        unsafe { SetWindowPos(self.0, None, x, y, 200, 120, flags) }.expect("move");
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: Owned test window handle.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// BGRA rows of one grey, `left` in the left half and `right` in the other.
fn pixels((width, height): (u32, u32), left: u8, right: u8) -> Vec<u8> {
    (0..width * height)
        .flat_map(|i| {
            let grey = if i % width < width / 2 { left } else { right };
            [grey, grey, grey, 255]
        })
        .collect()
}

fn image(size: (u32, u32), grey: u8) -> BackdropImage {
    BackdropImage::from_bgra(size.0, size.1, &pixels(size, grey, grey)).expect("image")
}

#[derive(Debug, Clone, Copy)]
enum Source {
    Image,
    Texture,
}

struct Scene {
    renderer: GlassRenderer,
    /// The app's device and texture, for a texture source.
    app: Option<(D3dContext, ID3D11Texture2D)>,
    window: Window,
}

impl Scene {
    fn new(source: Source) -> Self {
        let window = Window::new();
        let (renderer, app) = match source {
            Source::Image => {
                let picture = image(SIZE, BLACK);
                let options = GlassOptions::default();
                let renderer = GlassRenderer::attach_image(window.hwnd(), &picture, AREA, options);
                (renderer, None)
            }
            Source::Texture => {
                let d3d = D3dContext::new().expect("device");
                let desc = D3D11_TEXTURE2D_DESC {
                    Width: SIZE.0,
                    Height: SIZE.1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                    CPUAccessFlags: 0,
                    MiscFlags: 0,
                };
                let mut texture = None;
                // SAFETY: `desc` is a plain 2D texture and `texture` a valid out-pointer.
                unsafe { d3d.device.CreateTexture2D(&desc, None, Some(&mut texture)) }
                    .expect("texture");
                let texture = texture.expect("texture");
                upload(&d3d, &texture, BLACK);
                let options = GlassOptions::default();
                let renderer =
                    GlassRenderer::attach_texture(window.hwnd(), &texture, AREA, options);
                (renderer, Some((d3d, texture)))
            }
        };
        Self {
            renderer: renderer.expect("attach"),
            app,
            window,
        }
    }

    /// Puts a new grey picture behind the glass, as an app would.
    fn change(&mut self, grey: u8) {
        match &self.app {
            Some((d3d, texture)) => {
                upload(d3d, texture, grey);
                self.renderer.backdrop_changed();
            }
            None => self
                .renderer
                .set_backdrop_image(&image(SIZE, grey), AREA)
                .expect("image"),
        }
    }

    fn tick(&mut self) -> bool {
        std::thread::sleep(Duration::from_millis(10));
        self.renderer.render_frame(None).expect("frame")
    }

    /// Ticks for `ms`; returns the events and the number of drawn frames.
    fn run(&mut self, ms: u64) -> (Vec<BackdropEventKind>, usize) {
        let start = Instant::now();
        let (mut events, mut drawn) = (Vec::new(), 0);
        while start.elapsed() < Duration::from_millis(ms) {
            drawn += usize::from(self.tick());
            let due = self.renderer.take_backdrop_events();
            events.extend(due.into_iter().map(|e| e.kind));
        }
        (events, drawn)
    }

    /// The history of each drawn frame until 30 ticks in a row draw nothing.
    fn rest(&mut self) -> Vec<u16> {
        let start = Instant::now();
        let (mut quiet, mut drawn) = (0, Vec::new());
        while quiet < 30 {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "never rests: {drawn:?}"
            );
            if self.tick() {
                quiet = 0;
                drawn.push(history(&self.renderer));
            } else {
                quiet += 1;
            }
        }
        drawn
    }

    fn calm(&mut self, seconds: f32, hold: bool) -> Vec<u16> {
        self.renderer.set_calm(CalmParams { seconds, hold });
        self.rest()
    }
}

fn upload(d3d: &D3dContext, texture: &ID3D11Texture2D, grey: u8) {
    let bytes = pixels(SIZE, grey, grey);
    // SAFETY: `bytes` holds the texture's tight rows.
    unsafe {
        d3d.context
            .UpdateSubresource(texture, 0, None, bytes.as_ptr().cast(), SIZE.0 * 4, 0);
    }
}

/// The green of the middle of the calm history the glass was drawn from.
fn history(r: &GlassRenderer) -> u16 {
    history_at(r, 0.5)
}

/// As [`history`], at `x` in parts of the width.
fn history_at(r: &GlassRenderer, x: f32) -> u16 {
    let view = r.calm_gpu.as_ref().and_then(|c| c.shown.clone());
    let view = view.expect("a calm picture");
    let (device, context) = (r.capture.device(), r.capture.context());
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    let mut staging = None;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // SAFETY: the view's resource is a 2D texture of four 16 bit channels; the staging copy
    // has its size and is CPU readable, and the pixel read is inside it.
    unsafe {
        let texture: ID3D11Texture2D = view
            .GetResource()
            .expect("resource")
            .cast()
            .expect("texture");
        texture.GetDesc(&mut desc);
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        device
            .CreateTexture2D(&desc, None, Some(&mut staging))
            .expect("staging");
        let staging = staging.expect("staging");
        context.CopyResource(&staging, &texture);
        context
            .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
            .expect("map");
        let at = (desc.Width as f32 * x) as usize * 8
            + (desc.Height / 2) as usize * mapped.RowPitch as usize;
        let pixel = mapped.pData.cast::<u8>().add(at).cast::<[u16; 3]>().read();
        context.Unmap(&staging, 0);
        pixel[1]
    }
}

/// Asserts that `seen` starts at `from`, moves in steps and ends at `to`.
fn follows(seen: &[u16], from: u16, to: u16, what: &str) {
    assert!(
        seen.first().is_some_and(|v| v.abs_diff(from) < 1000),
        "{what}: jumped {seen:?}"
    );
    assert_eq!(seen.last(), Some(&to), "{what}: {seen:?}");
    let between = seen.iter().filter(|&&v| v > 1000 && v < 64_000).count();
    assert!(between >= 5, "{what}: {seen:?}");
    assert!(
        seen.windows(2)
            .all(|w| w[0] == w[1] || (w[1] > w[0]) == (to > from)),
        "{what}: {seen:?}"
    );
}

#[test]
fn a_new_picture_wakes_the_watches_and_none_leaves_them_at_rest() {
    use BackdropEventKind::{Changed, Still};
    for source in [Source::Image, Source::Texture] {
        for solid in [None, Some([0.2, 0.4, 0.6])] {
            let what = format!("{source:?}, solid {solid:?}");
            let mut scene = Scene::new(source);
            scene.renderer.set_solid_backdrop(solid);
            let watch = Watch::new(WatchRect::ALL, Duration::from_millis(150));
            assert!(scene.renderer.set_watch(WatchId(1), Some(watch)));
            assert_eq!(scene.run(500).0, [Still], "{what}: attach");
            assert_eq!(scene.run(300), (vec![], 0), "{what}: at rest");
            for grey in [WHITE, 128, BLACK] {
                scene.change(grey);
                assert_eq!(scene.run(500).0, [Changed, Still], "{what}: {grey}");
                assert_eq!(scene.run(300), (vec![], 0), "{what}: after {grey}");
            }
            // Identical pixels cannot be told apart from new ones.
            scene.change(BLACK);
            assert_eq!(scene.run(500).0, [Changed, Still], "{what}: same pixels");
            scene.window.place(320, 250);
            assert_eq!(scene.run(500).0, [Changed, Still], "{what}: moved");
        }
    }
}

#[test]
fn calm_glass_follows_a_new_picture_in_steps_and_then_rests() {
    for source in [Source::Image, Source::Texture] {
        let what = format!("{source:?}");
        let mut scene = Scene::new(source);
        scene.calm(0.3, false);
        assert_eq!(history(&scene.renderer), 0, "{what}");
        assert!(scene.rest().is_empty(), "{what}: drawn without a change");
        for (grey, from, to) in [(WHITE, 0, u16::MAX), (BLACK, u16::MAX, 0)] {
            scene.change(grey);
            follows(&scene.rest(), from, to, &what);
        }

        // Another picture on the way: on from where it is.
        scene.change(WHITE);
        let mut last = 0;
        while last < 20_000 {
            if scene.tick() {
                last = history(&scene.renderer);
            }
        }
        scene.change(BLACK);
        let seen = scene.rest();
        assert!(
            seen[0].abs_diff(last) < 8000,
            "{what}: {last} then {seen:?}"
        );
        assert_eq!(seen.last(), Some(&0), "{what}: {seen:?}");
    }
}

#[test]
fn held_calm_keeps_the_old_picture_until_released() {
    for source in [Source::Image, Source::Texture] {
        let what = format!("{source:?}");
        let mut scene = Scene::new(source);
        scene.calm(0.3, false);
        scene.calm(0.3, true);
        scene.change(WHITE);
        let held = scene.rest();
        assert!(held.iter().all(|&v| v == 0), "{what}: {held:?}");
        follows(&scene.calm(0.3, false), 0, u16::MAX, &what);
    }
}

#[test]
fn a_picture_of_another_size_or_area_is_followed_not_jumped_to() {
    let screen = |x, y, w, h| BackdropArea::Screen(ScreenRect::from_xywh(x, y, w, h));
    let cases = [
        ((100, 50), AREA),
        (SIZE, screen(100, 100, 600, 400)),
        ((640, 480), screen(0, 0, 1000, 800)),
        ((300, 300), BackdropArea::Window),
    ];
    for (size, area) in cases {
        for hold in [false, true] {
            let what = format!("{size:?} {area:?} hold {hold}");
            let mut scene = Scene::new(Source::Image);
            scene.calm(0.3, false);
            scene.calm(0.3, hold);
            scene
                .renderer
                .set_backdrop_image(&image(size, WHITE), area)
                .expect("image");
            let seen = scene.rest();
            if hold {
                assert!(seen.iter().all(|&v| v == 0), "{what}: {seen:?}");
                follows(&scene.calm(0.3, false), 0, u16::MAX, &what);
            } else {
                follows(&seen, 0, u16::MAX, &what);
            }
        }
    }
}

#[test]
fn a_moved_window_still_jumps_to_what_is_behind_it() {
    let mut scene = Scene::new(Source::Image);
    let picture =
        BackdropImage::from_bgra(SIZE.0, SIZE.1, &pixels(SIZE, BLACK, WHITE)).expect("image");
    scene
        .renderer
        .set_backdrop_image(&picture, AREA)
        .expect("image");
    scene.window.place(200, 240);
    scene.calm(0.3, false);
    assert_eq!(history(&scene.renderer), 0);
    scene.window.place(400, 240);
    assert_eq!(scene.rest(), [u16::MAX]);
}

fn halves(size: (u32, u32), left: u8, right: u8) -> BackdropImage {
    BackdropImage::from_bgra(size.0, size.1, &pixels(size, left, right)).expect("image")
}

fn set_frost(r: &mut GlassRenderer, frost: f32) {
    let look = r.options.look;
    r.set_look(LookParams { frost, ..look });
}

/// Frost 0 gives no blur, and calm then keeps its own copy of the window's texels.
const FROSTS: [f32; 2] = [0.0, 0.6];

#[test]
fn calm_ends_on_what_fresh_calm_glass_shows_of_the_new_picture() {
    let screen = |x, y, w, h| BackdropArea::Screen(ScreenRect::from_xywh(x, y, w, h));
    // (frost, new size, new area). Without blur only an unchanged scale is followed.
    let mut cases = vec![(0.0, SIZE, AREA), (0.0, SIZE, screen(300, 240, 400, 200))];
    for size in [SIZE, (8, 4), (401, 199), (1024, 768)] {
        for area in [AREA, BackdropArea::Window, screen(0, 0, 900, 700)] {
            cases.push((0.6, size, area));
        }
    }
    assert_eq!(cases.len(), 14);
    for (frost, size, area) in cases {
        let what = format!("frost {frost} {size:?} {area:?}");
        let new = halves(size, WHITE, 64);
        let mut fresh = Scene::new(Source::Image);
        set_frost(&mut fresh.renderer, frost);
        fresh
            .renderer
            .set_backdrop_image(&new, area)
            .expect("image");
        fresh.calm(0.1, false);
        let want = [0.25, 0.75].map(|x| history_at(&fresh.renderer, x));

        let mut scene = Scene::new(Source::Image);
        set_frost(&mut scene.renderer, frost);
        scene.calm(0.1, false);
        scene
            .renderer
            .set_backdrop_image(&new, area)
            .expect("image");
        let seen = scene.rest();
        assert!(
            seen.first().is_some_and(|&v| v < 1000),
            "{what}: jumped {seen:?}"
        );
        assert!(seen.len() >= 5, "{what}: {seen:?}");
        let got = [0.25, 0.75].map(|x| history_at(&scene.renderer, x));
        assert_eq!(got, want, "{what}");
    }
}

#[test]
fn a_picture_redrawn_every_tick_is_followed_and_is_never_still() {
    use BackdropEventKind::{Changed, Still};
    for source in [Source::Image, Source::Texture] {
        for frost in FROSTS {
            let what = format!("{source:?} frost {frost}");
            let mut scene = Scene::new(source);
            set_frost(&mut scene.renderer, frost);
            scene.calm(0.1, false);
            let watch = Watch::new(WatchRect::ALL, Duration::from_millis(200));
            assert!(scene.renderer.set_watch(WatchId(1), Some(watch)));
            assert_eq!(scene.run(500).0, [Still], "{what}");

            let start = Instant::now();
            let mut events = Vec::new();
            while start.elapsed() < Duration::from_millis(900) {
                scene.change(WHITE);
                scene.tick();
                let due = scene.renderer.take_backdrop_events();
                events.extend(due.into_iter().map(|e| e.kind));
            }
            assert_eq!(events, [Changed], "{what}");
            assert!(history(&scene.renderer) > 60_000, "{what}: stuck");
            assert_eq!(scene.run(500).0, [Still], "{what}: after");
            scene.rest();
            assert_eq!(history(&scene.renderer), u16::MAX, "{what}");
        }
    }
}

#[test]
fn a_refused_picture_and_no_call_change_nothing() {
    use BackdropEventKind::Still;
    for frost in FROSTS {
        let mut scene = Scene::new(Source::Texture);
        set_frost(&mut scene.renderer, frost);
        scene.calm(0.1, false);
        let watch = Watch::new(WatchRect::ALL, Duration::from_millis(150));
        assert!(scene.renderer.set_watch(WatchId(1), Some(watch)));
        assert_eq!(scene.run(500).0, [Still], "frost {frost}");
        let refused = scene.renderer.set_backdrop_image(&image(SIZE, WHITE), AREA);
        assert!(refused.is_err());
        assert_eq!(scene.run(500), (vec![], 0), "frost {frost}: refused");
        // Drawn into but not told.
        let (d3d, texture) = scene.app.as_ref().expect("texture");
        upload(d3d, texture, WHITE);
        assert_eq!(scene.run(500), (vec![], 0), "frost {frost}: not told");
        assert_eq!(history(&scene.renderer), 0, "frost {frost}");
    }
}

#[test]
fn several_new_pictures_between_two_frames_are_one_change_to_the_last() {
    use BackdropEventKind::{Changed, Still};
    for source in [Source::Image, Source::Texture] {
        let mut scene = Scene::new(source);
        scene.calm(0.1, false);
        let watch = Watch::new(WatchRect::ALL, Duration::from_millis(150));
        assert!(scene.renderer.set_watch(WatchId(1), Some(watch)));
        scene.run(500);
        for grey in [WHITE, 30, 200, WHITE] {
            scene.change(grey);
        }
        assert_eq!(scene.run(500).0, [Changed, Still], "{source:?}");
        scene.rest();
        assert_eq!(history(&scene.renderer), u16::MAX, "{source:?}");
    }
}

#[test]
fn what_arrived_unseen_by_calm_is_not_left_stale() {
    for source in [Source::Image, Source::Texture] {
        // Under a solid colour, and while calm is off.
        let mut scene = Scene::new(source);
        scene.calm(0.3, false);
        scene.renderer.set_solid_backdrop(Some([0.2, 0.4, 0.6]));
        scene.tick();
        scene.change(WHITE);
        scene.tick();
        scene.renderer.set_solid_backdrop(None);
        scene.tick();
        scene.rest();
        assert_eq!(history(&scene.renderer), u16::MAX, "{source:?}: solid");

        scene.renderer.set_calm(CalmParams::default());
        scene.change(BLACK);
        scene.tick();
        scene.calm(0.3, false);
        assert_eq!(history(&scene.renderer), 0, "{source:?}: off");
    }
}
