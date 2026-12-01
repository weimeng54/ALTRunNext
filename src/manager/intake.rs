// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) fn apply_intake(hwnd: HWND) {
    if crate::shortcut_intake::is_open() {
        return;
    }
    loop {
        let paths = INTAKE
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        if paths.is_empty() {
            break;
        }
        let settings_path = EDITOR.with(|c| {
            c.borrow()
                .as_ref()
                .unwrap()
                .file
                .path
                .with_extension("settings.ini")
        });
        if let Ok((_, text)) = altrun_probe::state_store::TextFile::open(&settings_path)
            && let Ok(prefs) = altrun_probe::preferences::Preferences::parse(&text)
        {
            theme::publish(&prefs);
            theme::install_chrome(&prefs);
            theme::frame(hwnd);
            let list = EDITOR.with(|c| c.borrow().as_ref().unwrap().list);
            report::set_background(list);
            unsafe {
                RedrawWindow(
                    hwnd,
                    std::ptr::null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME,
                );
            }
        }
        add_paths(hwnd, paths);
    }
    let action = ACTION.lock().ok().and_then(|mut p| p.take());
    if let Some((id, action)) = action {
        let found = EDITOR.with(|c| {
            let mut s = c.borrow_mut();
            let s = s.as_mut().unwrap();
            if let Some(index) = index_of(&s.file.entries, &id) {
                s.selected = index;
                true
            } else {
                false
            }
        });
        if action != VK_INSERT && !found {
            status("ui.launch_item_changed", true);
            return;
        }
        if action == VK_INSERT {
            add_command(hwnd, id);
        } else {
            show_selected_in_list();
            let command = EDITOR.with(|c| c.borrow().as_ref().unwrap().command);
            unsafe { SetFocus(command) };
        }
    }
}

fn apply_additions(additions: &[Entry]) -> Result<(), (usize, String)> {
    commit::change(|entries, selected| {
        *selected = entries.len();
        entries.extend_from_slice(additions);
        Ok(())
    })
    .map_err(|error| (0, error))?;
    show_selected_in_list();
    status("ui.shortcut_added", false);
    Ok(())
}

fn save_intake(_: HWND, additions: &[Entry]) -> Result<(), (usize, String)> {
    let mut aliases = EDITOR.with(|c| {
        let editor = c.borrow();
        editor
            .as_ref()
            .unwrap()
            .file
            .entries
            .iter()
            .filter(|e| e.kind == library::EntryKind::Command)
            .map(|e| e.alias.trim().to_lowercase())
            .collect::<std::collections::HashSet<_>>()
    });
    for (index, entry) in additions.iter().enumerate() {
        if entry.alias.is_empty() {
            return Err((index, "ui.enter_a_shortcut_keyword".into()));
        }
        if !aliases.insert(entry.alias.to_lowercase()) {
            return Err((
                index,
                "ui.this_shortcut_keyword_is_taken_choose_another".into(),
            ));
        }
    }
    apply_additions(additions)
}

pub(super) fn add_paths(hwnd: HWND, paths: Vec<PathBuf>) {
    let entries = paths
        .iter()
        .map(|path| altrun_probe::management::from_path(path))
        .collect::<Result<Vec<_>, _>>();
    let launch_enabled = EDITOR.with(|c| c.borrow().as_ref().unwrap().launch_enabled);
    match entries {
        Ok(entries) => {
            crate::shortcut_intake::open(hwnd, entries, launch_enabled, None, save_intake)
        }
        Err(error) => status(&error, true),
    }
}

pub(super) fn add_command(hwnd: HWND, alias: String) {
    if crate::shortcut_intake::is_open() {
        return;
    }
    let launch_enabled = EDITOR.with(|c| c.borrow().as_ref().unwrap().launch_enabled);
    let entry = Entry {
        alias,
        name: String::new(),
        command: String::new(),
        frequency: 0,
        param_type: ParamType::Auto,
        id: library::new_id(),
        working_directory: String::new(),
        open_target: None,
        run_as_admin: false,
        kind: library::EntryKind::Command,
    };
    crate::shortcut_intake::open(
        hwnd,
        vec![entry],
        launch_enabled,
        Some(super::actions::test_entry),
        save_command,
    );
}

fn save_command(hwnd: HWND, additions: &[Entry]) -> Result<(), (usize, String)> {
    if super::editor::confirm_alias(hwnd, &additions[0]) {
        apply_additions(additions)
    } else {
        Err((0, String::new()))
    }
}
