//! Backdrop grid: cell values, ink and calmest spot. Expected values are worked out by hand.

use vitrum::{BackdropGrid, GridCell};

const BLACK: [u8; 3] = [0; 3];
const WHITE: [u8; 3] = [255; 3];
const WHOLE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];

/// A BGRA8 picture from a function giving RGB per pixel.
fn picture(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = f(x, y);
            // Alpha varies: it must not matter.
            out.extend_from_slice(&[b, g, r, (x * 7 + y) as u8]);
        }
    }
    out
}

/// A grid of 4 x 4 px cells; `f` gives the RGB of pixel (px, py) in cell (col, row).
fn grid(f: impl Fn(u32, u32, u32, u32) -> [u8; 3]) -> BackdropGrid {
    let pixels = picture(64, 36, |x, y| f(x / 4, y / 4, x % 4, y % 4));
    BackdropGrid::from_bgra(&pixels, 64, 36).expect("64 x 36 is a valid picture")
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

fn cells(g: &BackdropGrid) -> impl Iterator<Item = GridCell> + '_ {
    (0..BackdropGrid::ROWS)
        .flat_map(|row| (0..BackdropGrid::COLS).map(move |col| (col, row)))
        .map(|(col, row)| g.cell(col, row).expect("inside the grid"))
}

/// WCAG contrast of black and of white against a grey given as an sRGB value.
fn contrasts(grey: f32) -> (f32, f32) {
    let l = if grey <= 0.04045 {
        grey / 12.92
    } else {
        ((grey + 0.055) / 1.055).powf(2.4)
    };
    ((l + 0.05) / 0.05, 1.05 / (l + 0.05))
}

#[test]
fn from_bgra_refuses_wrong_sizes() {
    let ok = 16 * 9 * 4;
    let table: [(usize, u32, u32); 9] = [
        (15 * 9 * 4, 15, 9),
        (16 * 8 * 4, 16, 8),
        (0, 0, 0),
        (ok - 1, 16, 9),
        (ok + 1, 16, 9),
        (ok - 4, 16, 9),
        (ok + 4, 16, 9),
        (ok, u32::MAX, u32::MAX),
        (0, u32::MAX, 9),
    ];
    for (len, w, h) in table {
        assert!(
            BackdropGrid::from_bgra(&vec![0; len], w, h).is_none(),
            "len {len} for {w} x {h}"
        );
    }
    assert!(BackdropGrid::from_bgra(&vec![0; ok], 16, 9).is_some());
    assert_eq!((BackdropGrid::COLS, BackdropGrid::ROWS), (16, 9));
}

#[test]
fn every_edge_pixel_lands_in_its_cell() {
    for (w, h) in [(16, 9), (17, 10), (31, 17), (64, 36), (40, 9)] {
        for i in 0..16u32 {
            let j = i % 9;
            let (x0, x1) = (i * w / 16, (i + 1) * w / 16);
            let (y0, y1) = (j * h / 9, (j + 1) * h / 9);
            let area = ((x1 - x0) * (y1 - y0)) as f32;
            for (px, py) in [(x0, y0), (x1 - 1, y0), (x0, y1 - 1), (x1 - 1, y1 - 1)] {
                let pixels = picture(w, h, |x, y| if (x, y) == (px, py) { WHITE } else { BLACK });
                let g = BackdropGrid::from_bgra(&pixels, w, h).expect("valid size");
                for (n, cell) in cells(&g).enumerate() {
                    let want = if n as u32 == j * 16 + i {
                        1.0 / area
                    } else {
                        0.0
                    };
                    assert!(near(cell.luma, want), "{w} x {h} pixel {px},{py} cell {n}");
                }
            }
        }
    }
}

#[test]
fn cell_values_follow_the_formulas() {
    // (left half, right half, rgb, luma, busy)
    type Row = ([u8; 3], [u8; 3], [f32; 3], f32, f32);
    let table: [Row; 7] = [
        (BLACK, BLACK, [0.0; 3], 0.0, 0.0),
        (WHITE, WHITE, [1.0; 3], 1.0, 0.0),
        ([255, 0, 0], [255, 0, 0], [1.0, 0.0, 0.0], 0.2126, 0.0),
        ([0, 255, 0], [0, 255, 0], [0.0, 1.0, 0.0], 0.7152, 0.0),
        ([0, 0, 255], [0, 0, 255], [0.0, 0.0, 1.0], 0.0722, 0.0),
        (BLACK, WHITE, [0.5; 3], 0.5, 1.0),
        // Greys 0.2 and 0.6: standard deviation 0.2, so busy is their difference.
        ([51; 3], [153; 3], [0.4; 3], 0.4, 0.4),
    ];
    for (left, right, rgb, luma, busy) in table {
        let g = grid(|_, _, x, _| if x < 2 { left } else { right });
        for cell in cells(&g).chain([g.mean()]) {
            assert!(
                near(cell.luma, luma) && near(cell.busy, busy),
                "{left:?}/{right:?} {cell:?}"
            );
            for (got, want) in cell.rgb.into_iter().zip(rgb) {
                assert!(near(got, want), "{left:?}/{right:?} {cell:?}");
            }
            let all = [cell.luma, cell.busy, cell.rgb[0], cell.rgb[1], cell.rgb[2]];
            assert!(all.iter().all(|v| (0.0..=1.0).contains(v)), "{cell:?}");
        }
    }
}

#[test]
fn mean_averages_the_cells_and_cell_stops_at_the_edge() {
    // One white cell and one busy cell among 144.
    let f = |col, row, x, _| match (col, row) {
        (0, 0) => WHITE,
        (15, 8) if x < 2 => WHITE,
        _ => BLACK,
    };
    let g = grid(f);
    let mean = g.mean();
    assert!(near(mean.luma * 144.0, 1.5), "{mean:?}");
    assert!(near(mean.rgb[2] * 144.0, 1.5), "{mean:?}");
    assert!(near(mean.busy * 144.0, 1.0), "{mean:?}");
    assert_eq!(g, grid(f));
    for (col, row) in [(16, 0), (0, 9), (16, 9), (usize::MAX, 0), (0, usize::MAX)] {
        assert!(g.cell(col, row).is_none(), "{col},{row}");
    }
}

#[test]
fn ink_takes_the_better_of_black_and_white() {
    for (grey, black_wins) in [
        (0u8, false),
        (64, false),
        (128, true),
        (200, true),
        (255, true),
    ] {
        let ink = grid(|_, _, _, _| [grey; 3]).ink(WHOLE);
        let (black, white) = contrasts(f32::from(grey) / 255.0);
        let (color, contrast) = if black_wins {
            (0.0, black)
        } else {
            (1.0, white)
        };
        assert_eq!(ink.color, [color; 3], "grey {grey}");
        assert!(
            (ink.contrast - contrast).abs() < 0.01,
            "grey {grey}: {}",
            ink.contrast
        );
    }
    // A rect over dark and light cells takes the better worst case: white is hopeless on the
    // white cell (1.0), black still reaches the contrast it has on the dark grey.
    let g = grid(|col, _, _, _| if col == 0 { [64; 3] } else { WHITE });
    let ink = g.ink(WHOLE);
    assert_eq!(ink.color, [0.0; 3]);
    assert!((ink.contrast - contrasts(64.0 / 255.0).0).abs() < 0.01);
}

#[test]
fn ink_does_not_claim_contrast_that_parts_of_a_busy_cell_break() {
    // Half black, half white: neither ink can be read, and the tie gives white.
    for flip in [false, true] {
        let ink = grid(|_, _, x, y| {
            if (if flip { y } else { x }) < 2 {
                BLACK
            } else {
                WHITE
            }
        })
        .ink(WHOLE);
        assert_eq!(ink.color, [1.0; 3]);
        assert!((ink.contrast - 1.0).abs() < 0.01, "{}", ink.contrast);
    }
    // Greys 0.6 and 1.0: busy 0.4, luma 0.8; black is judged at 0.6.
    let ink = grid(|_, _, x, _| if x < 2 { [153; 3] } else { WHITE }).ink(WHOLE);
    assert_eq!(ink.color, [0.0; 3]);
    assert!(
        (ink.contrast - contrasts(0.6).0).abs() < 0.01,
        "{}",
        ink.contrast
    );
    // Greys 0.0 and 0.4: white is judged at 0.4.
    let ink = grid(|_, _, x, _| if x < 2 { BLACK } else { [102; 3] }).ink(WHOLE);
    assert_eq!(ink.color, [1.0; 3]);
    assert!(
        (ink.contrast - contrasts(0.4).1).abs() < 0.01,
        "{}",
        ink.contrast
    );
    // One quarter white: luma 0.25, busy 0.866, so the greys reach 0.0 and 0.683.
    let ink = grid(|_, _, x, _| if x == 0 { WHITE } else { BLACK }).ink(WHOLE);
    assert_eq!(ink.color, [1.0; 3]);
    let lightest = 0.25 + 3f32.sqrt() / 4.0;
    assert!(
        (ink.contrast - contrasts(lightest).1).abs() < 0.01,
        "{}",
        ink.contrast
    );
}

/// Ink on a picture that is black except for one white cell: black ink can only be picked when
/// the rect touches that cell alone.
fn only_touches(rect: [f32; 4], col: u32, row: u32) -> bool {
    let g = grid(|c, r, _, _| if (c, r) == (col, row) { WHITE } else { BLACK });
    g.ink(rect).color == [0.0; 3]
}

#[test]
fn ink_reads_exactly_the_touched_cells() {
    // A rect of exactly one cell (or a block ending on edges) pulls in no neighbour.
    for row in 0..9 {
        for col in 0..16 {
            let rect = [col as f32 / 16.0, row as f32 / 9.0, 1.0 / 16.0, 1.0 / 9.0];
            assert!(only_touches(rect, col, row), "{rect:?}");
        }
    }
    let g = grid(|c, r, _, _| if c < 5 && r < 2 { WHITE } else { BLACK });
    let block = [0.0, 0.0, 5.0 / 16.0, 1.0 / 9.0 + 1.0 / 9.0];
    assert_eq!(g.ink(block).color, [0.0; 3]);
    // A rect just over an edge does touch the next cell.
    for rect in [[0.0, 0.0, 0.32, 0.2], [0.0, 0.0, 0.3, 0.23]] {
        assert_eq!(g.ink(rect).color, [1.0; 3], "{rect:?}");
    }
}

#[test]
fn ink_outside_the_window_and_without_size_uses_the_nearest_cells() {
    const M: f32 = f32::MAX;
    let table: [([f32; 4], u32, u32); 13] = [
        ([-2.0, 0.5, 1.0, 0.0], 0, 4),
        ([2.0, 0.5, 1.0, 0.0], 15, 4),
        ([0.5, -2.0, 0.0, 1.0], 8, 0),
        ([0.5, 2.0, 0.0, 1.0], 8, 8),
        ([-2.0, -2.0, 0.1, 0.1], 0, 0),
        ([2.0, -2.0, 0.1, 0.1], 15, 0),
        ([-2.0, 2.0, 0.1, 0.1], 0, 8),
        ([1.0, 1.0, 0.5, 0.5], 15, 8),
        ([0.53, 0.5, 0.0, 0.0], 8, 4),
        ([0.53, 0.5, -0.4, -0.4], 8, 4),
        ([M, M, M, M], 15, 8),
        ([-M, -M, M, M], 0, 0),
        ([-M, -M, -M, -M], 0, 0),
    ];
    for (rect, col, row) in table {
        assert!(only_touches(rect, col, row), "{rect:?}");
    }
}

#[test]
fn ink_on_a_non_finite_rect_uses_the_whole_window() {
    // Only the far corner is white, so the whole window differs from any small part.
    let g = grid(|c, r, _, _| if (c, r) == (15, 8) { WHITE } else { [100; 3] });
    let whole = g.ink(WHOLE);
    assert_ne!(whole, g.ink([0.0, 0.0, 0.1, 0.1]));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for field in 0..4 {
            let mut rect = [0.0, 0.0, 0.1, 0.1];
            rect[field] = bad;
            assert_eq!(g.ink(rect), whole, "{rect:?}");
        }
    }
}

fn assert_rect(got: [f32; 4], want: [f32; 4], what: &str) {
    assert!(
        got.iter().zip(want).all(|(a, b)| near(*a, b)),
        "{what}: got {got:?}, want {want:?}"
    );
}

/// Every cell busy except those for which `flat` holds.
fn busy_except(flat: impl Fn(u32, u32) -> bool) -> BackdropGrid {
    grid(|c, r, x, _| if flat(c, r) || x < 2 { BLACK } else { WHITE })
}

#[test]
fn calmest_finds_the_flat_spot() {
    for (col, row, cols, rows) in [(0, 0, 1, 1), (12, 6, 4, 3), (3, 1, 5, 2), (0, 7, 16, 2)] {
        let g =
            busy_except(|c, r| (col..col + cols).contains(&c) && (row..row + rows).contains(&r));
        let size = [cols as f32 / 16.0, rows as f32 / 9.0];
        let want = [col as f32 / 16.0, row as f32 / 9.0, size[0], size[1]];
        assert_rect(g.calmest(size), want, "exact size");
    }
    // A size between cells covers the cells it reaches into and keeps its own width and height.
    let g = busy_except(|c, r| (10..12).contains(&c) && (5..7).contains(&r));
    assert_rect(
        g.calmest([0.1, 0.15]),
        [0.625, 5.0 / 9.0, 0.1, 0.15],
        "partial cells",
    );
}

#[test]
fn calmest_scores_the_mean_of_the_covered_cells() {
    // Columns 0 and 1: one flat and one fully busy cell (mean 0.5). Columns 14 and 15: two cells
    // of busy 0.4 (mean 0.4), which win although their calmest cell is worse.
    let g = grid(|c, r, x, _| match (c, r) {
        (0, 0) => BLACK,
        (14 | 15, 8) if x < 2 => [51; 3],
        (14 | 15, 8) => [153; 3],
        _ if x < 2 => BLACK,
        _ => WHITE,
    });
    assert_rect(
        g.calmest([0.125, 0.1]),
        [0.875, 8.0 / 9.0, 0.125, 0.1],
        "mean",
    );
}

#[test]
fn calmest_ties_go_to_the_middle_then_top_left() {
    let flat = grid(|_, _, _, _| [90; 3]);
    let table: [([f32; 2], [f32; 4]); 4] = [
        ([0.25, 1.0 / 3.0], [0.375, 1.0 / 3.0, 0.25, 1.0 / 3.0]),
        // Two columns and two rows are equally near the middle.
        (
            [0.0625, 2.0 / 9.0],
            [7.0 / 16.0, 3.0 / 9.0, 0.0625, 2.0 / 9.0],
        ),
        (
            [1.0 / 16.0, 1.0 / 9.0],
            [7.0 / 16.0, 4.0 / 9.0, 1.0 / 16.0, 1.0 / 9.0],
        ),
        ([1.0, 1.0], WHOLE),
    ];
    for (size, want) in table {
        assert_rect(flat.calmest(size), want, "flat");
    }
    // Two mirrored flat spots, equally far from the middle: the top one, then the left one.
    let g = busy_except(|c, r| (r == 1 || r == 7) && (c == 2 || c == 13));
    assert_rect(
        g.calmest([0.0625, 1.0 / 9.0]),
        [0.125, 1.0 / 9.0, 0.0625, 1.0 / 9.0],
        "mirrored",
    );
    // A nearer spot beats a top left one.
    let g = busy_except(|c, r| (c, r) == (0, 0) || (c, r) == (9, 5));
    assert_rect(
        g.calmest([0.0625, 0.1]),
        [0.5625, 5.0 / 9.0, 0.0625, 0.1],
        "nearer",
    );
}

#[test]
fn calmest_keeps_any_size_inside_the_window() {
    let g = busy_except(|c, r| c == 15 && r == 8);
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    let sizes = [-1.0, 0.0, 0.01, 0.33, 0.95, 1.0, 7.0, f32::MAX];
    for w in sizes.into_iter().chain(bad) {
        for h in sizes.into_iter().chain(bad) {
            let [x, y, rw, rh] = g.calmest([w, h]);
            let clamp = |v: f32| {
                if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    1.0
                }
            };
            assert_eq!([rw, rh], [clamp(w), clamp(h)], "size {w} {h}");
            assert!(x >= 0.0 && y >= 0.0, "size {w} {h}: {x} {y}");
            assert!(
                x + rw <= 1.0 + 1e-6 && y + rh <= 1.0 + 1e-6,
                "size {w} {h}: {x} {y}"
            );
        }
    }
    assert_rect(
        g.calmest([0.0, 0.0]),
        [0.9375, 8.0 / 9.0, 0.0, 0.0],
        "empty panel",
    );
}

#[test]
fn ink_on_a_primary_colour_follows_its_wcag_luminance() {
    // (rgb, ink, contrast): by hand, (L + 0.05) / 0.05 for black and 1.05 / (L + 0.05) for white,
    // with L = 0.2126 for red, 0.7152 for green, 0.0722 for blue and 0.9278 for yellow.
    let table: [([u8; 3], [u8; 3], f32); 4] = [
        ([255, 0, 0], BLACK, 5.252),
        ([0, 255, 0], BLACK, 15.304),
        ([0, 0, 255], WHITE, 8.592),
        ([255, 255, 0], BLACK, 19.556),
    ];
    for (rgb, color, contrast) in table {
        let ink = grid(|_, _, _, _| rgb).ink(WHOLE);
        assert_eq!(ink.color, color.map(|v| f32::from(v) / 255.0), "{rgb:?}");
        assert!(
            (ink.contrast - contrast).abs() < 0.01,
            "{rgb:?}: {}",
            ink.contrast
        );
    }
}

// Attack: many inputs against references worked out from the brief.

/// A fixed pseudo random byte sequence.
fn noise(seed: u32) -> impl FnMut() -> u8 {
    let mut state = seed;
    move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 24) as u8
    }
}

#[test]
fn attack_every_size_gives_the_mean_and_spread_of_its_own_pixels() {
    let mut ran = 0;
    for w in 16..=49u32 {
        for h in 9..=26u32 {
            let mut next = noise(w * 100 + h);
            let rgb: Vec<[u8; 3]> = (0..w * h).map(|_| [next(), next(), next()]).collect();
            let pixels = picture(w, h, |x, y| rgb[(y * w + x) as usize]);
            let g = BackdropGrid::from_bgra(&pixels, w, h).expect("valid size");
            for (n, cell) in cells(&g).enumerate() {
                let (col, row) = (n as u32 % 16, n as u32 / 16);
                let mut own = Vec::new();
                for y in row * h / 9..(row + 1) * h / 9 {
                    for x in col * w / 16..(col + 1) * w / 16 {
                        own.push(rgb[(y * w + x) as usize].map(|v| f64::from(v) / 255.0));
                    }
                }
                let count = own.len() as f64;
                let luma = |p: &[f64; 3]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
                let mean: f64 = own.iter().map(luma).sum::<f64>() / count;
                let var = own.iter().map(|p| (luma(p) - mean).powi(2)).sum::<f64>() / count;
                let what = format!("{w} x {h} cell {n}");
                assert!(near(cell.luma, mean as f32), "{what} luma");
                assert!(
                    near(cell.busy, (2.0 * var.sqrt()).min(1.0) as f32),
                    "{what} busy"
                );
                for i in 0..3 {
                    let want = own.iter().map(|p| p[i]).sum::<f64>() / count;
                    assert!(near(cell.rgb[i], want as f32), "{what} channel {i}");
                }
                let ink = g.ink([col as f32 / 16.0, row as f32 / 9.0, 0.01, 0.01]);
                assert!(ink.color == [0.0; 3] || ink.color == [1.0; 3], "{what}");
                assert!(
                    (1.0..=21.001).contains(&ink.contrast),
                    "{what}: {}",
                    ink.contrast
                );
            }
            ran += 1;
        }
    }
    assert_eq!(ran, 34 * 18);
}

/// The cells of `n` touched by a span given in half cells, straight from the definition.
fn want_touched(start: i32, len: i32, n: i32) -> Vec<i32> {
    let a = start.clamp(0, 2 * n);
    let b = (start + len.max(0)).clamp(0, 2 * n);
    let found: Vec<i32> = (0..n).filter(|c| 2 * c + 2 > a && 2 * c < b).collect();
    if found.is_empty() {
        vec![start.div_euclid(2).clamp(0, n - 1)]
    } else {
        found
    }
}

#[test]
fn attack_ink_touches_the_right_cells_for_every_span() {
    let mut ran = 0;
    for (n, by_col) in [(16i32, true), (9, false)] {
        for black in 0..n {
            let g = grid(|c, r, _, _| {
                let line = if by_col { c } else { r } as i32;
                if line == black { BLACK } else { WHITE }
            });
            for start in -5..=2 * n + 5 {
                for len in -3..=2 * n + 3 {
                    let (at, size) = (start as f32 / (2 * n) as f32, len as f32 / (2 * n) as f32);
                    let rect = if by_col {
                        [at, 0.4, size, 0.0]
                    } else {
                        [0.4, at, 0.0, size]
                    };
                    // White ink wins exactly when the black line is touched.
                    let got = g.ink(rect).color == [1.0; 3];
                    let want = want_touched(start, len, n).contains(&black);
                    assert_eq!(got, want, "line {black} {rect:?}");
                    ran += 1;
                }
            }
        }
    }
    assert_eq!(ran, 16 * 43 * 39 + 9 * 29 * 25);
}

/// The calmest place by trying every one, with the brief's order of ties.
fn want_calmest(g: &BackdropGrid, cols: usize, rows: usize, w: f32, h: f32) -> [f32; 4] {
    let mut places = Vec::new();
    for row in 0..=9 - rows {
        for col in 0..=16 - cols {
            let mut busy = 0.0f64;
            for r in row..row + rows {
                for c in col..col + cols {
                    busy += f64::from(g.cell(c, r).expect("inside").busy);
                }
            }
            let (x, y) = (col as f64 / 16.0, row as f64 / 9.0);
            let off = (x + f64::from(w) / 2.0 - 0.5).hypot(y + f64::from(h) / 2.0 - 0.5);
            places.push((busy / (cols * rows) as f64, off, [x as f32, y as f32, w, h]));
        }
    }
    let least = places.iter().fold(f64::MAX, |m, p| m.min(p.0));
    places.retain(|p| p.0 <= least + 1e-6);
    let nearest = places.iter().fold(f64::MAX, |m, p| m.min(p.1));
    places
        .iter()
        .find(|p| p.1 <= nearest + 1e-6)
        .expect("a place")
        .2
}

#[test]
fn attack_calmest_matches_trying_every_place() {
    // Noise, few levels (many exact ties) and repeating patterns (sums in different orders).
    let mut grids = Vec::new();
    for seed in 0..4 {
        let mut next = noise(seed);
        let spread: Vec<u8> = (0..144).map(|_| next()).collect();
        grids.push(grid(|c, r, x, _| {
            if x < 2 {
                BLACK
            } else {
                [spread[(r * 16 + c) as usize]; 3]
            }
        }));
        let few: Vec<u8> = (0..144).map(|_| (next() % 2) * 70).collect();
        grids.push(grid(|c, r, x, _| {
            if x < 2 {
                BLACK
            } else {
                [few[(r * 16 + c) as usize]; 3]
            }
        }));
    }
    for period in [2, 3, 5] {
        grids.push(grid(|c, r, x, _| {
            if x < 2 {
                BLACK
            } else {
                [(37 * ((c + r) % period) + 11) as u8; 3]
            }
        }));
    }
    let mut ran = 0;
    for (i, g) in grids.iter().enumerate() {
        for cols in 1..=16usize {
            for rows in 1..=9usize {
                for short in [0.0, 0.4] {
                    let w = (cols as f32 - short) / 16.0;
                    let h = (rows as f32 - short) / 9.0;
                    let want = want_calmest(g, cols, rows, w, h);
                    assert_rect(
                        g.calmest([w, h]),
                        want,
                        &format!("grid {i} {cols} x {rows}"),
                    );
                    ran += 1;
                }
            }
        }
    }
    assert_eq!(ran, 11 * 16 * 9 * 2);
}

#[test]
fn attack_calmest_does_not_call_a_small_difference_a_tie() {
    // One level of grey in one of 135 cells moves the mean by 1 / 255 / 135, about 3e-5.
    let g = grid(|c, r, x, _| {
        if (c, r) == (0, 4) && x >= 2 {
            [1; 3]
        } else {
            BLACK
        }
    });
    assert_rect(
        g.calmest([0.9375, 1.0]),
        [0.0625, 0.0, 0.9375, 1.0],
        "tiny difference",
    );
}

#[test]
fn attack_ink_on_a_flat_colour_is_the_better_of_black_and_white() {
    let linear = |v: u8| {
        let c = f32::from(v) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut wrong = Vec::new();
    let mut ran = 0;
    for n in 0..216u32 {
        let rgb = [n / 36, n / 6 % 6, n % 6].map(|v| (v * 51) as u8);
        let l = 0.2126 * linear(rgb[0]) + 0.7152 * linear(rgb[1]) + 0.0722 * linear(rgb[2]);
        let (black, white) = ((l + 0.05) / 0.05, 1.05 / (l + 0.05));
        let (color, contrast) = if white >= black {
            (1.0, white)
        } else {
            (0.0, black)
        };
        let ink = grid(|_, _, _, _| rgb).ink(WHOLE);
        if ink.color != [color; 3] || (ink.contrast - contrast).abs() > 0.05 {
            wrong.push((rgb, ink.color[0], ink.contrast, color, contrast));
        }
        ran += 1;
    }
    assert_eq!(ran, 216);
    assert!(
        wrong.is_empty(),
        "{} of 216 colours, first (rgb, ink, claimed, better ink, real): {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(4)]
    );
}
