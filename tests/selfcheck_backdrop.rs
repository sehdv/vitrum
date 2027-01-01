//! Picture backdrops: what a `BackdropImage` holds and where it lies.

use vitrum::{BackdropArea, BackdropImage, ScreenRect, cover_rect};

#[test]
fn keeps_the_pixels_as_tight_bgra() {
    // 2x3, every byte different, so a swapped channel, row or column shows.
    let input: Vec<u8> = (0..6u8)
        .flat_map(|i| [i * 10 + 1, i * 10 + 2, i * 10 + 3, 255])
        .collect();
    let swapped: Vec<u8> = (0..6u8)
        .flat_map(|i| [i * 10 + 3, i * 10 + 2, i * 10 + 1, 255])
        .collect();

    let rgba = BackdropImage::from_rgba(2, 3, &input).unwrap();
    let bgra = BackdropImage::from_bgra(2, 3, &input).unwrap();

    assert_eq!((rgba.width(), rgba.height()), (2, 3));
    assert_eq!((bgra.width(), bgra.height()), (2, 3));
    assert_eq!(rgba.bgra(), swapped);
    assert_eq!(bgra.bgra(), input);
}

#[test]
fn lays_straight_alpha_over_black() {
    // alpha, then [200, 255, 1] laid over black, rounded to the nearest
    let table: [(u8, [u8; 3]); 5] = [
        (0, [0, 0, 0]),
        (1, [1, 1, 0]),
        (128, [100, 128, 1]),
        (254, [199, 254, 1]),
        (255, [200, 255, 1]),
    ];
    for (alpha, [a, b, c]) in table {
        let pixel = [200, 255, 1, alpha];
        let bgra = BackdropImage::from_bgra(1, 1, &pixel).unwrap();
        assert_eq!(bgra.bgra(), [a, b, c, 255], "bgra, alpha {alpha}");
        let rgba = BackdropImage::from_rgba(1, 1, &pixel).unwrap();
        assert_eq!(rgba.bgra(), [c, b, a, 255], "rgba, alpha {alpha}");
    }
}

#[test]
fn refuses_bad_sizes() {
    let bytes = vec![0u8; 16385 * 4];
    let table: [(u32, u32, usize); 12] = [
        (0, 1, 0),
        (1, 0, 0),
        (0, 0, 0),
        (2, 2, 15),
        (2, 2, 17),
        (2, 2, 12),
        (2, 2, 20),
        (16385, 1, 16385 * 4),
        (1, 16385, 16385 * 4),
        (u32::MAX, u32::MAX, 4),
        (1 << 16, 1 << 16, 0),
        (1 << 31, 2, 0),
    ];
    for (w, h, len) in table {
        assert_eq!(
            BackdropImage::from_rgba(w, h, &bytes[..len]),
            None,
            "rgba {w}x{h} len {len}"
        );
        assert_eq!(
            BackdropImage::from_bgra(w, h, &bytes[..len]),
            None,
            "bgra {w}x{h} len {len}"
        );
    }
    for (w, h) in [(16384, 1), (1, 16384)] {
        let image = BackdropImage::from_rgba(w, h, &bytes[..16384 * 4]).unwrap();
        assert_eq!((image.width(), image.height()), (w, h));
    }
}

#[test]
fn behaves_as_a_cheap_value() {
    let solid = BackdropImage::solid([1, 2, 3]);
    assert_eq!((solid.width(), solid.height()), (1, 1));
    assert_eq!(solid.bgra(), [3, 2, 1, 255]);
    assert_eq!(
        Some(&solid),
        BackdropImage::from_rgba(1, 1, &[1, 2, 3, 255]).as_ref()
    );
    assert_ne!(solid, BackdropImage::solid([1, 2, 4]));

    let wide = BackdropImage::from_bgra(3, 2, &[9; 24]).unwrap();
    let tall = BackdropImage::from_bgra(2, 3, &[9; 24]).unwrap();
    assert_ne!(wide, tall);
    assert_eq!(wide.clone().bgra().as_ptr(), wide.bgra().as_ptr());

    let debug = format!("{wide:?}");
    assert!(debug.contains('3') && debug.contains('2'), "{debug}");
    assert!(!debug.contains('9') && !debug.contains("255"), "{debug}");

    assert_eq!(BackdropArea::default(), BackdropArea::Window);
}

fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

fn contains(outer: ScreenRect, inner: ScreenRect) -> bool {
    outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

#[test]
fn covers_the_window_with_the_smallest_centred_rectangle() {
    let sides = [1, 2, 3, 7, 16, 99, 100, 1080, 1920, 16384];
    let origins = [(0, 0), (-1921, -7), (3840, 500)];
    for (x, y) in origins {
        for case in 0..sides.len().pow(4) {
            let side = |place: u32| sides[case / sides.len().pow(place) % sides.len()];
            let (ww, wh, pw, ph) = (side(0), side(1), side(2), side(3));
            let window = ScreenRect::from_xywh(x, y, ww, wh);
            let cover = cover_rect(window, pw as u32, ph as u32).unwrap();
            let case = format!("window {window:?} picture {pw}x{ph} cover {cover:?}");
            assert!(contains(cover, window), "{case}");

            let (cw, ch) = (i64::from(cover.width()), i64::from(cover.height()));
            let (ww, wh) = (i64::from(ww), i64::from(wh));
            let (pw, ph) = (i64::from(pw), i64::from(ph));
            // One side is the window's, the other is the exact ratio rounded up.
            if ww * ph >= wh * pw {
                assert_eq!(cw, ww, "{case}");
                assert!(ch * pw >= ww * ph && (ch - 1) * pw < ww * ph, "{case}");
            } else {
                assert_eq!(ch, wh, "{case}");
                assert!(cw * ph >= wh * pw && (cw - 1) * ph < wh * pw, "{case}");
            }
            // The odd pixel of a margin goes right or down.
            let dx = (cover.right - window.right) - (window.left - cover.left);
            let dy = (cover.bottom - window.bottom) - (window.top - cover.top);
            assert!((0..=1).contains(&dx) && (0..=1).contains(&dy), "{case}");
        }
    }
}

#[test]
fn has_nothing_to_cover_for_an_empty_window_or_picture() {
    let window = rect(0, 0, 10, 10);
    for empty in [
        rect(0, 0, 0, 10),
        rect(0, 0, 10, 0),
        rect(5, 5, 5, 5),
        rect(10, 0, 0, 10),
        rect(0, 10, 10, 0),
    ] {
        assert_eq!(cover_rect(empty, 4, 4), None, "{empty:?}");
    }
    for (w, h) in [(0, 4), (4, 0), (0, 0)] {
        assert_eq!(cover_rect(window, w, h), None, "{w}x{h}");
    }
}

#[test]
fn saturates_and_still_covers() {
    const MIN: i32 = i32::MIN;
    const MAX: i32 = i32::MAX;
    let windows = [
        rect(0, 0, 4000, 1),
        rect(0, 0, 1, 4000),
        rect(MIN, MIN, MAX, MAX),
        rect(MIN, 0, MAX, 1),
        rect(0, MIN, 1, MAX),
        rect(MIN, MIN, MIN + 10, MIN + 10),
        rect(MAX - 10, MAX - 10, MAX, MAX),
    ];
    let pictures = [
        (1, 1),
        (1, 16384),
        (16384, 1),
        (1, u32::MAX),
        (u32::MAX, 1),
        (u32::MAX, u32::MAX),
    ];
    for window in windows {
        for (w, h) in pictures {
            let cover = cover_rect(window, w, h).unwrap();
            assert!(contains(cover, window), "{window:?} {w}x{h} {cover:?}");
        }
    }
}

#[test]
fn rounds_every_colour_under_every_alpha() {
    // One picture holds every alpha against every channel value.
    let input: Vec<u8> = (0..=255u8)
        .flat_map(|c| (0..=255u8).flat_map(move |a| [c, 255 - c, c ^ 0x5a, a]))
        .collect();
    let over = |v: u8, a: u8| (f64::from(v) * f64::from(a) / 255.0).round() as u8;
    let bgra = BackdropImage::from_bgra(256, 256, &input).unwrap();
    let rgba = BackdropImage::from_rgba(256, 256, &input).unwrap();
    assert_eq!(bgra.bgra().len(), input.len());
    assert_eq!(rgba.bgra().len(), input.len());
    for (i, p) in input.chunks(4).enumerate() {
        let [x, y, z] = [over(p[0], p[3]), over(p[1], p[3]), over(p[2], p[3])];
        assert_eq!(&bgra.bgra()[i * 4..i * 4 + 4], [x, y, z, 255], "bgra {p:?}");
        assert_eq!(&rgba.bgra()[i * 4..i * 4 + 4], [z, y, x, 255], "rgba {p:?}");
    }
    // The result is opaque, so laying it over black again changes nothing.
    assert_eq!(BackdropImage::from_bgra(256, 256, bgra.bgra()), Some(bgra));
}

#[test]
fn accepts_exactly_the_matching_sizes() {
    let sides = [0, 1, 2, 3, 5, 16383, 16384, 16385, 1 << 30, u32::MAX];
    let bytes = vec![7u8; (1 << 20) + 4];
    let (mut accepted, mut refused) = (0, 0);
    for w in sides {
        for h in sides {
            let exact = u128::from(w) * u128::from(h) * 4;
            // The exact length and its neighbours, where they are small enough to make.
            let near = [-4, -1, 0, 1, 4].map(|d| exact.checked_add_signed(d));
            let lens: std::collections::BTreeSet<u128> =
                near.into_iter().flatten().chain([0, 4]).collect();
            for len in lens {
                if len > 1 << 20 {
                    continue;
                }
                let fits = (1..=16384).contains(&w) && (1..=16384).contains(&h) && len == exact;
                let data = &bytes[..len as usize];
                let case = format!("{w}x{h} len {len}");
                assert_eq!(
                    BackdropImage::from_rgba(w, h, data).is_some(),
                    fits,
                    "{case}"
                );
                assert_eq!(
                    BackdropImage::from_bgra(w, h, data).is_some(),
                    fits,
                    "{case}"
                );
                if fits {
                    accepted += 1;
                } else {
                    refused += 1;
                }
            }
        }
    }
    // 1, 2, 3, 5 squared, and each of those against 16383 and 16384 both ways.
    assert_eq!(accepted, 32);
    assert!(refused > 300, "{refused}");
}

#[test]
fn matches_exact_arithmetic_at_every_edge() {
    const MIN: i32 = i32::MIN;
    const MAX: i32 = i32::MAX;
    let edges = [
        MIN,
        MIN + 1,
        -1921,
        -1,
        0,
        1,
        2,
        7,
        1080,
        4000,
        MAX - 1,
        MAX,
    ];
    let sides = [
        0,
        1,
        2,
        3,
        1080,
        16384,
        16385,
        1 << 31,
        u32::MAX - 1,
        u32::MAX,
    ];
    let fit = |v: i128| i32::try_from(v).unwrap_or(if v < 0 { MIN } else { MAX });
    let mut covered = 0;
    for case in 0..edges.len().pow(4) {
        let edge = |place: u32| edges[case / edges.len().pow(place) % edges.len()];
        let window = rect(edge(0), edge(1), edge(2), edge(3));
        let ww = i128::from(window.right) - i128::from(window.left);
        let wh = i128::from(window.bottom) - i128::from(window.top);
        for width in sides {
            for height in sides {
                let (pw, ph) = (i128::from(width), i128::from(height));
                let expected = (ww > 0 && wh > 0 && pw > 0 && ph > 0).then(|| {
                    // Never narrower than the window, never lower, else the ratio rounded up.
                    let cw = ww.max((wh * pw + ph - 1) / ph);
                    let ch = wh.max((ww * ph + pw - 1) / pw);
                    let left = i128::from(window.left) - (cw - ww) / 2;
                    let top = i128::from(window.top) - (ch - wh) / 2;
                    rect(fit(left), fit(top), fit(left + cw), fit(top + ch))
                });
                let cover = cover_rect(window, width, height);
                assert_eq!(cover, expected, "{window:?} {width}x{height}");
                if let Some(cover) = cover {
                    assert!(contains(cover, window), "{window:?} {width}x{height}");
                    covered += 1;
                }
            }
        }
    }
    // 66 rising pairs of edges on each axis, 9 x 9 pictures.
    assert_eq!(covered, 66 * 66 * 81);
}

#[test]
fn shows_only_the_size_and_crosses_threads() {
    fn threads<T: Send + Sync + 'static>() {}
    threads::<BackdropImage>();
    threads::<BackdropArea>();

    let dark = BackdropImage::from_bgra(3, 2, &[0; 24]).unwrap();
    let light = BackdropImage::from_bgra(3, 2, &[200; 24]).unwrap();
    assert_ne!(dark, light);
    assert_eq!(format!("{dark:?}"), format!("{light:?}"));
    let turned = BackdropImage::from_bgra(2, 3, &[0; 24]).unwrap();
    assert_ne!(format!("{dark:?}"), format!("{turned:?}"));

    let screen = BackdropArea::Screen(rect(-5, 0, 5, 9));
    let copy = screen;
    assert_eq!(copy, screen);
    assert_ne!(screen, BackdropArea::Window);
    assert_ne!(screen, BackdropArea::Screen(rect(-5, 0, 5, 8)));
}
