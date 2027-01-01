use super::*;
use windows::Win32::Graphics::Gdi::{COLOR_WINDOWTEXT, SYS_COLOR_INDEX};

// `COLORREF` is `0x00BBGGRR`, read here without the production decoder.
fn raw(index: SYS_COLOR_INDEX) -> (u32, [f32; 3]) {
    // SAFETY: `GetSysColor` takes an index by value and has no preconditions.
    let c = unsafe { GetSysColor(index) };
    let rgb = [c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF].map(|v| v as f32 / 255.0);
    (c & 0x00FF_FFFF, rgb)
}

#[test]
fn window_text_is_the_system_text_colour() {
    let rgb = query_window_text_rgb();
    assert_eq!(rgb, raw(COLOR_WINDOWTEXT).1);
    assert!(rgb.iter().all(|v| (0.0..=1.0).contains(v)), "{rgb:?}");
}

#[test]
fn window_text_differs_from_window_only_if_windows_says_so() {
    assert_eq!(
        query_window_text_rgb() != query_window_rgb(),
        raw(COLOR_WINDOWTEXT).0 != raw(COLOR_WINDOW).0
    );
}
