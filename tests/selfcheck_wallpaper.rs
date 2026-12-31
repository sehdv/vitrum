//! Attack tests for `BackdropImage::from_file` and `BackdropImage::desktop_wallpaper`.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use vitrum::{BackdropImage, CaptureError};
use windows::Win32::Graphics::Gdi::{COLOR_DESKTOP, GetSysColor};
use windows::Win32::System::Com::{
    APTTYPE, APTTYPEQUALIFIER, APTTYPEQUALIFIER_IMPLICIT_MTA, CoGetApartmentType,
};
use windows::Win32::System::WinRT::{
    RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};

/// A folder of its own per test, removed again when it goes out of scope.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("vitrum_wall_{}_{name}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp folder");
        Self(dir)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).expect("write picture");
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// BMP bytes. `pixel(x, y)` is BGRA with y counted from the top. 24 bit uses the
/// 40 byte header; 32 bit uses the V5 header, which is what carries alpha.
fn bmp(w: u32, h: u32, bits: u16, top_down: bool, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Vec<u8> {
    let header: u32 = if bits == 32 { 124 } else { 40 };
    let bytes = u32::from(bits / 8);
    let row = (w * bytes).next_multiple_of(4);
    let mut out = b"BM".to_vec();
    let height = if top_down { -(h as i32) } else { h as i32 };
    for v in [
        14 + header + row * h,
        0,
        14 + header,
        header,
        w,
        height as u32,
    ] {
        out.extend(v.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes());
    out.extend(bits.to_le_bytes());
    let compression: u32 = if bits == 32 { 3 } else { 0 };
    for v in [compression, row * h, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    if bits == 32 {
        for mask in [0x00FF_0000u32, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000] {
            out.extend(mask.to_le_bytes());
        }
        out.extend(0x7352_4742u32.to_le_bytes()); // sRGB
        out.resize(14 + header as usize, 0);
    }
    for stored in 0..h {
        let y = if top_down { stored } else { h - 1 - stored };
        let start = out.len();
        for x in 0..w {
            out.extend(&pixel(x, y)[..bytes as usize]);
        }
        out.resize(start + row as usize, 0);
    }
    out
}

fn colours(x: u32, y: u32) -> [u8; 4] {
    let n = (y * 16 + x) as u8;
    [n, 255 - n, n.wrapping_mul(7), 255]
}

/// An 8 bit RGB PNG with one stored (uncompressed) deflate block.
fn png(w: u32, h: u32) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend((data.len() as u32).to_be_bytes());
        let body = [kind.as_slice(), data].concat();
        let crc = body.iter().fold(!0u32, |c, &b| {
            (0..8).fold(c ^ u32::from(b), |c, _| {
                (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
            })
        });
        out.extend(&body);
        out.extend((!crc).to_be_bytes());
    }
    let raw: Vec<u8> = (0..h)
        .flat_map(|y| std::iter::once(0).chain((0..w * 3).map(move |x| (x + y) as u8)))
        .collect();
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| {
        let a = (a + u32::from(v)) % 65521;
        (a, (b + a) % 65521)
    });
    let len = u16::try_from(raw.len()).expect("one block");
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend(len.to_le_bytes());
    zlib.extend((!len).to_le_bytes());
    zlib.extend(&raw);
    zlib.extend(((b << 16) | a).to_be_bytes());
    let mut header = [w.to_be_bytes(), h.to_be_bytes()].concat();
    header.extend([8, 2, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[test]
fn pixels_arrive_exactly() {
    let dir = Folder::new("exact");
    for (w, h) in [(1, 1), (3, 2), (5, 7), (16, 16)] {
        for (bits, top_down) in [(24, false), (24, true), (32, false), (32, true)] {
            let path = dir.file("p.bmp", &bmp(w, h, bits, top_down, colours));
            let image = BackdropImage::from_file(&path).expect("a good picture");
            let want: Vec<u8> = (0..h)
                .flat_map(|y| (0..w).flat_map(move |x| colours(x, y)))
                .collect();
            assert_eq!((image.width(), image.height()), (w, h), "{bits} {top_down}");
            assert_eq!(image.bgra(), want, "{w}x{h} {bits} {top_down}");
        }
    }
}

#[test]
fn translucent_pixels_lie_over_black() {
    let dir = Folder::new("alpha");
    let pixel = |x: u32, _| [200, 100, 50, [0, 1, 128, 255][x as usize]];
    let path = dir.file("a.bmp", &bmp(4, 1, 32, false, pixel));
    let source: Vec<u8> = (0..4).flat_map(|x| pixel(x, 0)).collect();
    assert_eq!(
        BackdropImage::from_file(&path).expect("a good picture"),
        BackdropImage::from_bgra(4, 1, &source).expect("valid")
    );
}

#[test]
fn a_png_loads() {
    let dir = Folder::new("png");
    let image = BackdropImage::from_file(&dir.file("p.png", &png(4, 3))).expect("a good PNG");
    assert_eq!((image.width(), image.height()), (4, 3));
    // RGB (0, 1, 2) is stored blue first.
    assert_eq!(image.bgra()[..4], [2, 1, 0, 255]);
}

#[test]
fn large_pictures_are_scaled_to_4096() {
    let dir = Folder::new("scale");
    let cases = [
        ((8192, 2), (4096, 1)),
        ((2, 8192), (1, 4096)),
        ((5000, 30), (4096, 25)),
        ((30, 5000), (25, 4096)),
        ((4097, 1), (4096, 1)),
        ((16384, 1), (4096, 1)),
        ((4096, 1), (4096, 1)),
        ((1, 4096), (1, 4096)),
    ];
    for ((w, h), want) in cases {
        let path = dir.file("s.bmp", &bmp(w, h, 24, false, |_, _| [10, 120, 240, 255]));
        let image = BackdropImage::from_file(&path).expect("a large picture");
        assert_eq!((image.width(), image.height()), want, "{w}x{h}");
        let off = image
            .bgra()
            .as_chunks::<4>()
            .0
            .iter()
            .find(|p| **p != [10, 120, 240, 255]);
        assert_eq!(off, None, "{w}x{h}");
    }
}

#[test]
fn bad_input_is_an_error() {
    let dir = Folder::new("bad");
    let good = bmp(16, 16, 24, false, colours);
    let real = dir.file("real.bmp", &good);
    let mut with_nul = real.into_os_string();
    with_nul.push("\0.txt");
    let mut paths = vec![
        dir.0.join("missing.bmp"),
        dir.0.join("no_folder").join("missing.bmp"),
        dir.0.clone(),
        PathBuf::new(),
        PathBuf::from(with_nul),
    ];
    let files: [(&str, &[u8]); 7] = [
        ("empty.bmp", &[]),
        ("text.bmp", b"this is not a picture, only a text file\n"),
        ("magic.bmp", &good[..2]),
        ("header.bmp", &good[..30]),
        ("no_pixels.bmp", &good[..54]),
        ("half.bmp", &good[..good.len() / 2]),
        ("one_short.bmp", &good[..good.len() - 1]),
    ];
    paths.extend(files.map(|(name, bytes)| dir.file(name, bytes)));
    for path in paths {
        let result = BackdropImage::from_file(&path);
        assert!(result.is_err(), "{path:?} gave {result:?}");
    }
}

/// A one-colour 16x16 GIF. A clear code after every second pixel keeps every
/// LZW code 3 bits wide.
fn gif() -> Vec<u8> {
    let mut out =
        b"GIF89a\x10\0\x10\0\x80\0\0\x0a\x78\xf0\0\0\0,\0\0\0\0\x10\0\x10\0\0\x02".to_vec();
    let codes: Vec<u32> = (0..128).flat_map(|_| [4, 0, 0]).chain([5]).collect();
    let (mut data, mut bits, mut held) = (Vec::new(), 0u32, 0);
    for code in codes {
        bits |= code << held;
        held += 3;
        while held >= 8 {
            data.push(bits as u8);
            (bits, held) = (bits >> 8, held - 8);
        }
    }
    data.push(bits as u8);
    out.push(data.len() as u8);
    out.extend(data);
    out.extend([0, b';']);
    out
}

/// A grey 64x64 JPEG: each Huffman table has one 1 bit code, so each of the 64
/// blocks is the two bits `00`.
fn jpeg() -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xDB, 0, 67, 0];
    out.extend([1u8; 64]);
    out.extend([0xFF, 0xC0, 0, 11, 8, 0, 64, 0, 64, 1, 1, 0x11, 0]);
    for class in [0x00, 0x10] {
        out.extend([0xFF, 0xC4, 0, 20, class, 1]);
        out.extend([0u8; 16]);
    }
    out.extend([0xFF, 0xDA, 0, 8, 1, 1, 0, 0, 63, 0]);
    out.extend([0u8; 16]);
    out.extend([0xFF, 0xD9]);
    out
}

/// Windows decodes a cut-off PNG, JPEG or GIF as far as it goes, so these may
/// load; then the size is the whole picture's.
#[test]
fn a_cut_off_png_jpeg_or_gif_is_an_error_or_full_size() {
    let dir = Folder::new("cut");
    for (name, bytes, side) in [
        ("png", png(16, 16), 16),
        ("jpg", jpeg(), 64),
        ("gif", gif(), 16),
    ] {
        let whole = dir.file(&format!("whole.{name}"), &bytes);
        let image = BackdropImage::from_file(&whole).expect("the whole file loads");
        assert_eq!((image.width(), image.height()), (side, side), "{name}");
        for keep in (0..bytes.len()).step_by(5).chain([bytes.len() - 1]) {
            let path = dir.file(&format!("cut.{name}"), &bytes[..keep]);
            if let Ok(image) = BackdropImage::from_file(&path) {
                assert_eq!(
                    (image.width(), image.height()),
                    (side, side),
                    "{name} {keep}"
                );
            }
        }
    }
}

#[test]
fn non_ascii_paths_load_and_the_file_is_released() {
    let dir = Folder::new("names");
    let inner = dir.0.join("Bilder Ünïcode 壁紙 \u{1F5BC}");
    fs::create_dir_all(&inner).expect("folder");
    let path = inner.join("Обои é.bmp");
    fs::write(&path, bmp(2, 2, 24, false, colours)).expect("write");
    assert!(BackdropImage::from_file(&path).is_ok());
    fs::remove_file(&path).expect("no handle is kept");
}

/// The apartment this thread itself entered; `None` when it entered none.
fn apartment() -> Option<APTTYPE> {
    let (mut kind, mut qualifier) = (APTTYPE::default(), APTTYPEQUALIFIER::default());
    // SAFETY: both are valid out-pointers.
    unsafe { CoGetApartmentType(&mut kind, &mut qualifier) }.ok()?;
    (qualifier != APTTYPEQUALIFIER_IMPLICIT_MTA).then_some(kind)
}

#[test]
fn the_callers_apartment_is_left_as_it_was() {
    let dir = Folder::new("com");
    let good = dir.file("g.bmp", &bmp(2, 2, 24, false, colours));
    let missing = dir.0.join("missing.bmp");
    for mode in [
        None,
        Some(RO_INIT_SINGLETHREADED),
        Some(RO_INIT_MULTITHREADED),
    ] {
        let (good, missing) = (good.clone(), missing.clone());
        std::thread::spawn(move || {
            if let Some(mode) = mode {
                // SAFETY: a fresh thread; undone below.
                unsafe { RoInitialize(mode) }.expect("enter the apartment");
            }
            let before = apartment();
            assert_eq!(before.is_some(), mode.is_some());
            for _ in 0..3 {
                assert!(BackdropImage::from_file(&good).is_ok(), "{mode:?}");
                assert_eq!(apartment(), before, "{mode:?}");
                assert!(BackdropImage::from_file(&missing).is_err(), "{mode:?}");
                assert_eq!(apartment(), before, "{mode:?}");
            }
            // Once, without a mode of its own: a large wallpaper is slow to load.
            if mode.is_none() {
                let _ = BackdropImage::desktop_wallpaper();
                assert_eq!(apartment(), before, "{mode:?}");
            }
            if mode.is_some() {
                // SAFETY: balances the call above.
                unsafe { RoUninitialize() };
                assert_eq!(apartment(), None, "a call was left unbalanced, {mode:?}");
            } else {
                // A later single-threaded start, as OLE drag and drop needs, works.
                // SAFETY: a fresh choice of mode, undone at once.
                unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.expect("still free to choose");
                // SAFETY: balances the line above.
                unsafe { RoUninitialize() };
            }
        })
        .join()
        .expect("apartment thread");
    }
}

/// Windows is asked here for the same two settings, and they are only read.
#[test]
fn the_wallpaper_is_the_set_file_or_the_desktop_colour() {
    let mut path = [0u16; 260];
    // SAFETY: the length given is that of the buffer.
    let asked = unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            260,
            Some(path.as_mut_ptr().cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    asked.expect("the path");
    let path = String::from_utf16_lossy(&path);
    let path = path.trim_end_matches('\0');
    let got = BackdropImage::desktop_wallpaper();
    if path.is_empty() {
        // SAFETY: reads a system setting.
        let colour = unsafe { GetSysColor(COLOR_DESKTOP) };
        let rgb = [colour, colour >> 8, colour >> 16].map(|c| c as u8);
        assert_eq!(got.expect("the colour"), BackdropImage::solid(rgb));
    } else {
        match (got, BackdropImage::from_file(path.as_ref())) {
            (Ok(a), Ok(b)) => assert_eq!(a, b),
            (Err(_), Err(_)) => {}
            other => panic!("not what {path} holds: {other:?}"),
        }
    }
}

/// An uncompressed BMP with a palette of `1 << bits` greys-and-colours.
fn paletted(w: u32, h: u32, bits: u32, index: impl Fn(u32, u32) -> u32) -> Vec<u8> {
    let colours = 1u32 << bits;
    let row = (w * bits).div_ceil(32) * 4;
    let start = 54 + colours * 4;
    let mut out = b"BM".to_vec();
    for v in [start + row * h, 0, start, 40, w, h] {
        out.extend(v.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes());
    out.extend((bits as u16).to_le_bytes());
    for v in [0, row * h, 0, 0, colours, 0] {
        out.extend(u32::to_le_bytes(v));
    }
    for i in 0..colours {
        out.extend(entry(i));
    }
    for y in (0..h).rev() {
        let mut line = vec![0u8; row as usize];
        for x in 0..w {
            let shift = 8 - bits - (x * bits) % 8;
            line[(x * bits / 8) as usize] |= (index(x, y) << shift) as u8;
        }
        out.extend(line);
    }
    out
}

fn entry(i: u32) -> [u8; 4] {
    [i as u8, 255 - i as u8, (i * 40) as u8, 0]
}

#[test]
fn palette_pictures_arrive_exactly() {
    let dir = Folder::new("palette");
    let mut ran = 0;
    for bits in [1, 4, 8] {
        for (w, h) in [(1, 1), (7, 3), (9, 9), (33, 2)] {
            let index = |x, y| (x + 3 * y) % (1 << bits);
            let path = dir.file("p.bmp", &paletted(w, h, bits, index));
            let image = BackdropImage::from_file(&path).expect("a palette picture");
            let want: Vec<u8> = (0..h)
                .flat_map(|y| (0..w).map(move |x| entry(index(x, y))))
                .flat_map(|[b, g, r, _]| [b, g, r, 255])
                .collect();
            assert_eq!(image.bgra(), want, "{bits} bit {w}x{h}");
            ran += 1;
        }
    }
    assert_eq!(ran, 12);
}

#[test]
fn every_large_shape_keeps_its_ratio() {
    let dir = Folder::new("ratio");
    let mut ran = 0;
    for long in [4096u32, 4097, 8191, 10_000] {
        for short in [1u32, 3, 101] {
            for (w, h) in [(long, short), (short, long)] {
                let path = dir.file("r.bmp", &paletted(w, h, 8, |_, _| 5));
                let image = BackdropImage::from_file(&path).expect("a large picture");
                let kept = (f64::from(short) * 4096.0 / f64::from(long)).max(1.0);
                let (a, b) = (image.width(), image.height());
                let (got_long, got_short) = if w > h { (a, b) } else { (b, a) };
                assert_eq!(got_long, long.min(4096), "{w}x{h}");
                assert!(
                    (f64::from(got_short) - kept).abs() <= 0.5,
                    "{w}x{h}: {got_short} for {kept}"
                );
                ran += 1;
            }
        }
    }
    assert_eq!(ran, 24);
}

#[test]
fn scaling_keeps_places_and_alpha() {
    let dir = Folder::new("places");
    let halves = |x: u32, y: u32| [u8::from(x >= 4096) * 255, u8::from(y >= 4) * 255, 0, 255];
    let path = dir.file(
        "h.bmp",
        &bmp(8192, 8, 24, false, |x, y| {
            let [b, g, ..] = halves(x, y);
            [b, g, 0, 255]
        }),
    );
    let image = BackdropImage::from_file(&path).expect("a large picture");
    assert_eq!((image.width(), image.height()), (4096, 4));
    let at = |x: usize, y: usize| image.bgra()[(y * 4096 + x) * 4..][..4].to_vec();
    assert_eq!(at(10, 0), [0, 0, 0, 255]);
    assert_eq!(at(4000, 0), [255, 0, 0, 255]);
    assert_eq!(at(10, 3), [0, 255, 0, 255]);
    assert_eq!(at(4000, 3), [255, 255, 0, 255]);

    let pixel = [200, 100, 50, 128];
    let path = dir.file("a.bmp", &bmp(8192, 2, 32, false, |_, _| pixel));
    let image = BackdropImage::from_file(&path).expect("a large translucent picture");
    let want = BackdropImage::from_bgra(1, 1, &pixel).expect("valid");
    let off = image
        .bgra()
        .as_chunks::<4>()
        .0
        .iter()
        .find(|p| p.iter().zip(want.bgra()).any(|(&a, &b)| a.abs_diff(b) > 1));
    assert_eq!(off, None);
}

#[test]
fn only_the_first_frame_is_read() {
    let dir = Folder::new("frames");
    let one = gif();
    // The same frame again, after a palette of its own with other colours.
    let frame = &one[19..one.len() - 1];
    let mut two = one[..one.len() - 1].to_vec();
    two.extend(&frame[..9]);
    two.push(0x80);
    two.extend([255, 255, 255, 0, 0, 0]);
    two.extend(&frame[10..]);
    two.push(b';');
    let image = BackdropImage::from_file(&dir.file("two.gif", &two)).expect("an animation");
    assert_eq!(image.bgra()[..4], [240, 120, 10, 255]);
}

#[test]
fn any_damaged_byte_is_an_error_or_a_whole_picture() {
    let dir = Folder::new("damage");
    let mut ran = 0;
    let files = [
        ("bmp", bmp(4, 4, 24, false, colours)),
        ("png", png(4, 4)),
        ("jpg", jpeg()),
        ("gif", gif()),
    ];
    for (name, bytes) in &files {
        // The headers byte by byte, then every seventh.
        for at in (0..bytes.len()).filter(|&at| at < 24 || at % 7 == 0) {
            for value in [0x00, 0xFF] {
                let mut damaged = bytes.clone();
                damaged[at] = value;
                let path = dir.file(&format!("d.{name}"), &damaged);
                match BackdropImage::from_file(&path) {
                    Ok(image) => {
                        let (w, h) = (image.width(), image.height());
                        assert!((1..=4096).contains(&w) && (1..=4096).contains(&h));
                        assert_eq!(image.bgra().len(), (w * h * 4) as usize);
                    }
                    Err(CaptureError::Windows { .. }) => {}
                    Err(other) => panic!("{name} {at} {value}: {other:?}"),
                }
                ran += 1;
            }
        }
    }
    assert!(ran > 200, "{ran}");
}

/// Sizes a file only claims must not be believed: decoding 100000 x 100000 took
/// over a minute. The limit is 16384 x 16384 pixels, whatever the shape.
#[test]
fn huge_claimed_sizes_are_refused_before_decoding() {
    fn claim(width: u32, height: u32) -> Vec<u8> {
        let mut claim = png(4, 4);
        claim[16..20].copy_from_slice(&width.to_be_bytes());
        claim[20..24].copy_from_slice(&height.to_be_bytes());
        let crc = claim[12..29].iter().fold(!0u32, |c, &b| {
            (0..8).fold(c ^ u32::from(b), |c, _| {
                (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
            })
        });
        claim[29..33].copy_from_slice(&(!crc).to_be_bytes());
        claim
    }
    const REFUSED: &str = "picture claims too many pixels";
    let dir = Folder::new("claims");
    let over = [
        (100_000, 100_000),
        (16_385, 16_384),
        (16_384, 16_385),
        (65_536, 4_097),
    ];
    for (w, h) in over {
        let path = dir.file("c.png", &claim(w, h));
        let start = Instant::now();
        let result = BackdropImage::from_file(&path);
        assert!(start.elapsed() < Duration::from_secs(1), "{w}x{h} stalled");
        assert!(
            matches!(
                result,
                Err(CaptureError::Windows {
                    context: REFUSED,
                    ..
                })
            ),
            "{w}x{h}: {result:?}"
        );
    }
    // Exactly at the limit. A wide shape, so that the scaled result is small.
    let result = BackdropImage::from_file(&dir.file("c.png", &claim(65_536, 4_096)));
    match result {
        Ok(image) => assert_eq!((image.width(), image.height()), (4096, 256)),
        Err(CaptureError::Windows { context, .. }) => assert_ne!(context, REFUSED),
        Err(other) => panic!("{other:?}"),
    }
}

#[test]
fn windows_ways_of_writing_a_path() {
    let dir = Folder::new("paths");
    let path = dir.file("p.bmp", &bmp(2, 2, 24, false, colours));
    let verbatim = fs::canonicalize(&path).expect("canonical");
    let slashes = PathBuf::from(path.to_string_lossy().replace('\\', "/"));
    for way in [&verbatim, &slashes] {
        assert!(BackdropImage::from_file(way).is_ok(), "{way:?}");
    }
    let mut permissions = fs::metadata(&path).expect("metadata").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone()).expect("read only");
    let read_only = BackdropImage::from_file(&path);
    #[allow(clippy::permissions_set_readonly_false)] // Windows only: no one gains rights.
    permissions.set_readonly(false);
    fs::set_permissions(&path, permissions).expect("writable again");
    assert!(read_only.is_ok(), "{read_only:?}");
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _held = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .expect("hold alone");
        assert!(BackdropImage::from_file(&path).is_err(), "held by another");
    }
    assert!(BackdropImage::from_file("NUL".as_ref()).is_err());
    let deep = dir.0.join("d".repeat(120)).join("e".repeat(120));
    fs::create_dir_all(&deep).expect("a deep folder");
    let long = deep.join("p.bmp");
    fs::write(&long, bmp(2, 2, 24, false, colours)).expect("write");
    eprintln!("long path: {:?}", BackdropImage::from_file(&long));
    eprintln!(
        "long verbatim path: {:?}",
        BackdropImage::from_file(&fs::canonicalize(&long).expect("canonical"))
    );
}

#[test]
fn many_threads_load_at_once() {
    let dir = Folder::new("threads");
    let path = dir.file("t.bmp", &bmp(9, 9, 24, false, colours));
    let want = BackdropImage::from_file(&path).expect("loads");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..25 {
                    assert_eq!(BackdropImage::from_file(&path).expect("loads"), want);
                }
            });
        }
    });
}
