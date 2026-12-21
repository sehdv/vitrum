//! Zero-dependency 32-bit BGRA BMP image encoder for visual backdrop/shader verification.

use std::fs;
use std::io;
use std::path::Path;

/// Encodes tight row-major top-down BGRA8 pixels into an uncompressed 32-bit BMP byte buffer.
///
/// Uses negative height (`-(height as i32)`) in the DIB header so top-down GPU/CPU buffers
/// write directly without vertically flipping rows.
pub fn encode_bgra_as_bmp(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("BMP dimensions must be non-zero".into());
    }
    if width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err("BMP dimensions exceed i32::MAX".into());
    }
    let pixel_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or_else(|| "BMP byte size overflow".to_string())?;
    if bgra.len() != pixel_bytes {
        return Err(format!(
            "BGRA buffer length mismatch: expected {pixel_bytes}, got {}",
            bgra.len()
        ));
    }

    let file_size = 54usize
        .checked_add(pixel_bytes)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "BMP total file size exceeds 4 GiB limit".to_string())?;
    let image_size = pixel_bytes as u32;
    let top_down_height = -(height as i32);

    let mut out = Vec::with_capacity(file_size as usize);
    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&top_down_height.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&image_size.to_le_bytes());
    out.extend_from_slice(&2835u32.to_le_bytes()); // 72 DPI X
    out.extend_from_slice(&2835u32.to_le_bytes()); // 72 DPI Y
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(bgra);
    Ok(out)
}

/// Writes tight top-down BGRA8 pixels to `path` as a 32-bit `.bmp` image.
pub fn save_bgra_as_bmp(
    path: impl AsRef<Path>,
    width: u32,
    height: u32,
    bgra: &[u8],
) -> io::Result<()> {
    let bytes = encode_bgra_as_bmp(width, height, bgra).map_err(io::Error::other)?;
    fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_bgra_as_bmp_writes_valid_32bit_top_down_header_and_pixels() {
        let pixels = [10u8, 20, 30, 255, 40, 50, 60, 255];
        let bmp = encode_bgra_as_bmp(2, 1, &pixels).expect("valid bmp");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 62);
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 54);
        assert_eq!(i32::from_le_bytes(bmp[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), -1);
        assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().unwrap()), 32);
        assert_eq!(&bmp[54..62], &pixels);
    }

    #[test]
    fn encode_bgra_as_bmp_rejects_zero_or_mismatched_buffers() {
        assert!(encode_bgra_as_bmp(0, 4, &[]).is_err());
        assert!(encode_bgra_as_bmp(2, 2, &[0u8; 8]).is_err());
        assert!(encode_bgra_as_bmp(u32::MAX, 1, &[]).is_err());
    }
}
