// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) type Rows<'a> = [(&'a str, &'a str); 2];

pub(super) const WIDTH: i32 = 526;
pub(super) const MARGIN: i32 = 22;
pub(super) const SUMMARY_HEIGHT: i32 = 38;
const FIRST_ROW: i32 = 59;
const ROW_HEIGHT: i32 = 69;
const FIELD_HEIGHT: i32 = 44;
pub(super) const FOOTER_TOP: i32 = FIRST_ROW + 2 * ROW_HEIGHT;
pub(super) const FOOTER_HEIGHT: i32 = 58;
pub(super) const BUTTON_HEIGHT: i32 = 36;
const LABELS: [usize; 2] = [20, 22];
const FIELDS: [usize; 2] = [21, 23];

pub(super) fn text_background(id: usize) -> Option<(u32, u32)> {
    if LABELS.contains(&id) {
        Some((theme::muted(), theme::dialog_surface()))
    } else if FIELDS.contains(&id) {
        Some((theme::text(), theme::paper()))
    } else {
        None
    }
}

pub(super) fn controls(hwnd: HWND, rows: Rows<'_>, dpi: i32, label_font: HFONT, path_font: HFONT) {
    let px = |value| scaled(value, dpi);
    let instance = unsafe { GetModuleHandleW(null_mut()) };
    for (row, (label, path)) in rows.into_iter().enumerate() {
        let top = ui::geometry::CAPTION + FIRST_ROW + row as i32 * ROW_HEIGHT;
        let control = |class: &str, value: &[u16], id: usize, style: u32, y: i32, h: i32| unsafe {
            CreateWindowExW(
                0,
                wide(class).as_ptr(),
                value.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | style,
                px(MARGIN),
                px(y),
                px(WIDTH - 2 * MARGIN),
                px(h),
                hwnd,
                id as HMENU,
                instance,
                null_mut(),
            )
        };
        let caption = control("STATIC", &ui(label), LABELS[row], SS_NOPREFIX, top, 18);
        ui::language::caption(caption, label);
        let value = control(
            "EDIT",
            &wide(path),
            FIELDS[row],
            WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            top + 19,
            FIELD_HEIGHT,
        );
        unsafe {
            SendMessageW(caption, WM_SETFONT, label_font as usize, 0);
            SendMessageW(value, WM_SETFONT, path_font as usize, 0);
        }
        ui::style_edit_with_colours(value, dpi, || (theme::dialog_surface(), theme::paper()));
        ui::style_rounded_text_scrollbar(value, 24 + row, dpi);
    }
}
