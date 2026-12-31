//! Still pictures behind the glass, and where on the screen they lie.

use std::fmt;
use std::sync::Arc;

use crate::types::ScreenRect;

/// Largest side of a Direct3D 11 texture.
const MAX_SIDE: u32 = 16384;

/// A still picture for the glass to draw over. Cloning shares the pixels.
#[derive(Clone, PartialEq)]
pub struct BackdropImage {
    width: u32,
    height: u32,
    bgra: Arc<[u8]>,
}

impl BackdropImage {
    /// A picture from tight RGBA rows with straight (not premultiplied) alpha,
    /// laid over black. `None` when a side is 0 or above 16384, or `rgba` is not
    /// `width * height * 4` bytes.
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Self> {
        Self::over_black(width, height, rgba, [2, 1, 0])
    }

    /// As [`Self::from_rgba`], from BGRA rows.
    #[must_use]
    pub fn from_bgra(width: u32, height: u32, bgra: &[u8]) -> Option<Self> {
        Self::over_black(width, height, bgra, [0, 1, 2])
    }

    /// A 1x1 picture of one colour.
    #[must_use]
    pub fn solid(rgb: [u8; 3]) -> Self {
        let [r, g, b] = rgb;
        Self {
            width: 1,
            height: 1,
            bgra: Arc::new([b, g, r, 255]),
        }
    }

    /// Width in pixels.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Height in pixels.
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// The pixels as tight BGRA rows, alpha 255.
    #[must_use]
    pub fn bgra(&self) -> &[u8] {
        &self.bgra
    }

    /// `order` names the source channels that become blue, green and red.
    fn over_black(width: u32, height: u32, pixels: &[u8], order: [usize; 3]) -> Option<Self> {
        let sides = 1..=MAX_SIDE;
        if !sides.contains(&width)
            || !sides.contains(&height)
            || pixels.len() as u64 != u64::from(width) * u64::from(height) * 4
        {
            return None;
        }
        let bgra = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| {
                let alpha = u16::from(p[3]);
                let over = |i: usize| ((u16::from(p[i]) * alpha + 127) / 255) as u8;
                [over(order[0]), over(order[1]), over(order[2]), 255]
            })
            .collect();
        Some(Self {
            width,
            height,
            bgra,
        })
    }
}

impl fmt::Debug for BackdropImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BackdropImage({}x{})", self.width, self.height)
    }
}

/// The screen rectangle a backdrop covers.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum BackdropArea {
    /// The window: the picture covers it, centred, see [`cover_rect`].
    #[default]
    Window,
    /// A fixed screen rectangle; the glass shows the part behind the window.
    Screen(ScreenRect),
}

/// The smallest rectangle with the aspect ratio of a `width` x `height` picture
/// that contains `window`, centred on it. The longer side is rounded up, and an
/// odd pixel of margin goes right or down. Edges saturate at the `i32` limits, so
/// an extreme ratio still covers the window but loses ratio and centring.
/// `None` for an empty window or picture.
#[must_use]
pub fn cover_rect(window: ScreenRect, width: u32, height: u32) -> Option<ScreenRect> {
    let (window_w, window_h) = (u64::from(window.width()), u64::from(window.height()));
    let (w, h) = (u64::from(width), u64::from(height));
    if window_w == 0 || window_h == 0 || w == 0 || h == 0 {
        return None;
    }
    // Both products are of two u32 values, so they fit u64.
    let (cover_w, cover_h) = if window_w * h >= window_h * w {
        (window_w, (window_w * h).div_ceil(w))
    } else {
        ((window_h * w).div_ceil(h), window_h)
    };
    let span = |start: i32, window_len: u64, cover_len: u64| {
        let clamp = |v: i128| v.clamp(i32::MIN.into(), i32::MAX.into()) as i32;
        let low = i128::from(start) - i128::from((cover_len - window_len) / 2);
        (clamp(low), clamp(low + i128::from(cover_len)))
    };
    let (left, right) = span(window.left, window_w, cover_w);
    let (top, bottom) = span(window.top, window_h, cover_h);
    Some(ScreenRect {
        left,
        top,
        right,
        bottom,
    })
}
