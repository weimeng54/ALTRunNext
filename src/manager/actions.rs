// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

fn change_open_with(hwnd: HWND, use_default: bool) {
    let program = if use_default {
        None
    } else {
        match crate::windows::file_picker::pick_program(hwnd) {
            Ok(Some(path)) => Some(path),
            Ok(None) => return,
            Err(error) => {
                status(&error, true);
                return;
            }
        }
    };
    match commit::selected(|entry| {
        if let Some(OpenTarget::Document(current)) = entry.open_target.as_mut() {
            *current = program;
        }
    }) {
        Ok(true) => sync_fields(),
        Ok(false) => {}
        Err(error) => status(&error, true),
    }
}

fn choose_command_target(hwnd: HWND) {
    let Some(path) = pick_path(hwnd, false) else {
        return;
    };
    let Ok(path) = altrun_probe::management::absolute_path(&path) else {
        return;
    };
    let field = unsafe { GetDlgItem(hwnd, COMMAND as i32) };
    let existing = text(field);
    let value = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        let entry = s.file.entries.get(s.selected)?;
        if entry.open_target.is_some() {
            Some(path.clone())
        } else {
            altrun_probe::launch::replace_command_target(&existing, &path)
        }
    });
    let value = match value {
        Some(value) => value,
        None if confirm(hwnd, "ui.replace_ambiguous_command") => format!("\"{path}\""),
        None => return,
    };
    unsafe {
        SetWindowTextW(field, wide(&value).as_ptr());
        SetFocus(field);
        let end = value.encode_utf16().count();
        SendMessageW(field, EM_SETSEL, end, end as isize);
    }
    commit_fields(hwnd, COMMAND);
}

pub(super) fn tool(hwnd: HWND, id: usize) {
    if matches!(id, SORT_ORIGINAL | SORT_ALIAS | SORT_NAME) {
        EDITOR.with(|c| {
            let mut s = c.borrow_mut();
            let s = s.as_mut().unwrap();
            s.sort = id;
        });
        refresh_list_rows();
        return;
    }
    if matches!(id, MOVE_UP | MOVE_DOWN) {
        let original_order = EDITOR.with(|c| c.borrow().as_ref().unwrap().sort == SORT_ORIGINAL);
        if original_order {
            match commit::change(|entries, selected| {
                let next = if id == MOVE_UP {
                    selected.checked_sub(1)
                } else {
                    Some(*selected + 1)
                };
                if let Some(next) = next.filter(|&next| next < entries.len()) {
                    entries.swap(*selected, next);
                    *selected = next;
                }
                Ok(())
            }) {
                Ok(true) => refresh_list(),
                Ok(false) => {}
                Err(error) => status(&error, true),
            }
        }
        return;
    }
    if id == ADD_FILE || id == ADD_FOLDER {
        if let Some(path) = pick_path(hwnd, id == ADD_FOLDER) {
            add_paths(hwnd, vec![path]);
        }
        return;
    }
    let (path, rows) = EDITOR.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        (s.file.path.clone(), s.file.entries.clone())
    });
    let context = TEST_CONTEXT.lock().map(|c| c.clone()).unwrap_or_default();
    let base = if context.base_directory.is_empty() {
        path.parent().unwrap_or(std::path::Path::new("."))
    } else {
        std::path::Path::new(&context.base_directory)
    };
    match id {
        VALIDATE => {
            repair::inspect(hwnd, &rows, base);
        }
        EXPORT => super::export::launch_items(hwnd, &path, &rows),
        RESTORE => super::imports::launch_items(hwnd),
        IMPORT_BOOKMARKS => super::imports::bookmarks(hwnd),
        _ => {}
    }
}

fn test_selected(hwnd: HWND) {
    if !EDITOR.with(|c| c.borrow().as_ref().unwrap().launch_enabled) {
        status("ui.preview_mode_the_test_command_was_not", false);
        return;
    }
    let entry = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        s.file.entries.get(s.selected).cloned()
    });
    if let Some(entry) = entry {
        test_entry(hwnd, entry);
    }
}

pub(super) fn test_entry(hwnd: HWND, entry: Entry) {
    if !can_test(&entry) {
        status("ui.the_selected_entry_has_no_command_to", true);
        return;
    }
    let mut context = TEST_CONTEXT.lock().map(|c| c.clone()).unwrap_or_default();
    if context.base_directory.is_empty() {
        context.base_directory = EDITOR.with(|c| {
            let state = c.borrow();
            let s = state.as_ref().unwrap();
            s.file
                .path
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_string_lossy()
                .into_owned()
        });
    }
    let parameter = if altrun_probe::launch::requires_input(&entry) {
        use crate::ui::dialogs::input::{ParameterOptions, ask_parameter};
        let Some(value) = ask_parameter(
            hwnd,
            &entry.name,
            ParameterOptions {
                english: TEST_ENGLISH.load(Ordering::Relaxed),
                history: Vec::new(),
                opened: None,
                submit: None,
            },
        ) else {
            return;
        };
        Some(value)
    } else {
        None
    };
    status("ui.test_launch_requested", false);
    let language = crate::localization::current();
    let palette = theme::Snapshot::capture();
    std::thread::spawn(move || {
        crate::localization::install_snapshot(language);
        if entry.open_target.is_none()
            && altrun_probe::launch::has_context(&entry.command)
            && entry.command.contains("%c")
        {
            context.clipboard = crate::windows::clipboard::clipboard_text();
        }
        let result =
            crate::windows::shell_execute::execute_entry(&entry, parameter.as_deref(), &context);
        if let Err(error) = result {
            palette.install();
            crate::ui::dialogs::input::notice(null_mut(), "ui.try_opening", &error);
        }
    });
}

pub(super) fn prepare_backup_restore(hwnd: HWND) -> Result<(), &'static str> {
    if unsafe { IsWindowEnabled(hwnd) } == 0 || crate::shortcut_intake::is_open() {
        return Err("backup.close_manager");
    }
    unsafe { DestroyWindow(hwnd) };
    Ok(())
}

fn delete_selected(hwnd: HWND) {
    let entry = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        s.file.entries.get(s.selected).cloned()
    });
    let Some(entry) = entry else {
        return;
    };
    let label = format!("{} · {}", entry.alias, entry.name);
    if crate::ui::dialogs::input::confirm_details(
        hwnd,
        "ui.delete",
        move || crate::localization::message("ui.confirm_delete_command", &[("item", &label)]),
        None,
    ) {
        match commit::change(|entries, _| commit::remove(entries, &entry)) {
            Ok(true) => refresh_list(),
            Ok(false) => {}
            Err(error) => status(&error, true),
        }
    }
}

pub(super) fn handle_command(hwnd: HWND, w: WPARAM) -> LRESULT {
    let id = w & 0xffff;
    let notification = (w >> 16) & 0xffff;
    if id == FILTER && notification == EN_CHANGE as usize {
        let field = unsafe { GetDlgItem(hwnd, FILTER as i32) };
        let value = text(field);
        EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().query = value);
        refresh_list_rows();
    } else if id == COMMAND && notification == EN_CHANGE as usize {
        let editing_command = EDITOR.with(|c| {
            let state = c.borrow();
            let s = state.as_ref().unwrap();
            !s.loading
                && s.file
                    .entries
                    .get(s.selected)
                    .is_some_and(|entry| entry.kind == library::EntryKind::Command)
        });
        if editing_command {
            unsafe {
                let command = text(GetDlgItem(hwnd, COMMAND as i32));
                EnableWindow(
                    GetDlgItem(hwnd, TEST as i32),
                    i32::from(!command.trim().is_empty()),
                );
            }
        }
    } else if [ALIAS, NAME, COMMAND].contains(&id) && notification == EN_KILLFOCUS as usize
        || id == KIND && notification == CBN_SELCHANGE as usize
        || matches!(id, ASK_PARAMETER | RUN_AS_ADMIN) && notification == BN_CLICKED as usize
    {
        if !crate::search_ime::is_composing(unsafe { GetDlgItem(hwnd, id as i32) }) {
            commit_fields(hwnd, id);
        }
    } else if notification == BN_CLICKED as usize {
        match id {
            CAPTION_CLOSE => unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            },
            NEW_MENU | TOOLS_MENU => popup(hwnd, id, None),
            OPEN_WITH | OPEN_DEFAULT => change_open_with(hwnd, id == OPEN_DEFAULT),
            CHOOSE_TARGET => choose_command_target(hwnd),
            ADD => intake::add_command(hwnd, String::new()),
            DELETE => delete_selected(hwnd),
            TEST => test_selected(hwnd),
            CLOSE => unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            },
            ADD_FILE | ADD_FOLDER | VALIDATE | EXPORT | RESTORE | IMPORT_BOOKMARKS
            | SORT_ORIGINAL | SORT_ALIAS | SORT_NAME | MOVE_UP | MOVE_DOWN => tool(hwnd, id),
            _ => {}
        }
    }
    0
}
