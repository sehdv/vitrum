//! A picture or the app's own texture behind the glass, in place of a screen capture.

use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_TEXTURECUBE, D3D11_SUBRESOURCE_DATA,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, ID3D11Device,
    ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R10G10B10A2_UNORM,
    DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_SAMPLE_DESC,
};

use crate::backdrop::{BackdropArea, BackdropImage, cover_rect};
use crate::d3d::D3dContext;
use crate::types::{CaptureError, ScreenRect, TextureRegion};
use crate::wgc::CapturedFrame;

/// Stands where a `MonitorCapture` does, for a picture that only changes when told.
pub(crate) struct StillSource {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    texture: ID3D11Texture2D,
    /// Size of `texture` in texels.
    size: (u32, u32),
    /// Whether the texture is ours, so that `set_image` may write it.
    owned: bool,
    area: BackdropArea,
    changed: bool,
}

impl StillSource {
    /// A source over a copy of `image`, on a device of its own.
    pub(crate) fn from_image(
        image: &BackdropImage,
        area: BackdropArea,
    ) -> Result<Self, CaptureError> {
        let d3d = D3dContext::new()?;
        let texture = upload(&d3d.device, image)?;
        Ok(Self {
            device: d3d.device,
            context: d3d.context,
            texture,
            size: (image.width(), image.height()),
            owned: true,
            area,
            changed: true,
        })
    }

    /// A source over the app's texture, on its device and immediate context, so
    /// use it only from the thread that uses that context. The texture is never
    /// written. It must be a single, not multisampled, shader-readable BGRA8,
    /// RGBA8, RGB10A2 or RGBA16F texture. Its values are sampled as they are and
    /// taken to be sRGB-encoded already, so sRGB and typeless formats are refused.
    pub(crate) fn from_texture(
        texture: &ID3D11Texture2D,
        area: BackdropArea,
    ) -> Result<Self, CaptureError> {
        let desc = describe(texture);
        let refuse = |reason| Err(CaptureError::Unsupported(reason));
        if desc.BindFlags & D3D11_BIND_SHADER_RESOURCE.0 as u32 == 0 {
            return refuse("backdrop texture lacks D3D11_BIND_SHADER_RESOURCE");
        }
        if desc.SampleDesc.Count != 1 {
            return refuse("backdrop texture is multisampled");
        }
        if desc.ArraySize != 1 || desc.MiscFlags & D3D11_RESOURCE_MISC_TEXTURECUBE.0 as u32 != 0 {
            return refuse("backdrop texture is an array");
        }
        if ![
            DXGI_FORMAT_B8G8R8A8_UNORM,
            DXGI_FORMAT_R8G8B8A8_UNORM,
            DXGI_FORMAT_R10G10B10A2_UNORM,
            DXGI_FORMAT_R16G16B16A16_FLOAT,
        ]
        .contains(&desc.Format)
        {
            return refuse("backdrop texture format is not BGRA8, RGBA8, RGB10A2 or RGBA16F");
        }
        // SAFETY: `texture` is a live D3D11 resource.
        let device = unsafe { texture.GetDevice() }
            .map_err(|e| CaptureError::win("ID3D11Texture2D::GetDevice", e))?;
        // SAFETY: `device` is live.
        let context = unsafe { device.GetImmediateContext() }
            .map_err(|e| CaptureError::win("ID3D11Device::GetImmediateContext", e))?;
        Ok(Self {
            device,
            context,
            texture: texture.clone(),
            size: (desc.Width, desc.Height),
            owned: false,
            area,
            changed: true,
        })
    }

    /// The device to draw with.
    pub(crate) fn device(&self) -> &ID3D11Device {
        &self.device
    }

    /// The immediate context to draw with.
    pub(crate) fn context(&self) -> &ID3D11DeviceContext {
        &self.context
    }

    /// Replaces the picture and its area. An error for a source over a texture.
    pub(crate) fn set_image(
        &mut self,
        image: &BackdropImage,
        area: BackdropArea,
    ) -> Result<(), CaptureError> {
        if !self.owned {
            return Err(CaptureError::Unsupported(
                "the backdrop is the app's texture, not a picture",
            ));
        }
        let size = (image.width(), image.height());
        if size == self.size {
            // SAFETY: the texture is ours and as large as `image`, whose rows are tight.
            unsafe {
                self.context.UpdateSubresource(
                    &self.texture,
                    0,
                    None,
                    image.bgra().as_ptr().cast(),
                    size.0 * 4,
                    0,
                );
            }
        } else {
            self.texture = upload(&self.device, image)?;
            self.size = size;
        }
        self.area = area;
        self.changed = true;
        Ok(())
    }

    /// Makes the next poll hand out a frame again.
    pub(crate) fn mark_changed(&mut self) {
        self.changed = true;
    }

    /// The screen rectangle the picture covers behind `window`; `None` when it is
    /// empty. A window that only moved gets no new frame: give the old one this area.
    pub(crate) fn area_for(&self, window: ScreenRect) -> Option<ScreenRect> {
        match self.area {
            BackdropArea::Window => cover_rect(window, self.size.0, self.size.1),
            BackdropArea::Screen(area) => Some(area).filter(|a| a.width() > 0 && a.height() > 0),
        }
    }

    /// Where `window` lies on the picture, as `[u0, v0, du, dv]`. Not clamped, so
    /// a window reaching past the area is not stretched. `None` for an empty
    /// window or area.
    pub(crate) fn uv_rect(&self, window: ScreenRect) -> Option<[f32; 4]> {
        if window.width() == 0 || window.height() == 0 {
            return None;
        }
        let area = self.area_for(window)?;
        let (w, h) = (f64::from(area.width()), f64::from(area.height()));
        Some([
            ((f64::from(window.left) - f64::from(area.left)) / w) as f32,
            ((f64::from(window.top) - f64::from(area.top)) / h) as f32,
            (f64::from(window.width()) / w) as f32,
            (f64::from(window.height()) / h) as f32,
        ])
    }

    /// A frame after creation, `set_image` or `mark_changed`, once; an empty
    /// `window` leaves it for later. An error when the device is lost.
    pub(crate) fn try_latest_frame(
        &mut self,
        window: ScreenRect,
    ) -> Result<Option<CapturedFrame>, CaptureError> {
        // SAFETY: `device` is live.
        unsafe { self.device.GetDeviceRemovedReason() }
            .map_err(|e| CaptureError::win("ID3D11Device::GetDeviceRemovedReason", e))?;
        if !self.changed || window.width() == 0 || window.height() == 0 {
            return Ok(None);
        }
        let Some(area) = self.area_for(window) else {
            return Ok(None);
        };
        self.changed = false;
        Ok(Some(CapturedFrame::from_texture(
            self.texture.clone(),
            area,
        )))
    }

    /// The texels behind `screen_rect`, clipped to the frame's area and rounded
    /// outward, as tight BGRA8 rows.
    pub(crate) fn readback_screen_rect(
        &self,
        frame: &CapturedFrame,
        screen_rect: ScreenRect,
    ) -> Result<(TextureRegion, Vec<u8>), CaptureError> {
        let area = frame.monitor_rect();
        // First texel and count along one axis. Offsets fit 32 bits and a side
        // 15, so the products fit i64.
        let axis = |from: i32, to: i32, start: i32, end: i32, texels: u32| {
            let (low, high) = (from.max(start), to.min(end));
            if high <= low {
                return Err(CaptureError::EmptyRegion);
            }
            let offset = |v: i32| (i64::from(v) - i64::from(start)) * i64::from(texels);
            let length = i64::from(end) - i64::from(start);
            let first = offset(low) / length;
            let past = (offset(high) + length - 1) / length;
            Ok((first as u32, (past - first) as u32))
        };
        let (x, width) = axis(
            screen_rect.left,
            screen_rect.right,
            area.left,
            area.right,
            frame.width(),
        )?;
        let (y, height) = axis(
            screen_rect.top,
            screen_rect.bottom,
            area.top,
            area.bottom,
            frame.height(),
        )?;
        let region = TextureRegion {
            x,
            y,
            width,
            height,
        };
        let pixels = self.readback_texture_region(frame.texture(), region)?;
        Ok((region, pixels))
    }

    /// A part of a BGRA8 or RGBA8 texture on this device, as tight BGRA8 rows.
    pub(crate) fn readback_texture_region(
        &self,
        texture: &ID3D11Texture2D,
        region: TextureRegion,
    ) -> Result<Vec<u8>, CaptureError> {
        let source = describe(texture);
        let swap = match source.Format {
            DXGI_FORMAT_B8G8R8A8_UNORM => false,
            DXGI_FORMAT_R8G8B8A8_UNORM => true,
            _ => {
                return Err(CaptureError::Unsupported(
                    "only 8-bit backdrops can be read back",
                ));
            }
        };
        let inside = |start: u32, len: u32, side: u32| {
            len > 0 && start.checked_add(len).is_some_and(|end| end <= side)
        };
        if !inside(region.x, region.width, source.Width)
            || !inside(region.y, region.height, source.Height)
        {
            return Err(CaptureError::EmptyRegion);
        }

        // A copy only works between formats of one family, so stage in the source's.
        let desc = D3D11_TEXTURE2D_DESC {
            Width: region.width,
            Height: region.height,
            MipLevels: 1,
            ArraySize: 1,
            Format: source.Format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            MiscFlags: 0,
        };
        let mut staging = None;
        // SAFETY: `desc` describes a 2D staging texture and `staging` is a valid out-pointer.
        unsafe { self.device.CreateTexture2D(&desc, None, Some(&mut staging)) }
            .map_err(|e| CaptureError::win("CreateTexture2D(staging)", e))?;
        let staging = staging.ok_or(CaptureError::Unsupported("staging texture was null"))?;

        let part = D3D11_BOX {
            left: region.x,
            top: region.y,
            front: 0,
            right: region.x + region.width,
            bottom: region.y + region.height,
            back: 1,
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: both textures live on this device, `part` lies inside `texture`
        // and has the size of `staging`.
        unsafe {
            self.context
                .CopySubresourceRegion(&staging, 0, 0, 0, 0, texture, 0, Some(&part));
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| CaptureError::win("ID3D11DeviceContext::Map", e))?;
        }
        let row = region.width as usize * 4;
        let mut pixels = Vec::with_capacity(row * region.height as usize);
        for y in 0..region.height as usize {
            // SAFETY: the mapping holds `height` rows, `RowPitch` apart, of at least `row` bytes.
            pixels.extend_from_slice(unsafe {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                std::slice::from_raw_parts(start, row)
            });
        }
        // SAFETY: mapped above.
        unsafe { self.context.Unmap(&staging, 0) };
        if swap {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        Ok(pixels)
    }
}

fn describe(texture: &ID3D11Texture2D) -> D3D11_TEXTURE2D_DESC {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    // SAFETY: `texture` is a live D3D11 texture.
    unsafe { texture.GetDesc(&mut desc) };
    desc
}

/// A shader-readable BGRA8 texture holding `image`, as a captured frame is.
fn upload(device: &ID3D11Device, image: &BackdropImage) -> Result<ID3D11Texture2D, CaptureError> {
    let desc = D3D11_TEXTURE2D_DESC {
        Width: image.width(),
        Height: image.height(),
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    };
    let data = D3D11_SUBRESOURCE_DATA {
        pSysMem: image.bgra().as_ptr().cast(),
        SysMemPitch: image.width() * 4,
        SysMemSlicePitch: 0,
    };
    let mut texture = None;
    // SAFETY: `data` points at `height` tight rows of `width` BGRA pixels.
    unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut texture)) }
        .map_err(|e| CaptureError::win("CreateTexture2D(backdrop)", e))?;
    texture.ok_or(CaptureError::Unsupported("backdrop texture was null"))
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET;
    use windows::Win32::Graphics::Dxgi::Common::{
        DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
        DXGI_FORMAT_B8G8R8X8_UNORM, DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8B8A8_TYPELESS,
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
    };

    use windows_core::Interface;

    use super::*;
    use crate::backdrop::cover_rect;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A picture whose every pixel differs from the others.
    fn picture(width: u32, height: u32) -> BackdropImage {
        let bgra: Vec<u8> = (0..width * height)
            .flat_map(|i| [i as u8, (i >> 8) as u8, (i >> 16) as u8 ^ 0x5a, 255])
            .collect();
        BackdropImage::from_bgra(width, height, &bgra).expect("picture")
    }

    fn desc_of(format: DXGI_FORMAT, width: u32, height: u32) -> D3D11_TEXTURE2D_DESC {
        D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        }
    }

    fn make(
        device: &ID3D11Device,
        desc: D3D11_TEXTURE2D_DESC,
        bytes: Option<(&[u8], u32)>,
    ) -> ID3D11Texture2D {
        let data = bytes.map(|(bytes, pitch)| D3D11_SUBRESOURCE_DATA {
            pSysMem: bytes.as_ptr().cast(),
            SysMemPitch: pitch,
            SysMemSlicePitch: 0,
        });
        let mut texture = None;
        // SAFETY: `data`, when present, holds `Height` rows of `SysMemPitch` bytes.
        unsafe {
            device.CreateTexture2D(
                &desc,
                data.as_ref().map(std::ptr::from_ref),
                Some(&mut texture),
            )
        }
        .expect("texture");
        texture.expect("texture")
    }

    fn frame(source: &mut StillSource, window: ScreenRect) -> Option<CapturedFrame> {
        source.try_latest_frame(window).expect("device alive")
    }

    fn read(source: &mut StillSource, area: ScreenRect) -> Vec<u8> {
        source.mark_changed();
        let frame = frame(source, area).expect("frame");
        source.readback_screen_rect(&frame, area).expect("read").1
    }

    #[test]
    fn a_picture_is_uploaded_pixel_for_pixel() {
        for (w, h) in [(1, 1), (3, 5), (7, 1), (1, 9), (640, 481)] {
            let image = picture(w, h);
            let area = ScreenRect::from_xywh(0, 0, w as i32, h as i32);
            let mut source =
                StillSource::from_image(&image, BackdropArea::Screen(area)).expect("source");
            assert_eq!(read(&mut source, area), image.bgra(), "{w}x{h}");

            let mut desc = D3D11_TEXTURE2D_DESC::default();
            // SAFETY: the source's texture is live.
            unsafe { source.texture.GetDesc(&mut desc) };
            assert_eq!(desc.Format, DXGI_FORMAT_B8G8R8A8_UNORM);
            assert_ne!(desc.BindFlags & D3D11_BIND_SHADER_RESOURCE.0 as u32, 0);
        }
    }

    #[test]
    fn one_frame_after_creation_and_after_each_change() {
        let window = rect(10, 10, 110, 60);
        let mut source =
            StillSource::from_image(&picture(8, 4), BackdropArea::Window).expect("source");
        assert!(
            frame(&mut source, rect(5, 5, 5, 90)).is_none(),
            "empty window"
        );

        let first = frame(&mut source, window).expect("after creation");
        assert_eq!((first.width(), first.height()), (8, 4));
        assert!(first.dirty_regions().is_none());
        assert!(frame(&mut source, window).is_none());
        assert!(
            frame(&mut source, rect(0, 0, 300, 20)).is_none(),
            "a moved window"
        );

        source.mark_changed();
        source.mark_changed();
        assert!(frame(&mut source, window).is_some());
        assert!(frame(&mut source, window).is_none());

        source
            .set_image(&picture(8, 4), BackdropArea::Window)
            .expect("set");
        assert!(frame(&mut source, window).is_some());
        assert!(frame(&mut source, window).is_none());
    }

    #[test]
    fn set_image_reuses_the_texture_only_for_the_same_size() {
        let area = rect(0, 0, 6, 6);
        let mut source =
            StillSource::from_image(&picture(6, 6), BackdropArea::Screen(area)).expect("source");
        let first = source.texture.as_raw();

        let other = BackdropImage::from_bgra(6, 6, &[7; 6 * 6 * 4]).expect("picture");
        source
            .set_image(&other, BackdropArea::Screen(area))
            .expect("set");
        assert_eq!(source.texture.as_raw(), first);
        assert_eq!(read(&mut source, area), other.bgra());

        for (w, h) in [(9, 4), (1, 1), (6, 7)] {
            let held = source.texture.clone();
            let image = picture(w, h);
            let area = ScreenRect::from_xywh(0, 0, w as i32, h as i32);
            source
                .set_image(&image, BackdropArea::Screen(area))
                .expect("set");
            assert_ne!(source.texture.as_raw(), held.as_raw(), "{w}x{h}");
            assert_eq!(read(&mut source, area), image.bgra(), "{w}x{h}");
        }
    }

    #[test]
    fn the_area_follows_the_window_or_stays_put() {
        let fixed = rect(-100, -50, 700, 550);
        let windows = [
            rect(0, 0, 100, 100),
            rect(300, -40, 340, 500),
            rect(-9, -9, 1911, 1071),
        ];
        let mut covering =
            StillSource::from_image(&picture(16, 9), BackdropArea::Window).expect("source");
        let mut pinned =
            StillSource::from_image(&picture(16, 9), BackdropArea::Screen(fixed)).expect("source");
        for window in windows {
            let want = cover_rect(window, 16, 9);
            assert_eq!(covering.area_for(window), want);
            assert_eq!(pinned.area_for(window), Some(fixed));
            covering.mark_changed();
            pinned.mark_changed();
            assert_eq!(frame(&mut covering, window).map(|f| f.monitor_rect()), want);
            assert_eq!(
                frame(&mut pinned, window).map(|f| f.monitor_rect()),
                Some(fixed)
            );
        }
        assert_eq!(covering.area_for(rect(4, 4, 4, 9)), None);
    }

    #[test]
    fn uv_rect_is_exact_and_not_clamped() {
        // (picture, area, window, [u0, v0, du, dv])
        let cases = [
            (
                (100, 50),
                (0, 0, 100, 50),
                (0, 0, 100, 50),
                [0.0, 0.0, 1.0, 1.0],
            ),
            (
                (100, 50),
                (0, 0, 200, 100),
                (50, 25, 100, 50),
                [0.25, 0.25, 0.25, 0.25],
            ),
            (
                (100, 50),
                (0, 0, 50, 25),
                (10, 5, 35, 20),
                [0.2, 0.2, 0.5, 0.6],
            ),
            (
                (8, 8),
                (-200, 100, 200, 500),
                (-100, 200, 0, 300),
                [0.25, 0.25, 0.25, 0.25],
            ),
            (
                (8, 8),
                (0, 0, 100, 100),
                (-50, 80, 50, 130),
                [-0.5, 0.8, 1.0, 0.5],
            ),
            (
                (8, 8),
                (0, 0, 100, 100),
                (200, -300, 250, -250),
                [2.0, -3.0, 0.5, 0.5],
            ),
            ((3, 3), (0, 0, 3, 3), (1, 1, 2, 2), [1.0 / 3.0; 4]),
        ];
        for ((w, h), a, win, want) in cases {
            let area = BackdropArea::Screen(rect(a.0, a.1, a.2, a.3));
            let source = StillSource::from_image(&picture(w, h), area).expect("source");
            let got = source.uv_rect(rect(win.0, win.1, win.2, win.3));
            assert_eq!(got, Some(want), "area {a:?} window {win:?}");
        }

        // A 2x1 picture covering a square window shows its middle half.
        let source = StillSource::from_image(&picture(2, 1), BackdropArea::Window).expect("source");
        assert_eq!(
            source.uv_rect(rect(0, 0, 100, 100)),
            Some([0.25, 0.0, 0.5, 1.0])
        );
        assert_eq!(source.uv_rect(rect(0, 0, 0, 100)), None);

        for (area, window) in [
            (rect(0, 0, 0, 10), rect(0, 0, 10, 10)),
            (rect(9, 9, 1, 1), rect(0, 0, 10, 10)),
            (rect(0, 0, 10, 10), rect(3, 3, 3, 8)),
        ] {
            let source = StillSource::from_image(&picture(2, 2), BackdropArea::Screen(area))
                .expect("source");
            assert_eq!(source.uv_rect(window), None, "{area:?} {window:?}");
        }
    }

    #[test]
    fn readback_returns_the_texels_behind_the_rectangle() {
        type Edges = (i32, i32, i32, i32);
        type Texels = Option<(u32, u32, u32, u32)>;
        const MIN: i32 = i32::MIN;
        const MAX: i32 = i32::MAX;
        // A 10x8 picture: (area, asked, texels as x, y, width, height).
        let cases: [(Edges, Edges, Texels); 12] = [
            ((0, 0, 10, 8), (2, 3, 5, 7), Some((2, 3, 3, 4))),
            ((0, 0, 20, 16), (2, 3, 7, 9), Some((1, 1, 3, 4))),
            ((0, 0, 5, 4), (1, 1, 3, 2), Some((2, 2, 4, 2))),
            (
                (-30, 100, -20, 108),
                (-28, 101, -25, 104),
                Some((2, 1, 3, 3)),
            ),
            ((0, 0, 10, 8), (-5, -5, 3, 2), Some((0, 0, 3, 2))),
            ((0, 0, 10, 8), (8, 6, 50, 50), Some((8, 6, 2, 2))),
            ((0, 0, 10, 8), (20, 20, 30, 30), None),
            ((0, 0, 10, 8), (10, 0, 20, 8), None),
            ((0, 0, 10, 8), (5, 5, 2, 2), None),
            ((0, 0, 10, 8), (4, 4, 4, 6), None),
            ((0, 0, 10, 8), (MIN, MIN, MAX, MAX), Some((0, 0, 10, 8))),
            (
                (MIN, MIN, MAX, MAX),
                (MAX - 1, MAX - 1, MAX, MAX),
                Some((9, 7, 1, 1)),
            ),
        ];
        let image = picture(10, 8);
        for (a, r, texels) in cases {
            let area = BackdropArea::Screen(rect(a.0, a.1, a.2, a.3));
            let mut source = StillSource::from_image(&image, area).expect("source");
            let frame = frame(&mut source, rect(0, 0, 1, 1)).expect("frame");
            let got = source.readback_screen_rect(&frame, rect(r.0, r.1, r.2, r.3));
            let Some((x, y, width, height)) = texels else {
                assert!(matches!(got, Err(CaptureError::EmptyRegion)), "{a:?} {r:?}");
                continue;
            };
            let (region, pixels) = got.expect("read");
            let want = TextureRegion {
                x,
                y,
                width,
                height,
            };
            assert_eq!(region, want, "{a:?} {r:?}");
            let want: Vec<u8> = (y..y + height)
                .flat_map(|row| {
                    let start = ((row * 10 + x) * 4) as usize;
                    image.bgra()[start..start + (width * 4) as usize].to_vec()
                })
                .collect();
            assert_eq!(pixels, want, "{a:?} {r:?}");
        }
    }

    #[test]
    fn the_apps_texture_is_read_and_never_written() {
        let d3d = D3dContext::new().expect("device");
        let area = rect(0, 0, 3, 2);
        for (format, texel) in [
            (DXGI_FORMAT_B8G8R8A8_UNORM, 4),
            (DXGI_FORMAT_R8G8B8A8_UNORM, 4),
            (DXGI_FORMAT_R10G10B10A2_UNORM, 4),
            (DXGI_FORMAT_R16G16B16A16_FLOAT, 8),
        ] {
            let bytes: Vec<u8> = (0..3 * 2 * texel).map(|i| i as u8).collect();
            let mut desc = desc_of(format, 3, 2);
            desc.BindFlags |= D3D11_BIND_RENDER_TARGET.0 as u32;
            let mine = make(&d3d.device, desc, Some((&bytes, 3 * texel)));
            let mut source =
                StillSource::from_texture(&mine, BackdropArea::Screen(area)).expect("accepted");
            assert_eq!(source.device(), &d3d.device);
            assert_eq!(source.context(), &d3d.context);
            assert!(
                source
                    .set_image(&picture(3, 2), BackdropArea::Window)
                    .is_err()
            );

            let first = frame(&mut source, area).expect("frame");
            assert_eq!(first.texture(), &mine);
            assert!(frame(&mut source, area).is_none(), "a refused set_image");
            let read = source.readback_screen_rect(&first, area);
            match format {
                DXGI_FORMAT_B8G8R8A8_UNORM => assert_eq!(read.expect("BGRA").1, bytes),
                DXGI_FORMAT_R8G8B8A8_UNORM => {
                    let swapped: Vec<u8> = bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .flat_map(|p| [p[2], p[1], p[0], p[3]])
                        .collect();
                    assert_eq!(read.expect("RGBA").1, swapped);
                }
                _ => assert!(matches!(read, Err(CaptureError::Unsupported(_)))),
            }
            assert_eq!(raw(&d3d, &mine, 3 * texel as usize), bytes, "{format:?}");
        }
    }

    /// Every byte of a small texture, whatever its format.
    fn raw(d3d: &D3dContext, texture: &ID3D11Texture2D, row: usize) -> Vec<u8> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is live.
        unsafe { texture.GetDesc(&mut desc) };
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let staging = make(&d3d.device, desc, None);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: same device, same size and format; the mapping covers `Height` pitched rows.
        unsafe {
            d3d.context.CopyResource(&staging, texture);
            d3d.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .expect("map");
            let bytes = (0..desc.Height as usize)
                .flat_map(|y| {
                    let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                    std::slice::from_raw_parts(start, row).to_vec()
                })
                .collect();
            d3d.context.Unmap(&staging, 0);
            bytes
        }
    }

    #[test]
    fn a_texture_the_glass_cannot_read_is_refused() {
        let d3d = D3dContext::new().expect("device");
        let good = desc_of(DXGI_FORMAT_B8G8R8A8_UNORM, 4, 4);
        let target = D3D11_BIND_RENDER_TARGET.0 as u32;
        let mut cases = vec![
            D3D11_TEXTURE2D_DESC {
                BindFlags: target,
                ..good
            },
            D3D11_TEXTURE2D_DESC {
                BindFlags: good.BindFlags | target,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 4,
                    Quality: 0,
                },
                ..good
            },
            D3D11_TEXTURE2D_DESC {
                ArraySize: 2,
                ..good
            },
            D3D11_TEXTURE2D_DESC {
                ArraySize: 6,
                MiscFlags: D3D11_RESOURCE_MISC_TEXTURECUBE.0 as u32,
                ..good
            },
        ];
        cases.extend(
            [
                DXGI_FORMAT_R8_UNORM,
                DXGI_FORMAT_B8G8R8X8_UNORM,
                DXGI_FORMAT_B8G8R8A8_TYPELESS,
                DXGI_FORMAT_R8G8B8A8_TYPELESS,
                DXGI_FORMAT_B8G8R8A8_UNORM_SRGB,
                DXGI_FORMAT_R8G8B8A8_UNORM_SRGB,
            ]
            .map(|format| D3D11_TEXTURE2D_DESC {
                Format: format,
                ..good
            }),
        );
        for desc in cases {
            let texture = make(&d3d.device, desc, None);
            let got = StillSource::from_texture(&texture, BackdropArea::Window);
            assert!(
                matches!(got, Err(CaptureError::Unsupported(_))),
                "format {:?} array {} samples {} bind {}",
                desc.Format,
                desc.ArraySize,
                desc.SampleDesc.Count,
                desc.BindFlags,
            );
        }
    }
}

#[cfg(test)]
#[path = "tests/selfcheck_still_source.rs"]
mod selfcheck_still_source;
