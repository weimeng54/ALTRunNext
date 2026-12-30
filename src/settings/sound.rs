// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use crate::ui::menu_style::{Anchor, PopupStyle};
use altrun_probe::{popup_sound, preferences::DEFAULT_POPUP_SOUND};
use std::path::{Path, PathBuf};

const SOUND_KEY: &str = "PopupFileName";
const PREVIEW_SOUND: usize = 1;
const CHOOSE_DIRECTORY: usize = 2;
const DEFAULT_DIRECTORY: usize = 3;
const FIRST_FILE: usize = 4;

pub(super) fn load_caption(field: HWND, value: &str) {
    let data = EDITOR.with(|cell| cell.borrow().as_ref().unwrap().data.clone());
    let path = popup_sound::path(&data, value);
    let label = match &path {
        Some(path) => popup_sound::label(&data, path).filter(|label| *label != "ui.sound_original"),
        None => Some("ui.sound_none"),
    };
    let caption = label.map_or_else(
        || match path {
            Some(path) => path.to_string_lossy().into_owned(),
            None => String::new(),
        },
        localization::tr,
    );
    if text(field) != caption {
        unsafe { SetWindowTextW(field, wide(&caption).as_ptr()) };
    }
    if let Some(label) = label {
        ui::language::caption(field, label);
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

pub(super) fn open_menu(hwnd: HWND, id: usize) {
    let (dpi, font, data, value) = EDITOR.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        (
            s.dpi,
            s.draft.get("MenuFont"),
            s.data.clone(),
            s.draft.get(SOUND_KEY),
        )
    });
    let Some(mut style) = PopupStyle::with_font(dpi, &font) else {
        return;
    };
    let directory = popup_sound::directory(&data, &value);
    let default = popup_sound::default_directory(&data);
    let files = popup_sound::files(&directory);
    let selected = popup_sound::path(&data, &value)
        .and_then(|path| files.iter().position(|file| same_file(file, &path)));
    let menu = style.root();
    style.add(
        menu,
        PREVIEW_SOUND,
        "ui.sound_preview_current",
        false,
        selected.is_none(),
    );
    style.separator(menu);
    for (index, file) in files.iter().enumerate() {
        let id = FIRST_FILE + index;
        let checked = selected == Some(index);
        if let Some(label) = popup_sound::label(&data, file) {
            style.add(menu, id, label, checked, false);
        } else {
            style.raw_choice(
                id,
                &file.file_name().unwrap_or_default().to_string_lossy(),
                checked,
            );
        }
    }
    if !files.is_empty() {
        style.separator(menu);
    }
    style.add(
        menu,
        CHOOSE_DIRECTORY,
        "ui.sound_choose_folder",
        false,
        false,
    );
    if !same_file(&directory, &default) {
        style.add(
            menu,
            DEFAULT_DIRECTORY,
            "ui.sound_default_folder",
            false,
            false,
        );
    }
    let button = unsafe { GetDlgItem(hwnd, id as i32) };
    let selection = style.track(
        hwnd,
        Anchor::Button {
            hwnd: button,
            above: false,
        },
    );
    let next = match selection {
        PREVIEW_SOUND if selected.is_some() => {
            preview(value);
            return;
        }
        CHOOSE_DIRECTORY => crate::windows::file_picker::pick_path(hwnd, true)
            .map(|directory| choose_directory(&data, directory)),
        DEFAULT_DIRECTORY => Some(choose_directory(&data, default)),
        _ => selection
            .checked_sub(FIRST_FILE)
            .and_then(|index| files.get(index))
            .map(|file| popup_sound::setting_value(&data, file)),
    };
    if let Some(value) = next {
        let old = form::draft();
        let mut next = old.clone();
        if next.set(SOUND_KEY, &value).is_ok() && next != old {
            form::restore_fields(&old, &next);
            apply::submit(next);
        }
    }
}

fn choose_directory(data: &Path, directory: PathBuf) -> String {
    let files = popup_sound::files(&directory);
    if same_file(&directory, &popup_sound::default_directory(data))
        && files.iter().any(|file| {
            file.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case(DEFAULT_POPUP_SOUND))
        })
    {
        return DEFAULT_POPUP_SOUND.to_owned();
    }
    if let Some(file) = files.first() {
        return popup_sound::setting_value(data, file);
    }
    let mut value = popup_sound::setting_value(data, &directory);
    if value.is_empty() {
        value.push('.');
    }
    if !value.ends_with(['\\', '/']) {
        value.push(std::path::MAIN_SEPARATOR);
    }
    value
}

fn preview(value: String) {
    let (sender, owner) = EDITOR.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        (s.sender.clone(), s.owner)
    });
    if sender.send(Change::PreviewPopupSound(value)).is_ok() {
        unsafe { PostMessageW(owner as HWND, UPDATED, 0, 0) };
    }
}
