// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! Show the full value when a filename or font caption needs an ellipsis.
use super::{geometry::work_area, scaled, text_width, wide, window_text};
use crate::theme;
use std::{cell::RefCell, mem::size_of, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{
        Controls::*,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const DISMISS: u32 = WM_APP + 51;

struct Caption {
    dpi: i32,
    inset: i32,
    file: bool,
    tip: RefCell<Option<Tip>>,
}

struct Tip {
    hwnd: HWND,
    // Keep the buffer alive until the native tooltip is destroyed.
    text: Vec<u16>,
}

impl Drop for Tip {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) };
    }
}

pub(crate) fn name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

pub(crate) fn attach_file(hwnd: HWND, dpi: i32) {
    attach(hwnd, dpi, 0, true);
}

pub(crate) fn attach_value(hwnd: HWND, dpi: i32, inset: i32) {
    attach(hwnd, dpi, scaled(inset, dpi), false);
}

fn attach(hwnd: HWND, dpi: i32, inset: i32, file: bool) {
    let state = Box::into_raw(Box::new(Caption {
        dpi,
        inset,
        file,
        tip: RefCell::new(None),
    }));
    unsafe {
        if SetWindowSubclass(hwnd, Some(procedure), 1, state as usize) != 0 {
            sync_focus(hwnd, &*state);
        } else {
            drop(Box::from_raw(state));
        }
    }
}

pub(crate) fn dismiss(hwnd: HWND) {
    unsafe { SendMessageW(hwnd, DISMISS, 0, 0) };
}

fn clipped(hwnd: HWND, state: &Caption, value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    unsafe {
        let mut bounds = RECT::default();
        GetClientRect(hwnd, &mut bounds);
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return false;
        }
        let font = SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT;
        let old = SelectObject(dc, font);
        let label = if state.file { name(value) } else { value };
        let width = text_width(dc, &wide(label));
        SelectObject(dc, old);
        ReleaseDC(hwnd, dc);
        width > bounds.right - state.inset
    }
}

unsafe fn sync_focus(hwnd: HWND, state: &Caption) {
    if !state.file {
        return;
    }
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let next_style = if clipped(hwnd, state, &window_text(hwnd)) {
            style | WS_TABSTOP
        } else {
            style & !WS_TABSTOP
        };
        if style != next_style {
            SetWindowLongW(hwnd, GWL_STYLE, next_style as i32);
        }
    }
}

fn wrap_path(value: &str, dc: HDC, width: i32) -> Vec<u16> {
    let text: Vec<_> = value.encode_utf16().collect();
    let mut remaining = &text[..];
    let mut wrapped = Vec::with_capacity(text.len() + 1);
    while !remaining.is_empty() {
        let mut fit = 0;
        unsafe {
            GetTextExtentExPointW(
                dc,
                remaining.as_ptr(),
                remaining.len() as i32,
                width,
                &mut fit,
                null_mut(),
                &mut SIZE::default(),
            );
        }
        let mut take = (fit.max(1) as usize).min(remaining.len());
        if take < remaining.len() {
            if (0xdc00..=0xdfff).contains(&remaining[take]) {
                take += 1;
            }
            if let Some(sep) = remaining[take / 2..take]
                .iter()
                .rposition(|c| matches!(*c, 0x002f | 0x005c | 0x0020))
            {
                take = take / 2 + sep + 1;
            }
        }
        wrapped.extend_from_slice(&remaining[..take]);
        remaining = &remaining[take..];
        if !remaining.is_empty() {
            wrapped.push(0x000a);
        }
    }
    wrapped.push(0);
    wrapped
}

fn show(hwnd: HWND, state: &Caption) {
    if state.tip.borrow().is_some() || unsafe { IsWindowVisible(hwnd) } == 0 {
        return;
    }
    let path = window_text(hwnd);
    if !clipped(hwnd, state, &path) {
        return;
    }
    unsafe {
        let mut anchor = RECT::default();
        GetWindowRect(hwnd, &mut anchor);
        let max_width = work_area(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST))
            .map_or(scaled(420, state.dpi), |area| {
                (area.right - area.left - 32).min(scaled(420, state.dpi))
            })
            .max(120);
        let owner = GetParent(hwnd);
        let popup = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            TOOLTIPS_CLASSW,
            std::ptr::null(),
            WS_POPUP | TTS_ALWAYSTIP | TTS_NOPREFIX | TTS_NOFADE | TTS_NOANIMATE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            owner,
            null_mut(),
            null_mut(),
            std::ptr::null(),
        );
        if popup.is_null() {
            return;
        }
        let font = SendMessageW(hwnd, WM_GETFONT, 0, 0) as HFONT;
        let dc = GetDC(hwnd);
        let text = if dc.is_null() {
            wide(&path)
        } else {
            let old = SelectObject(dc, font);
            let text = wrap_path(&path, dc, max_width - scaled(14, state.dpi));
            SelectObject(dc, old);
            ReleaseDC(hwnd, dc);
            text
        };
        let mut tip = Tip { hwnd: popup, text };
        let mut tool = TTTOOLINFOW {
            cbSize: size_of::<TTTOOLINFOW>() as u32,
            uFlags: TTF_IDISHWND | TTF_TRACK,
            hwnd: owner,
            uId: hwnd as usize,
            lpszText: tip.text.as_mut_ptr(),
            ..Default::default()
        };
        SetWindowTheme(popup, [0_u16].as_ptr(), [0_u16].as_ptr());
        SendMessageW(popup, WM_SETFONT, font as WPARAM, 0);
        SendMessageW(popup, TTM_SETMAXTIPWIDTH, 0, max_width as LPARAM);
        let margins = RECT {
            left: scaled(6, state.dpi),
            top: scaled(4, state.dpi),
            right: scaled(6, state.dpi),
            bottom: scaled(4, state.dpi),
        };
        SendMessageW(popup, TTM_SETMARGIN, 0, (&raw const margins) as LPARAM);
        SendMessageW(
            popup,
            TTM_SETTIPBKCOLOR,
            theme::dialog_surface() as WPARAM,
            0,
        );
        SendMessageW(popup, TTM_SETTIPTEXTCOLOR, theme::text() as WPARAM, 0);
        if SendMessageW(popup, TTM_ADDTOOLW, 0, (&raw mut tool) as LPARAM) == 0 {
            return;
        }
        let y = anchor.bottom + scaled(2, state.dpi);
        let position = ((y as u16 as u32) << 16) | anchor.left as u16 as u32;
        SendMessageW(popup, TTM_TRACKPOSITION, 0, position as LPARAM);
        drop(state.tip.replace(Some(tip)));
        SendMessageW(popup, TTM_TRACKACTIVATE, 1, (&raw mut tool) as LPARAM);
    }
}

fn hide(state: &Caption) {
    let tip = state.tip.take();
    drop(tip);
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    unsafe {
        let state = &*(data as *const Caption);
        match msg {
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(procedure), id);
                drop(Box::from_raw(data as *mut Caption));
                return DefSubclassProc(hwnd, msg, w, l);
            }
            WM_MOUSEMOVE if state.tip.borrow().is_none() => {
                TrackMouseEvent(&mut TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_HOVER | TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: HOVER_DEFAULT,
                });
            }
            WM_MOUSEHOVER => show(hwnd, state),
            WM_MOUSELEAVE if GetFocus() != hwnd => hide(state),
            DISMISS | WM_KILLFOCUS | WM_SETTEXT | WM_SETFONT | WM_WINDOWPOSCHANGED => hide(state),
            WM_LBUTTONDOWN
                if state.file && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_TABSTOP != 0 =>
            {
                SetFocus(hwnd);
                show(hwnd, state);
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        match msg {
            WM_SETTEXT | WM_SETFONT | WM_WINDOWPOSCHANGED => sync_focus(hwnd, state),
            WM_SETFOCUS => {
                show(hwnd, state);
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            WM_KILLFOCUS => {
                InvalidateRect(hwnd, std::ptr::null(), 0);
            }
            _ => {}
        }
        result
    }
}
