// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! Optional image decoding lives entirely off the resident UI thread.
use altrun_probe::preferences::WallpaperFraming;
use std::{cell::RefCell, ffi::c_void, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::{HBRUSH, HDC},
};

mod canvas;
pub(crate) use canvas::{Layout, fill_at, highlight_selection, origin};

#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    path: PathBuf,
    tint: u32,
}

impl Request {
    pub fn for_settings(
        prefs: &altrun_probe::preferences::Preferences,
        data: &std::path::Path,
        tint: u32,
    ) -> Option<Self> {
        let path = prefs.get("BGFileName");
        let strength = prefs.number("BGStrength");
        if !prefs.flag("ShowSkin")
            || path.is_empty()
            || strength == 0
            || crate::theme::high_contrast()
        {
            return None;
        }
        Some(Self {
            path: data
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .join(path),
            tint,
        })
    }
}

pub struct Bitmap {
    pixels: Vec<u32>,
    matte: Vec<u32>,
    tint: u32,
    width: i32,
    height: i32,
    canvas: RefCell<Option<(canvas::Style, canvas::Brush)>>,
}

fn cover(source: (i32, i32), destination: (i32, i32), position: &str) -> (i32, i32, i32, i32) {
    let (w, h) = source;
    let (dw, dh) = destination;
    if i64::from(w) * i64::from(dh) > i64::from(h) * i64::from(dw) {
        let width = (i64::from(h) * i64::from(dw) / i64::from(dh)).max(1) as i32;
        ((w - width) / 2, 0, width, h)
    } else {
        let height = (i64::from(w) * i64::from(dh) / i64::from(dw)).max(1) as i32;
        let y = match position {
            "top" => 0,
            "bottom" => h - height,
            _ => (h - height) / 2,
        };
        (0, y, w, height)
    }
}

impl Bitmap {
    pub(crate) fn initial_framing(&self, width: i32, height: i32, crop: &str) -> WallpaperFraming {
        let (_, y, _, h) = cover((self.width, self.height), (width, height), crop);
        WallpaperFraming {
            x: WallpaperFraming::UNIT / 2,
            y: (((f64::from(self.height) / 2.0 - f64::from(y)) / f64::from(h))
                * f64::from(WallpaperFraming::UNIT)) as i32,
            zoom: 100,
        }
        .clamped()
    }

    pub fn draw_thumb(&self, dc: HDC, rect: RECT, strength: i32) {
        let layout = Layout::new(rect.right - rect.left, rect.bottom - rect.top, 96);
        if let Some(brush) =
            canvas::compose(self, canvas::Style::new(layout, "center", strength, None))
        {
            fill_at(dc, rect, brush.handle(), rect.left, rect.top);
        }
    }

    pub fn brush(
        &self,
        layout: Layout,
        position: &str,
        strength: i32,
        framing: Option<WallpaperFraming>,
    ) -> HBRUSH {
        let style = canvas::Style::new(layout, position, strength, framing);
        let mut cached = self.canvas.borrow_mut();
        if cached.as_ref().is_none_or(|(old, _)| *old != style) {
            *cached = canvas::compose(self, style).map(|brush| (style, brush));
        }
        cached
            .as_ref()
            .map_or(null_mut(), |(_, brush)| brush.handle())
    }
}

#[repr(C)]
struct Startup {
    version: u32,
    callback: *const c_void,
    suppress_thread: i32,
    suppress_codecs: i32,
}
#[link(name = "gdiplus")]
unsafe extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const Startup, output: *mut c_void) -> i32;
    fn GdiplusShutdown(token: usize);
    fn GdipLoadImageFromFile(file: *const u16, image: *mut *mut c_void) -> i32;
    fn GdipBitmapLockBits(
        bitmap: *mut c_void,
        rect: *const c_void,
        flags: u32,
        format: i32,
        data: *mut BitmapData,
    ) -> i32;
    fn GdipBitmapUnlockBits(bitmap: *mut c_void, data: *mut BitmapData) -> i32;
    fn GdipDisposeImage(image: *mut c_void) -> i32;
    fn GdipGetImageWidth(image: *mut c_void, width: *mut u32) -> i32;
    fn GdipGetImageHeight(image: *mut c_void, height: *mut u32) -> i32;
    fn GdipGetImageThumbnail(
        image: *mut c_void,
        width: u32,
        height: u32,
        thumbnail: *mut *mut c_void,
        callback: *const c_void,
        data: *mut c_void,
    ) -> i32;
}
#[repr(C)]
struct BitmapData {
    width: u32,
    height: u32,
    stride: i32,
    format: i32,
    scan: *const u8,
    reserved: usize,
}

fn pixels(image: *mut c_void, width: u32, height: u32) -> Option<Vec<u32>> {
    unsafe {
        let mut data: BitmapData = std::mem::zeroed();
        const PREMULTIPLIED_BGRA: i32 = 0x000e_200b;
        if GdipBitmapLockBits(image, std::ptr::null(), 1, PREMULTIPLIED_BGRA, &mut data) != 0 {
            return None;
        }
        let mut pixels = Vec::with_capacity((width * height) as usize);
        if !data.scan.is_null() && data.width == width && data.height == height {
            for y in 0..height as isize {
                let row = data.scan.offset(y * data.stride as isize);
                for x in 0..width as usize {
                    pixels.push(row.add(4 * x).cast::<u32>().read_unaligned());
                }
            }
        }
        GdipBitmapUnlockBits(image, &mut data);
        (!pixels.is_empty()).then_some(pixels)
    }
}

pub fn load(request: &Request) -> Result<Bitmap, String> {
    use std::os::windows::ffi::OsStrExt;
    let wide = request
        .path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    unsafe {
        let mut token = 0;
        let input = Startup {
            version: 1,
            callback: std::ptr::null(),
            suppress_thread: 0,
            suppress_codecs: 0,
        };
        if GdiplusStartup(&mut token, &input, null_mut()) != 0 {
            return Err("ui.could_not_initialize_the_image_service".into());
        }
        let mut image = null_mut();
        let mut thumbnail = null_mut();
        let loaded = GdipLoadImageFromFile(wide.as_ptr(), &mut image) == 0;
        let (mut width, mut height) = (0, 0);
        if loaded {
            GdipGetImageWidth(image, &mut width);
            GdipGetImageHeight(image, &mut height);
        }
        let result = if !loaded {
            Err("ui.could_not_read_the_image_use_png".into())
        } else if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 25_000_000 {
            Err("ui.resize_the_image_to_25_megapixels_or".into())
        } else {
            let max = width.max(height).max(1024);
            let w = (width * 1024 / max).max(1);
            let h = (height * 1024 / max).max(1);
            if GdipGetImageThumbnail(image, w, h, &mut thumbnail, std::ptr::null(), null_mut()) != 0
            {
                Err("ui.could_not_create_the_background_image".into())
            } else if let Some(pixels) = pixels(thumbnail, w, h) {
                Ok(Bitmap {
                    matte: canvas::matte(&pixels, w as usize, h as usize),
                    pixels,
                    tint: request.tint,
                    width: w as i32,
                    height: h as i32,
                    canvas: RefCell::new(None),
                })
            } else {
                Err("ui.could_not_create_the_background_image".into())
            }
        };
        if !thumbnail.is_null() {
            GdipDisposeImage(thumbnail);
        }
        if !image.is_null() {
            GdipDisposeImage(image);
        }
        GdiplusShutdown(token);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::{Request, cover, load};

    #[test]
    fn cover_preserves_aspect_and_allows_vertical_alignment() {
        assert_eq!(cover((800, 600), (400, 200), "center"), (0, 100, 800, 400));
        assert_eq!(cover((800, 600), (400, 200), "top"), (0, 0, 800, 400));
        assert_eq!(cover((800, 600), (400, 200), "bottom"), (0, 200, 800, 400));
        assert_eq!(cover((1000, 300), (400, 200), "center"), (200, 0, 600, 300));
    }

    #[test]
    fn decodes_a_background_bitmap() {
        let folder = std::env::current_dir().unwrap().join("target/skin-fixture");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("image.bmp");
        let mut bmp = vec![0u8; 70];
        bmp[..2].copy_from_slice(b"BM");
        bmp[2..6].copy_from_slice(&70u32.to_le_bytes());
        bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
        bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
        bmp[18..22].copy_from_slice(&2u32.to_le_bytes());
        bmp[22..26].copy_from_slice(&2u32.to_le_bytes());
        bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
        bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
        bmp[54..].fill(255);
        std::fs::write(&path, bmp).unwrap();
        let image = load(&Request {
            path,
            tint: 0x251e19,
        })
        .unwrap();
        assert_eq!((image.width, image.height), (2, 2));
    }
}
