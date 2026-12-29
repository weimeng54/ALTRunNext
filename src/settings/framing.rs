// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use altrun_probe::preferences::WallpaperFraming;

pub(super) const ZOOM: usize = 2371;
pub(super) const RESET: usize = 2372;
pub(super) const UNDO: usize = 2373;
pub(super) const ZOOM_LABEL: usize = 2375;
pub(super) const DRAG_HINT: usize = 2376;
pub(super) const ZOOM_VALUE: usize = 2377;
pub(super) const SAVE_TIMER: usize = 2378;
const CONTROLS: [usize; 6] = [ZOOM, RESET, UNDO, ZOOM_LABEL, ZOOM_VALUE, DRAG_HINT];
pub(super) const HINT: BoxRect =
    BoxRect::new(layout::RIGHT + 222, 152, layout::PREVIEW.w - 222, 23);

pub(super) struct Session {
    image: String,
    original: Composition,
    pub(super) pending: Option<WallpaperFraming>,
    drag: Option<POINT>,
    tracking_slider: bool,
}

impl Session {
    pub(super) fn new(prefs: &Preferences) -> Self {
        Self {
            image: prefs.get("BGFileName"),
            original: Composition::read(prefs),
            pending: None,
            drag: None,
            tracking_slider: false,
        }
    }

    pub(super) fn update_image(&mut self, prefs: &Preferences) {
        if self.image != prefs.get("BGFileName") {
            *self = Self::new(prefs);
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Composition {
    crop: String,
    frame: Option<WallpaperFraming>,
}

impl Composition {
    fn read(prefs: &Preferences) -> Self {
        Self {
            crop: prefs.get("BGCrop"),
            frame: WallpaperFraming::parse(&prefs.get("BGFraming")),
        }
    }
}

pub(super) fn create(
    control: &impl Fn(&str, &str, u32, i32, i32, i32, i32, usize) -> HWND,
    dpi: i32,
    canvas: HWND,
    small_font: HFONT,
) {
    for (key, id, x, width) in [
        ("ui.reset_wallpaper_framing", RESET, 226, 112),
        ("ui.undo_session_changes", UNDO, 346, 146),
    ] {
        control("BUTTON", key, WS_TABSTOP, x, 511, width, 33, id);
    }
    control(
        "STATIC",
        "ui.wallpaper_zoom",
        OWNER_STATIC,
        226,
        451,
        190,
        22,
        ZOOM_LABEL,
    );
    control("STATIC", "", OWNER_STATIC, 416, 451, 76, 22, ZOOM_VALUE);
    let slider = control(
        "msctls_trackbar32",
        "ui.wallpaper_zoom",
        WS_TABSTOP | TBS_NOTICKS,
        226,
        478,
        266,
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
            .is_some_and(|s| s.preview.composes_wallpaper())
    })
}

pub(super) fn begin_page() {
    EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.preview.framing = Some(Session::new(&s.draft));
    });
}

pub(super) fn leave_page(hwnd: HWND) {
    flush(hwnd);
    EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().preview.framing = None);
}

pub(super) fn sync(hwnd: HWND) {
    let (show, loaded, changed, zoom) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        let current = Composition::read(&s.draft);
        let session = s.preview.framing.as_ref();
        (
            s.page == 3 && s.draft.flag("ShowSkin"),
            s.preview.has_wallpaper(),
            session.is_some_and(|session| current != session.original),
            session
                .and_then(|session| session.pending)
                .or(current.frame)
                .map_or(100, |frame| frame.zoom),
        )
    });
    update_visibility(CONTROLS.map(|id| (unsafe { GetDlgItem(hwnd, id as i32) }, show)));
    if show {
        set_slider(hwnd, zoom);
    }
    unsafe {
        for (id, enabled) in [(ZOOM, loaded), (RESET, loaded), (UNDO, changed)] {
            let control = GetDlgItem(hwnd, id as i32);
            if (IsWindowEnabled(control) != 0) != enabled {
                EnableWindow(control, i32::from(enabled));
            }
        }
    }
}

fn take_pending(hwnd: HWND) -> Option<WallpaperFraming> {
    unsafe { KillTimer(hwnd, SAVE_TIMER) };
    let pending = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let session = state.as_mut()?.preview.framing.as_mut()?;
        session.drag = None;
        session.tracking_slider = false;
        session.pending.take()
    });
    unsafe {
        if GetCapture() == GetDlgItem(hwnd, PREVIEW as i32) {
            ReleaseCapture();
        }
    }
    pending
}

pub(super) fn flush(hwnd: HWND) {
    if let Some(frame) = take_pending(hwnd) {
        let mut composition = Composition::read(&form::draft());
        let initial = EDITOR.with(|c| c.borrow().as_ref().unwrap().preview.initial_framing());
        if composition.frame.is_some() || initial != Some(frame) {
            composition.frame = Some(frame);
        }
        apply_composition(hwnd, composition);
    }
}

fn defer_save(hwnd: HWND) {
    if unsafe { SetTimer(hwnd, SAVE_TIMER, 200, None) } == 0 {
        flush(hwnd);
    }
}

pub(super) fn command(hwnd: HWND, id: usize) -> bool {
    if !matches!(id, RESET | UNDO) {
        return false;
    }
    if !active() {
        return true;
    }
    let _ = take_pending(hwnd);
    let composition = match id {
        RESET => Composition {
            crop: "center".into(),
            frame: None,
        },
        _ => EDITOR.with(|c| {
            let state = c.borrow();
            state
                .as_ref()
                .unwrap()
                .preview
                .framing
                .as_ref()
                .unwrap()
                .original
                .clone()
        }),
    };
    if id == UNDO {
        unsafe {
            let undo = GetDlgItem(hwnd, UNDO as i32);
            let reset = GetDlgItem(hwnd, RESET as i32);
            if GetFocus() == undo && IsWindowEnabled(reset) != 0 {
                SetFocus(reset);
            }
        }
    }
    apply_composition(hwnd, composition);
    true
}

fn apply_composition(hwnd: HWND, composition: Composition) {
    let previous = form::draft();
    let mut prefs = previous.clone();
    let value = composition
        .frame
        .map_or_else(String::new, |frame| frame.to_string());
    if prefs.set("BGCrop", &composition.crop).is_ok()
        && prefs.set("BGFraming", &value).is_ok()
        && prefs != previous
    {
        apply::submit(prefs);
        update_preview();
    } else {
        sync(hwnd);
        invalidate_preview();
    }
}

pub(super) fn slider(hwnd: HWND, control: HWND, code: u32) -> bool {
    if unsafe { GetDlgCtrlID(control) } as usize != ZOOM {
        return false;
    }
    if !active() {
        return true;
    }
    let zoom = unsafe { SendMessageW(control, TBM_GETPOS, 0, 0) } as i32;
    update(|frame| frame.zoom = zoom);
    update_zoom_label(hwnd, zoom);
    match code {
        TB_THUMBTRACK | TB_THUMBPOSITION => {
            unsafe { KillTimer(hwnd, SAVE_TIMER) };
            EDITOR.with(|c| {
                c.borrow_mut()
                    .as_mut()
                    .unwrap()
                    .preview
                    .framing
                    .as_mut()
                    .unwrap()
                    .tracking_slider = true;
            });
        }
        TB_ENDTRACK
            if EDITOR.with(|c| {
                c.borrow()
                    .as_ref()
                    .unwrap()
                    .preview
                    .framing
                    .as_ref()
                    .unwrap()
                    .tracking_slider
            }) =>
        {
            flush(hwnd)
        }
        _ => defer_save(hwnd),
    }
    true
}

fn set_slider(hwnd: HWND, zoom: i32) {
    unsafe {
        let slider = GetDlgItem(hwnd, ZOOM as i32);
        if SendMessageW(slider, TBM_GETPOS, 0, 0) != zoom as isize {
            SendMessageW(slider, TBM_SETPOS, 1, zoom as LPARAM);
        }
    }
    update_zoom_label(hwnd, zoom);
}

fn update_zoom_label(hwnd: HWND, zoom: i32) {
    let label = unsafe { GetDlgItem(hwnd, ZOOM_VALUE as i32) };
    let value = format!("{zoom}%");
    if text(label) != value {
        unsafe {
            SetWindowTextW(label, wide(&value).as_ptr());
            InvalidateRect(label, std::ptr::null(), 0);
        }
    }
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
        if !preview.has_wallpaper() {
            return None;
        }
        let mut value = preview
            .framing
            .as_ref()?
            .pending
            .or_else(|| WallpaperFraming::parse(&preview.prefs.get("BGFraming")))
            .or_else(|| preview.initial_framing())?;
        let previous = value;
        change(&mut value);
        let value = value.clamped();
        let changed = value != previous;
        if changed {
            preview.framing.as_mut().unwrap().pending = Some(value);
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
        let loaded = EDITOR.with(|c| c.borrow().as_ref().unwrap().preview.has_wallpaper());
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
            WM_GETDLGCODE if loaded => DLGC_WANTARROWS as LRESULT,
            WM_SETCURSOR if loaded => {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL));
                1
            }
            WM_LBUTTONDOWN if loaded => {
                let in_panel = EDITOR.with(|c| {
                    let state = c.borrow();
                    let s = state.as_ref().unwrap();
                    let panel = s.preview.geometry().0.pixels(s.dpi);
                    PtInRect(&panel, cursor) != 0
                });
                if !in_panel {
                    return 0;
                }
                KillTimer(owner, SAVE_TIMER);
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
                flush(owner);
                0
            }
            WM_CAPTURECHANGED => {
                if drag(None).is_some() {
                    flush(owner);
                }
                0
            }
            WM_MOUSEWHEEL if loaded => {
                let delta = (w >> 16) as i16 as i32;
                if let Some(frame) = update(|frame| frame.zoom += delta / 12) {
                    set_slider(owner, frame.zoom);
                    defer_save(owner);
                }
                0
            }
            WM_KEYDOWN if loaded && matches!(w as u16, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN) => {
                nudge(POINT {
                    x: 4 * (i32::from(w as u16 == VK_RIGHT) - i32::from(w as u16 == VK_LEFT)),
                    y: 4 * (i32::from(w as u16 == VK_DOWN) - i32::from(w as u16 == VK_UP)),
                });
                defer_save(owner);
                0
            }
            _ => DefSubclassProc(hwnd, msg, w, l),
        }
    }
}
