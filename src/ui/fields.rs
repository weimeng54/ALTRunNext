// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::{painting::*, scaled};
use crate::theme;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::*,
        Input::KeyboardAndMouse::{GetCapture, GetFocus, IsWindowEnabled},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

pub fn combo(item: &DRAWITEMSTRUCT, dpi: i32) {
    let selected = item.itemState & ODS_SELECTED != 0;
    let dc = item.hDC;
    let mut rect = item.rcItem;
    fill(
        dc,
        &rect,
        if selected {
            theme::selection()
        } else {
            theme::paper()
        },
    );
    if item.itemID == u32::MAX {
        return;
    }
    unsafe {
        let hwnd = item.hwndItem;
        let n = SendMessageW(hwnd, CB_GETLBTEXTLEN, item.itemID as usize, 0);
        if n < 0 {
            return;
        }
        let mut label = vec![0u16; n as usize + 1];
        let n = SendMessageW(
            hwnd,
            CB_GETLBTEXT,
            item.itemID as usize,
            label.as_mut_ptr() as isize,
        );
        if n < 0 {
            return;
        }
        let old = SelectObject(dc, SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT);
        rect.left += scaled(5, dpi);
        rect.right -= scaled(4, dpi);
        line_text(
            dc,
            rect,
            &String::from_utf16_lossy(&label[..n as usize]),
            theme::row_ink(selected, theme::text()),
            0,
        );
        SelectObject(dc, old);
    }
}

pub fn style_combo(hwnd: HWND, dpi: i32) {
    unsafe { SetWindowSubclass(hwnd, Some(combo_proc), 1, dpi as usize) };
    super::scrollbars::style_combo_scrollbar(hwnd, dpi);
}

#[derive(Clone, Copy)]
struct EditStyle {
    dpi: i32,
    number: bool,
    colours: Option<fn() -> (u32, u32)>,
    cue: Option<&'static str>,
}

pub fn style_edit(hwnd: HWND, dpi: i32) {
    set_edit_style(
        hwnd,
        EditStyle {
            dpi,
            number: false,
            colours: None,
            cue: None,
        },
    );
}

pub fn style_edit_with_colours(hwnd: HWND, dpi: i32, colours: fn() -> (u32, u32)) {
    set_edit_style(
        hwnd,
        EditStyle {
            dpi,
            number: false,
            colours: Some(colours),
            cue: None,
        },
    );
}

pub fn style_search(hwnd: HWND, dpi: i32, cue: &'static str, colours: fn() -> (u32, u32)) {
    super::language::cue(hwnd, cue, 0);
    unsafe {
        SendMessageW(hwnd, EM_SETCUEBANNER, 0, super::ui(cue).as_ptr() as LPARAM);
    }
    set_edit_style(
        hwnd,
        EditStyle {
            dpi,
            number: false,
            colours: Some(colours),
            cue: Some(cue),
        },
    );
}

pub const NUMBER_STEP: u32 = 0x670;

pub fn style_number(hwnd: HWND, dpi: i32) {
    set_edit_style(
        hwnd,
        EditStyle {
            dpi,
            number: true,
            colours: None,
            cue: None,
        },
    );
}

fn number_arrow(rect: RECT, dpi: i32) -> RECT {
    RECT {
        left: rect.right - scaled(25, dpi),
        right: rect.right - scaled(6, dpi),
        top: rect.top + scaled(5, dpi),
        bottom: rect.bottom - scaled(5, dpi),
    }
}

fn draw_arrows(dc: HDC, rect: RECT, dpi: i32) {
    let well = number_arrow(rect, dpi);
    let center = (well.left + well.right) / 2;
    let middle = (well.top + well.bottom) / 2;
    let offset = scaled(4, dpi);
    for (y, direction) in [
        (middle - offset, Chevron::Up),
        (middle + offset, Chevron::Down),
    ] {
        chevron(dc, POINT { x: center, y }, direction, dpi, theme::muted());
    }
}

fn set_edit_style(hwnd: HWND, style: EditStyle) {
    let data = Box::into_raw(Box::new(style));
    unsafe {
        if SetWindowSubclass(hwnd, Some(edit_proc), 1, data as usize) == 0 {
            drop(Box::from_raw(data));
        }
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
        );
    }
}

pub(crate) fn style_command_preview(hwnd: HWND) {
    buffer_edit_selection(hwnd);
    unsafe { SetWindowSubclass(hwnd, Some(command_preview_proc), 1, 0) };
}

unsafe extern "system" fn command_preview_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if GetFocus() != hwnd {
            match msg {
                WM_ERASEBKGND => return 1,
                WM_PAINT => {
                    return paint_buffered_client(hwnd, |dc| paint_command_preview(hwnd, dc));
                }
                WM_PRINTCLIENT => {
                    paint_command_preview(hwnd, w as HDC);
                    return 0;
                }
                _ => {}
            }
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS) {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}

fn paint_command_preview(hwnd: HWND, dc: HDC) {
    unsafe {
        let mut bounds = RECT::default();
        GetClientRect(hwnd, &mut bounds);
        let font = SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT;
        let old = SelectObject(dc, font);
        let brush = SendMessageW(
            GetParent(hwnd),
            WM_CTLCOLORSTATIC,
            dc as WPARAM,
            hwnd as LPARAM,
        ) as HBRUSH;
        FillRect(dc, &bounds, brush);
        let margins = SendMessageW(hwnd, EM_GETMARGINS, 0, 0) as u32;
        bounds.left += (margins & 0xffff) as i32;
        bounds.right -= (margins >> 16) as i32;
        let line = window_text(hwnd);
        let measure = |value: &str| super::text_width(dc, &super::wide(value));
        let line = compact_command(&line, bounds.right - bounds.left, measure);
        line_text(dc, bounds, &line, GetTextColor(dc), 0);
        SelectObject(dc, old);
    }
}

fn compact_command(
    line: &str,
    width: i32,
    measure: impl Fn(&str) -> i32,
) -> std::borrow::Cow<'_, str> {
    if measure(line) <= width {
        return line.into();
    }
    let (label, command) = line.split_once("  ").unwrap_or(("", line));
    let label = if label.is_empty() {
        String::new()
    } else {
        format!("{label}  ")
    };
    let available = width - measure(&label);
    if available <= measure("…") {
        return middle_ellipsis(line, width, &measure).into();
    }
    let command = if let Some(offset) = altrun_probe::launch::preview_argument_offset(command) {
        let (target, arguments) = command.split_at(offset);
        let target = target.trim_end();
        let budget = available - measure(" ");
        let reserve = measure(arguments).min((budget / 3).max(0));
        let target = compact_target(target, budget - reserve, &measure);
        let arguments = middle_ellipsis(arguments, budget - measure(&target), &measure);
        format!("{target} {arguments}")
    } else {
        compact_target(command, available, &measure)
    };
    format!("{label}{command}").into()
}

fn compact_target(value: &str, width: i32, measure: &impl Fn(&str) -> i32) -> String {
    let shortened = middle_ellipsis(value, width, measure);
    if shortened == value {
        return shortened;
    }
    if let Some((start, end)) = shortened.split_once('…')
        && let Some(left) = start.rfind(['\\', '/'])
        && let Some(right) = end.find(['\\', '/'])
    {
        return format!("{}…{}", &start[..=left], &end[right..]);
    }
    shortened
}

fn middle_ellipsis(value: &str, width: i32, measure: &impl Fn(&str) -> i32) -> String {
    if measure(value) <= width {
        return value.to_owned();
    }
    if measure("…") > width {
        return String::new();
    }
    let boundaries: Vec<_> = value
        .char_indices()
        .map(|(i, _)| i)
        .chain([value.len()])
        .collect();
    let count = boundaries.len() - 1;
    let mut start = 0;
    let mut end = count;
    while end - start > 1 {
        let kept = (start + end) / 2;
        let prefix = kept / 3;
        let suffix = count - (kept - prefix);
        let candidate = format!(
            "{}…{}",
            &value[..boundaries[prefix]],
            &value[boundaries[suffix]..]
        );
        if measure(&candidate) <= width {
            start = kept;
        } else {
            end = kept;
        }
    }
    let prefix = start / 3;
    let suffix = count - (start - prefix);
    format!(
        "{}…{}",
        &value[..boundaries[prefix]],
        &value[boundaries[suffix]..]
    )
}

pub fn buffer_edit_selection(hwnd: HWND) {
    unsafe { SetWindowSubclass(hwnd, Some(plain_edit_proc), 1, 0) };
}

unsafe extern "system" fn plain_edit_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if let Some(result) = deferred_edit_drag(hwnd, msg, w, l) {
        return result;
    }
    match msg {
        WM_ERASEBKGND if unsafe { GetCapture() } == hwnd => 1,
        WM_PAINT if w == 0 && unsafe { GetCapture() } == hwnd => {
            paint_buffered_client(hwnd, |dc| print_edit_client(hwnd, dc))
        }
        _ => unsafe { DefSubclassProc(hwnd, msg, w, l) },
    }
}

fn deferred_edit_drag(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_MOUSEMOVE | WM_TIMER) {
        return None;
    }
    unsafe {
        if GetCapture() != hwnd || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
            return None;
        }
        // EDIT can draw directly while extending a selection or scrolling at the
        // edge. Preserve its native selection logic and present via WM_PAINT.
        DefSubclassProc(hwnd, WM_SETREDRAW, 0, 0);
        let result = DefSubclassProc(hwnd, msg, w, l);
        if IsWindow(hwnd) != 0 {
            DefSubclassProc(hwnd, WM_SETREDRAW, 1, 0);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        Some(result)
    }
}

fn print_edit_client(hwnd: HWND, dc: HDC) {
    unsafe { DefSubclassProc(hwnd, WM_PRINTCLIENT, dc as WPARAM, PRF_CLIENT as LPARAM) };
}

fn paint_buffered_client(hwnd: HWND, draw: impl FnOnce(HDC)) -> LRESULT {
    unsafe {
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut paint);
        buffered(dc, paint.rcPaint, draw);
        EndPaint(hwnd, &paint);
    }
    0
}

unsafe fn search_inset(hwnd: HWND, height: i32, dpi: i32) -> i32 {
    unsafe {
        let dc = GetDC(hwnd);
        let font = SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT;
        let old = SelectObject(dc, font);
        let mut metrics = TEXTMETRICW::default();
        let measured = GetTextMetricsW(dc, &mut metrics) != 0;
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        if measured {
            ((height - metrics.tmHeight) / 2).max(0)
        } else {
            scaled(4, dpi)
        }
    }
}

fn edit_rects(hwnd: HWND) -> (RECT, RECT) {
    unsafe {
        let mut rect = RECT::default();
        let mut client = RECT::default();
        GetWindowRect(hwnd, &mut rect);
        GetClientRect(hwnd, &mut client);
        MapWindowPoints(hwnd, null_mut(), (&raw mut client).cast::<POINT>(), 2);
        OffsetRect(&mut client, -rect.left, -rect.top);
        OffsetRect(&mut rect, -rect.left, -rect.top);
        (rect, client)
    }
}

// Both direct and composed paints render the frame in window coordinates.
fn draw_edit_frame(hwnd: HWND, dc: HDC, style: EditStyle, buffer_screen: bool) {
    unsafe {
        let (rect, client) = edit_rects(hwnd);
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        ExcludeClipRect(dc, client.left, client.top, client.right, client.bottom);
        let draw = |target| {
            let (backdrop, paper) = style.colours.map_or_else(
                || (theme::control_surface(), theme::paper()),
                |colours| colours(),
            );
            let border = if GetFocus() == hwnd {
                theme::accent()
            } else {
                theme::border()
            };
            if super::painting::paint_backdrop(hwnd, target) {
                super::painting::rounded_outline(target, rect, scaled(12, style.dpi), border);
            } else {
                fill(target, &rect, backdrop);
                rounded(target, rect, scaled(12, style.dpi), paper, border);
            }
            if style.number {
                draw_arrows(target, rect, style.dpi);
            }
        };
        if buffer_screen {
            buffered(dc, rect, draw);
        } else {
            draw(dc);
        }
        RestoreDC(dc, saved);
    }
}

fn draw_disabled_number(hwnd: HWND, dc: HDC, bounds: RECT) {
    unsafe {
        let old = SelectObject(dc, SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT);
        fill(dc, &bounds, theme::paper());
        line_text(dc, bounds, &window_text(hwnd), theme::disabled_text(), 0);
        SelectObject(dc, old);
    }
}

unsafe extern "system" fn edit_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let style = data as *mut EditStyle;
    if msg == WM_NCDESTROY {
        unsafe {
            RemoveWindowSubclass(hwnd, Some(edit_proc), id);
            drop(Box::from_raw(style));
            return DefSubclassProc(hwnd, msg, w, l);
        }
    }
    let EditStyle {
        dpi,
        number,
        colours,
        cue,
    } = unsafe { *style };
    let inset_x = scaled(9, dpi);
    let inset_y = scaled(7, dpi);
    let inset_right = if number { scaled(27, dpi) } else { inset_x };
    unsafe {
        let disabled_number = number && IsWindowEnabled(hwnd) == 0;
        if number && !disabled_number {
            let delta = if msg == WM_KEYDOWN && matches!(w as u16, 0x26 | 0x28) {
                Some(if w as u16 == 0x26 { 1 } else { -1 })
            } else if matches!(msg, WM_NCHITTEST | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK) {
                let mut rect = RECT::default();
                GetWindowRect(hwnd, &mut rect);
                let well = number_arrow(rect, dpi);
                let point = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                if PtInRect(&well, point) != 0 {
                    if msg == WM_NCHITTEST {
                        return HTBORDER as isize;
                    }
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(hwnd);
                    Some(if point.y < (well.top + well.bottom) / 2 {
                        1
                    } else {
                        -1
                    })
                } else {
                    None
                }
            } else {
                None
            };
            if let Some(delta) = delta {
                let id = GetDlgCtrlID(hwnd) as usize;
                SendMessageW(
                    GetParent(hwnd),
                    WM_COMMAND,
                    id | ((NUMBER_STEP as usize) << 16),
                    delta,
                );
                return 0;
            }
            if msg == WM_GETDLGCODE {
                return DefSubclassProc(hwnd, msg, w, l) | DLGC_WANTARROWS as isize;
            }
        }
        if msg == WM_NCCALCSIZE && l != 0 {
            let rect = &mut *(l as *mut RECT);
            let available = (rect.right - rect.left - 1).max(0);
            let x = inset_x.min(available / 2);
            let height = rect.bottom - rect.top;
            let y = if cue.is_some() {
                search_inset(hwnd, height, dpi)
            } else {
                inset_y
            }
            .min((height - 1).max(0) / 2);
            rect.left += x;
            rect.right -= inset_right.min(available - x);
            rect.top += y;
            rect.bottom -= y;
            return 0;
        }
        if msg == WM_NCPAINT {
            let dc = if w > 1 {
                GetDCEx(hwnd, w as HRGN, DCX_WINDOW | DCX_INTERSECTRGN | DCX_CACHE)
            } else {
                GetWindowDC(hwnd)
            };
            if !dc.is_null() {
                draw_edit_frame(hwnd, dc, *style, true);
                ReleaseDC(hwnd, dc);
            }
            return 0;
        }
        if disabled_number {
            // The native disabled EDIT paint differs between the child window
            // and the form's composition. Use the same themed text for both.
            let draw_client = |dc| {
                let mut bounds = RECT::default();
                GetClientRect(hwnd, &mut bounds);
                draw_disabled_number(hwnd, dc, bounds);
            };
            match msg {
                WM_PAINT if w == 0 => return paint_buffered_client(hwnd, draw_client),
                WM_PRINTCLIENT | WM_PAINT if w != 0 => {
                    draw_client(w as HDC);
                    return 0;
                }
                WM_PRINT if w != 0 => {
                    let dc = w as HDC;
                    if l & PRF_NONCLIENT as LPARAM != 0 {
                        draw_edit_frame(hwnd, dc, *style, false);
                    }
                    if l & PRF_CLIENT as LPARAM != 0 {
                        draw_disabled_number(hwnd, dc, edit_rects(hwnd).1);
                    }
                    return 0;
                }
                _ => {}
            }
        }
        if msg == WM_PRINT && w != 0 && l & PRF_NONCLIENT as LPARAM != 0 {
            let result = DefSubclassProc(hwnd, msg, w, l);
            draw_edit_frame(hwnd, w as HDC, *style, false);
            return result;
        }
        let draw_cue = |dc: HDC| {
            if let Some(cue) = cue
                && GetFocus() != hwnd
                && GetWindowTextLengthW(hwnd) == 0
                && !dc.is_null()
            {
                let mut bounds = RECT::default();
                GetClientRect(hwnd, &mut bounds);
                let old = SelectObject(dc, SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT);
                fill(
                    dc,
                    &bounds,
                    colours.map_or_else(theme::paper, |colours| colours().1),
                );
                line_text(dc, bounds, &crate::localization::tr(cue), theme::muted(), 0);
                SelectObject(dc, old);
            }
        };
        if msg == WM_ERASEBKGND {
            return 1;
        }
        if msg == WM_PAINT && w == 0 {
            return paint_buffered_client(hwnd, |dc| {
                print_edit_client(hwnd, dc);
                draw_cue(dc);
            });
        }
        if let Some(result) = deferred_edit_drag(hwnd, msg, w, l) {
            return result;
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) {
            draw_cue(w as HDC);
        }
        if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE) {
            RedrawWindow(
                hwnd,
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_INVALIDATE | RDW_FRAME,
            );
        }
        result
    }
}

pub fn style_slider(hwnd: HWND, dpi: i32) {
    unsafe {
        SetWindowSubclass(hwnd, Some(slider_proc), 1, dpi as usize);
    }
}

unsafe extern "system" fn slider_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    dpi: usize,
) -> LRESULT {
    unsafe {
        if msg == WM_ERASEBKGND {
            return 1;
        }
        if matches!(msg, WM_MOUSEHOVER | WM_MOUSELEAVE)
            || (msg == WM_MOUSEMOVE && GetCapture() != hwnd)
        {
            // The themed slider has no hover state. Keep pointer tracking for drags.
            return 0;
        }
        if matches!(msg, WM_PAINT | WM_PRINTCLIENT) {
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            if msg == WM_PAINT {
                return paint_buffered_client(hwnd, |dc| paint_slider(hwnd, dc, rect, dpi as i32));
            }
            paint_slider(hwnd, w as HDC, rect, dpi as i32);
            return 0;
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(
            msg,
            TBM_SETPOS
                | WM_MOUSEMOVE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
                | WM_KEYDOWN
                | WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_UPDATEUISTATE
                | WM_ENABLE
        ) {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}

fn paint_slider(hwnd: HWND, dc: HDC, rect: RECT, dpi: i32) {
    unsafe {
        fill(dc, &rect, theme::control_surface());
        let enabled = IsWindowEnabled(hwnd) != 0;
        let mut thumb: RECT = std::mem::zeroed();
        DefSubclassProc(hwnd, TBM_GETTHUMBRECT, 0, &mut thumb as *mut _ as isize);
        let x = ((thumb.left + thumb.right) / 2).clamp(
            scaled(6, dpi),
            (rect.right - scaled(6, dpi)).max(scaled(6, dpi)),
        );
        let y = rect.bottom / 2;
        let left = scaled(1, dpi);
        let right = (rect.right - left).max(left + 1);
        let width = scaled(8, dpi).max(2);
        let track = RECT {
            left,
            top: y - width / 2,
            right,
            bottom: y + width / 2,
        };
        rounded(
            dc,
            track,
            width,
            theme::paper(),
            if enabled {
                theme::border()
            } else {
                theme::divider()
            },
        );
        let ink = if enabled {
            theme::accent()
        } else {
            theme::disabled_text()
        };
        if x > left {
            rounded(dc, RECT { right: x, ..track }, width, ink, ink);
        }
        let radius = scaled(7, dpi);
        rounded(
            dc,
            RECT {
                left: x - radius,
                top: y - radius,
                right: x + radius,
                bottom: y + radius,
            },
            2 * radius,
            ink,
            ink,
        );
        if GetFocus() == hwnd
            && (theme::high_contrast()
                || DefSubclassProc(hwnd, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0)
        {
            let inset = scaled(3, dpi).max(1);
            let core = (radius - inset).max(1);
            let centre = theme::control_surface();
            rounded(
                dc,
                RECT {
                    left: x - core,
                    top: y - core,
                    right: x + core,
                    bottom: y + core,
                },
                core * 2,
                centre,
                centre,
            );
        }
    }
}

unsafe extern "system" fn combo_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    dpi: usize,
) -> LRESULT {
    unsafe {
        if msg == theme::CHANGED {
            let mut info = COMBOBOXINFO {
                cbSize: size_of::<COMBOBOXINFO>() as u32,
                ..Default::default()
            };
            if GetComboBoxInfo(hwnd, &mut info) != 0 && IsWindowVisible(info.hwndList) != 0 {
                RedrawWindow(
                    info.hwndList,
                    std::ptr::null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_FRAME,
                );
            }
            return 0;
        }
        if msg == WM_ERASEBKGND {
            return 1;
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
            let dpi = dpi as i32;
            let enabled =
                windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(hwnd) != 0;
            let focused = GetFocus() == hwnd;
            fill(dc, &bounds, theme::surface());
            rounded(
                dc,
                bounds,
                scaled(6, dpi),
                theme::paper(),
                if focused {
                    theme::accent()
                } else {
                    theme::border()
                },
            );
            let ink = if enabled {
                theme::text()
            } else {
                theme::muted()
            };
            let font = DefSubclassProc(hwnd, WM_GETFONT, 0, 0) as HFONT;
            let old = SelectObject(dc, font);
            let label = RECT {
                left: scaled(8, dpi),
                right: bounds.right - scaled(25, dpi),
                ..bounds
            };
            line_text(dc, label, &window_text(hwnd), ink, 0);
            SelectObject(dc, old);
            chevron(
                dc,
                POINT {
                    x: bounds.right - scaled(14, dpi),
                    y: bounds.bottom / 2,
                },
                Chevron::Down,
                dpi,
                ink,
            );
            if msg == WM_PAINT {
                EndPaint(hwnd, &paint);
            }
            return 0;
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        if matches!(
            msg,
            CB_SETCURSEL
                | CB_SHOWDROPDOWN
                | WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_ENABLE
                | WM_KEYDOWN
                | WM_LBUTTONUP
        ) {
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}

pub(crate) fn suppress_native_slider_paint(item: &NMCUSTOMDRAW) -> LRESULT {
    // The common control can request custom draw while processing input.
    // The subclass owns the visible frame, including its focus indicator.
    if item.dwDrawStage == CDDS_PREPAINT {
        CDRF_SKIPDEFAULT as LRESULT
    } else {
        CDRF_DODEFAULT as LRESULT
    }
}

#[cfg(test)]
mod command_preview_tests {
    use super::compact_command;

    #[test]
    fn compact_preview_keeps_the_filename_and_arguments() {
        let measure = |value: &str| value.chars().count() as i32;
        let command = r#"Command  "C:\工作资料\very-long-folder-name\staging\runner.exe" --safe"#;
        let preview = compact_command(command, 39, measure);
        assert!(preview.starts_with("Command  "));
        assert!(preview.contains('…'));
        assert!(preview.ends_with("runner.exe\" --safe"));
        assert!(measure(&preview) <= 39);
        let short = "Command  calc.exe";
        assert_eq!(compact_command(short, 39, measure), short);
    }
}
