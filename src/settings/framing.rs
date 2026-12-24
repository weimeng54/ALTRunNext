// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use altrun_probe::preferences::WallpaperFraming;

pub(super) const OPEN: usize = 2370;
pub(super) const ZOOM: usize = 2371;
const RESET: usize = 2372;
const CANCEL: usize = 2373;
pub(super) const DONE: usize = 2374;
pub(super) const ZOOM_LABEL: usize = 2375;
pub(super) const DRAG_HINT: usize = 2376;
const EDIT_CONTROLS: [usize; 6] = [ZOOM, RESET, CANCEL, DONE, ZOOM_LABEL, DRAG_HINT];
const HINT: BoxRect = BoxRect::new(layout::RIGHT + 222, 152, layout::PREVIEW.w - 222, 23);
pub(super) const CARD: BoxRect = BoxRect::new(layout::CONTENT, 515, 290, 104);

pub(super) fn create(
    control: &impl Fn(&str, &str, u32, i32, i32, i32, i32, usize) -> HWND,
    dpi: i32,
    canvas: HWND,
    small_font: HFONT,
) {
    for (key, id, x, y, width) in [
        ("ui.adjust_wallpaper_framing", OPEN, 227, 477, 264),
        ("ui.reset_wallpaper_framing", RESET, 227, 576, 99),
        ("ui.cancel", CANCEL, 334, 576, 75),
        ("ui.finish_wallpaper_framing", DONE, 417, 576, 74),
    ] {
        control("BUTTON", key, WS_TABSTOP, x, y, width, 33, id);
    }
    control(
        "STATIC",
        "ui.wallpaper_zoom",
        OWNER_STATIC,
        229,
        525,
        253,
        22,
        ZOOM_LABEL,
    );
    let slider = control(
        "msctls_trackbar32",
        "ui.wallpaper_zoom",
        WS_TABSTOP | TBS_NOTICKS,
        229,
        549,
        260,
        23,
        ZOOM,
    );
    let hint = control(
        "STATIC",
        "ui.wallpaper_drag_hint",
        OWNER_STATIC,
        HINT.x,
        HINT.y,
        HINT.w,
        HINT.h,
        DRAG_HINT,
    );
    ui::style_slider(slider, dpi);
    unsafe {
        SendMessageW(hint, WM_SETFONT, small_font as WPARAM, 0);
        SendMessageW(
            slider,
            TBM_SETRANGEMIN,
            0,
            WallpaperFraming::MIN_ZOOM as LPARAM,
        );
        SendMessageW(
            slider,
            TBM_SETRANGEMAX,
            0,
            WallpaperFraming::MAX_ZOOM as LPARAM,
        );
        SetWindowSubclass(canvas, Some(canvas_proc), 1, 0);
    }
}

pub(super) fn active() -> bool {
    EDITOR.with(|c| {
        c.borrow()
            .as_ref()
            .is_some_and(|s| s.preview.framing.is_some())
    })
}

pub(super) fn sync(hwnd: HWND) {
    let (page, loaded) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (s.page, s.preview.has_wallpaper())
    });
    let show = page == 3 && background_image();
    let editing = show && active();
    unsafe {
        let open = GetDlgItem(hwnd, OPEN as i32);
        EnableWindow(open, i32::from(loaded && !editing));
        update_visibility(
            std::iter::once((open, show))
                .chain(EDIT_CONTROLS.map(|id| (GetDlgItem(hwnd, id as i32), editing))),
        );
    }
}

fn repaint(hwnd: HWND) {
    super::appearance::refresh_preview(true);
    let dpi = EDITOR.with(|c| c.borrow().as_ref().unwrap().dpi);
    unsafe {
        for bounds in [
            BoxRect::new(CARD.x, 467, CARD.w, CARD.y + CARD.h - 467),
            HINT,
        ] {
            RedrawWindow(
                hwnd,
                &bounds.pixels(dpi),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_NOERASE,
            );
        }
    }
}

pub(super) fn cancel(hwnd: HWND) -> bool {
    if !active() {
        return false;
    }
    EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().preview.framing = None);
    release_drag(hwnd);
    sync(hwnd);
    repaint(hwnd);
    true
}

fn release_drag(hwnd: HWND) {
    unsafe {
        if GetCapture() == GetDlgItem(hwnd, PREVIEW as i32) {
            ReleaseCapture();
        }
    }
}

pub(super) fn command(hwnd: HWND, id: usize) -> bool {
    match id {
        OPEN => {
            if active() {
                return true;
            }
            let prefs = form::draft();
            let value = WallpaperFraming::parse(&prefs.get("BGFraming"));
            let started = EDITOR.with(|c| {
                let mut state = c.borrow_mut();
                let preview = &mut state.as_mut().unwrap().preview;
                if !preview.has_wallpaper() {
                    return false;
                }
                preview.framing = Some(preview::FramingEdit { value, drag: None });
                true
            });
            if started {
                unsafe { SetWindowTextW(GetDlgItem(hwnd, PREVIEW_QUERY as i32), [0_u16].as_ptr()) };
                set_slider(hwnd, value.map_or(100, |frame| frame.zoom));
                sync(hwnd);
                repaint(hwnd);
                unsafe { SetFocus(GetDlgItem(hwnd, PREVIEW as i32)) };
            }
        }
        RESET if active() => {
            EDITOR.with(|c| {
                c.borrow_mut()
                    .as_mut()
                    .unwrap()
                    .preview
                    .framing
                    .as_mut()
                    .unwrap()
                    .value = None;
            });
            set_slider(hwnd, 100);
            invalidate_preview();
        }
        CANCEL => {
            if cancel(hwnd) {
                unsafe { SetFocus(GetDlgItem(hwnd, OPEN as i32)) };
            }
        }
        DONE if active() => {
            let edit = EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().preview.framing.take());
            release_drag(hwnd);
            let mut prefs = form::draft();
            let value = edit
                .and_then(|edit| edit.value)
                .map_or_else(String::new, |f| f.to_string());
            if prefs.set("BGFraming", &value).is_ok() {
                apply::submit(prefs);
            }
            sync(hwnd);
            update_preview();
            repaint(hwnd);
            unsafe { SetFocus(GetDlgItem(hwnd, OPEN as i32)) };
        }
        _ => return false,
    }
    true
}

pub(super) fn slider(hwnd: HWND, control: HWND) -> bool {
    if unsafe { GetDlgCtrlID(control) } as usize != ZOOM {
        return false;
    }
    let zoom = unsafe { SendMessageW(control, TBM_GETPOS, 0, 0) } as i32;
    update(|frame| frame.zoom = zoom);
    update_zoom_label(hwnd, zoom);
    true
}

fn set_slider(hwnd: HWND, zoom: i32) {
    unsafe { SendMessageW(GetDlgItem(hwnd, ZOOM as i32), TBM_SETPOS, 1, zoom as LPARAM) };
    update_zoom_label(hwnd, zoom);
}

fn update_zoom_label(hwnd: HWND, zoom: i32) {
    let label = unsafe { GetDlgItem(hwnd, ZOOM_LABEL as i32) };
    let value = move || format!("{}  {zoom}%", localization::tr("ui.wallpaper_zoom"));
    unsafe {
        SetWindowTextW(label, wide(&value()).as_ptr());
        InvalidateRect(label, std::ptr::null(), 0);
    }
    ui::language::dynamic_caption(label, value);
}

fn invalidate_preview() {
    let canvas = EDITOR.with(|c| c.borrow().as_ref().unwrap().preview_controls[1]);
    unsafe {
        InvalidateRect(canvas, std::ptr::null(), 0);
    }
}

fn update(change: impl FnOnce(&mut WallpaperFraming)) -> Option<WallpaperFraming> {
    let (framing, changed) = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let preview = &mut state.as_mut()?.preview;
        let mut value = preview
            .framing
            .as_ref()?
            .value
            .or_else(|| preview.initial_framing())?;
        let previous = value;
        change(&mut value);
        let value = value.clamped();
        let changed = value != previous;
        if changed {
            preview.framing.as_mut().unwrap().value = Some(value);
        }
        Some((value, changed))
    })?;
    if changed {
        invalidate_preview();
    }
    Some(framing)
}

fn nudge(delta: POINT) {
    let bounds = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        s.preview.geometry().0.pixels(s.dpi)
    });
    update(|frame| {
        frame.x += delta.x * WallpaperFraming::UNIT / (bounds.right - bounds.left).max(1);
        frame.y += delta.y * WallpaperFraming::UNIT / (bounds.bottom - bounds.top).max(1);
    });
}

unsafe extern "system" fn canvas_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    unsafe {
        if !active() {
            return DefSubclassProc(hwnd, msg, w, l);
        }
        let owner = GetParent(hwnd);
        let cursor = POINT {
            x: l as i16 as i32,
            y: (l >> 16) as i16 as i32,
        };
        let drag = |position| {
            EDITOR.with(|c| {
                let mut state = c.borrow_mut();
                std::mem::replace(
                    &mut state
                        .as_mut()
                        .unwrap()
                        .preview
                        .framing
                        .as_mut()
                        .unwrap()
                        .drag,
                    position,
                )
            })
        };
        match msg {
            WM_ERASEBKGND => 1,
            WM_PAINT if w == 0 => {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut bounds = RECT::default();
                GetClientRect(hwnd, &mut bounds);
                crate::ui::buffered(dc, paint.rcPaint, |target| {
                    super::paint::draw(&DRAWITEMSTRUCT {
                        CtlType: ODT_STATIC,
                        CtlID: PREVIEW as u32,
                        hwndItem: hwnd,
                        hDC: target,
                        rcItem: bounds,
                        ..Default::default()
                    });
                });
                EndPaint(hwnd, &paint);
                0
            }
            WM_GETDLGCODE => DLGC_WANTARROWS as LRESULT,
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                1
            }
            WM_LBUTTONDOWN => {
                drag(Some(cursor));
                SetFocus(hwnd);
                SetCapture(hwnd);
                0
            }
            WM_MOUSEMOVE if GetCapture() == hwnd => {
                if let Some(last) = drag(Some(cursor)) {
                    nudge(POINT {
                        x: cursor.x - last.x,
                        y: cursor.y - last.y,
                    });
                }
                0
            }
            WM_LBUTTONUP => {
                release_drag(owner);
                0
            }
            WM_CAPTURECHANGED => {
                drag(None);
                0
            }
            WM_MOUSEWHEEL => {
                let delta = (w >> 16) as i16 as i32;
                if let Some(frame) = update(|frame| frame.zoom += delta / 12) {
                    set_slider(owner, frame.zoom);
                }
                0
            }
            WM_KEYDOWN if matches!(w as u16, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) => {
                nudge(POINT {
                    x: 4 * (i32::from(w as u16 == VK_RIGHT) - i32::from(w as u16 == VK_LEFT)),
                    y: 4 * (i32::from(w as u16 == VK_DOWN) - i32::from(w as u16 == VK_UP)),
                });
                0
            }
            _ => DefSubclassProc(hwnd, msg, w, l),
        }
    }
}
