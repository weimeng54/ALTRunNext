// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use crate::{
    theme,
    ui::{self, make_font, scaled, ui, wide},
};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

mod comparison;
mod parameter;
pub(crate) use parameter::Options as ParameterOptions;

const SS_NOPREFIX: u32 = 0x80;

struct Input {
    dpi: i32,
    caption: HFONT,
    title: String,
    done: bool,
    answer: Option<Answer>,
    edit: HWND,
    old_edit: isize,
    composing: bool,
    report: Option<Report>,
    select_row: bool,
    custom_caption: bool,
    footer_top: Option<i32>,
    parameter: Option<parameter::Prompt>,
    launched: bool,
}

enum Answer {
    Confirmed,
    Text(String),
    Row(usize),
}

#[derive(Clone)]
pub enum ReportCell {
    Key(&'static str),
    Value(String),
}
impl ReportCell {
    fn text(&self) -> String {
        match self {
            Self::Key(key) => crate::localization::tr(key),
            Self::Value(value) => value.clone(),
        }
    }
}

pub struct Report {
    pub summary: std::rc::Rc<dyn Fn() -> String>,
    pub rows: Vec<(ReportCell, ReportCell)>,
}

pub struct PreviewLabels<'a> {
    pub columns: [&'a str; 2],
    pub note: &'a str,
}

#[derive(Default)]
struct Options<'a> {
    message_text: Option<Box<dyn Fn() -> String>>,
    action: Option<&'a str>,
    preview: Option<PreviewLabels<'a>>,
    parameter: Option<ParameterOptions>,
    notice: bool,
    cancel_default: bool,
    select_row: bool,
    comparison: Option<comparison::Rows<'a>>,
}

unsafe extern "system" fn edit_procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Input;
    unsafe {
        match msg {
            WM_IME_STARTCOMPOSITION => (*state).composing = true,
            WM_IME_ENDCOMPOSITION => (*state).composing = false,
            _ => {}
        }
        CallWindowProcW(
            Some(std::mem::transmute::<
                isize,
                unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            >((*state).old_edit)),
            hwnd,
            msg,
            w,
            l,
        )
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let create = unsafe { &*(l as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        }
    }
    let state = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut Input;
    if !state.is_null() {
        match msg {
            WM_NCHITTEST if unsafe { (*state).custom_caption } => unsafe {
                let mut point = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut point);
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                let dpi = (*state).dpi;
                return if (0..scaled(ui::geometry::CAPTION, dpi)).contains(&point.y)
                    && point.x < client.right - scaled(47, dpi)
                {
                    HTCAPTION as isize
                } else {
                    HTCLIENT as isize
                };
            },
            WM_PAINT if unsafe { (*state).custom_caption } => unsafe {
                let state = &*state;
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut paint);
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                let caption = scaled(ui::geometry::CAPTION, state.dpi);
                ui::fill(dc, &client, theme::dialog_surface());
                ui::fill(
                    dc,
                    &RECT {
                        bottom: caption,
                        ..client
                    },
                    theme::chrome(),
                );
                ui::fill(
                    dc,
                    &RECT {
                        top: caption - 1,
                        bottom: caption,
                        ..client
                    },
                    theme::divider(),
                );
                if let Some(top) = state.footer_top {
                    ui::fill(dc, &RECT { top, ..client }, theme::chrome());
                    ui::fill(
                        dc,
                        &RECT {
                            top,
                            bottom: top + 1,
                            ..client
                        },
                        theme::divider(),
                    );
                }
                ui::panel_caption(dc, state.dpi, state.caption, &state.title);
                EndPaint(hwnd, &paint);
                return 0;
            },
            WM_ERASEBKGND => unsafe {
                let mut rect = std::mem::zeroed();
                GetClientRect(hwnd, &mut rect);
                ui::fill(w as HDC, &rect, theme::dialog_surface());
                return 1;
            },
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => unsafe {
                let control = l as HWND;
                let read_only_edit = GetDlgCtrlID(control) == 10
                    && GetWindowLongW(control, GWL_STYLE) as u32 & ES_READONLY as u32 != 0;
                let background = if msg != WM_CTLCOLORSTATIC || read_only_edit {
                    theme::paper()
                } else {
                    theme::dialog_surface()
                };
                let error = (*state)
                    .parameter
                    .as_ref()
                    .is_some_and(|prompt| control == prompt.error);
                let (ink, color) = comparison::text_background(GetDlgCtrlID(control) as usize)
                    .unwrap_or((
                        if error { theme::error() } else { theme::text() },
                        background,
                    ));
                SetTextColor(w as HDC, ink);
                SetBkColor(w as HDC, color);
                SetDCBrushColor(w as HDC, color);
                return GetStockObject(DC_BRUSH) as isize;
            },
            WM_DRAWITEM if l != 0 => {
                let item = unsafe { &*(l as *const DRAWITEMSTRUCT) };
                let state = unsafe { &*state };
                if item.CtlType == ODT_LISTBOX {
                    draw_report_row(item, state);
                } else if item.CtlID == 4 && state.custom_caption {
                    ui::caption_close(item, state.dpi);
                } else {
                    let backdrop = if state.footer_top.is_some() {
                        theme::chrome()
                    } else {
                        theme::dialog_surface()
                    };
                    ui::button_on(item, item.CtlID == 1, backdrop, state.dpi);
                }
                return 1;
            }
            _ => {}
        }
    }
    if !state.is_null() && msg == WM_COMMAND && w & 65535 == 11 {
        unsafe {
            if (*state).select_row && w >> 16 == LBN_SELCHANGE as usize {
                let row = SendMessageW(GetDlgItem(hwnd, 11), LB_GETCURSEL, 0, 0);
                EnableWindow(GetDlgItem(hwnd, 1), i32::from(row >= 0));
                return 0;
            }
        }
    }
    if !state.is_null()
        && ((msg == WM_COMMAND && matches!(w & 65535, 1 | 2 | 4)) || msg == WM_CLOSE)
    {
        if msg == WM_COMMAND && w & 65535 == 1 {
            unsafe {
                if (*state).select_row {
                    let row = SendMessageW(GetDlgItem(hwnd, 11), LB_GETCURSEL, 0, 0);
                    let Ok(row) = usize::try_from(row) else {
                        return 0;
                    };
                    (*state).answer = Some(Answer::Row(row));
                    (*state).done = true;
                    close(hwnd, state);
                    return 0;
                }
                let edit = (*state).edit;
                let value = if edit.is_null() {
                    String::new()
                } else {
                    let mut b = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
                    let n = GetWindowTextW(edit, b.as_mut_ptr(), b.len() as i32);
                    String::from_utf16_lossy(&b[..n.max(0) as usize])
                };
                if let Some(prompt) = (*state).parameter.as_mut() {
                    if (*state).composing || prompt.pending.is_some() {
                        return 0;
                    }
                    if let Some(submit) = prompt.options.submit.take() {
                        prompt.pending = Some(value.clone());
                        let error = prompt.error;
                        SetWindowTextW(error, [0_u16].as_ptr());
                        SendMessageW(edit, EM_SETREADONLY, 1, 0);
                        EnableWindow(GetDlgItem(hwnd, 1), 0);
                        submit(hwnd, value);
                        (*state).parameter.as_mut().unwrap().options.submit = Some(submit);
                        return 0;
                    }
                }
                (*state).answer = Some(if edit.is_null() {
                    Answer::Confirmed
                } else {
                    Answer::Text(value)
                });
            }
        }
        unsafe {
            (*state).done = true;
            close(hwnd, state);
        }
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}
unsafe fn close(hwnd: HWND, state: *mut Input) {
    unsafe {
        if let Some(mode) = (*state)
            .parameter
            .as_mut()
            .and_then(|prompt| prompt.original_mode.take())
        {
            mode.restore((*state).edit);
        }
        DestroyWindow(hwnd);
    }
}

pub(crate) fn ask_parameter(
    owner: HWND,
    title: &str,
    parameter: ParameterOptions,
) -> Option<String> {
    match open(
        owner,
        title,
        None,
        None,
        Options {
            parameter: Some(parameter),
            ..Options::default()
        },
    ) {
        Some(Answer::Text(value)) => Some(value),
        _ => None,
    }
}

pub(crate) fn activate_parameter(hwnd: HWND) {
    unsafe {
        SetForegroundWindow(hwnd);
        SetFocus(GetDlgItem(hwnd, 10));
    }
}

pub(crate) fn finish_parameter(hwnd: HWND, result: Result<(), String>) {
    unsafe {
        // The launcher drops the handle when its modal loop exits.
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Input;
        if state.is_null() || (*state).done {
            return;
        }
        let Some(prompt) = (*state).parameter.as_mut() else {
            return;
        };
        let Some(value) = prompt.pending.take() else {
            return;
        };
        match result {
            Ok(()) => {
                (*state).answer = Some(Answer::Text(value));
                (*state).launched = true;
                (*state).done = true;
                close(hwnd, state);
            }
            Err(message) => {
                let error = prompt.error;
                let edit = (*state).edit;
                SetWindowTextW(error, ui(&message).as_ptr());
                ui::language::caption(error, &message);
                SendMessageW(edit, EM_SETREADONLY, 0, 0);
                EnableWindow(GetDlgItem(hwnd, 1), 1);
                SetFocus(edit);
            }
        }
    }
}

pub fn confirm(owner: HWND, title: &str, message: &str) -> bool {
    open(owner, title, Some(message), None, Options::default()).is_some()
}

pub(crate) fn notice(owner: HWND, title: &str, message: &str) {
    open(
        owner,
        title,
        Some(message),
        None,
        Options {
            notice: true,
            ..Options::default()
        },
    );
}

pub fn report(owner: HWND, title: &str, report: Report) -> bool {
    open(owner, title, Some(""), Some(report), Options::default()).is_some()
}

pub fn confirm_details(
    owner: HWND,
    title: &str,
    message: impl Fn() -> String + 'static,
    action: Option<&str>,
) -> bool {
    let text = message();
    open(
        owner,
        title,
        Some(&text),
        None,
        Options {
            action,
            message_text: Some(Box::new(message)),
            ..Options::default()
        },
    )
    .is_some()
}

pub(crate) fn confirm_comparison(
    owner: HWND,
    title: &str,
    message: impl Fn() -> String + 'static,
    rows: [(&str, &str); 2],
    action: &str,
) -> bool {
    let text = message();
    open(
        owner,
        title,
        Some(&text),
        None,
        Options {
            action: Some(action),
            message_text: Some(Box::new(message)),
            cancel_default: true,
            comparison: Some(rows),
            ..Options::default()
        },
    )
    .is_some()
}

pub(crate) fn select_report_row(
    owner: HWND,
    title: &str,
    report: Report,
    columns: [&str; 2],
) -> Option<usize> {
    if report.rows.is_empty() {
        return None;
    }
    match open(
        owner,
        title,
        Some(""),
        Some(report),
        Options {
            action: Some("ui.ok"),
            preview: Some(PreviewLabels { columns, note: "" }),
            cancel_default: true,
            select_row: true,
            ..Options::default()
        },
    ) {
        Some(Answer::Row(row)) => Some(row),
        _ => None,
    }
}

pub fn confirm_preview(
    owner: HWND,
    title: &str,
    report: Report,
    labels: PreviewLabels<'_>,
    action: &str,
) -> bool {
    open(
        owner,
        title,
        Some(""),
        Some(report),
        Options {
            action: Some(action),
            preview: Some(labels),
            ..Options::default()
        },
    )
    .is_some()
}

fn draw_report_row(item: &DRAWITEMSTRUCT, state: &Input) {
    let rect = item.rcItem;
    let selected = item.itemState & ODS_SELECTED != 0;
    ui::fill(
        item.hDC,
        &rect,
        if selected {
            theme::selection()
        } else {
            theme::paper()
        },
    );
    let Some((alias, name)) = state
        .report
        .as_ref()
        .and_then(|r| r.rows.get(item.itemID as usize))
    else {
        return;
    };
    let inset = scaled(10, state.dpi);
    let split = scaled(190, state.dpi);
    unsafe {
        let font = SendMessageW(item.hwndItem, WM_GETFONT, 0, 0) as HFONT;
        let previous = SelectObject(item.hDC, font);
        for (value, left, right) in [
            (alias, rect.left + inset, rect.left + split - inset),
            (name, rect.left + split + inset, rect.right - inset),
        ] {
            ui::line_text(
                item.hDC,
                RECT {
                    left,
                    right,
                    ..rect
                },
                &value.text(),
                theme::row_ink(selected, theme::text()),
                0,
            );
        }
        SelectObject(item.hDC, previous);
        if state.custom_caption {
            let line = RECT {
                top: rect.bottom - 1,
                ..rect
            };
            ui::fill(item.hDC, &line, theme::divider());
        }
        ui::row_focus(item, &rect);
    }
}

fn open(
    owner: HWND,
    title: &str,
    message: Option<&str>,
    report: Option<Report>,
    options: Options<'_>,
) -> Option<Answer> {
    unsafe {
        let Options {
            message_text,
            action,
            preview,
            parameter,
            notice,
            cancel_default,
            select_row,
            comparison,
        } = options;
        let custom_caption = preview.is_some() || notice || comparison.is_some();
        let title_key = title;
        let title = if message.is_some() {
            crate::localization::tr(title)
        } else {
            title.to_owned()
        };
        let instance = GetModuleHandleW(std::ptr::null());
        let class = wide(if message.is_some() {
            "ALTRun.Native.Confirmation"
        } else {
            "ALTRun.Native.ParameterDialog"
        });
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(procedure);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);
        let inline_error = parameter
            .as_ref()
            .is_some_and(|prompt| prompt.submit.is_some());
        let state = Box::into_raw(Box::new(Input {
            dpi: 96,
            caption: null_mut(),
            title: title_key.to_owned(),
            done: false,
            answer: None,
            edit: null_mut(),
            old_edit: 0,
            composing: false,
            report,
            select_row,
            custom_caption,
            footer_top: None,
            parameter: parameter.map(parameter::Prompt::new),
            launched: false,
        }));
        let hwnd = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.as_ptr(),
            wide(&title).as_ptr(),
            (if custom_caption {
                crate::ui::window_frame::STYLE
            } else {
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU
            }) | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            420,
            160,
            owner,
            null_mut(),
            instance,
            state as _,
        );
        if hwnd.is_null() {
            UnregisterClassW(class.as_ptr(), instance);

            drop(Box::from_raw(state));
            return None;
        }
        if message.is_some() {
            ui::language::caption(hwnd, title_key);
        }
        let localized_message = message.map(crate::localization::tr);
        let long = comparison.is_none()
            && if notice {
                localized_message
                    .as_deref()
                    .is_some_and(|text| text.chars().count() > 72 || text.contains('\n'))
            } else {
                message.is_some_and(|text| text.chars().count() > 84 || text.contains('\n'))
            };
        let report = (*state).report.as_ref();
        let has_rows = report.is_some_and(|r| !r.rows.is_empty());
        let width = if comparison.is_some() {
            comparison::WIDTH
        } else if report.is_some() || action.is_some() {
            600
        } else {
            420
        };
        let summary_height =
            if select_row || report.is_some_and(|report| (report.summary)().contains('\n')) {
                62
            } else {
                34
            };
        let table_top = 16 + summary_height + 30;
        let row_height = 32;
        let visible_rows = report.map_or(0, |r| r.rows.len().min(7) as i32);
        let table_height = visible_rows * row_height;
        let note_top = table_top + table_height + 14;
        let note_height = if preview.as_ref().is_some_and(|p| !p.note.is_empty()) {
            38
        } else {
            0
        };
        let start_y = if custom_caption {
            ui::geometry::CAPTION
        } else {
            0
        };
        let footer_top = if comparison.is_some() {
            Some(comparison::FOOTER_TOP)
        } else {
            select_row.then_some(note_top + note_height)
        };
        let (height, content_height, action_y) = if let Some(top) = footer_top {
            let content_height = if comparison.is_some() {
                comparison::SUMMARY_HEIGHT
            } else {
                summary_height
            };
            (
                top + comparison::FOOTER_HEIGHT,
                content_height,
                top + (comparison::FOOTER_HEIGHT - comparison::BUTTON_HEIGHT) / 2,
            )
        } else if preview.is_some() {
            let action_y = note_top + note_height;
            (action_y + 48, summary_height, action_y)
        } else if has_rows {
            (408, 78, 360)
        } else if report.is_some() {
            (168, 96, 120)
        } else if action.is_some() && long {
            (298, 218, 249)
        } else if long {
            (278, 203, 230)
        } else if message.is_some() {
            (135, 55, 88)
        } else if inline_error {
            (152, 30, 108)
        } else {
            (110, 32, 66)
        };
        let dpi = crate::ui::window_frame::fit(hwnd, width, height + start_y);
        (*state).dpi = dpi;
        let font = make_font(15, 400, "Microsoft YaHei UI", dpi);
        let y = |coordinate| scaled(start_y + coordinate, dpi);
        (*state).footer_top = footer_top.map(y);
        if custom_caption {
            (*state).caption = make_font(14, 600, "Microsoft YaHei UI", dpi);
            let close = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                ui("ui.close").as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                scaled(width - 46, dpi),
                0,
                scaled(46, dpi),
                scaled(start_y, dpi),
                hwnd,
                4usize as HMENU,
                instance,
                null_mut(),
            );
            ui::language::caption(close, "ui.close");
            ui::style_caption_close(close);
        }
        let content_style = if long {
            WS_TABSTOP
                | WS_VSCROLL
                | WS_BORDER
                | WS_CLIPSIBLINGS
                | (ES_MULTILINE | ES_READONLY) as u32
        } else if message.is_none() {
            WS_TABSTOP | ES_AUTOHSCROLL as u32
        } else {
            SS_NOPREFIX
        };
        let content_text = report
            .map_or_else(|| localized_message.unwrap_or_default(), |r| (r.summary)())
            .replace("\r\n", "\n")
            .replace('\n', "\r\n");
        let margin = if comparison.is_some() {
            comparison::MARGIN
        } else {
            16
        };
        let content = CreateWindowExW(
            0,
            wide(if message.is_some() && !long {
                "STATIC"
            } else {
                "EDIT"
            })
            .as_ptr(),
            wide(&content_text).as_ptr(),
            WS_CHILD | WS_VISIBLE | content_style,
            scaled(margin, dpi),
            y(16),
            scaled(width - 2 * margin, dpi),
            scaled(content_height, dpi),
            hwnd,
            10usize as HMENU,
            instance,
            std::ptr::null(),
        );
        if content.is_null() {
            DestroyWindow(hwnd);
            DeleteObject(font);
            UnregisterClassW(class.as_ptr(), instance);

            drop(Box::from_raw(state));
            return None;
        }
        if message.is_none() {
            (*state).edit = content;
            SetWindowLongPtrW(content, GWLP_USERDATA, state as isize);
            (*state).old_edit =
                SetWindowLongPtrW(content, GWLP_WNDPROC, edit_procedure as *const () as isize);
        }
        if let Some(report) = report {
            let summary = report.summary.clone();
            ui::language::dynamic_caption(content, move || {
                summary().replace("\r\n", "\n").replace('\n', "\r\n")
            });
        }
        if let Some(text) = message_text {
            ui::language::dynamic_caption(content, move || {
                text().replace("\r\n", "\n").replace('\n', "\r\n")
            });
        } else if report.is_none()
            && let Some(key) = message
        {
            ui::language::caption(content, key);
        }
        SendMessageW(content, WM_SETFONT, font as usize, 0);
        let path_font = if let Some(rows) = comparison {
            let path_font = make_font(13, 400, "Consolas", dpi);
            comparison::controls(hwnd, rows, dpi, font, path_font);
            path_font
        } else {
            null_mut()
        };
        if message.is_none() {
            ui::style_edit_with_colours(content, dpi, || (theme::dialog_surface(), theme::paper()));
        } else if long {
            crate::ui::buffer_edit_selection(content);
        }
        if inline_error {
            let error = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                std::ptr::null(),
                WS_CHILD | WS_VISIBLE | SS_NOPREFIX,
                scaled(16, dpi),
                y(54),
                scaled(width - 32, dpi),
                scaled(47, dpi),
                hwnd,
                12usize as HMENU,
                instance,
                null_mut(),
            );
            SendMessageW(error, WM_SETFONT, font as usize, 0);
            (*state).parameter.as_mut().unwrap().error = error;
        }
        if long {
            let inset = scaled(8, dpi) as isize;
            SendMessageW(
                content,
                EM_SETMARGINS,
                (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize,
                inset | (inset << 16),
            );
            ui::style_text_scrollbar(content, 13, dpi);
        }
        if let Some(report) = report.filter(|r| !r.rows.is_empty()) {
            let [left, right] = preview
                .as_ref()
                .map_or(["ui.alias", "ui.name"], |p| p.columns);
            for (label, x, w) in [(left, 26, 170), (right, 216, 350)] {
                let header = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    ui(label).as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    scaled(x, dpi),
                    y(if preview.is_some() {
                        table_top - 26
                    } else {
                        105
                    }),
                    scaled(w, dpi),
                    scaled(22, dpi),
                    hwnd,
                    null_mut(),
                    instance,
                    std::ptr::null(),
                );
                ui::language::caption(header, label);
                SendMessageW(header, WM_SETFONT, font as usize, 0);
            }
            let table_style =
                WS_TABSTOP | WS_VSCROLL | if select_row { LBS_NOTIFY as u32 } else { 0 };
            let table = CreateWindowExW(
                0,
                wide("LISTBOX").as_ptr(),
                std::ptr::null(),
                WS_CHILD
                    | WS_VISIBLE
                    | table_style
                    | WS_CLIPSIBLINGS
                    | (LBS_NOINTEGRALHEIGHT | LBS_OWNERDRAWFIXED | LBS_HASSTRINGS) as u32,
                scaled(16, dpi),
                y(if preview.is_some() { table_top } else { 132 }),
                scaled(width - 32, dpi),
                if preview.is_some() {
                    visible_rows * scaled(row_height, dpi)
                } else {
                    7 * scaled(29, dpi)
                },
                hwnd,
                11usize as HMENU,
                instance,
                std::ptr::null(),
            );
            SendMessageW(table, WM_SETFONT, font as usize, 0);
            SendMessageW(
                table,
                LB_SETITEMHEIGHT,
                0,
                scaled(if preview.is_some() { row_height } else { 29 }, dpi) as isize,
            );
            for (alias, name) in &report.rows {
                SendMessageW(
                    table,
                    LB_ADDSTRING,
                    0,
                    wide(&format!("{} · {}", alias.text(), name.text())).as_ptr() as LPARAM,
                );
            }
            let rows = report.rows.clone();
            ui::language::bind(table, move |hwnd| {
                let selected = SendMessageW(hwnd, LB_GETCURSEL, 0, 0);
                let top = SendMessageW(hwnd, LB_GETTOPINDEX, 0, 0);
                SendMessageW(hwnd, LB_RESETCONTENT, 0, 0);
                for (first, second) in &rows {
                    let row = wide(&format!("{} · {}", first.text(), second.text()));
                    SendMessageW(hwnd, LB_ADDSTRING, 0, row.as_ptr() as LPARAM);
                }
                SendMessageW(hwnd, LB_SETCURSEL, selected as usize, 0);
                SendMessageW(hwnd, LB_SETTOPINDEX, top as usize, 0);
            });
            ui::style_list_scrollbar(table, 14, dpi);
            if let Some(preview) = &preview
                && !preview.note.is_empty()
            {
                let note = CreateWindowExW(
                    0,
                    wide("STATIC").as_ptr(),
                    ui(preview.note).as_ptr(),
                    WS_CHILD | WS_VISIBLE,
                    scaled(16, dpi),
                    y(note_top),
                    scaled(width - 32, dpi),
                    scaled(note_height, dpi),
                    hwnd,
                    null_mut(),
                    instance,
                    null_mut(),
                );
                ui::language::caption(note, preview.note);
                SendMessageW(note, WM_SETFONT, font as usize, 0);
            }
        }
        let mut focus = content;
        let actions: &[(&str, usize, i32, i32)] = if footer_top.is_some() {
            let confirm = width - comparison::MARGIN - 126;
            &[
                ("ui.cancel", 2, confirm - 114, 104),
                (action.unwrap_or("ui.ok"), 1, confirm, 126),
            ]
        } else if notice {
            &[("ui.ok", 1, width - 100, 84)]
        } else if action == Some("ui.close") {
            &[("ui.close", 1, 500, 84)]
        } else if let Some(action) = action {
            &[(action, 1, 404, 180), ("ui.cancel", 2, 310, 84)]
        } else if has_rows {
            &[
                ("ui.remove_missing", 1, 372, 120),
                ("ui.cancel", 2, 500, 84),
            ]
        } else if report.is_some() {
            &[("ui.close", 1, 500, 84)]
        } else {
            &[("ui.ok", 1, 224, 84), ("ui.cancel", 2, 320, 84)]
        };
        for &(text, id, x, width) in actions {
            let button = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                ui(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                scaled(x, dpi),
                y(action_y),
                scaled(width, dpi),
                scaled(
                    if footer_top.is_some() {
                        comparison::BUTTON_HEIGHT
                    } else {
                        28
                    },
                    dpi,
                ),
                hwnd,
                id as HMENU,
                instance,
                std::ptr::null(),
            );
            ui::language::caption(button, text);
            SendMessageW(button, WM_SETFONT, font as usize, 0);
            if select_row && id == 1 {
                EnableWindow(button, 0);
            }
            if message.is_some() && id == if cancel_default { 2 } else { 1 } {
                focus = button;
            }
        }
        if (*state).parameter.is_some() {
            let mode = crate::search_ime::InputMode::capture(content);
            (*state).parameter.as_mut().unwrap().original_mode = Some(mode);
        }
        let modal_owner = super::ModalOwner::disable(owner);
        ShowWindow(hwnd, SW_SHOW);
        SetFocus(focus);
        if let Some(prompt) = (*state).parameter.as_ref() {
            let (english, opened) = (prompt.options.english, prompt.options.opened);
            if english {
                crate::search_ime::InputMode::start_in_english(content);
            }
            if let Some(opened) = opened {
                opened(hwnd);
            }
        }
        loop {
            if (*state).done {
                break;
            }
            let mut msg: MSG = std::mem::zeroed();
            let status = GetMessageW(&mut msg, null_mut(), 0, 0);
            if status <= 0 {
                if status == 0 {
                    PostQuitMessage(msg.wParam as i32);
                }
                break;
            }
            if !(*state).composing && parameter::history_key(state, hwnd, content, &msg) {
                continue;
            }
            if msg.message == WM_KEYDOWN
                && (msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd) != 0)
                && matches!(msg.wParam as u16, VK_RETURN | VK_ESCAPE)
            {
                if (*state).composing {
                    DispatchMessageW(&msg);
                    continue;
                }
                if msg.wParam as u16 == VK_ESCAPE {
                    SendMessageW(hwnd, WM_COMMAND, 2, 0);
                } else if (!cancel_default && (*state).parameter.is_none())
                    || msg.lParam & (1 << 30) == 0
                {
                    super::accept_key(hwnd, 1, &[2, 4]);
                }
                continue;
            }
            if IsDialogMessageW(hwnd, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if IsWindow(hwnd) != 0 {
            (*state).done = true;
            close(hwnd, state);
        }
        modal_owner.restore(!(*state).launched);
        DeleteObject(font);
        if !path_font.is_null() {
            DeleteObject(path_font);
        }
        if !(*state).caption.is_null() {
            DeleteObject((*state).caption);
        }
        UnregisterClassW(class.as_ptr(), instance);

        let state = Box::from_raw(state);
        state.answer
    }
}
