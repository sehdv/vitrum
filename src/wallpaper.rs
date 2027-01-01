//! Pictures read from files, and the desktop wallpaper.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{
    E_FAIL, E_INVALIDARG, GENERIC_READ, MAX_PATH, RPC_E_CHANGED_MODE,
};
use windows::Win32::Graphics::Gdi::{COLOR_DESKTOP, GetSysColor};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETDESKWALLPAPER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use windows_core::{Interface, PCWSTR};

use crate::backdrop::BackdropImage;
use crate::types::CaptureError;

/// Largest side of a loaded picture. It is blurred anyway, and this bounds memory.
const MAX_LOADED_SIDE: u32 = 4096;

/// Most pixels a file may claim, 16384 x 16384: decoding takes as long as the
/// claim is large, however small the file.
const MAX_SOURCE_PIXELS: u64 = 16384 * 16384;

impl BackdropImage {
    /// The first frame of a picture file, in any format Windows can decode. A
    /// side above 4096 is scaled down to 4096, keeping the aspect ratio.
    /// Semi-transparent pixels are laid over black. A picture whose header claims
    /// more than 268,435,456 pixels (16384 x 16384) is refused before it is
    /// decoded. A path longer than 260 characters needs the `\\?\` prefix.
    ///
    /// A cut-off PNG, JPEG or GIF may load with a part of the picture missing.
    ///
    /// The EXIF orientation is not applied: a photo that relies on it appears
    /// turned or mirrored.
    ///
    /// The calling thread's COM apartment is left as it was.
    ///
    /// # Errors
    /// [`CaptureError::Windows`] when the file cannot be opened or decoded.
    pub fn from_file(path: &Path) -> Result<Self, CaptureError> {
        // shortcut: EXIF orientation is ignored; apply it through WIC's flip
        // rotator once camera photos must show upright.
        let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        // Windows would stop at a NUL and open a file with a shorter name.
        if wide.contains(&0) {
            return Err(CaptureError::win("picture path", E_INVALIDARG.into()));
        }
        wide.push(0);

        // Declared first, so it is left after every WIC object below is dropped.
        let _apartment = Apartment::enter()?;
        let failed = |context| move |err| CaptureError::win(context, err);
        // SAFETY: `wide` is NUL-terminated and outlives the call that reads it.
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(failed("CoCreateInstance(WICImagingFactory)"))?;
            let frame = factory
                .CreateDecoderFromFilename(
                    PCWSTR(wide.as_ptr()),
                    None,
                    GENERIC_READ,
                    WICDecodeMetadataCacheOnDemand,
                )
                .map_err(failed("IWICImagingFactory::CreateDecoderFromFilename"))?
                .GetFrame(0)
                .map_err(failed("IWICBitmapDecoder::GetFrame"))?;
            let (mut width, mut height) = (0, 0);
            frame
                .GetSize(&mut width, &mut height)
                .map_err(failed("IWICBitmapSource::GetSize"))?;
            if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
                return Err(CaptureError::win(
                    "picture claims too many pixels",
                    E_INVALIDARG.into(),
                ));
            }
            let converter = factory
                .CreateFormatConverter()
                .map_err(failed("IWICImagingFactory::CreateFormatConverter"))?;
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .map_err(failed("IWICFormatConverter::Initialize"))?;

            let mut source: IWICBitmapSource =
                converter.cast().map_err(failed("IWICBitmapSource"))?;
            let longest = width.max(height);
            if longest > MAX_LOADED_SIDE {
                // To the nearest pixel, and never to nothing.
                let scaled = |side: u32| {
                    let longest = u64::from(longest);
                    let side = u64::from(side) * u64::from(MAX_LOADED_SIDE);
                    ((side + longest / 2) / longest).max(1) as u32
                };
                (width, height) = (scaled(width), scaled(height));
                let scaler = factory
                    .CreateBitmapScaler()
                    .map_err(failed("IWICImagingFactory::CreateBitmapScaler"))?;
                scaler
                    .Initialize(&source, width, height, WICBitmapInterpolationModeFant)
                    .map_err(failed("IWICBitmapScaler::Initialize"))?;
                source = scaler.cast().map_err(failed("IWICBitmapSource"))?;
            }

            let mut pixels = vec![0; width as usize * height as usize * 4];
            source
                .CopyPixels(std::ptr::null(), width * 4, &mut pixels)
                .map_err(failed("IWICBitmapSource::CopyPixels"))?;
            Self::from_bgra(width, height, &pixels)
                .ok_or_else(|| CaptureError::win("picture size", E_FAIL.into()))
        }
    }

    /// The desktop wallpaper's picture file, read as [`Self::from_file`] does, or
    /// the desktop colour when no picture is set. How Windows places the picture
    /// on the desktop is not applied.
    ///
    /// # Errors
    /// [`CaptureError::Windows`] when Windows does not give the path, or the file
    /// cannot be read.
    pub fn desktop_wallpaper() -> Result<Self, CaptureError> {
        let mut path = [0u16; MAX_PATH as usize];
        // SAFETY: the length given is that of the buffer.
        unsafe {
            SystemParametersInfoW(
                SPI_GETDESKWALLPAPER,
                MAX_PATH,
                Some(path.as_mut_ptr().cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .map_err(|e| CaptureError::win("SystemParametersInfoW(SPI_GETDESKWALLPAPER)", e))?;
        let len = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        if len == 0 {
            // SAFETY: `GetSysColor` only reads a system setting.
            let [r, g, b, _] = unsafe { GetSysColor(COLOR_DESKTOP) }.to_le_bytes();
            return Ok(Self::solid([r, g, b]));
        }
        Self::from_file(&PathBuf::from(OsString::from_wide(&path[..len])))
    }
}

/// COM on the calling thread, for as long as this value lives.
struct Apartment {
    entered: bool,
}

impl Apartment {
    /// Enters the multithreaded apartment. A thread that already chose another
    /// mode keeps it.
    fn enter() -> Result<Self, CaptureError> {
        // SAFETY: `RoInitialize` may be called again on an initialised thread.
        match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
            Ok(()) => Ok(Self { entered: true }),
            Err(err) if err.code() == RPC_E_CHANGED_MODE => Ok(Self { entered: false }),
            Err(err) => Err(CaptureError::win("RoInitialize", err)),
        }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.entered {
            // SAFETY: balances this value's successful `RoInitialize` on this thread.
            unsafe { RoUninitialize() };
        }
    }
}
