// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;
use crate::ui::menu_style::{Anchor, PopupStyle};
use altrun_probe::popup_sound::{BUILTINS, builtin};
use altrun_probe::preferences::DEFAULT_POPUP_SOUND;

const SOUND_KEY: &str = "PopupFileName";
const PREVIEW_SOUND: usize = 1;
const ORIGINAL: usize = 2;
const FIRST_BUILTIN: usize = 3;
const CHOOSE_FILE: usize = FIRST_BUILTIN + BUILTINS.len();

pub(super) fn load_caption(field: HWND, value: &str) {
    let label = builtin(value).map(|sound| sound.label);
    let caption = label.map_or_else(|| value.to_owned(), localization::tr);
    if text(field) != caption {
        unsafe { SetWindowTextW(field, wide(&caption).as_ptr()) };
    }
    if let Some(label) = label {
        ui::language::caption(field, label);
    }
}

pub(super) fn open_menu(hwnd: HWND, id: usize) {
    let (dpi, prefs) = EDITOR.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        (s.dpi, s.draft.clone())
    });
    let Some(mut style) = PopupStyle::with_font(dpi, &prefs.get("MenuFont")) else {
        return;
    };
    let value = prefs.get(SOUND_KEY);
    let menu = style.root();
    style.add(
        menu,
        PREVIEW_SOUND,
        "ui.sound_preview_current",
        false,
        false,
    );
    style.separator(menu);
    style.add(
        menu,
        ORIGINAL,
        "ui.sound_original",
        value.eq_ignore_ascii_case(DEFAULT_POPUP_SOUND),
        false,
    );
    for (index, sound) in BUILTINS.iter().enumerate() {
        style.add(
            menu,
            FIRST_BUILTIN + index,
            sound.label,
            sound.value == value,
            false,
        );
    }
    style.separator(menu);
    style.add(menu, CHOOSE_FILE, "ui.sound_choose_file", false, false);
    let button = unsafe { GetDlgItem(hwnd, id as i32) };
    let selection = style.track(
        hwnd,
        Anchor::Button {
            hwnd: button,
            above: false,
        },
    );
    let selected = match selection {
        PREVIEW_SOUND => {
            let (sender, owner) = EDITOR.with(|cell| {
                let state = cell.borrow();
                let s = state.as_ref().unwrap();
                (s.sender.clone(), s.owner)
            });
            if sender.send(Change::PreviewPopupSound(value)).is_ok() {
                unsafe { PostMessageW(owner as HWND, UPDATED, 0, 0) };
            }
            return;
        }
        ORIGINAL => Some(DEFAULT_POPUP_SOUND.to_owned()),
        CHOOSE_FILE => pickers::choose(hwnd, SOUND_KEY, &value),
        selection => selection
            .checked_sub(FIRST_BUILTIN)
            .and_then(|index| BUILTINS.get(index))
            .map(|sound| sound.value.to_owned()),
    };
    if let Some(value) = selected {
        let old = form::draft();
        let mut next = old.clone();
        if next.set(SOUND_KEY, &value).is_ok() && next != old {
            form::restore_fields(&old, &next);
            apply::submit(next);
        }
    }
}
