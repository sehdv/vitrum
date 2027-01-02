//! What lies behind each part of a window: a 16 x 9 grid of brightness, colour and busyness.

use crate::color::linear_to_srgb;
use crate::contrast::{relative_luminance, wcag_contrast_ratio};
use crate::types::{RegionStats, compute_bgra_stats};

/// Slack for rects and sizes that end on a cell edge but miss it by a rounding error (in cells).
const EDGE: f32 = 1e-4;
/// Contrasts closer than this are equal: half black, half white misses 1:1 by a rounding error.
const EVEN_CONTRAST: f32 = 1e-4;
/// Busyness scores and distances closer than this are equal.
const TIE: f64 = 1e-6;

/// Averages of one cell of a [`BackdropGrid`], all in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridCell {
    /// Rec.709 brightness of the mean colour.
    pub luma: f32,
    /// Mean sRGB colour.
    pub rgb: [f32; 3],
    /// Twice the standard deviation of the pixels' brightness, limited to 1.
    pub busy: f32,
}

/// Text colour for a rect, from [`BackdropGrid::ink`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    /// Black or white.
    pub color: [f32; 3],
    /// WCAG contrast of `color` against the worst part of the rect.
    pub contrast: f32,
}

/// The area behind a window as `COLS` x `ROWS` cells.
#[derive(Debug, Clone, PartialEq)]
pub struct BackdropGrid {
    cells: [GridCell; Self::COLS * Self::ROWS],
}

impl BackdropGrid {
    /// Cells from left to right.
    pub const COLS: usize = 16;
    /// Cells from top to bottom.
    pub const ROWS: usize = 9;

    /// Reads a tightly packed BGRA8 picture of at least `COLS` x `ROWS` px.
    #[must_use]
    pub fn from_bgra(pixels: &[u8], width: u32, height: u32) -> Option<Self> {
        let (w, h) = (width as usize, height as usize);
        let len = w.checked_mul(h).and_then(|n| n.checked_mul(4));
        if w < Self::COLS || h < Self::ROWS || len != Some(pixels.len()) {
            return None;
        }
        let cells = std::array::from_fn(|i| {
            let (col, row) = (i % Self::COLS, i / Self::COLS);
            let left = col * w / Self::COLS * 4;
            let right = (col + 1) * w / Self::COLS * 4;
            let own: Vec<u8> = (row * h / Self::ROWS..(row + 1) * h / Self::ROWS)
                .flat_map(|y| &pixels[y * w * 4..][left..right])
                .copied()
                .collect();
            read_cell(&own)
        });
        Some(Self { cells })
    }

    /// The cell in column `col` and row `row`, counted from the top left.
    #[must_use]
    pub fn cell(&self, col: usize, row: usize) -> Option<GridCell> {
        (col < Self::COLS && row < Self::ROWS).then(|| self.cells[row * Self::COLS + col])
    }

    /// The plain average of all cells.
    #[must_use]
    pub fn mean(&self) -> GridCell {
        let avg = |f: fn(&GridCell) -> f32| {
            (self.cells.iter().map(f).sum::<f32>() / self.cells.len() as f32).min(1.0)
        };
        GridCell {
            luma: avg(|c| c.luma),
            rgb: [avg(|c| c.rgb[0]), avg(|c| c.rgb[1]), avg(|c| c.rgb[2])],
            busy: avg(|c| c.busy),
        }
    }

    /// Black or white text for `rect` (x, y, width, height in window fractions), whichever
    /// reads better on the worst cell it touches.
    ///
    /// A busy cell is judged by its mean colour and by greys half its `busy` darker and lighter.
    /// This is a spread, not the extremes: a few very light or dark pixels, such as a thin line,
    /// can read worse than the returned contrast.
    #[must_use]
    pub fn ink(&self, rect: [f32; 4]) -> Ink {
        let whole = [0.0, 0.0, 1.0, 1.0];
        let [x, y, w, h] = if rect.iter().all(|v| v.is_finite()) {
            rect
        } else {
            whole
        };
        let (mut black, mut white) = (f32::MAX, f32::MAX);
        for row in touched(y, h, Self::ROWS) {
            for col in touched(x, w, Self::COLS) {
                let cell = self.cells[row * Self::COLS + col];
                // The grey that is as bright as the mean colour under WCAG, which luma is not.
                let mid = linear_to_srgb(relative_luminance(cell.rgb));
                // A busy cell holds darker and lighter parts than its mean.
                for step in [-0.5, 0.0, 0.5] {
                    let grey = [(mid + step * cell.busy).clamp(0.0, 1.0); 3];
                    black = black.min(wcag_contrast_ratio([0.0; 3], grey));
                    white = white.min(wcag_contrast_ratio([1.0; 3], grey));
                }
            }
        }
        if white >= black - EVEN_CONTRAST {
            Ink {
                color: [1.0; 3],
                contrast: white,
            }
        } else {
            Ink {
                color: [0.0; 3],
                contrast: black,
            }
        }
    }

    /// Where a panel of `size` (width, height in window fractions) covers the least busy cells,
    /// as x, y, width, height. Ties go to the place nearest the middle, then top left.
    #[must_use]
    pub fn calmest(&self, size: [f32; 2]) -> [f32; 4] {
        let [w, h] = size.map(|v| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                1.0
            }
        });
        let span = |v: f32, n: usize| (v * n as f32 - EDGE).ceil().max(1.0) as usize;
        let (cols, rows) = (span(w, Self::COLS), span(h, Self::ROWS));
        // (busyness, distance from the middle, rect), top left first.
        let mut places = Vec::new();
        for row in 0..=Self::ROWS - rows {
            for col in 0..=Self::COLS - cols {
                // Summed in f64, so the order of the cells does not split a tie.
                let busy: f64 = (row..row + rows)
                    .flat_map(|r| &self.cells[r * Self::COLS + col..][..cols])
                    .map(|c| f64::from(c.busy))
                    .sum();
                let x = (col as f32 / Self::COLS as f32).min(1.0 - w);
                let y = (row as f32 / Self::ROWS as f32).min(1.0 - h);
                let off = (x + w / 2.0 - 0.5).hypot(y + h / 2.0 - 0.5);
                places.push((busy / (cols * rows) as f64, f64::from(off), [x, y, w, h]));
            }
        }
        let least = places.iter().fold(f64::MAX, |m, p| m.min(p.0));
        places.retain(|p| p.0 <= least + TIE);
        let nearest = places.iter().fold(f64::MAX, |m, p| m.min(p.1));
        // At least the place with that distance is left.
        places
            .into_iter()
            .find(|p| p.1 <= nearest + TIE)
            .map_or([0.0, 0.0, w, h], |p| p.2)
    }
}

/// The cells of `n` that the span touches; a span outside the window gives the nearest one.
fn touched(start: f32, len: f32, n: usize) -> std::ops::RangeInclusive<usize> {
    let in_cells = |v: f32| (v * n as f32).clamp(0.0, n as f32);
    let first = ((in_cells(start) + EDGE).floor() as usize).min(n - 1);
    let end = (in_cells(start + len.max(0.0)) - EDGE).ceil() as usize;
    first..=end.saturating_sub(1).clamp(first, n - 1)
}

/// The values of one cell from its BGRA8 pixels.
fn read_cell(bgra: &[u8]) -> GridCell {
    let stats = |px: &[u8]| -> RegionStats {
        compute_bgra_stats(px).expect("a cell holds at least one pixel")
    };
    let lumas = || {
        bgra.as_chunks::<4>()
            .0
            .iter()
            .map(|px| f64::from(stats(px).mean_luma))
    };
    let count = (bgra.len() / 4) as f64;
    let mean = lumas().sum::<f64>() / count;
    let spread = (lumas().map(|l| (l - mean).powi(2)).sum::<f64>() / count).sqrt();
    let all = stats(bgra);
    GridCell {
        luma: all.mean_luma.min(1.0),
        rgb: [all.mean_r, all.mean_g, all.mean_b].map(|v| (v / 255.0).min(1.0)),
        busy: (2.0 * spread).min(1.0) as f32,
    }
}
