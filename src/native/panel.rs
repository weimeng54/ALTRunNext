// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use crate::ui::geometry::launcher_limits;

mod reopen_frame;
pub(super) use reopen_frame::invalidate as invalidate_result_frame;

pub(super) fn update_caption_button_labels(hwnd: HWND) {
    for (id, _, key) in CAPTION_BUTTONS {
        let title = crate::localization::tr(key);
        let label = title.split('\t').next().unwrap_or(&title);
        unsafe { SetWindowTextW(GetDlgItem(hwnd, id as i32), wide(label).as_ptr()) };
    }
}

pub(super) fn show_focused(hwnd: HWND, edit: HWND, from_hotkey: bool) {
    unsafe {
        if IsWindowVisible(hwnd) == 0 {
            // Showing the parent exposes the child HWNDs before their queued
            // WM_PAINTs run. Keep that first frame off screen until all visible
            // controls have painted, including the edit and owner-drawn list.
            let cloak = |value: i32| {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_CLOAK as u32,
                    (&raw const value).cast(),
                    size_of::<i32>() as u32,
                )
            };
            let cloaked = cloak(1) >= 0;
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            if cloaked && from_hotkey {
                // Let Windows route keystrokes to the search field while we finish painting.
                SetForegroundWindow(hwnd);
                SetFocus(edit);
            }
            RedrawWindow(
                hwnd,
                std::ptr::null(),
                null_mut(),
                RDW_INVALIDATE | RDW_FRAME | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
            GdiFlush();
            if cloaked {
                cloak(0);
            }
        }
        if GetForegroundWindow() != hwnd || GetFocus() != edit {
            SetForegroundWindow(hwnd);
            SetFocus(edit);
        }
    }
}

pub(super) fn show_inline_error(message: &str) {
    let (hwnd, edit) = set_inline_error(message);
    unsafe { show_focused(hwnd, edit, false) };
}

pub(super) fn set_inline_error(message: &str) -> (HWND, HWND) {
    let (hwnd, edit, error) = STATE.with(|c| {
        let mut s = c.borrow_mut();
        let s = s.as_mut().unwrap();
        s.error = true;
        (s.hwnd, s.edit, s.inline_error)
    });
    unsafe {
        let key = message;
        let message = crate::localization::tr(message)
            .replace("\r\n", "\n")
            .replace('\n', "\r\n");
        SetWindowTextW(error, wide(&message).as_ptr());
        crate::ui::language::caption(error, key);
        layout_inline_error();
    }
    (hwnd, edit)
}

pub(super) fn layout_inline_error() {
    let (hwnd, list, command, error, font, dpi, visible, preview, layout) = STATE.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (
            s.hwnd,
            s.list,
            s.command,
            s.inline_error,
            s.error_font,
            s.dpi,
            s.error,
            s.preferences.flag("ShowCommandLine"),
            s.layout,
        )
    });
    let Some(layout) = layout else {
        return;
    };
    unsafe {
        ShowWindow(
            command,
            if preview && !visible {
                SW_SHOWNOACTIVATE
            } else {
                SW_HIDE
            },
        );
        ShowWindow(error, SW_HIDE);
        let mut panel = RECT::default();
        let mut rows = RECT::default();
        GetClientRect(hwnd, &mut panel);
        GetClientRect(list, &mut rows);
        let mut origin = POINT {
            x: 0,
            y: rows.bottom,
        };
        ClientToScreen(list, &mut origin);
        ScreenToClient(hwnd, &mut origin);
        let y = origin.y + scaled(8, dpi);
        let inset = scaled(12, dpi);
        let mut height = 0;
        if visible {
            let dc = GetDC(error);
            let old = SelectObject(dc, font);
            let mut measure = RECT {
                right: (panel.right - 2 * inset).max(1),
                ..Default::default()
            };
            let text = wide(&edit_text(error));
            height = DrawTextW(
                dc,
                text.as_ptr(),
                -1,
                &mut measure,
                DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL,
            )
            .max(scaled(16, dpi));
            SelectObject(dc, old);
            ReleaseDC(error, dc);
            SetWindowPos(
                error,
                null_mut(),
                inset,
                y,
                (panel.right - 2 * inset).max(1),
                height,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        let height = if visible {
            y + height + scaled(5, dpi)
        } else {
            layout.window_height()
        };
        let width = scaled(layout.width, dpi);
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            width,
            height,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let radius = scaled(16, dpi);
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, radius, radius);
        if !region.is_null() && SetWindowRgn(hwnd, region, 0) == 0 {
            DeleteObject(region);
        }
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PanelLayout {
    width: i32,
    row: i32,
    height: i32,
    dpi: i32,
    show_command: bool,
}

impl PanelLayout {
    fn window_height(self) -> i32 {
        let chrome = if self.show_command {
            theme::BASE_HEIGHT
        } else {
            70
        };
        scaled(chrome, self.dpi) + self.height
    }
}

pub(super) fn result_label(entry: &Entry) -> Vec<u16> {
    entry
        .alias
        .encode_utf16()
        .chain(" · ".encode_utf16())
        .chain(entry.name.encode_utf16())
        .chain(Some(0))
        .collect()
}

pub(super) fn render_hits() {
    render_results(true);
}

pub(super) fn render_results(reset_scroll: bool) {
    let (hwnd, dpi, count) = STATE.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        (s.hwnd, s.dpi, s.hits.len())
    });
    let (width, row, max_rows, show_command) = STATE.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        (
            s.preferences.number("FormWidth"),
            s.preferences.number("RowHeight"),
            s.preferences.number("MaxRows"),
            s.preferences.flag("ShowCommandLine"),
        )
    });
    let row_pixels = scaled(row, dpi).max(1);
    let (width, max_rows) = launcher_limits(hwnd, dpi, width, row, max_rows);
    let layout = PanelLayout {
        width,
        row,
        height: max_rows * row_pixels,
        dpi,
        show_command,
    };
    let alias_divider = alias_divider(hwnd, width, dpi, max_rows);
    let (list, empty, show_empty, dirty, virtual_results, labels, resize, columns_changed) = STATE
        .with(|c| {
            let mut state = c.borrow_mut();
            let s = state.as_mut().unwrap();
            let dirty = std::mem::take(&mut s.list_dirty);
            let labels = if dirty && !s.virtual_results {
                s.hits
                    .iter()
                    .map(|&i| result_label(&s.entries[i]))
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            let resize = s.layout != Some(layout);
            s.layout = Some(layout);
            (
                s.list,
                s.empty,
                count == 0 && s.enabled && !s.current_query.trim().is_empty(),
                dirty,
                s.virtual_results,
                labels,
                resize,
                std::mem::replace(&mut s.alias_divider, alias_divider) != alias_divider,
            )
        });
    unsafe {
        if columns_changed {
            InvalidateRect(list, std::ptr::null(), 0);
        }
        if dirty {
            SendMessageW(list, WM_SETREDRAW, 0, 0);
            if virtual_results {
                if SendMessageW(list, LB_GETCOUNT, 0, 0) != count as isize {
                    SendMessageW(list, LB_SETCOUNT, count, 0);
                }
            } else {
                SendMessageW(list, LB_RESETCONTENT, 0, 0);
                let bytes = labels
                    .iter()
                    .map(|label| label.len() * size_of::<u16>())
                    .sum::<usize>();
                SendMessageW(list, LB_INITSTORAGE, labels.len(), bytes as LPARAM);
                for label in &labels {
                    SendMessageW(list, LB_ADDSTRING, 0, label.as_ptr() as LPARAM);
                }
            }
            SendMessageW(list, LB_SETCURSEL, 0, 0);
            if count != 0 && SendMessageW(list, LB_GETTOPINDEX, 0, 0) != 0 {
                SendMessageW(list, LB_SETTOPINDEX, 0, 0);
            }
            SendMessageW(list, WM_SETREDRAW, 1, 0);
            InvalidateRect(list, std::ptr::null(), 0);
            if virtual_results {
                windows_sys::Win32::UI::Accessibility::NotifyWinEvent(
                    EVENT_OBJECT_REORDER,
                    list,
                    OBJID_CLIENT,
                    0,
                );
            }
        } else if reset_scroll && count != 0 {
            // A new query starts at the first result even if its rows are identical.
            if SendMessageW(list, LB_GETCURSEL, 0, 0) != 0 {
                SendMessageW(list, LB_SETCURSEL, 0, 0);
            }
            if SendMessageW(list, LB_GETTOPINDEX, 0, 0) != 0 {
                SendMessageW(list, LB_SETTOPINDEX, 0, 0);
            }
        }
        if resize {
            layout_results(hwnd, layout);
        }
        if (GetWindowLongW(empty, GWL_STYLE) as u32 & WS_VISIBLE != 0) != show_empty {
            ShowWindow(
                empty,
                if show_empty {
                    SW_SHOWNOACTIVATE
                } else {
                    SW_HIDE
                },
            );
        }
    }
    update_selection();
}

fn alias_divider(hwnd: HWND, width: i32, dpi: i32, rows: i32) -> i32 {
    let default = scaled(146, dpi);
    STATE.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        if s.current_query.is_empty() || s.hits.is_empty() {
            return default;
        }
        let visible = s
            .hits
            .iter()
            .take(rows as usize)
            .map(|&hit| &s.entries[hit]);
        unsafe {
            let dc = GetDC(hwnd);
            if dc.is_null() {
                return default;
            }
            let old = SelectObject(dc, s.alias_font);
            let alias = visible
                .clone()
                .map(|entry| crate::ui::text_width(dc, &wide(&entry.alias)))
                .max()
                .unwrap_or(0);
            let desired = alias + scaled(37, dpi);
            let split = if desired > default {
                SelectObject(dc, s.font);
                let name = visible
                    .map(|entry| crate::ui::text_width(dc, &wide(&entry.name)))
                    .max()
                    .unwrap_or(0);
                let spare = scaled(width - 40, dpi) - name.max(scaled(105, dpi));
                desired.min(spare).max(default)
            } else {
                default
            };
            SelectObject(dc, old);
            ReleaseDC(hwnd, dc);
            split
        }
    })
}

fn layout_results(hwnd: HWND, layout: PanelLayout) {
    let PanelLayout {
        width,
        row,
        height,
        dpi,
        ..
    } = layout;
    let (list, edit, title, command, empty, buttons) = STATE.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (s.list, s.edit, s.title, s.command, s.empty, s.buttons)
    });
    unsafe {
        SetWindowPos(
            empty,
            null_mut(),
            scaled(12, dpi),
            scaled(theme::LIST_Y + 2, dpi),
            scaled(width - 24, dpi),
            scaled(row, dpi),
            SWP_NOACTIVATE,
        );
        SetWindowPos(
            edit,
            null_mut(),
            scaled(18, dpi),
            scaled(35, dpi),
            scaled(width - 36, dpi),
            scaled(22, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let mut offset = 10;
        for button in buttons.into_iter().rev() {
            offset += 24;
            SetWindowPos(
                button,
                null_mut(),
                scaled(width - offset, dpi),
                scaled(4, dpi),
                scaled(22, dpi),
                scaled(22, dpi),
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        SetWindowPos(
            title,
            null_mut(),
            scaled(12, dpi),
            scaled(6, dpi),
            scaled(width - offset - 20, dpi),
            scaled(20, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetWindowPos(
            list,
            null_mut(),
            scaled(8, dpi),
            scaled(theme::LIST_Y, dpi),
            scaled(width - 16, dpi),
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetWindowPos(
            command,
            null_mut(),
            scaled(12, dpi),
            scaled(73, dpi) + height,
            scaled(width - 24, dpi),
            scaled(16, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            scaled(width, dpi),
            layout.window_height(),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let diameter = scaled(16, dpi);
        let region = CreateRoundRectRgn(
            0,
            0,
            scaled(width, dpi) + 1,
            layout.window_height() + 1,
            diameter,
            diameter,
        );
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

fn search_bounds(s: &State, rect: RECT) -> RECT {
    RECT {
        left: scaled(10, s.dpi),
        top: scaled(29, s.dpi),
        right: rect.right - scaled(10, s.dpi),
        bottom: scaled(60, s.dpi),
    }
}

pub(super) fn wallpaper(s: &State) -> HBRUSH {
    let Some(image) = &s.skin else {
        return null_mut();
    };
    let mut rect = RECT::default();
    unsafe { GetClientRect(s.hwnd, &mut rect) };
    let footer = if s.preferences.flag("ShowCommandLine") || s.error {
        RECT {
            left: scaled(12, s.dpi),
            top: rect.bottom - scaled(24, s.dpi),
            right: rect.right - scaled(12, s.dpi),
            bottom: rect.bottom - scaled(5, s.dpi),
        }
    } else {
        RECT::default()
    };
    image.brush(
        crate::skin::Layout::new(rect.right, rect.bottom, s.dpi).with_bands(
            search_bounds(s, rect),
            scaled(8, s.dpi),
            footer,
        ),
        &s.preferences.get("BGCrop"),
        s.preferences.number("BGStrength"),
        s.preferences
            .values
            .get("BGFraming")
            .and_then(|value| altrun_probe::preferences::WallpaperFraming::parse(value)),
    )
}

pub(super) fn child_wallpaper(s: &State, child: HWND, dc: HDC, bounds: RECT) -> bool {
    let mut offset = POINT::default();
    unsafe { MapWindowPoints(child, s.hwnd, &mut offset, 1) };
    crate::skin::fill_at(dc, bounds, wallpaper(s), -offset.x, -offset.y)
}

pub(super) fn paint_wallpaper_cue(hwnd: HWND, dc: HDC) {
    let _palette = panel_colours();
    STATE.with(|c| {
        let state = c.borrow();
        let Some(s) = state.as_ref() else {
            return;
        };
        unsafe {
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            if child_wallpaper(s, hwnd, dc, rect) {
                let old = SelectObject(dc, s.input_font);
                crate::ui::line_text(
                    dc,
                    rect,
                    &crate::localization::tr("ui.type_a_shortcut_enter_to_launch_esc"),
                    theme::muted(),
                    DT_END_ELLIPSIS,
                );
                SelectObject(dc, old);
            }
        }
    });
}

pub(super) fn paint_title(item: &DRAWITEMSTRUCT) {
    let name = crate::ui::window_text(item.hwndItem);
    STATE.with(|state| {
        let state = state.borrow();
        let Some(s) = state.as_ref() else {
            return;
        };
        let dc = item.hDC;
        unsafe {
            if !child_wallpaper(s, item.hwndItem, dc, item.rcItem) {
                FillRect(dc, &item.rcItem, s.background);
            }
            let font = SelectObject(dc, s.title_font);
            crate::ui::launcher_title(dc, item.rcItem, &name, s.font_colours[0], s.dpi);
            SelectObject(dc, font);
        }
    });
}

pub(super) fn paint_panel(hwnd: HWND) {
    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        STATE.with(|c| {
            let s = c.borrow();
            let Some(s) = s.as_ref() else {
                return;
            };
            let mut rect = RECT::default();
            GetClientRect(hwnd, &mut rect);
            let image = wallpaper(s);
            if !crate::skin::fill_at(dc, rect, image, 0, 0) {
                FillRect(dc, &rect, s.background);
                let diameter = scaled(16, s.dpi);
                crate::ui::rounded_outline(dc, rect, diameter, theme::border());
            }
            let search = search_bounds(s, rect);
            let old_brush = SelectObject(
                dc,
                if image.is_null() {
                    s.input_paper
                } else {
                    GetStockObject(NULL_BRUSH)
                },
            );
            let old_pen = SelectObject(dc, s.border);
            RoundRect(
                dc,
                search.left,
                search.top,
                search.right,
                search.bottom,
                scaled(8, s.dpi),
                scaled(8, s.dpi),
            );
            if s.preferences.flag("ShowCommandLine") || s.error {
                let mut label = RECT::default();
                if s.error {
                    GetWindowRect(s.inline_error, &mut label);
                    let mut start = POINT {
                        x: label.left,
                        y: label.top,
                    };
                    ScreenToClient(hwnd, &mut start);
                    rect.bottom = start.y + scaled(4, s.dpi);
                }
                MoveToEx(
                    dc,
                    scaled(12, s.dpi),
                    rect.bottom - scaled(if s.error { 8 } else { 25 }, s.dpi),
                    std::ptr::null_mut(),
                );
                LineTo(
                    dc,
                    rect.right - scaled(12, s.dpi),
                    rect.bottom - scaled(if s.error { 8 } else { 25 }, s.dpi),
                );
            }
            SelectObject(dc, old_brush);
            SelectObject(dc, old_pen);
        });
        EndPaint(hwnd, &ps);
    }
}

thread_local! {
    static PANEL_PALETTE: Cell<Option<theme::Snapshot>> = const { Cell::new(None) };
}

pub(super) fn panel_colours() -> Option<theme::Restore> {
    PANEL_PALETTE.get().map(theme::Snapshot::enter)
}

pub(super) fn refresh_colours() {
    invalidate_result_frame();
    let mut prefs = STATE.with(|state| state.borrow().as_ref().unwrap().preferences.clone());
    if let Some(mode) = theme::applied_mode() {
        let _ = prefs.set("Theme", &mode);
    }
    let previous = theme::Snapshot::capture();
    theme::install(&prefs);
    PANEL_PALETTE.set(Some(theme::Snapshot::capture()));
    unsafe {
        STATE.with(|c| {
            let mut s = c.borrow_mut();
            let s = s.as_mut().unwrap();
            s.result_dividers = ResultDividers::from_preferences(&prefs);
            let background = CreateSolidBrush(theme::surface());
            for (slot, new) in [
                (&mut s.background, background),
                (&mut s.paper, CreateSolidBrush(theme::paper())),
                (&mut s.selected_brush, CreateSolidBrush(theme::selection())),
                (&mut s.accent, CreateSolidBrush(theme::accent())),
                (&mut s.input_paper, CreateSolidBrush(theme::keyword())),
            ] {
                let old = std::mem::replace(slot, new);
                DeleteObject(old);
            }
            let old = std::mem::replace(&mut s.border, CreatePen(PS_SOLID, 1, theme::border()));
            DeleteObject(old);
        });
        STATE.with(|c| {
            let mut s = c.borrow_mut();
            let s = s.as_mut().unwrap();
            s.font_colours = [
                theme::font_colour(&prefs.get("TitleFont")),
                theme::font_colour(&prefs.get("KeywordFont")),
                theme::font_colour(&prefs.get("ListFont")),
            ];
        });
    }
    load_skin();
    previous.install();
}

pub(super) fn apply_fonts(previous: Option<&altrun_probe::preferences::Preferences>) {
    let (list, title, edit, prefs, dpi) = STATE.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (s.list, s.title, s.edit, s.preferences.clone(), s.dpi)
    });
    let changed =
        |key: &str| previous.is_none_or(|old| old.values.get(key) != prefs.values.get(key));
    if changed("ListFont") {
        invalidate_result_frame();
    }
    let _palette = panel_colours();
    unsafe {
        let definitions = [
            ("ListFont", list),
            ("TitleFont", title),
            ("KeywordFont", edit),
        ];
        let mut fonts = Vec::new();
        for (key, control) in definitions {
            if changed(key)
                && let Ok(f) = altrun_probe::preferences::Font::parse(&prefs.get(key))
            {
                let font = CreateFontW(
                    -scaled(f.size_dip(), dpi),
                    0,
                    0,
                    0,
                    f.weight,
                    u32::from(f.italic),
                    u32::from(f.underline),
                    u32::from(f.strike_out),
                    u32::from(f.charset),
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    wide(&f.name).as_ptr(),
                );
                if !font.is_null() {
                    SendMessageW(control, WM_SETFONT, font as usize, 1);
                    if key == "ListFont" {
                        let empty = STATE.with(|c| c.borrow().as_ref().unwrap().empty);
                        SendMessageW(empty, WM_SETFONT, font as usize, 1);
                    }
                    fonts.push((key, font));
                }
            }
        }
        STATE.with(|c| {
            let mut s = c.borrow_mut();
            let s = s.as_mut().unwrap();
            for (key, font) in fonts {
                let slot = match key {
                    "ListFont" => &mut s.font,
                    "TitleFont" => &mut s.title_font,
                    _ => &mut s.input_font,
                };
                let old = std::mem::replace(slot, font);
                DeleteObject(old);
            }
        });
        if changed("ListFont")
            && let Ok(font) = altrun_probe::preferences::Font::parse(&prefs.get("ListFont"))
        {
            let alias = make_font(font.size_dip(), 600, &font.name, dpi);
            STATE.with(|c| {
                let mut s = c.borrow_mut();
                let s = s.as_mut().unwrap();
                DeleteObject(std::mem::replace(&mut s.alias_font, alias));
            });
        }
    }
    STATE.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.font_colours = [
            theme::font_colour(&prefs.get("TitleFont")),
            theme::font_colour(&prefs.get("KeywordFont")),
            theme::font_colour(&prefs.get("ListFont")),
        ];
    });
}

pub(super) fn apply_appearance() {
    let (hwnd, list, command, inline_error, prefs, dpi) = STATE.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        (
            s.hwnd,
            s.list,
            s.command,
            s.inline_error,
            s.preferences.clone(),
            s.dpi,
        )
    });
    refresh_colours();
    apply_fonts(None);
    unsafe {
        let error_font = make_font(12, 400, "Microsoft YaHei UI", dpi);
        if !error_font.is_null() {
            SendMessageW(inline_error, WM_SETFONT, error_font as WPARAM, 0);
            STATE.with(|c| {
                DeleteObject(std::mem::replace(
                    &mut c.borrow_mut().as_mut().unwrap().error_font,
                    error_font,
                ))
            });
        }
        let preview = make_font(12, 400, "Consolas", dpi);
        if !preview.is_null() {
            SendMessageW(command, WM_SETFONT, preview as usize, 1);
            STATE.with(|c| {
                DeleteObject(std::mem::replace(
                    &mut c.borrow_mut().as_mut().unwrap().command_font,
                    preview,
                ))
            });
        }
        ShowWindow(
            command,
            if prefs.flag("ShowCommandLine") {
                SW_SHOWNOACTIVATE
            } else {
                SW_HIDE
            },
        );
        sync_tray(hwnd, &prefs);
        SendMessageW(
            list,
            LB_SETITEMHEIGHT,
            0,
            scaled(prefs.number("RowHeight"), dpi) as isize,
        );
    }
    unsafe {
        RedrawWindow(
            hwnd,
            std::ptr::null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN,
        );
    }
}

pub(super) fn sync_tray(hwnd: HWND, prefs: &altrun_probe::preferences::Preferences) {
    let has_hotkey = STATE.with(|c| {
        c.borrow()
            .as_ref()
            .unwrap()
            .hotkeys
            .iter()
            .any(|h| h.1.is_some())
    });
    tray_icon(
        hwnd,
        if prefs.flag("ShowTrayIcon") || !has_hotkey {
            NIM_ADD
        } else {
            NIM_DELETE
        },
    );
}

pub(super) fn load_skin() {
    let task = STATE.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        let request =
            crate::skin::Request::for_settings(&s.preferences, &s.data_path, theme::surface());
        if request == s.skin_request {
            return None;
        }
        invalidate_result_frame();
        s.skin = None;
        s.skin_request = request.clone();
        request.map(|request| (request, s.skin_sender.clone(), s.hwnd as usize))
    });
    if let Some((request, sender, owner)) = task {
        std::thread::spawn(move || {
            let result = crate::skin::load(&request);
            if sender.send((request, result)).is_ok() {
                unsafe {
                    PostMessageW(owner as HWND, SKIN_DONE, 0, 0);
                }
            }
        });
    }
}

pub(super) unsafe extern "system" fn list_proc(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
) -> LRESULT {
    if msg == WM_KEYDOWN && w as u16 == VK_DELETE {
        super::input::request_delete(hwnd, l);
        return 0;
    }
    if msg == WM_KEYDOWN
        && w as u16 == VK_RETURN
        && unsafe { GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 }
    {
        super::input::launch_from_enter(hwnd, true, l);
        return 0;
    }
    if msg == WM_CHAR && w == 0x0a {
        return 0;
    }
    if msg == WM_MBUTTONUP {
        launch_selected();
        return 0;
    }
    if msg == WM_MOUSEWHEEL {
        move_selection(if ((w >> 16) as i16) > 0 { -1 } else { 1 });
        return 0;
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_PAINT && w == 0 {
        unsafe {
            let mut paint = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut paint);
            let draw = |target: HDC, rect: RECT| {
                STATE.with(|c| {
                    let state = c.borrow();
                    let s = state.as_ref().unwrap();
                    if !child_wallpaper(s, hwnd, target, rect) {
                        FillRect(target, &rect, s.paper);
                    }
                });
                SendMessageW(hwnd, WM_PRINTCLIENT, target as WPARAM, PRF_CLIENT as LPARAM);
            };
            let dirty = paint.rcPaint;
            if !dc.is_null()
                && dirty.right > dirty.left
                && dirty.bottom > dirty.top
                && !reopen_frame::paint(hwnd, dc, dirty, draw)
            {
                crate::ui::buffered(dc, dirty, |target| draw(target, dirty));
            }
            EndPaint(hwnd, &paint);
        }
        return 0;
    }
    let (old, wallpaper) = STATE.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        (s.old_list, s.skin.is_some())
    });
    unsafe {
        let before = (wallpaper
            && matches!(msg, WM_VSCROLL | WM_KEYDOWN | LB_SETTOPINDEX | LB_SETCURSEL))
        .then(|| SendMessageW(hwnd, LB_GETTOPINDEX, 0, 0));
        let result = CallWindowProcW(
            Some(std::mem::transmute::<
                isize,
                unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            >(old)),
            hwnd,
            msg,
            w,
            l,
        );
        if before.is_some_and(|top| top != SendMessageW(hwnd, LB_GETTOPINDEX, 0, 0)) {
            // The system may scroll existing pixels along with the rows.
            // Repaint against the stationary panel image.
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
        result
    }
}
