// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use crate::ui::dialogs::input::{
    Report, ReportCell, confirm_with_cancel_default, select_report_row,
};
use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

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

fn matching_entries(entries: &[Entry], keys: &HashSet<String>) -> HashMap<String, Vec<Entry>> {
    let mut matches = HashMap::<String, Vec<Entry>>::new();
    for entry in entries
        .iter()
        .filter(|entry| entry.kind == library::EntryKind::Command)
    {
        let key = entry.alias.trim().to_lowercase();
        if keys.contains(&key) {
            matches.entry(key).or_default().push(entry.clone());
        }
    }
    matches
}

fn confirm_replacement<'a>(
    hwnd: HWND,
    incoming: &Entry,
    matches: &'a [Entry],
) -> Option<&'a Entry> {
    let title = "ui.add_shortcut";
    let previous = if let [only] = matches {
        only
    } else {
        let alias = incoming.alias.clone();
        let report = Report {
            summary: Rc::new(move || {
                crate::localization::message(
                    "ui.choose_shortcut_to_overwrite",
                    &[("alias", &alias)],
                )
            }),
            rows: matches
                .iter()
                .map(|entry| {
                    (
                        ReportCell::Value(entry.name.clone()),
                        ReportCell::Value(entry.command.clone()),
                    )
                })
                .collect(),
        };
        let row = select_report_row(hwnd, title, report, ["ui.name", "ui.command_label"])?;
        matches.get(row)?
    };
    let alias = incoming.alias.clone();
    let current = previous.command.clone();
    let new = incoming.command.clone();
    confirm_with_cancel_default(
        hwnd,
        title,
        move || {
            crate::localization::message(
                "ui.confirm_overwrite_shortcut",
                &[("alias", &alias), ("current", &current), ("new", &new)],
            )
        },
        "ui.overwrite",
    )
    .then_some(previous)
}

fn save_additions(hwnd: HWND, additions: &[Entry]) -> Result<(), (usize, String)> {
    let keys: Vec<_> = additions
        .iter()
        .map(|entry| entry.alias.trim().to_lowercase())
        .collect();
    let mut key_set = HashSet::new();
    for (row, key) in keys.iter().enumerate() {
        if key.is_empty() {
            return Err((row, "ui.enter_a_shortcut_keyword".into()));
        }
        if !key_set.insert(key.clone()) {
            return Err((row, "ui.duplicate_alias_in_addition".into()));
        }
    }
    library::serialize(additions).map_err(|error| (0, error))?;
    let expected =
        EDITOR.with(|c| matching_entries(&c.borrow().as_ref().unwrap().file.entries, &key_set));
    let replacements = additions
        .iter()
        .zip(&keys)
        .enumerate()
        .map(|(row, (incoming, key))| {
            expected
                .get(key)
                .map(|matches| {
                    confirm_replacement(hwnd, incoming, matches).ok_or((row, String::new()))
                })
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;

    let changed_row = |entries: &[Entry]| {
        let actual = matching_entries(entries, &key_set);
        keys.iter()
            .position(|key| actual.get(key) != expected.get(key))
    };
    let mut failed_row = 0;
    let result = commit::change(|entries, selected| {
        if let Some(row) = changed_row(entries) {
            failed_row = row;
            return Err("ui.overwrite_shortcut_changed".into());
        }
        for (row, (incoming, previous)) in additions.iter().zip(&replacements).enumerate() {
            let mut entry = incoming.clone();
            let index = if let Some(previous) = previous {
                let index =
                    index_of(entries, &previous.id).ok_or("ui.overwrite_shortcut_changed")?;
                entry.id.clone_from(&previous.id);
                entry.frequency = previous.frequency;
                entries[index] = entry;
                index
            } else {
                let index = entries.len();
                entries.push(entry);
                index
            };
            if row == 0 {
                *selected = index;
            }
        }
        Ok(())
    });
    match result {
        Ok(true) => {}
        Ok(false) => {
            let path = EDITOR.with(|c| c.borrow().as_ref().unwrap().file.path.clone());
            let latest = Snapshot::open(&path).map_err(|error| (0, error))?;
            if let Some(row) = changed_row(&latest.entries) {
                commit::reload();
                return Err((row, "ui.overwrite_shortcut_changed".into()));
            }
            if let Some(Some(previous)) = replacements.first() {
                EDITOR.with(|c| {
                    let mut state = c.borrow_mut();
                    let state = state.as_mut().unwrap();
                    if let Some(index) = index_of(&state.file.entries, &previous.id) {
                        state.selected = index;
                    }
                });
            }
        }
        Err(error) if error == "ui.launch_items_changed_on_disk" => {
            commit::reload();
            return Err((failed_row, "ui.overwrite_shortcut_changed".into()));
        }
        Err(error) => return Err((failed_row, error)),
    }
    show_selected_in_list();
    let status_key = if replacements.iter().any(Option::is_some) {
        "ui.shortcuts_saved"
    } else {
        "ui.shortcut_added"
    };
    status(status_key, false);
    Ok(())
}

pub(super) fn add_paths(hwnd: HWND, paths: Vec<PathBuf>) {
    let entries = paths
        .iter()
        .map(|path| altrun_probe::management::from_path(path))
        .collect::<Result<Vec<_>, _>>();
    let launch_enabled = EDITOR.with(|c| c.borrow().as_ref().unwrap().launch_enabled);
    match entries {
        Ok(entries) => {
            crate::shortcut_intake::open(hwnd, entries, launch_enabled, None, save_additions)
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
        save_additions,
    );
}
