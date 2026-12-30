// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) fn handle_command(hwnd: HWND, w: WPARAM, l: LPARAM) -> LRESULT {
    let id = w & 65535;
    let code = (w >> 16) as u32;
    if backup::busy() {
        return 0;
    }
    if code == BN_CLICKED && id == colors::UNDO {
        colors::undo(hwnd);
        return 0;
    }
    if code == BN_CLICKED && id == colors::PRESET {
        colors::open_menu(hwnd, id, None);
        return 0;
    }
    if code == BN_CLICKED && framing::command(hwnd, id) {
        return 0;
    }
    if code == BN_CLICKED && matches!(id, CREATE_BACKUP | RESTORE_BACKUP) {
        backup::open(hwnd, id == RESTORE_BACKUP);
        return 0;
    }
    if code == BN_CLICKED
        && let Some((_, _, _, url)) = PROJECT_LINKS.iter().find(|(action, _, _, _)| *action == id)
    {
        open_about_link(hwnd, url, "ui.couldn_t_open_the_link_open_the");
        return 0;
    }
    if (SEGMENT..SEGMENT + 5).contains(&id) && code == BN_CLICKED {
        unsafe {
            if id < SEGMENT + 3 {
                SendMessageW(
                    field("Theme").value,
                    CB_SETCURSEL,
                    [2, 0, 1][id - SEGMENT],
                    0,
                );
                for segment in SEGMENT..SEGMENT + 3 {
                    InvalidateRect(GetDlgItem(hwnd, segment as i32), std::ptr::null(), 0);
                }
                form::commit_fields(&["Theme"]);
                return 0;
            } else {
                if background_image() == (id == SEGMENT + 4) {
                    return 0;
                }
                framing::flush(hwnd);
                SendMessageW(
                    field("ShowSkin").value,
                    BM_SETCHECK,
                    usize::from(id == SEGMENT + 4),
                    0,
                );
            }
        }
        form::commit_fields(&["ShowSkin"]);
        update_background_mode();
        return 0;
    }
    if (SOLID_DEFAULT..=SOLID_PICK).contains(&id) && code == BN_CLICKED {
        if id == SOLID_PICK {
            choose_colour(hwnd, "TitleColor");
        } else {
            set_colour("TitleColor", &preset(id - SOLID_DEFAULT));
        }
        return 0;
    }
    if code == ui::NUMBER_STEP {
        adjust_number(hwnd, id, l as i32);
        return 0;
    }
    if id == STRENGTH_VALUE && code == EN_KILLFOCUS {
        form::commit_fields(&["BGStrength"]);
        return 0;
    }
    if id == MORE_COLORS && code == BN_CLICKED {
        toggle_extra_colors(hwnd);
        return 0;
    }
    if matches!(id, FONT_FAMILY | MENU_FONT_FAMILY) && code == BN_CLICKED {
        choose_font_family(hwnd, id);
        return 0;
    }
    if id == TAB && code == LBN_SELCHANGE {
        let page = unsafe { SendMessageW(l as HWND, LB_GETCURSEL, 0, 0) };
        if EDITOR.with(|c| c.borrow().as_ref().unwrap().page) != page as usize {
            show_page(page as usize);
        }
        return 0;
    }
    if id == PREVIEW_QUERY && code == EN_CHANGE {
        let preview = EDITOR.with(|c| {
            c.borrow_mut().as_mut().map(|e| {
                e.preview.selected = 0;
                e.preview_controls[1]
            })
        });
        if let Some(preview) = preview {
            align_preview();
            unsafe {
                InvalidateRect(preview, std::ptr::null(), 0);
            }
        }
        return 0;
    }
    if id == PREVIEW && code == STN_CLICKED {
        if framing::active() {
            return 0;
        }
        let canvas = l as HWND;
        let input = unsafe { GetDlgItem(hwnd, PREVIEW_QUERY as i32) };
        let query = text(input);
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) != 0 && ScreenToClient(canvas, &mut cursor) != 0 } {
            let selected = EDITOR.with(|c| {
                let mut state = c.borrow_mut();
                let Some(s) = state.as_mut() else {
                    return false;
                };
                let count = s.preview.matches(&query).len();
                let (panel, input_height, row_height) = s.preview.geometry();
                let px = |n| scaled(n, s.dpi);
                let top = panel.y + s.preview.list_top(input_height);
                if cursor.x < px(panel.x + 9) || cursor.x >= px(panel.x + panel.w - 9) {
                    return false;
                }
                if let Some(index) = (0..count).find(|i| {
                    let y = top + *i as i32 * row_height;
                    cursor.y >= px(y) && cursor.y < px(y + row_height)
                }) {
                    s.preview.selected = index;
                    return true;
                }
                false
            });
            if selected {
                unsafe {
                    SetFocus(input);
                    InvalidateRect(canvas, std::ptr::null(), 0);
                }
            }
        }
        return 0;
    }
    if let Some(index) = id.checked_sub(FIELD).filter(|i| *i < SPECS.len()) {
        let spec = &SPECS[index];
        let changed = if switch_field(spec) {
            code == BN_CLICKED
        } else if spec.key == "Lang" || !choices(spec.key).is_empty() {
            code == CBN_SELENDOK
                || (code == CBN_SELCHANGE
                    && unsafe { SendMessageW(l as HWND, CB_GETDROPPEDSTATE, 0, 0) == 0 })
        } else {
            code == EN_KILLFOCUS && form::edit_key(hwnd, l as HWND).is_some()
        };
        if changed && EDITOR.with(|c| c.borrow().as_ref().is_some_and(|s| !s.loading_form)) {
            if spec.key == "PlayPopupNotify" {
                let checked = unsafe { SendMessageW(l as HWND, BM_GETCHECK, 0, 0) != 0 };
                sync_sound_picker(checked);
            }
            form::commit_fields(&[spec.key]);
        }
        return 0;
    }
    if let Some(index) = id.checked_sub(PICK).filter(|index| *index < SPECS.len()) {
        let spec = &SPECS[index];
        if spec.key == "BGFileName" {
            framing::flush(hwnd);
        }
        stop_capture();
        if spec.key == "PopupFileName" {
            sound::open_menu(hwnd, id);
        } else if matches!(spec.key, "TextColor" | "ResultDividerColor") {
            colors::open_menu(hwnd, id, Some(spec.key));
        } else if spec.key.ends_with("Color") {
            choose_colour(hwnd, spec.key);
        } else {
            let value = fields()[index].value;
            if let Some(chosen) = pickers::choose(hwnd, spec.key, &text(value)) {
                unsafe {
                    SetWindowTextW(value, wide(&chosen).as_ptr());
                }
                if spec.key == "BGFileName" {
                    let skin = SPECS
                        .iter()
                        .position(|spec| spec.key == "ShowSkin")
                        .unwrap();
                    unsafe {
                        SendMessageW(fields()[skin].value, BM_SETCHECK, BST_CHECKED as usize, 0);
                    }
                    form::commit_fields(&[spec.key, "ShowSkin"]);
                    update_background_mode();
                } else {
                    form::commit_fields(&[spec.key]);
                }
            }
        }
        return 0;
    }
    if let Some(index) = id.checked_sub(CLEAR).filter(|index| *index < SPECS.len()) {
        stop_capture();
        unsafe {
            SetWindowTextW(fields()[index].value, wide("").as_ptr());
        }
        form::commit_fields(&[SPECS[index].key]);
        return 0;
    }
    match id {
        2311 => {
            framing::flush(hwnd);
            stop_capture();
            if crate::ui::dialogs::input::confirm(
                hwnd,
                "ui.reset_defaults",
                "settings.confirm_reset_defaults",
            ) {
                let prefs = Preferences::default();
                form::restore_fields(&form::draft(), &prefs);
                super::apply::submit(prefs);
                update_background_mode();
                update_preview();
            }
        }
        BACKUP_MENU => backup::menu(hwnd),
        2314 | TITLE_CLOSE => unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        },
        _ => {}
    }
    0
}
