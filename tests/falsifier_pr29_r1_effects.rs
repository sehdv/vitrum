#![allow(warnings, clippy::all)]
//! Glass effects as a user sees them: the engine's windows read back from the screen, and the
//! glass shader drawn over normal, very bright and broken backdrops.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropImage, DropShadow, GlassConstants, GlassEffects, GlassEngine,
    GlassOptions, GlassPreset, GpuEffects, GpuLens, Hwnd, LookParams, MAX_LENSES, PowerPolicy,
    ResolvedLook, ResolvedShape, WindowStatus,
};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_11_0, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R32G32B32A32_FLOAT, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, HWND_TOPMOST, MSG, PM_REMOVE, PeekMessageW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos, ShowWindow,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    WS_VISIBLE,
};
use windows_core::{PCSTR, w};

// The shader is not public; the module holds nothing but the shader texts.
#[path = "../src/hlsl_sources.rs"]
mod hlsl_sources;

const LIMIT: Duration = Duration::from_secs(60);
const WIDTH: i32 = 200;
const HEIGHT: i32 = 140;
/// The flat middle of the pane that is read from the screen.
const VIEW: (i32, i32, i32, i32) = (60, 40, 80, 60);

/// The windows share one screen, so one test at a time.
fn screen() -> MutexGuard<'static, ()> {
    static SCREEN: Mutex<()> = Mutex::new(());
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn pump(time: Duration) {
    let end = Instant::now() + time;
    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe { DispatchMessageW(&msg) };
        }
        if Instant::now() >= end {
            break;
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < LIMIT, "{what}: not within {LIMIT:?}");
        pump(Duration::from_millis(5));
    }
}

struct Window {
    raw: HWND,
    x: i32,
}

impl Window {
    fn open(slot: i32) -> Self {
        let x = 60 + slot * (WIDTH + 20);
        let raw = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                w!("STATIC"),
                w!("vitrum-falsifier-pr29"),
                WS_POPUP | WS_VISIBLE,
                x,
                120,
                WIDTH,
                HEIGHT,
                None,
                None,
                None,
                None,
            )
        };
        Self {
            raw: raw.expect("create the test window"),
            x,
        }
    }

    fn id(&self) -> Hwnd {
        Hwnd::new(self.raw.0 as isize).expect("non-null window")
    }

    fn show(&self, visible: bool) {
        let how = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        let _ = unsafe { ShowWindow(self.raw, how) };
    }

    /// Above every other window, as other programs open topmost ones too.
    fn raise(&self) {
        unsafe {
            SetWindowPos(
                self.raw,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        }
        .expect("raise the test window");
    }

    /// What the screen shows in the middle of the window, as BGRX bytes.
    fn grab(&self) -> Vec<u8> {
        self.raise();
        let (x, y, w, h) = VIEW;
        let mut out = vec![0u8; (w * h * 4) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = unsafe {
            let desktop = GetDC(None);
            let memory = CreateCompatibleDC(Some(desktop));
            let bitmap = CreateCompatibleBitmap(desktop, w, h);
            let old = SelectObject(memory, bitmap.into());
            BitBlt(
                memory,
                0,
                0,
                w,
                h,
                Some(desktop),
                self.x + x,
                120 + y,
                SRCCOPY,
            )
            .expect("read the screen");
            SelectObject(memory, old);
            let lines = GetDIBits(
                memory,
                bitmap,
                0,
                h as u32,
                Some(out.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            ReleaseDC(None, desktop);
            lines
        };
        assert_eq!(lines, h, "rows read from the screen");
        out.chunks_exact_mut(4).for_each(|p| p[3] = 0);
        out
    }

    /// The picture once it stands still.
    fn settled(&self, what: &str) -> Vec<u8> {
        let mut last = self.grab();
        let mut same = 0;
        wait_for(&format!("{what}: a still picture"), || {
            pump(Duration::from_millis(30));
            let now = self.grab();
            same = if now == last { same + 1 } else { 0 };
            last = now;
            same >= 10
        });
        last
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.raw) };
    }
}

/// How far the picture is from `want` once it settled. Another program's window may pass over the
/// test window, so a difference must last.
fn lasting_difference(window: &Window, want: &[u8], what: &str) -> f64 {
    let mut off = f64::MAX;
    for _ in 0..8 {
        off = apart(&window.settled(what), want);
        if off < 1.0 {
            break;
        }
    }
    off
}

/// Mean difference of two pictures, in steps of 255, over the three colours.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .iter()
        .zip(b)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    sum as f64 / (a.len() / 4 * 3) as f64
}

fn engine() -> GlassEngine {
    let engine = GlassEngine::start(PowerPolicy {
        foreground_ac_fps: 60,
        foreground_battery_fps: 60,
        background_fps: 60,
        animating_battery_fps: 60,
        ..PowerPolicy::default()
    });
    // The machine's own settings must not decide the result.
    engine.set_follow_system_prefs(false);
    engine
}

fn options(grain: f32) -> GlassOptions {
    GlassOptions {
        look: LookParams {
            grain,
            ..LookParams::default()
        },
        cursor_sheen: 0.0,
        ..GlassOptions::default()
    }
}

/// Attaches over a flat picture and waits for the new renderer's first frame. Nothing else may
/// be drawing meanwhile.
fn attach(engine: &GlassEngine, window: &Window, options: GlassOptions, what: &str) {
    let before = engine.metrics().frames_rendered;
    engine.attach_image(
        window.id(),
        BackdropImage::solid([120, 120, 120]),
        BackdropArea::Window,
        options,
    );
    wait_drawn(engine, window, before, what);
}

fn wait_drawn(engine: &GlassEngine, window: &Window, before: u64, what: &str) {
    let start = Instant::now();
    loop {
        // A covered window draws nothing.
        window.raise();
        let status = engine.status(window.id());
        let frames = engine.metrics().frames_rendered;
        if status == Some(WindowStatus::Running) && frames > before {
            break;
        }
        assert!(
            start.elapsed() < LIMIT,
            "{what}: no drawn frame within {LIMIT:?}, {status:?}, {frames} after {before}"
        );
        pump(Duration::from_millis(5));
    }
}

#[derive(Clone, Copy, Debug)]
enum Renewal {
    SamePicture,
    OtherOptions,
    WhileHidden,
}

fn renew(engine: &GlassEngine, window: &Window, how: Renewal, what: &str) {
    match how {
        Renewal::SamePicture => attach(engine, window, options(0.0), what),
        Renewal::OtherOptions => {
            let other = GlassOptions {
                shadow: DropShadow {
                    opacity: 0.1,
                    ..DropShadow::default()
                },
                ..options(0.0)
            };
            attach(engine, window, other, what);
        }
        // The renderer is then built by the loop that also replaces a lost one.
        Renewal::WhileHidden => {
            window.show(false);
            wait_for(&format!("{what}: hidden"), || {
                matches!(engine.status(window.id()), Some(WindowStatus::Paused(_)))
            });
            reattach(engine, window);
            // Still hidden when the worker takes the attach: it skips the window once a turn.
            let skipped = engine.metrics().frames_skipped;
            wait_for(&format!("{what}: attached while hidden"), || {
                engine.metrics().frames_skipped >= skipped + 5
            });
            let before = engine.metrics().frames_rendered;
            window.show(true);
            wait_drawn(engine, window, before, what);
        }
    }
}

fn reattach(engine: &GlassEngine, window: &Window) {
    engine.attach_image(
        window.id(),
        BackdropImage::solid([120, 120, 120]),
        BackdropArea::Window,
        options(0.0),
    );
}

/// Lets `effects` move until the picture has clearly changed, then stops them. Returns the
/// picture of the never moved effects and the one they stopped at.
fn move_and_stop(
    engine: &GlassEngine,
    window: &Window,
    effects: GlassEffects,
    what: &str,
) -> (Vec<u8>, Vec<u8>) {
    attach(engine, window, options(0.0), what);
    let plain = window.settled(what);
    engine.set_effects(window.id(), effects.moving(0.0));
    wait_for(&format!("{what}: the effects show"), || {
        apart(&window.grab(), &plain) > 2.0
    });
    let first = window.settled(what);
    for _ in 0..20 {
        engine.set_effects(window.id(), effects.moving(4.0));
        wait_for(&format!("{what}: the effects move"), || {
            apart(&window.grab(), &first) > 8.0
        });
        engine.set_effects(window.id(), effects.moving(0.0));
        let stopped = window.settled(what);
        if apart(&stopped, &first) > 6.0 {
            return (first, stopped);
        }
    }
    panic!("{what}: the effects never stopped away from their start");
}

fn film() -> GlassEffects {
    GlassEffects {
        film: 1.0,
        film_nm: 700.0,
        film_variation: 1.0,
        ..GlassEffects::default()
    }
}

fn water() -> GlassEffects {
    GlassEffects {
        caustics: 1.0,
        caustic_scale_px: 60.0,
        ..GlassEffects::default()
    }
}

/// Effects at speed 0 stand still, so a window attached again shows the picture it had.
#[test]
fn a_still_film_does_not_jump_when_the_window_is_attached_again() {
    let _screen = screen();
    let (engine, window) = (engine(), Window::open(0));
    let (first, stopped) = move_and_stop(&engine, &window, film(), "film");
    renew(&engine, &window, Renewal::SamePicture, "film");
    let off = lasting_difference(&window, &stopped, "film, attached again");
    assert!(
        off < 1.0,
        "a film at speed 0 changed by {off:.1} of 255 when attached again; it is {:.1} from the \
         picture it had before it ever moved",
        apart(&window.grab(), &first)
    );
}

/// Every moving effect x every way to a new renderer that an app has. A window that never
/// moved, and one attached from scratch, show the start of the loop.
#[test]
fn still_effects_keep_their_picture_over_every_new_renderer() {
    let _screen = screen();
    let both = GlassEffects {
        caustics: 1.0,
        caustic_scale_px: 60.0,
        ..film()
    };
    let mut wrong = Vec::new();
    let mut cases = 0;
    for (name, effects) in [("film", film()), ("water", water()), ("both", both)] {
        let engine = engine();
        let (window, other) = (Window::open(0), Window::open(1));
        let (first, stopped) = move_and_stop(&engine, &window, effects, name);

        // Another window has its own time.
        attach(&engine, &other, options(0.0), name);
        engine.set_effects(other.id(), effects.moving(0.0));
        wait_for(&format!("{name}: the other window"), || {
            apart(&other.grab(), &first) < 1.0
        });

        for how in [
            Renewal::SamePicture,
            Renewal::OtherOptions,
            Renewal::WhileHidden,
        ] {
            cases += 1;
            let what = format!("{name}, {how:?}");
            renew(&engine, &window, how, &what);
            let off = lasting_difference(&window, &stopped, &what);
            if off >= 1.0 {
                wrong.push(format!("{what}: {off:.1} of 255"));
            }
            assert!(
                lasting_difference(&other, &first, &what) < 1.0,
                "{what}: the other window changed"
            );
        }

        // Kept until detached: a new attach then starts without effects.
        engine.detach(window.id());
        wait_for(&format!("{name}: detached"), || {
            engine.status(window.id()).is_none()
        });
        attach(&engine, &window, options(0.0), name);
        let plain = window.settled(name);
        assert!(
            plain.chunks_exact(4).all(|p| apart(p, &plain[..4]) <= 4.0),
            "{name}: effects outlived the detach"
        );
    }
    assert_eq!(cases, 9);
    assert!(wrong.is_empty(), "the picture jumped: {wrong:#?}");
}

/// What a window does with `effects` over a look with `grain`: frames drawn while the worker
/// took 60 turns, and whether the screen changed meanwhile.
fn turns(engine: &GlassEngine, window: &Window, effects: GlassEffects, what: &str) -> (u64, bool) {
    engine.set_effects(window.id(), effects);
    // The new value itself may be drawn once.
    let start = engine.metrics();
    wait_for(&format!("{what}: first turns"), || {
        let now = engine.metrics();
        now.frames_rendered + now.frames_skipped >= start.frames_rendered + start.frames_skipped + 4
    });
    pump(Duration::from_millis(100));
    let start = engine.metrics();
    let first = window.grab();
    let mut changed = false;
    wait_for(&format!("{what}: 60 turns"), || {
        changed |= window.grab() != first;
        let now = engine.metrics();
        now.frames_rendered + now.frames_skipped
            >= start.frames_rendered + start.frames_skipped + 60
    });
    (
        engine.metrics().frames_rendered - start.frames_rendered,
        changed,
    )
}

fn grain_cases(looks: &[(String, f32)]) -> (Vec<String>, usize) {
    let engine = engine();
    let window = Window::open(0);
    let mut wrong = Vec::new();
    for (name, grain) in looks {
        attach(&engine, &window, options(*grain), name);
        window.settled(name);
        let (frames, changed) = turns(&engine, &window, GlassEffects::FILM_GRAIN, name);
        if frames > 2 && !changed {
            wrong.push(format!("{name}: {frames} frames in 60 turns, all the same"));
        }
        if *grain >= 0.02 {
            assert!(
                frames > 5 && changed,
                "{name}: the grain does not move, {frames} frames, changed {changed}"
            );
        }
        // Proof that this window is on the screen and can draw.
        let (frames, changed) = turns(&engine, &window, water().moving(4.0), name);
        assert!(
            frames > 5 && changed,
            "{name}: water does not move, {frames} frames, changed {changed}"
        );
        let (frames, _) = turns(&engine, &window, water(), name);
        assert_eq!(frames, 0, "{name}: frames of still water");
    }
    (wrong, looks.len())
}

/// The default look has no grain. Either the set shows something there or it draws nothing.
#[test]
fn moving_grain_on_the_default_look_does_not_redraw_the_same_picture() {
    let _screen = screen();
    let grain = LookParams::default().grain;
    let (wrong, _) = grain_cases(&[("default look".to_owned(), grain)]);
    assert!(wrong.is_empty(), "needless frames: {wrong:#?}");
}

/// The grain of every ready-made look, and values around the smallest grain that is drawn.
#[test]
fn moving_grain_redraws_only_what_changes_on_every_look() {
    let _screen = screen();
    let mut looks: Vec<(String, f32)> = Vec::new();
    for preset in GlassPreset::ALL {
        let grain = LookParams::from_preset(preset).grain;
        if looks.iter().all(|(_, g)| *g != grain) {
            looks.push((format!("{preset:?}, grain {grain}"), grain));
        }
    }
    assert!(looks.len() >= 5, "{looks:?}");
    for grain in [-1.0, f32::NAN, 0.0005, 0.25, 9.0] {
        looks.push((format!("grain {grain}"), grain));
    }
    let (wrong, ran) = grain_cases(&looks);
    assert_eq!(ran, looks.len());
    assert!(wrong.is_empty(), "needless frames: {wrong:#?}");
}

const SIZE: u32 = 128;

struct Rig {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
}

fn compile(source: &str, entry: PCSTR, target: PCSTR) -> Vec<u8> {
    let mut code: Option<ID3DBlob> = None;
    unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            None,
        )
        .expect("shader compiles");
        let blob = code.expect("bytecode");
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
            .to_vec()
    }
}

impl Rig {
    fn new(source: &str) -> Self {
        let (mut device, mut context) = (None, None);
        let (mut vs, mut ps, mut sampler) = (None, None, None);
        let sampling = D3D11_SAMPLER_DESC {
            Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            MaxLOD: f32::MAX,
            ..Default::default()
        };
        let vs_code = compile(
            hlsl_sources::FULLSCREEN_VS_HLSL,
            windows_core::s!("vs_main"),
            windows_core::s!("vs_5_0"),
        );
        let ps_code = compile(
            source,
            windows_core::s!("ps_glass"),
            windows_core::s!("ps_5_0"),
        );
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .expect("WARP device");
            let device: &ID3D11Device = device.as_ref().expect("device");
            device
                .CreateVertexShader(&vs_code, None, Some(&mut vs))
                .expect("vertex shader");
            device
                .CreatePixelShader(&ps_code, None, Some(&mut ps))
                .expect("pixel shader");
            device
                .CreateSamplerState(&sampling, Some(&mut sampler))
                .expect("sampler");
        }
        Self {
            device: device.expect("device"),
            context: context.expect("context"),
            vs: vs.expect("vertex shader"),
            ps: ps.expect("pixel shader"),
            sampler: sampler.expect("sampler"),
        }
    }

    fn texture(
        &self,
        usage: D3D11_USAGE,
        bind: u32,
        cpu: u32,
        texels: Option<&[[f32; 4]]>,
    ) -> ID3D11Texture2D {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: SIZE,
            Height: SIZE,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: usage,
            BindFlags: bind,
            CPUAccessFlags: cpu,
            MiscFlags: 0,
        };
        let init = texels.map(|t| {
            assert_eq!(t.len(), (SIZE * SIZE) as usize);
            D3D11_SUBRESOURCE_DATA {
                pSysMem: t.as_ptr().cast(),
                SysMemPitch: SIZE * 16,
                SysMemSlicePitch: 0,
            }
        });
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(
                    &desc,
                    init.as_ref().map(std::ptr::from_ref),
                    Some(&mut texture),
                )
                .expect("texture");
        }
        texture.expect("texture")
    }

    fn buffer<T>(&self, value: &T) -> Option<ID3D11Buffer> {
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: std::mem::size_of::<T>() as u32,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            ..Default::default()
        };
        let init = D3D11_SUBRESOURCE_DATA {
            pSysMem: std::ptr::from_ref(value).cast(),
            ..Default::default()
        };
        let mut buffer = None;
        unsafe {
            self.device
                .CreateBuffer(&desc, Some(&init), Some(&mut buffer))
                .expect("constants");
        }
        buffer
    }

    /// RGBA of every pixel, as the shader gave it.
    fn draw(
        &self,
        backdrop: &[[f32; 4]],
        constants: &GlassConstants,
        effects: &GpuEffects,
    ) -> Vec<[f32; 4]> {
        let source = self.texture(
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_SHADER_RESOURCE.0 as u32,
            0,
            Some(backdrop),
        );
        let target = self.texture(
            D3D11_USAGE_DEFAULT,
            D3D11_BIND_RENDER_TARGET.0 as u32,
            0,
            None,
        );
        let staging = self.texture(D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, None);
        let viewport = D3D11_VIEWPORT {
            Width: SIZE as f32,
            Height: SIZE as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        let (mut view, mut rtv) = (None, None);
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        let mut out = Vec::with_capacity((SIZE * SIZE) as usize);
        unsafe {
            self.device
                .CreateShaderResourceView(&source, None, Some(&mut view))
                .expect("view");
            self.device
                .CreateRenderTargetView(&target, None, Some(&mut rtv))
                .expect("target view");
            let c = &self.context;
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.RSSetViewports(Some(&[viewport]));
            c.OMSetRenderTargets(Some(&[rtv]), None);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.PSSetConstantBuffers(0, Some(&[self.buffer(constants), self.buffer(effects)]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[view.clone(), view]));
            c.Draw(3, 0);
            c.CopyResource(&staging, &target);
            c.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut map))
                .expect("map");
            for y in 0..SIZE as usize {
                let row = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(
                    row.cast::<[f32; 4]>(),
                    SIZE as usize,
                ));
            }
            c.Unmap(&staging, 0);
        }
        out
    }
}

fn flat(v: f32) -> Vec<[f32; 4]> {
    vec![[v, v, v, 1.0]; (SIZE * SIZE) as usize]
}

fn pane(look: ResolvedLook, half: [f32; 2]) -> GlassConstants {
    let c = SIZE as f32 / 2.0;
    GlassConstants::build(
        (SIZE, SIZE),
        [0.0, 0.0, 1.0, 1.0],
        ResolvedShape {
            center: [c, c],
            half_size: half,
            corner_radius: half[0].min(half[1]).min(12.0),
            squircle_power: 2.0,
            bevel_width: half[0].min(half[1]).min(16.0),
        },
        DropShadow::default(),
        look,
        [GpuLens::default(); MAX_LENSES],
        0,
        None,
        0.0,
        1.0,
    )
}

fn clear() -> ResolvedLook {
    ResolvedLook {
        frost: 0.0,
        tint_rgb: [0.0; 3],
        tint_alpha: 0.0,
        refraction: 0.0,
        dispersion: 0.0,
        saturation: 1.0,
        rim_light: 0.0,
        grain: 0.0,
        ..LookParams::default().resolve(0.5)
    }
}

/// Backdrops as an app's RGBA16F texture can hold them: below black, up to and far beyond
/// white, and broken.
const LEVELS: [f32; 12] = [
    -0.5,
    0.0,
    0.25,
    0.5,
    0.75,
    1.0,
    1.5,
    4.0,
    125.0,
    65504.0,
    f32::INFINITY,
    f32::NAN,
];

/// The film of the weakest ready-made set spreads the colours by 12 of 255 or more on every
/// grey, those brighter than white included, and never leaves the range of the display.
#[test]
fn keeps_the_film_visible_over_backdrops_brighter_than_white() {
    let rig = Rig::new(hlsl_sources::VITRUM_GLASS_PS_HLSL);
    let constants = pane(clear(), [56.0, 56.0]);
    let film = GlassEffects::PEARL;
    let mut ran = 0;
    for level in LEVELS.into_iter().filter(|v| v.is_finite()) {
        for phase in [0.0, 2.0, 6.2] {
            let effects = GpuEffects {
                film: [film.film, film.film_nm, film.film_variation, phase],
                ..GpuEffects::default()
            };
            let out = rig.draw(&flat(level), &constants, &effects);
            let middle = (SIZE / 2 * SIZE + SIZE / 2) as usize;
            let most = (0..40)
                .map(|i| {
                    let [r, g, b, _] = out[middle - 20 + i];
                    (r.max(g).max(b) - r.min(g).min(b)) * 255.0
                })
                .fold(0.0, f32::max);
            assert!(most >= 12.0, "backdrop {level}, phase {phase}: {most}");
            ran += 1;
        }
    }
    assert_eq!(ran, 10 * 3);
}

/// Every ready-made set and the strongest values x phases x backdrops x pane sizes x looks.
#[test]
fn keeps_every_pixel_finite_and_in_range_under_all_effects() {
    let rig = Rig::new(hlsl_sources::VITRUM_GLASS_PS_HLSL);
    let mut sets: Vec<[f32; 5]> = GlassEffects::ALL_NAMED
        .iter()
        .map(|(_, e)| {
            [
                e.film,
                e.film_nm,
                e.film_variation,
                e.caustics,
                e.caustic_scale_px,
            ]
        })
        .collect();
    sets.extend([
        [1.0, 80.0, 0.0, 1.0, 24.0],
        [1.0, 1200.0, 1.0, 1.0, 800.0],
        [0.0, 420.0, 0.35, 1.0, 24.0],
    ]);
    let looks = [
        clear(),
        LookParams::from_preset(GlassPreset::Frosted).resolve(0.5),
        LookParams {
            saturation: 2.0,
            grain: 0.25,
            rim_light: 1.0,
            ..LookParams::default()
        }
        .resolve(0.9),
    ];
    let mut ran = 0;
    for look in looks {
        for half in [[56.0, 56.0], [60.0, 2.0], [0.5, 0.5]] {
            let constants = pane(look, half);
            for level in LEVELS {
                let backdrop = flat(level);
                let bare = rig.draw(&backdrop, &constants, &GpuEffects::default());
                for set in &sets {
                    for (phase, frame) in [(0.0, 0.0), (6.2831, 63.0)] {
                        let effects = GpuEffects {
                            film: [set[0], set[1], set[2], phase],
                            light: [set[3], set[4], frame, 0.0],
                        };
                        let what = format!("{half:?} over {level}: {effects:?}");
                        let out = rig.draw(&backdrop, &constants, &effects);
                        for (i, (p, b)) in out.iter().zip(&bare).enumerate() {
                            assert!(
                                p.iter().all(|v| (0.0..=1.0).contains(v)),
                                "{what}: pixel {i} is {p:?}"
                            );
                            assert_eq!(p[3], b[3], "{what}: alpha of pixel {i}");
                            let top = |p: &[f32; 4]| p[0].max(p[1]).max(p[2]);
                            assert!(
                                top(b) <= (0.2 + look.grain) * b[3] || top(p) > 0.05 * b[3],
                                "{what}: pixel {i} went black, {b:?} to {p:?}"
                            );
                        }
                        ran += 1;
                    }
                }
            }
        }
    }
    assert_eq!(ran, 3 * 3 * 12 * 8 * 2);
}
