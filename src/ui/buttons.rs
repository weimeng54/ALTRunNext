// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::{painting::*, scaled};
mod caption_icons;
mod check_option;
use crate::theme;
pub(crate) use caption_icons::CaptionIcon;
pub(crate) use check_option::{check_option, option_focus_cues};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::*,
        Input::KeyboardAndMouse::GetFocus,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub(crate) fn action_width(button: HWND, dpi: i32, minimum: i32, chrome: i32) -> i32 {
    unsafe {
        let dc = GetDC(button);
        if dc.is_null() {
            return minimum;
        }
        let old = SelectObject(dc, SendMessageW(button, WM_GETFONT, 0, 0) as HFONT);
        let pixels = super::text_width(dc, &super::wide(&window_text(button)));
        SelectObject(dc, old);
        ReleaseDC(button, dc);
        minimum.max((pixels * 96 + dpi - 1) / dpi + chrome)
    }
}

pub(crate) fn move_action(hwnd: HWND, bounds: super::geometry::BoxRect, dpi: i32) {
    let rect = bounds.pixels(dpi);
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
        );
    }
}

pub(crate) fn layout_segmented_row<const N: usize>(
    parent: HWND,
    font: HFONT,
    dpi: i32,
    group: super::geometry::BoxRect,
    buttons: [(usize, &str); N],
) {
    const INSET: i32 = 4;
    const GAP: i32 = 3;
    let count = N as i32;
    let available = group.w - 2 * INSET - GAP * (count - 1);
    let minimum = buttons.map(|(_, label)| super::caption_width(parent, font, dpi, label) + 12);
    let equal = available / count;
    let needed: i32 = minimum.iter().sum();
    let mut remaining = available;
    let mut x = group.x + INSET;
    for (index, (id, _)) in buttons.into_iter().enumerate() {
        let width = if index + 1 == N {
            remaining
        } else if minimum.iter().all(|width| *width <= equal) {
            equal
        } else if needed <= available {
            minimum[index] + (available - needed) / count
        } else {
            minimum[index] * available / needed
        };
        let rect = super::geometry::BoxRect::new(x, group.y + INSET, width, group.h - 2 * INSET)
            .pixels(dpi);
        unsafe {
            SetWindowPos(
                GetDlgItem(parent, id as i32),
                std::ptr::null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW,
            );
        }
        remaining -= width;
        x += width + GAP;
    }
}

pub fn button_on(item: &DRAWITEMSTRUCT, primary: bool, backdrop: u32, dpi: i32) {
    draw_button(
        item,
        primary,
        |dc, rect| fill(dc, &rect, backdrop),
        dpi,
        ButtonContent::Label,
    );
}

pub fn menu_button(item: &DRAWITEMSTRUCT, dpi: i32) {
    menu_button_on(item, theme::chrome(), dpi);
}

pub(crate) fn menu_button_on(item: &DRAWITEMSTRUCT, backdrop: u32, dpi: i32) {
    draw_button(
        item,
        false,
        |dc, rect| fill(dc, &rect, backdrop),
        dpi,
        ButtonContent::Dropdown(None),
    );
}

pub(crate) fn colour_menu_button(item: &DRAWITEMSTRUCT, dpi: i32, colour: u32) {
    draw_button(
        item,
        false,
        |dc, rect| fill(dc, &rect, theme::control_surface()),
        dpi,
        ButtonContent::Dropdown(Some(colour)),
    );
}

pub(crate) fn caption_button(
    item: &DRAWITEMSTRUCT,
    backdrop: impl FnOnce(HDC, RECT),
    dpi: i32,
    icon: CaptionIcon,
) {
    draw_button(item, false, backdrop, dpi, ButtonContent::Icon(icon));
}

enum ButtonContent {
    Label,
    Dropdown(Option<u32>),
    Icon(CaptionIcon),
}

fn draw_button(
    item: &DRAWITEMSTRUCT,
    primary: bool,
    backdrop: impl FnOnce(HDC, RECT),
    dpi: i32,
    content: ButtonContent,
) {
    let dc = item.hDC;
    let rect = item.rcItem;
    let menu_direction = if matches!(content, ButtonContent::Dropdown(_)) {
        super::menu_style::button_direction(item.hwndItem)
    } else {
        None
    };
    let pressed = item.itemState & ODS_SELECTED != 0 || menu_direction.is_some();
    let disabled = item.itemState & ODS_DISABLED != 0;
    let (colour, text) = if disabled && primary {
        theme::disabled_primary()
    } else if disabled {
        (theme::surface(), theme::disabled_text())
    } else if primary && !pressed {
        (theme::accent(), theme::on_accent())
    } else if pressed {
        (theme::selection(), theme::selection_text())
    } else {
        (theme::control_surface(), theme::text())
    };
    backdrop(dc, rect);
    rounded(
        dc,
        rect,
        scaled(12, dpi),
        colour,
        if disabled && primary {
            theme::divider()
        } else if item.itemState & ODS_FOCUS != 0 {
            theme::accent()
        } else {
            theme::border()
        },
    );
    if let ButtonContent::Icon(icon) = content {
        let ink = if pressed || theme::high_contrast() {
            text
        } else {
            theme::muted()
        };
        icon.draw(dc, rect, dpi, ink);
        return;
    }
    unsafe {
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HFONT;
        let old = SelectObject(dc, font);
        let mut label = rect;
        let caption = window_text(item.hwndItem);
        if let ButtonContent::Dropdown(swatch) = content {
            let icon_and_gap = scaled(16, dpi);
            let swatch_space = swatch.map_or(0, |_| scaled(20, dpi));
            let width = super::text_width(dc, &super::wide(&caption)).min(
                (rect.right - rect.left - scaled(12, dpi) - icon_and_gap - swatch_space).max(1),
            );
            label.left += (rect.right - rect.left - width - icon_and_gap - swatch_space) / 2;
            if let Some(colour) = swatch {
                let top = (rect.top + rect.bottom - scaled(12, dpi)) / 2;
                rounded(
                    dc,
                    RECT {
                        left: label.left,
                        top,
                        right: label.left + scaled(12, dpi),
                        bottom: top + scaled(12, dpi),
                    },
                    scaled(4, dpi),
                    colour,
                    theme::border(),
                );
                label.left += swatch_space;
            }
            label.right = label.left + width;
            chevron(
                dc,
                POINT {
                    x: label.right + scaled(12, dpi),
                    y: (rect.top + rect.bottom) / 2,
                },
                if menu_direction == Some(true) {
                    Chevron::Up
                } else {
                    Chevron::Down
                },
                dpi,
                text,
            );
        }
        line_text(dc, label, &caption, text, DT_CENTER);
        SelectObject(dc, old);
    }
}

pub fn style_caption_close(hwnd: HWND) {
    unsafe { SetWindowSubclass(hwnd, Some(caption_close_proc), 1, 0) };
}

unsafe extern "system" fn caption_close_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_MOUSEMOVE {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
            TrackMouseEvent(&mut TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            });
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(
            msg,
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_KILLFOCUS | WM_SETFOCUS | WM_UPDATEUISTATE
        ) {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}

pub fn caption_close(item: &DRAWITEMSTRUCT, dpi: i32) {
    let rect = item.rcItem;
    unsafe {
        let active = GetForegroundWindow() == GetParent(item.hwndItem);
        let focused = active
            && item.itemState & ODS_FOCUS != 0
            && SendMessageW(item.hwndItem, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0;
        let mut cursor = POINT::default();
        let hovered =
            active && GetCursorPos(&mut cursor) != 0 && WindowFromPoint(cursor) == item.hwndItem;
        fill(
            item.hDC,
            &rect,
            if hovered {
                theme::selection()
            } else {
                theme::chrome()
            },
        );
        if focused {
            let mut bounds = rect;
            InflateRect(&mut bounds, -scaled(4, dpi), -scaled(4, dpi));
            rounded(
                item.hDC,
                bounds,
                scaled(6, dpi),
                if hovered {
                    theme::selection()
                } else {
                    theme::chrome()
                },
                theme::accent(),
            );
        }
        let x = (rect.left + rect.right) / 2;
        let y = (rect.top + rect.bottom) / 2;
        let r = scaled(5, dpi).max(3);
        let pen = CreatePen(
            PS_SOLID,
            scaled(1, dpi).max(1),
            theme::row_ink(hovered, theme::text()),
        );
        let old = SelectObject(item.hDC, pen);
        for (from, to) in [(x - r, x + r), (x + r, x - r)] {
            MoveToEx(item.hDC, from, y - r, std::ptr::null_mut());
            LineTo(item.hDC, to, y + r);
        }
        SelectObject(item.hDC, old);
        DeleteObject(pen);
    }
}

pub fn switch(hwnd: HWND, dpi: i32) {
    unsafe {
        SetWindowSubclass(hwnd, Some(switch_proc), 1, dpi as usize);
    }
}

fn switch_track(bounds: RECT, dpi: i32) -> RECT {
    let height = scaled(20, dpi);
    let right = bounds.right - scaled(9, dpi);
    let top = (bounds.bottom - height) / 2;
    RECT {
        left: right - scaled(35, dpi),
        top,
        right,
        bottom: top + height,
    }
}

unsafe extern "system" fn switch_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    dpi: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(switch_proc), id);
            return DefSubclassProc(hwnd, msg, w, l);
        }
        let dpi = dpi as i32;
        if matches!(
            msg,
            WM_NCHITTEST
                | WM_LBUTTONDOWN
                | WM_LBUTTONDBLCLK
                | WM_LBUTTONUP
                | WM_MOUSEMOVE
                | BM_CLICK
        ) {
            let mut bounds = RECT::default();
            GetClientRect(hwnd, &mut bounds);
            let track = switch_track(bounds, dpi);
            if msg == BM_CLICK {
                // Native button automation should click the track, not the row origin.
                let x = (track.left + track.right) / 2;
                let y = (track.top + track.bottom) / 2;
                let center = (x | (y << 16)) as LPARAM;
                DefSubclassProc(hwnd, WM_LBUTTONDOWN, 1, center);
                return DefSubclassProc(hwnd, WM_LBUTTONUP, 0, center);
            }
            let mut point = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            if msg == WM_NCHITTEST {
                ScreenToClient(hwnd, &mut point);
            }
            let inside = (track.left..track.right).contains(&point.x)
                && (track.top..track.bottom).contains(&point.y);
            if !inside {
                return match msg {
                    WM_NCHITTEST => HTTRANSPARENT as LRESULT,
                    WM_LBUTTONUP => DefSubclassProc(hwnd, WM_CANCELMODE, 0, 0),
                    WM_MOUSEMOVE => DefSubclassProc(hwnd, msg, w, -1),
                    _ => 0,
                };
            }
        }
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) {
            let mut paint: PAINTSTRUCT = std::mem::zeroed();
            let dc = if msg == WM_PAINT {
                BeginPaint(hwnd, &mut paint)
            } else {
                w as HDC
            };
            let mut bounds: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut bounds);
            let px = |n| scaled(n, dpi);
            let checked = DefSubclassProc(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
            let enabled =
                windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hwnd) != 0;
            let focused = GetFocus() == hwnd;
            let track = switch_track(bounds, dpi);
            let top = track.top;
            let h = track.bottom - track.top;
            fill(dc, &bounds, theme::control_surface());
            if focused && DefSubclassProc(hwnd, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0
            {
                let mut outline = track;
                InflateRect(&mut outline, px(5), px(5));
                rounded(dc, outline, px(30), theme::accent(), theme::accent());
                InflateRect(&mut outline, -px(2), -px(2));
                rounded(
                    dc,
                    outline,
                    px(26),
                    theme::control_surface(),
                    theme::control_surface(),
                );
            }
            rounded(
                dc,
                track,
                h,
                if checked && enabled {
                    theme::accent()
                } else {
                    theme::paper()
                },
                if focused || (checked && enabled) {
                    theme::accent()
                } else {
                    theme::border()
                },
            );
            let diameter = px(12);
            let inset = (h - diameter) / 2;
            let side = px(3);
            let left = if checked {
                track.right - side - diameter
            } else {
                track.left + side
            };
            let knob = RECT {
                left,
                top: top + inset,
                right: left + diameter,
                bottom: top + inset + diameter,
            };
            let ink = if checked && enabled {
                theme::on_accent()
            } else {
                theme::muted()
            };
            rounded(dc, knob, diameter, ink, ink);
            let font = DefSubclassProc(hwnd, WM_GETFONT, 0, 0) as HFONT;
            let old = SelectObject(dc, font);
            bounds.left += px(9);
            bounds.right = track.left - px(7);
            line_text(
                dc,
                bounds,
                &window_text(hwnd),
                if enabled {
                    theme::text()
                } else {
                    theme::muted()
                },
                0,
            );
            SelectObject(dc, old);
            if msg == WM_PAINT {
                EndPaint(hwnd, &paint);
            }
            return 0;
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(
            msg,
            BM_SETCHECK | BM_SETSTATE | WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE
        ) {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}
