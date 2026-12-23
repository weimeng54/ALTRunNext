// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! A single cached pixel surface supplies both owner-drawn and native controls.
use super::{Bitmap, WallpaperFraming, cover};
use crate::{theme, ui::scaled};
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*};

const MATTE: usize = 16;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layout {
    width: i32,
    height: i32,
    radius: i32,
    line: i32,
    input: [i32; 4],
    input_radius: i32,
    footer: [i32; 4],
}

impl Layout {
    pub(crate) fn new(width: i32, height: i32, dpi: i32) -> Self {
        Self {
            width,
            height,
            radius: scaled(8, dpi),
            line: scaled(1, dpi).max(1),
            input: [0; 4],
            input_radius: 0,
            footer: [0; 4],
        }
    }

    pub(crate) fn with_bands(mut self, input: RECT, input_diameter: i32, footer: RECT) -> Self {
        self.input = edges(input);
        self.input_radius = input_diameter / 2;
        self.footer = edges(footer);
        self
    }
}

fn edges(r: RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Style {
    layout: Layout,
    crop: &'static str,
    framing: Option<WallpaperFraming>,
    strength: u32,
    dark: bool,
    input: u32,
    footer: u32,
    edge: u32,
}

impl Style {
    pub(super) fn new(
        layout: Layout,
        align: &str,
        strength: i32,
        framing: Option<WallpaperFraming>,
    ) -> Self {
        Self {
            layout,
            crop: match align {
                "top" => "top",
                "bottom" => "bottom",
                _ => "center",
            },
            framing,
            strength: strength.clamp(0, 100) as u32,
            dark: theme::is_dark(),
            input: rgb(theme::keyword()),
            footer: rgb(theme::surface()),
            edge: rgb(theme::border()),
        }
    }
}

pub(super) struct Brush(usize);

impl Brush {
    pub(super) fn handle(&self) -> HBRUSH {
        self.0 as HBRUSH
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.handle()) };
    }
}

// Brush origin is in device coordinates, including a buffered paint's viewport.
pub(crate) fn origin(dc: HDC, x: i32, y: i32) {
    unsafe {
        let mut view = POINT::default();
        GetViewportOrgEx(dc, &mut view);
        SetBrushOrgEx(dc, x + view.x, y + view.y, null_mut());
    }
}

pub(crate) fn fill_at(dc: HDC, rect: RECT, brush: HBRUSH, x: i32, y: i32) -> bool {
    if brush.is_null() {
        return false;
    }
    unsafe {
        let mut old = POINT::default();
        GetBrushOrgEx(dc, &mut old);
        origin(dc, x, y);
        FillRect(dc, &rect, brush);
        SetBrushOrgEx(dc, old.x, old.y, null_mut());
    }
    true
}

// Keep one colour pixel per UI thread so moving the selection only blends
// the dirty rows, without rebuilding the wallpaper or allocating GDI objects.
thread_local! {
    static SELECTION: RefCell<Option<SelectionPixel>> = const { RefCell::new(None) };
}

struct SelectionPixel {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
}

impl SelectionPixel {
    fn new(target: HDC) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(target);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(target, 1, 1);
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
            })
        }
    }
}

impl Drop for SelectionPixel {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub(crate) fn highlight_selection(dc: HDC, rect: RECT) -> bool {
    if theme::high_contrast() {
        return false;
    }
    SELECTION.with(|cached| {
        let mut cached = cached.borrow_mut();
        if cached.is_none() {
            *cached = SelectionPixel::new(dc);
        }
        let Some(pixel) = cached.as_ref() else {
            return false;
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 179,
            AlphaFormat: 0,
        };
        unsafe {
            SetPixelV(pixel.dc, 0, 0, theme::selection()) != 0
                && GdiAlphaBlend(
                    dc,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    pixel.dc,
                    0,
                    0,
                    1,
                    1,
                    blend,
                ) != 0
        }
    })
}

fn rgb(colorref: u32) -> u32 {
    ((colorref & 0xff) << 16) | (colorref & 0xff00) | ((colorref >> 16) & 0xff)
}

fn mix(base: u32, over: u32, amount: u32) -> u32 {
    let remainder = 256 - amount;
    let rb = ((base & 0xff00ff) * remainder + (over & 0xff00ff) * amount) >> 8;
    let g = ((base & 0xff00) * remainder + (over & 0xff00) * amount) >> 8;
    (rb & 0xff00ff) | (g & 0xff00)
}

pub(super) fn matte(pixels: &[u32], width: usize, height: usize) -> Vec<u32> {
    // Average premultiplied colours in a small grid, then stretch the grid under
    // transparent pixels. Ignore RGB hidden by the original alpha channel.
    let mut regions = [[0u32; 5]; MATTE * MATTE];
    let mut total = [0u64; 4];
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        for (x, &pixel) in row.iter().enumerate() {
            let region = &mut regions[(y * MATTE / height) * MATTE + x * MATTE / width];
            for (i, total) in total.iter_mut().enumerate() {
                let channel = (pixel >> (8 * i)) & 0xff;
                region[i] += channel;
                *total += u64::from(channel);
            }
            region[4] += 1;
        }
    }
    let average = |sum: u64, alpha: u64| ((sum * 255 / alpha.max(1)).min(255)) as u32;
    let fallback = (average(total[2], total[3]) << 16)
        | (average(total[1], total[3]) << 8)
        | average(total[0], total[3]);
    regions
        .into_iter()
        .map(|[b, g, r, a, count]| {
            let local = (average(r.into(), a.into()) << 16)
                | (average(g.into(), a.into()) << 8)
                | average(b.into(), a.into());
            mix(fallback, local, (a / count.max(1)).min(216))
        })
        .collect()
}

fn within([left, top, right, bottom]: [i32; 4], rad: i32, x: i32, y: i32) -> bool {
    if x < left || x >= right || y < top || y >= bottom {
        return false;
    }
    let dx = (left + rad - x).max(x - (right - 1 - rad)).max(0);
    let dy = (top + rad - y).max(y - (bottom - 1 - rad)).max(0);
    dx * dx + dy * dy <= rad * rad
}

fn projected_axis(
    length: i32,
    source: i32,
    center: i32,
    scale: f64,
) -> impl Fn(i32) -> Option<usize> {
    let start = f64::from(length) * f64::from(center) / f64::from(WallpaperFraming::UNIT)
        - f64::from(source) * scale / 2.0;
    move |pixel| {
        let sample = (f64::from(pixel) + 0.5 - start) / scale;
        (sample >= 0.0 && sample < f64::from(source)).then_some(sample as usize)
    }
}

pub(super) fn compose(image: &Bitmap, style: Style) -> Option<Brush> {
    let Layout {
        width,
        height,
        radius,
        line,
        input,
        input_radius,
        footer,
    } = style.layout;
    if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > 16_000_000 {
        return None;
    }
    let (src_x, src_y, src_w, src_h) =
        cover((image.width, image.height), (width, height), style.crop);
    let projection = style.framing.map(|framing| {
        let scale = (f64::from(width) / f64::from(image.width))
            .max(f64::from(height) / f64::from(image.height))
            * f64::from(framing.zoom)
            / 100.0;
        (
            projected_axis(width, image.width, framing.x, scale),
            projected_axis(height, image.height, framing.y, scale),
        )
    });
    let tint = rgb(image.tint);
    let edge = [line, line, width - line, height - line];
    let texture = style.strength * if style.dark { 128 } else { 103 } / 100;
    let steps = (0..width)
        .map(|x| {
            let source = projection.as_ref().map_or_else(
                || Some((src_x + x * src_w / width) as usize),
                |(column, _)| column(x),
            );
            let edge = (x.min(width - 1 - x) * 512 / width).min(256);
            let matte = (x * ((MATTE - 1) * 256) as i32 / width) as usize;
            (source, edge, matte)
        })
        .collect::<Vec<_>>();

    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            return None;
        }
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
        for (y, row) in pixels.chunks_exact_mut(width as usize).enumerate() {
            let y = y as i32;
            let source_row = projection.as_ref().map_or_else(
                || Some((src_y + y * src_h / height) as usize),
                |(_, row)| row(y),
            );
            let dy = (y.min(height - 1 - y) * 512 / height).min(256);
            let my = (y * ((MATTE - 1) * 256) as i32 / height) as usize;
            let grid_top = my / 256 * MATTE;
            let grid_bottom = grid_top + MATTE;
            for (x, (result, &(source, dx, mx))) in row.iter_mut().zip(&steps).enumerate() {
                let x = x as i32;
                let ink = source_row
                    .zip(source)
                    .map_or(0, |(y, x)| image.pixels[y * image.width as usize + x]);
                let alpha = ink >> 24;
                let backdrop = if alpha == 255 {
                    0
                } else {
                    let column = mx / 256;
                    let upper = mix(
                        image.matte[grid_top + column],
                        image.matte[grid_top + column + 1],
                        (mx % 256) as u32,
                    );
                    let lower = mix(
                        image.matte[grid_bottom + column],
                        image.matte[grid_bottom + column + 1],
                        (mx % 256) as u32,
                    );
                    mix(0, mix(upper, lower, (my % 256) as u32), 255 - alpha)
                };
                let artwork = (ink & 0xffffff) + backdrop;
                let depth = (160 + (dx * dy / 256) as u32 * 96 / 256) * texture / 256;
                let mut colour = mix(tint, artwork, depth);
                if within(input, input_radius, x, y) {
                    colour = mix(colour, style.input, 71);
                } else if within(footer, 0, x, y) {
                    colour = mix(colour, style.footer, 49);
                }
                if !within(edge, (radius - line).max(0), x, y) {
                    colour = mix(colour, style.edge, 95);
                }
                *result = colour;
            }
        }
        let brush = CreatePatternBrush(bitmap);
        DeleteObject(bitmap);
        (!brush.is_null()).then_some(Brush(brush as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::projected_axis;

    #[test]
    fn a_shrunken_image_on_the_right_leaves_room_for_the_blurred_background() {
        let column = projected_axis(400, 400, 7500, 0.5);
        assert_eq!(column(100), None);
        assert_eq!(column(199), None);
        assert_eq!(column(200), Some(1));
        assert_eq!(column(300), Some(201));
    }
}
