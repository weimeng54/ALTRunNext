// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::{
    geometry::{BoxRect, CAPTION},
    scaled, wide,
};
use crate::theme;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*},
};

mod result_dividers;
pub(crate) use result_dividers::ResultDividers;

// Paint a child-sized backdrop when its owner has a composited surface.
pub(crate) const PAINT_BACKDROP: u32 = WM_APP + 0x420;

pub(crate) fn paint_backdrop(hwnd: HWND, dc: HDC) -> bool {
    unsafe {
        SendMessageW(
            GetParent(hwnd),
            PAINT_BACKDROP,
            dc as WPARAM,
            hwnd as LPARAM,
        ) != 0
    }
}

pub(crate) fn rounded_outline(dc: HDC, rect: RECT, diameter: i32, colour: u32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, colour);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            diameter,
            diameter,
        );
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}

pub const STATIC_CENTER_IMAGE: u32 = 0x0200;

/// Draw a row cue only while its native list owns keyboard focus.
pub(crate) fn row_focus(item: &DRAWITEMSTRUCT, bounds: &RECT) {
    unsafe {
        if item.itemState & ODS_FOCUS != 0
            && GetFocus() == item.hwndItem
            && (theme::high_contrast()
                || item.itemState & ODS_NOFOCUSRECT == 0
                    && SendMessageW(item.hwndItem, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS
                        == 0)
        {
            DrawFocusRect(item.hDC, bounds);
        }
    }
}

pub(crate) struct PaintBuffer {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
}

impl PaintBuffer {
    pub(crate) fn new(reference: HDC, width: i32, height: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(reference);
            if dc.is_null() {
                return None;
            }
            let bitmap = CreateCompatibleBitmap(reference, width, height);
            if bitmap.is_null() || SelectObject(dc, bitmap).is_null() {
                DeleteDC(dc);
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                return None;
            }
            Some(Self { dc, bitmap })
        }
    }

    pub(crate) fn present(&self, target: HDC, rect: RECT) -> bool {
        unsafe {
            BitBlt(
                target,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                self.dc,
                rect.left,
                rect.top,
                SRCCOPY,
            ) != 0
        }
    }
}

impl Drop for PaintBuffer {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}

/// Compose a dirty rectangle before presenting it to the clipped window DC.
pub(crate) fn buffered(dc: HDC, rect: RECT, draw: impl FnOnce(HDC)) {
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if dc.is_null() || width <= 0 || height <= 0 {
        return;
    }
    let Some(buffer) = PaintBuffer::new(dc, width, height) else {
        draw(dc);
        return;
    };
    unsafe {
        SetViewportOrgEx(buffer.dc, -rect.left, -rect.top, std::ptr::null_mut());
        BitBlt(
            buffer.dc,
            rect.left,
            rect.top,
            width,
            height,
            dc,
            rect.left,
            rect.top,
            SRCCOPY,
        );
    }
    draw(buffer.dc);
    buffer.present(dc, rect);
}

/// Present a form and its visible child controls in a single buffered paint.
pub(crate) fn paint_with_children(hwnd: HWND, background: impl FnOnce(HDC)) {
    unsafe {
        let dirty = CreateRectRgn(0, 0, 0, 0);
        let has_damage = !dirty.is_null() && GetUpdateRgn(hwnd, dirty, 0) > NULLREGION;
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut paint);
        if has_damage && !dc.is_null() {
            // This frame includes the children. Consume only their damage inside
            // the area we will present, before painting can queue fresh updates.
            RedrawWindow(
                hwnd,
                std::ptr::null(),
                dirty,
                RDW_VALIDATE | RDW_ALLCHILDREN | RDW_NOERASE,
            );
        }
        if !dirty.is_null() {
            DeleteObject(dirty);
        }
        buffered(dc, paint.rcPaint, |target| {
            background(target);
            paint_children(hwnd, target);
        });
        EndPaint(hwnd, &paint);
    }
}

// Compose siblings back to front in the same client coordinates they use for
// WM_PAINT. Printing the top-level frame here includes its non-client offset.
fn paint_children(parent: HWND, dc: HDC) {
    unsafe {
        let mut child = GetWindow(parent, GW_CHILD);
        if !child.is_null() {
            child = GetWindow(child, GW_HWNDLAST);
        }
        while !child.is_null() {
            let mut bounds = RECT::default();
            if IsWindowVisible(child) != 0 && GetWindowRect(child, &mut bounds) != 0 {
                MapWindowPoints(std::ptr::null_mut(), parent, (&raw mut bounds).cast(), 2);
                if RectVisible(dc, &bounds) != 0 {
                    let saved = SaveDC(dc);
                    if saved != 0 {
                        IntersectClipRect(dc, bounds.left, bounds.top, bounds.right, bounds.bottom);
                        OffsetViewportOrgEx(dc, bounds.left, bounds.top, std::ptr::null_mut());
                        SendMessageW(
                            child,
                            WM_PRINT,
                            dc as WPARAM,
                            (PRF_NONCLIENT | PRF_CLIENT | PRF_ERASEBKGND | PRF_CHILDREN) as LPARAM,
                        );
                        RestoreDC(dc, saved);
                    }
                }
            }
            child = GetWindow(child, GW_HWNDPREV);
        }
    }
}

pub fn fill(dc: HDC, rect: &RECT, colour: u32) {
    unsafe {
        let brush = CreateSolidBrush(colour);
        FillRect(dc, rect, brush);
        DeleteObject(brush);
    }
}

#[derive(Clone, Copy)]
pub enum Chevron {
    Right,
    Down,
    Up,
}

pub fn chevron(dc: HDC, center: POINT, direction: Chevron, dpi: i32, ink: u32) {
    let points = [(-3, -4), (-1, -4), (3, 0), (-1, 4), (-3, 4), (1, 0)].map(|(x, y)| {
        let (x, y) = match direction {
            Chevron::Right => (x, y),
            Chevron::Down => (-y, x),
            Chevron::Up => (y, -x),
        };
        POINT {
            x: center.x + scaled(x, dpi),
            y: center.y + scaled(y, dpi),
        }
    });
    unsafe {
        let brush = CreateSolidBrush(ink);
        let old_brush = SelectObject(dc, brush);
        let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
        Polygon(dc, points.as_ptr(), points.len() as i32);
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(brush);
    }
}

struct AppIcon(HICON);

impl Drop for AppIcon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}

pub fn app_icon(size: i32) -> HICON {
    thread_local! {
        static ICONS: std::cell::RefCell<std::collections::BTreeMap<i32, AppIcon>> =
            const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
    }
    ICONS.with(|icons| {
        icons
            .borrow_mut()
            .entry(size)
            .or_insert_with(|| {
                AppIcon(unsafe {
                    LoadImageW(
                        GetModuleHandleW(std::ptr::null()),
                        1usize as _,
                        IMAGE_ICON,
                        size,
                        size,
                        0,
                    ) as HICON
                })
            })
            .0
    })
}

pub fn draw_app_icon(dc: HDC, bounds: RECT) {
    let size = bounds.right - bounds.left;
    let icon = app_icon(size);
    if !icon.is_null() {
        unsafe {
            DrawIconEx(
                dc,
                bounds.left,
                bounds.top,
                icon,
                size,
                size,
                0,
                std::ptr::null_mut(),
                DI_NORMAL,
            );
        }
    }
}

pub fn launcher_title(dc: HDC, mut bounds: RECT, title: &str, colour: u32, dpi: i32) {
    let size = scaled(18, dpi);
    let top = bounds.top + (bounds.bottom - bounds.top - size) / 2;
    draw_app_icon(
        dc,
        RECT {
            left: bounds.left,
            top,
            right: bounds.left + size,
            bottom: top + size,
        },
    );
    bounds.left += size + scaled(6, dpi);
    line_text(dc, bounds, title, colour, 0);
}

pub fn panel_caption(dc: HDC, dpi: i32, font: HFONT, title: &str) {
    draw_app_icon(dc, BoxRect::new(16, 12, 18, 18).pixels(dpi));
    unsafe {
        let old = SelectObject(dc, font);
        line_text(
            dc,
            RECT {
                left: scaled(44, dpi),
                top: 0,
                right: scaled(334, dpi),
                bottom: scaled(CAPTION, dpi),
            },
            &crate::localization::tr(title),
            theme::text(),
            0,
        );
        SelectObject(dc, old);
    }
}

pub fn line_text(dc: HDC, mut rect: RECT, value: &str, colour: u32, flags: u32) {
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colour);
        DrawTextW(
            dc,
            wide(value).as_ptr(),
            -1,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | flags,
        );
    }
}

pub fn window_text(hwnd: HWND) -> String {
    unsafe {
        let mut value = vec![0; GetWindowTextLengthW(hwnd).max(0) as usize + 1];
        let n = GetWindowTextW(hwnd, value.as_mut_ptr(), value.len() as i32);
        String::from_utf16_lossy(&value[..n.max(0) as usize])
    }
}

pub fn rounded(dc: HDC, rect: RECT, radius: i32, colour: u32, border: u32) {
    if smooth_round(dc, rect, radius, colour, border) {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(colour);
        let pen = CreatePen(PS_SOLID, 1, border);
        let old_brush = SelectObject(dc, brush);
        let old_pen = SelectObject(dc, pen);
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            radius,
            radius,
        );
        SelectObject(dc, old_pen);
        SelectObject(dc, old_brush);
        DeleteObject(pen);
        DeleteObject(brush);
    }
}

// Only the four corners need compositing. The body is filled directly with
// GDI, so rounded cards never allocate or rasterize a window-sized surface.
const CORNER_TILE: i32 = 64;

struct Corners {
    dc: HDC,
    bitmap: HBITMAP,
    pixels: *mut u32,
    key: (i32, u32, u32),
}

impl Corners {
    fn new() -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = CORNER_TILE;
            info.bmiHeader.biHeight = -CORNER_TILE;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &info,
                DIB_RGB_COLORS,
                &mut pixels,
                std::ptr::null_mut(),
                0,
            );
            if bitmap.is_null() {
                DeleteDC(dc);
                return None;
            }
            SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                pixels: pixels.cast(),
                key: (0, 0, 0),
            })
        }
    }

    fn prepare(&mut self, radius: i32, colour: u32, border: u32) {
        let key = (radius, colour, border);
        if self.key == key {
            return;
        }
        self.key = key;
        let outer = radius * 8;
        let inner = outer - 8;
        let channel = |shift: u32, fill_samples: u32, stroke_samples: u32| {
            (((colour >> shift) & 255u32) * fill_samples
                + ((border >> shift) & 255u32) * stroke_samples
                + 8)
                / 16
        };
        unsafe {
            // Flush reads of this DIB before replacing its pixels.
            GdiFlush();
            for y in 0..radius {
                for x in 0..radius {
                    let mut coverage = 0;
                    let mut inside = 0;
                    for dy in [1, 3, 5, 7] {
                        for dx in [1, 3, 5, 7] {
                            let vx = outer - (x * 8 + dx);
                            let vy = outer - (y * 8 + dy);
                            let distance = vx * vx + vy * vy;
                            coverage += u32::from(distance <= outer * outer);
                            inside += u32::from(distance <= inner * inner);
                        }
                    }
                    let stroke = coverage - inside;
                    let pixel = ((coverage * 255 + 8) / 16) << 24
                        | channel(0, inside, stroke) << 16
                        | channel(8, inside, stroke) << 8
                        | channel(16, inside, stroke);
                    for (tx, ty) in [
                        (x, y),
                        (2 * radius - 1 - x, y),
                        (x, 2 * radius - 1 - y),
                        (2 * radius - 1 - x, 2 * radius - 1 - y),
                    ] {
                        *self.pixels.add((ty * CORNER_TILE + tx) as usize) = pixel;
                    }
                }
            }
        }
    }
}

impl Drop for Corners {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bitmap);
        }
    }
}

thread_local! {
    static CORNERS: std::cell::RefCell<Option<Corners>> = std::cell::RefCell::new(Corners::new());
}

fn smooth_round(dc: HDC, rect: RECT, diameter: i32, colour: u32, border: u32) -> bool {
    let radius = ((diameter + 1) / 2)
        .min((rect.right - rect.left) / 2)
        .min((rect.bottom - rect.top) / 2);
    if radius <= 1 || radius > CORNER_TILE / 2 {
        return false;
    }
    CORNERS.with(|buffer| {
        let mut buffer = buffer.borrow_mut();
        let Some(tile) = buffer.as_mut() else {
            return false;
        };
        tile.prepare(radius, colour, border);
        let edge = i32::from(colour != border);
        let RECT {
            left,
            top,
            right,
            bottom,
        } = rect;
        if left + radius < right - radius {
            fill(
                dc,
                &RECT {
                    left: left + radius,
                    right: right - radius,
                    ..rect
                },
                border,
            );
            fill(
                dc,
                &RECT {
                    left: left + radius,
                    right: right - radius,
                    top: top + edge,
                    bottom: bottom - edge,
                },
                colour,
            );
        }
        if top + radius < bottom - radius {
            fill(
                dc,
                &RECT {
                    top: top + radius,
                    bottom: bottom - radius,
                    ..rect
                },
                border,
            );
            fill(
                dc,
                &RECT {
                    top: top + radius,
                    bottom: bottom - radius,
                    left: left + edge,
                    right: right - edge,
                },
                colour,
            );
        }
        unsafe {
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            for (x, y, tx, ty) in [
                (left, top, 0, 0),
                (right - radius, top, radius, 0),
                (left, bottom - radius, 0, radius),
                (right - radius, bottom - radius, radius, radius),
            ] {
                GdiAlphaBlend(
                    dc, x, y, radius, radius, tile.dc, tx, ty, radius, radius, blend,
                );
            }
        }
        true
    })
}
