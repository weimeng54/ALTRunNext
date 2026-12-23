// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) fn text(hwnd: HWND) -> String {
    unsafe {
        let mut buffer = vec![0; GetWindowTextLengthW(hwnd) as usize + 1];
        let n = GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..n as usize])
    }
}

pub(super) fn status(message: &str, error: bool) {
    let (hwnd, color_changed) = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        let color_changed = s.error != error;
        s.error = error;
        (s.status, color_changed)
    });
    let key = message;
    let message = crate::localization::tr(message);
    unsafe {
        KillTimer(GetParent(hwnd), CLEAR_INTAKE_STATUS);
        if text(hwnd) != message {
            SetWindowTextW(hwnd, wide(&message).as_ptr());
        } else if color_changed {
            InvalidateRect(hwnd, std::ptr::null(), 1);
        }
    }
    crate::ui::language::caption(hwnd, key);
}

pub(super) fn can_test(entry: &Entry) -> bool {
    entry.kind == library::EntryKind::Command && !entry.command.trim().is_empty()
}

pub(super) fn supports_parameter(entry: &Entry) -> bool {
    entry.kind == library::EntryKind::Command
        && match entry.open_target {
            None => true,
            Some(OpenTarget::Path) => {
                altrun_probe::management::is_executable(std::path::Path::new(&entry.command))
            }
            Some(OpenTarget::Document(_) | OpenTarget::LinkArguments(_) | OpenTarget::WebUrl) => {
                false
            }
        }
}

fn parameter_choice(entry: &Entry) -> usize {
    let command = entry
        .command
        .trim_start()
        .trim_start_matches(['@', '+', '-'])
        .trim_start();
    let prefix = command.get(..8).unwrap_or(command).to_ascii_lowercase();
    let default = if prefix.starts_with("https://") || prefix.starts_with("http://") {
        ParamType::Utf8Url
    } else {
        ParamType::Raw
    };
    let visible_kind = match entry.param_type {
        ParamType::Auto if entry.param_type.needs_input(&entry.command) => ParamType::Raw,
        ParamType::Auto | ParamType::None => default,
        kind => kind,
    };
    PARAMETER_CHOICES
        .iter()
        .position(|&(kind, _)| kind == visible_kind)
        .expect("every visible parameter type is in the dropdown")
}

fn sync_parameter_controls(entry: Option<&Entry>, toggle: HWND, kind: HWND) {
    unsafe {
        let checked =
            entry.is_some_and(|e| supports_parameter(e) && e.param_type.needs_input(&e.command));
        if (SendMessageW(toggle, BM_GETCHECK, 0, 0) != 0) != checked {
            SendMessageW(toggle, BM_SETCHECK, usize::from(checked), 0);
        }
        let index = entry.map_or(0, parameter_choice);
        if SendMessageW(kind, CB_GETCURSEL, 0, 0) != index as isize {
            SendMessageW(kind, CB_SETCURSEL, index, 0);
        }
    }
}

pub(super) fn sync_fields() {
    let (alias, name, command, kind, toggle, delete, entry) = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.loading = true;
        (
            s.alias,
            s.name,
            s.command,
            s.kind,
            s.ask_parameter,
            s.delete,
            s.file.entries.get(s.selected).cloned(),
        )
    });
    unsafe {
        for hwnd in [alias, name, command, kind, toggle, delete] {
            EnableWindow(hwnd, i32::from(entry.is_some()));
        }
        for (field, value) in [
            (alias, entry.as_ref().map_or("", |e| e.alias.as_str())),
            (name, entry.as_ref().map_or("", |e| e.name.as_str())),
            (command, entry.as_ref().map_or("", |e| e.command.as_str())),
        ] {
            if text(field) != value {
                SetWindowTextW(field, wide(value).as_ptr());
            }
        }
        let program = entry.as_ref().and_then(|e| match &e.open_target {
            Some(OpenTarget::Document(Some(program))) => Some(program),
            _ => None,
        });
        let hwnd = GetParent(command);
        let admin = GetDlgItem(hwnd, RUN_AS_ADMIN as i32);
        let checked = entry.as_ref().is_some_and(|entry| entry.run_as_admin);
        if (SendMessageW(admin, BM_GETCHECK, 0, 0) != 0) != checked {
            SendMessageW(admin, BM_SETCHECK, usize::from(checked), 0);
        }
        let label = program.map_or_else(
            || crate::localization::tr("ui.choose_app"),
            |p| altrun_probe::local_target::program_name(p).to_owned(),
        );
        SetWindowTextW(GetDlgItem(hwnd, OPEN_WITH as i32), wide(&label).as_ptr());
        if program.is_none() {
            crate::ui::language::caption(GetDlgItem(hwnd, OPEN_WITH as i32), "ui.choose_app");
        }
        sync_parameter_controls(entry.as_ref(), toggle, kind);
        EnableWindow(
            GetDlgItem(hwnd, TEST as i32),
            i32::from(entry.as_ref().is_some_and(can_test)),
        );
    }
    EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().loading = false);
    sync_kind_layout();
}

pub(super) fn refresh_list_rows() {
    let (list, rows, selected, dpi, filter_hint, show_filter_hint) = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.refreshing_list = true;
        s.view = view_order(&s.file.entries, s.sort, &s.query);
        let selected = s.view.iter().position(|&i| i == s.selected);
        (
            s.list,
            s.view
                .iter()
                .map(|&i| {
                    let entry = &s.file.entries[i];
                    (entry.alias.clone(), entry.name.clone())
                })
                .collect::<Vec<_>>(),
            selected,
            s.dpi,
            s.filter_hint,
            !s.query.trim().is_empty()
                && s.file.entries.get(s.selected).is_some()
                && selected.is_none(),
        )
    });
    report::replace_rows(
        list,
        rows.iter()
            .map(|(alias, name)| [alias.as_str(), name.as_str()]),
        selected,
        scaled(ROW_HEIGHT, dpi),
    );
    EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().refreshing_list = false);
    unsafe {
        ShowWindow(
            filter_hint,
            if show_filter_hint {
                SW_SHOWNOACTIVATE
            } else {
                SW_HIDE
            },
        );
    }
}

pub(super) fn refresh_list() {
    refresh_list_rows();
    sync_fields();
}

pub(super) fn show_selected_in_list() {
    let filter = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        let query = s.query.trim().to_lowercase();
        s.file
            .entries
            .get(s.selected)
            .is_some_and(|entry| !view::matches_filter(entry, &query))
            .then_some(s.filter)
    });
    if let Some(filter) = filter {
        unsafe {
            SetWindowTextW(filter, wide("").as_ptr());
        }
    }
    refresh_list();
}

pub(super) fn select_view_row(row: usize) -> bool {
    let filter_hint = EDITOR.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        if let Some(&index) = s.view.get(row) {
            s.selected = index;
            Some(s.filter_hint)
        } else {
            None
        }
    });
    if let Some(hint) = filter_hint {
        unsafe { ShowWindow(hint, SW_HIDE) };
    }
    filter_hint.is_some()
}

pub(super) fn confirm_alias(hwnd: HWND, entry: &Entry) -> bool {
    let duplicate = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref().unwrap();
        let alias = entry.alias.trim().to_lowercase();
        !alias.is_empty()
            && s.file.entries.iter().any(|other| {
                other.kind == library::EntryKind::Command
                    && other.id != entry.id
                    && other.alias.trim().to_lowercase() == alias
            })
    });
    if !duplicate {
        return true;
    }
    let alias = entry.alias.clone();
    crate::ui::dialogs::input::confirm_details(
        hwnd,
        "ui.manage_shortcuts",
        move || crate::localization::message("ui.confirm_duplicate_alias", &[("alias", &alias)]),
        None,
    )
}

pub(super) fn commit_fields(hwnd: HWND, changed: usize) {
    let form = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref()?;
        if s.loading {
            return None;
        }
        let entry = s.file.entries.get(s.selected)?.clone();
        Some((entry, s.alias, s.name, s.command, s.kind, s.ask_parameter))
    });
    let Some((previous, alias, name, command, kind, toggle)) = form else {
        return;
    };
    let mut entry = previous.clone();
    entry.name = text(name);
    if entry.kind == library::EntryKind::Command {
        entry.alias = text(alias);
        let value = text(command);
        if value != entry.command {
            entry.command = if entry.open_target.is_some() {
                altrun_probe::local_target::plain_path(&value).to_owned()
            } else {
                value
            };
        }
        if changed == RUN_AS_ADMIN {
            entry.run_as_admin = unsafe {
                SendMessageW(GetDlgItem(hwnd, RUN_AS_ADMIN as i32), BM_GETCHECK, 0, 0) != 0
            };
        }
        if !supports_parameter(&entry) {
            entry.param_type = ParamType::None;
        } else if changed == ASK_PARAMETER {
            let checked = unsafe { SendMessageW(toggle, BM_GETCHECK, 0, 0) != 0 };
            if checked {
                entry.param_type = PARAMETER_CHOICES[parameter_choice(&entry)].0;
            } else if entry.open_target.is_none()
                && altrun_probe::launch::has_parameter(&entry.command)
            {
                sync_parameter_controls(Some(&previous), toggle, kind);
                status("ui.remove_the_parameter_placeholder_from_the_command", true);
                return;
            } else {
                entry.param_type = ParamType::None;
            }
        } else if changed == KIND {
            let index = unsafe { SendMessageW(kind, CB_GETCURSEL, 0, 0) } as usize;
            if let Some(&(param_type, _)) = PARAMETER_CHOICES.get(index) {
                entry.param_type = param_type;
            }
        }
    }
    if entry == previous {
        return;
    }
    EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().loading = true);
    let accepted = entry.alias == previous.alias || confirm_alias(hwnd, &entry);
    EDITOR.with(|c| c.borrow_mut().as_mut().unwrap().loading = false);
    if !accepted {
        sync_fields();
        return;
    }
    let update_rows = entry.alias != previous.alias
        || entry.name != previous.name
        || (entry.command != previous.command
            && EDITOR.with(|c| !c.borrow().as_ref().unwrap().query.trim().is_empty()));
    match commit::change(|entries, selected| {
        let index = index_of(entries, &previous.id).ok_or("ui.launch_item_changed")?;
        if entries[index] != previous {
            return Err("ui.launch_item_changed".into());
        }
        entries[index] = entry;
        *selected = index;
        Ok(())
    }) {
        Ok(changed) => {
            if changed && update_rows {
                refresh_list_rows();
            }
        }
        Err(error) => status(&error, true),
    }
    sync_fields();
}

pub(super) fn confirm(hwnd: HWND, message: &str) -> bool {
    crate::ui::dialogs::input::confirm(hwnd, "ui.manage_shortcuts", message)
}

pub(super) fn publish_selection() {
    let (parent, selected) = EDITOR.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        (
            s.parent,
            s.file
                .entries
                .get(s.selected)
                .map(|e| e.id.clone())
                .unwrap_or_default(),
        )
    });
    if let Ok(mut state) = WINDOW_STATE.lock() {
        state.selected = selected;
    }
    unsafe {
        PostMessageW(parent as HWND, GEOMETRY_CHANGED, 0, 0);
    }
}
