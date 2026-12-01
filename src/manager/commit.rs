// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use altrun_probe::library_updates::LibraryWriter;
use std::{path::Path, sync::Mutex};

// The launcher and manager have separate window threads. Serialize the
// snapshot check, write, and publication across both of them.
static WRITE: Mutex<()> = Mutex::new(());

fn persist(
    file: &mut Snapshot,
    entries: &[Entry],
    sender: &LibraryWriter,
    launcher: usize,
) -> Result<(), String> {
    let _write = WRITE.lock().map_err(|_| "error.reopen_altrunnext")?;
    file.save(entries)?;
    sender.saved(file.entries.clone());
    unsafe { PostMessageW(launcher as HWND, UPDATED, 0, 0) };
    Ok(())
}

pub(super) fn change(
    update: impl FnOnce(&mut Vec<Entry>, &mut usize) -> Result<(), String>,
) -> Result<bool, String> {
    let changed = EDITOR.with(|editor| {
        let mut editor = editor.borrow_mut();
        let s = editor.as_mut().unwrap();
        let mut entries = s.file.entries.clone();
        let mut selected = s.selected;
        update(&mut entries, &mut selected)?;
        if entries == s.file.entries {
            return Ok::<_, String>(false);
        }
        persist(&mut s.file, &entries, &s.sender, s.parent)?;
        s.selected = selected.min(s.file.entries.len().saturating_sub(1));
        Ok(true)
    })?;
    if changed {
        status("", false);
    }
    Ok(changed)
}

pub(super) fn selected(update: impl FnOnce(&mut Entry)) -> Result<bool, String> {
    change(|entries, index| {
        if let Some(entry) = entries.get_mut(*index) {
            update(entry);
        }
        Ok(())
    })
}

pub(super) fn remove(entries: &mut Vec<Entry>, expected: &Entry) -> Result<(), String> {
    let index = entries
        .iter()
        .position(|entry| entry == expected)
        .ok_or("ui.launch_item_changed")?;
    entries.remove(index);
    Ok(())
}

pub(crate) fn remove_from_launcher(
    path: &Path,
    entry: &Entry,
    sender: &LibraryWriter,
    launcher: HWND,
) -> Result<(), String> {
    let mut file = Snapshot::open(path)?;
    let mut entries = file.entries.clone();
    remove(&mut entries, entry)?;
    persist(&mut file, &entries, sender, launcher as usize)?;
    let hwnd = WINDOW.load(Ordering::Acquire) as HWND;
    if !hwnd.is_null() {
        unsafe { PostMessageW(hwnd, RELOAD_ITEMS, 0, 0) };
    }
    Ok(())
}

pub(super) fn reload() {
    let (path, selected) = EDITOR.with(|editor| {
        let editor = editor.borrow();
        let s = editor.as_ref().unwrap();
        (s.file.path.clone(), s.file.entries.get(s.selected).cloned())
    });
    let file = match Snapshot::open(&path) {
        Ok(file) => file,
        Err(error) => {
            status(&error, true);
            return;
        }
    };
    let selection_kept = EDITOR.with(|editor| {
        let mut editor = editor.borrow_mut();
        let s = editor.as_mut().unwrap();
        let index = selected
            .as_ref()
            .and_then(|entry| index_of(&file.entries, &entry.id));
        s.selected = index.unwrap_or_else(|| s.selected.min(file.entries.len().saturating_sub(1)));
        let selection_kept = selected.as_ref() == file.entries.get(s.selected);
        s.file = file;
        selection_kept
    });
    refresh_list_rows();
    if !selection_kept {
        sync_fields();
    }
}
