//! Glass over a picture, the desktop wallpaper and the app's own texture.
//!
//! `cargo run --example m14_picture` shows the three scenes for 4 s each and
//! prints how many frames each one drew; a scene at rest draws nothing.
//! `--scene picture|wallpaper|texture` holds one of them for 10 s.

use std::time::{Duration, Instant};

use vitrum::{
    BackdropArea, BackdropImage, GlassOptions, GlassRenderer, Hwnd, cover_rect,
    query_window_monitor,
};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11CreateDevice, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const SCENES: [&str; 3] = ["picture", "wallpaper", "texture"];
const WIDTH: u32 = 640;
const HEIGHT: u32 = 400;
/// One step of the moving pattern, about 30 a second.
const STEP: Duration = Duration::from_millis(33);

/// Tight BGRA rows of soft colour ramps under slanted stripes, moved by `shift` pixels.
fn pattern(shift: u32) -> Vec<u8> {
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let stripe = if (x + y + shift) / 40 % 2 == 0 { 70 } else { 0 };
            let red = (x * 180 / WIDTH) as u8 + stripe;
            let green = (y * 180 / HEIGHT) as u8 + stripe;
            [200 - red / 2, green, red, 255]
        })
        .collect()
}

/// The app's own device, context and texture, as an app with its own drawing has them.
fn app_texture() -> Result<(ID3D11DeviceContext, ID3D11Texture2D), Box<dyn std::error::Error>> {
    let (mut device, mut context, mut texture) = (None, None, None);
    let desc = D3D11_TEXTURE2D_DESC {
        Width: WIDTH,
        Height: HEIGHT,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    // SAFETY: the output slots are live locals and `desc` describes a valid texture.
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        device
            .ok_or("no Direct3D 11 device")?
            .CreateTexture2D(&desc, None, Some(&mut texture))?;
    }
    Ok((
        context.ok_or("no device context")?,
        texture.ok_or("no texture")?,
    ))
}

/// Draws the next step of the pattern into the app's texture.
fn draw(context: &ID3D11DeviceContext, texture: &ID3D11Texture2D, shift: u32) {
    let pixels = pattern(shift);
    // SAFETY: `pixels` holds tight rows for the whole texture, which is on `context`'s device.
    unsafe {
        context.UpdateSubresource(texture, 0, None, pixels.as_ptr().cast(), WIDTH * 4, 0);
    }
}

/// The wallpaper, placed over the window's monitor.
fn wallpaper(
    hwnd: Hwnd,
    options: GlassOptions,
) -> Result<GlassRenderer, Box<dyn std::error::Error>> {
    let image = BackdropImage::desktop_wallpaper()?;
    // Without a wallpaper the picture is the desktop colour, 1x1.
    if (image.width(), image.height()) == (1, 1) {
        println!("wallpaper: none is set, showing the desktop colour");
    }
    // shortcut: the monitor of the window when the scene starts, filled as Windows'
    // "Fill" does; follow WM_MOVE and the wallpaper style in a real app.
    let monitor = query_window_monitor(hwnd).ok_or("no monitor")?.rect;
    let area = cover_rect(monitor, image.width(), image.height()).ok_or("empty monitor")?;
    Ok(GlassRenderer::attach_image(
        hwnd,
        &image,
        BackdropArea::Screen(area),
        options,
    )?)
}

/// Shows one scene for `hold`. Returns `false` when the window was closed.
fn show(window: HWND, scene: &str, hold: Duration) -> Result<bool, Box<dyn std::error::Error>> {
    let hwnd = Hwnd(window.0 as isize);
    let options = GlassOptions::default();
    let mut app = None;
    let mut renderer = match scene {
        "picture" => {
            let image = BackdropImage::from_bgra(WIDTH, HEIGHT, &pattern(0)).ok_or("picture")?;
            GlassRenderer::attach_image(hwnd, &image, BackdropArea::Window, options)?
        }
        "wallpaper" => match wallpaper(hwnd, options) {
            Ok(renderer) => renderer,
            Err(err) => {
                println!("wallpaper: cannot be shown, {err}");
                return Ok(true);
            }
        },
        _ => {
            let (context, texture) = app_texture()?;
            draw(&context, &texture, 0);
            let renderer =
                GlassRenderer::attach_texture(hwnd, &texture, BackdropArea::Window, options)?;
            app = Some((context, texture));
            renderer
        }
    };

    let started = Instant::now();
    let (mut frames, mut shift) = (0u32, 0u32);
    while started.elapsed() < hold {
        let mut message = MSG::default();
        // SAFETY: pumps the messages of this thread.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
            if message.message == WM_QUIT {
                return Ok(false);
            }
            // SAFETY: a message just taken from the queue.
            unsafe { DispatchMessageW(&message) };
        }
        // SAFETY: a plain query; the handle may be gone, which reads as not minimised.
        if !unsafe { IsIconic(window) }.as_bool() && unsafe { IsWindow(Some(window)) }.as_bool() {
            if let Some((context, texture)) = &app {
                shift += 4;
                draw(context, texture, shift);
                renderer.backdrop_changed();
            }
            frames += u32::from(renderer.render_frame(None)?);
        }
        std::thread::sleep(STEP);
    }
    println!("{scene}: {frames} frames drawn in {} s", hold.as_secs());
    Ok(true)
}

extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        // SAFETY: ends the message loop of this thread.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    // SAFETY: forwards the arguments Windows gave this procedure.
    unsafe { DefWindowProcW(window, message, w, l) }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    env_logger::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (scenes, hold) = match args.as_slice() {
        [] => (&SCENES[..], Duration::from_secs(4)),
        ["--scene", name] if SCENES.contains(name) => {
            let at = SCENES.iter().position(|scene| scene == name).unwrap_or(0);
            (&SCENES[at..=at], Duration::from_secs(10))
        }
        _ => {
            eprintln!("usage: m14_picture [--scene {}]", SCENES.join("|"));
            std::process::exit(2);
        }
    };

    // SAFETY: the class name and procedure live as long as the program.
    let window = unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("VitrumM14Picture"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&class);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let mut outer = RECT {
            right: WIDTH as i32,
            bottom: HEIGHT as i32,
            ..Default::default()
        };
        AdjustWindowRectEx(&mut outer, style, false, Default::default())?;
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            class.lpszClassName,
            w!("Vitrum backdrops"),
            style,
            200,
            150,
            outer.right - outer.left,
            outer.bottom - outer.top,
            None,
            None,
            None,
            None,
        )?
    };
    // SAFETY: a window of this thread.
    let _ = unsafe { ShowWindow(window, SW_SHOW) };

    // Each scene's renderer is dropped before the next one takes the window.
    for scene in scenes {
        if !show(window, scene, hold)? {
            break;
        }
    }
    Ok(())
}
