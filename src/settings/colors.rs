// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) const UNDO: usize = 2379;
const KEYS: [&str; 7] = [
    "UseCustomTextColor",
    "TextColor",
    "ResultDividerColor",
    "TitleColor",
    "KeywordColor",
    "ListColor",
    "SelectionColor",
];

pub(super) struct Snapshot([String; KEYS.len()]);

impl Snapshot {
    pub(super) fn read(prefs: &Preferences) -> Self {
        Self(KEYS.map(|key| prefs.get(key)))
    }

    fn differs(&self, prefs: &Preferences) -> bool {
        KEYS.into_iter()
            .zip(&self.0)
            .any(|(key, value)| prefs.get(key) != *value)
    }
}

pub(super) fn sync(hwnd: HWND) {
    let Some(changed) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref()?;
        Some(s.original_colors.as_ref()?.differs(&s.draft))
    }) else {
        return;
    };
    unsafe {
        let undo = GetDlgItem(hwnd, UNDO as i32);
        if (IsWindowEnabled(undo) != 0) != changed {
            if !changed && GetFocus() == undo {
                SetFocus(field("UseCustomTextColor").value);
            }
            EnableWindow(undo, i32::from(changed));
        }
    }
}

pub(super) fn undo(hwnd: HWND) {
    let Some((previous, restored)) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref()?;
        let original = s.original_colors.as_ref()?;
        let mut restored = s.draft.clone();
        for (key, value) in KEYS.into_iter().zip(&original.0) {
            restored.set(key, value).ok()?;
        }
        Some((s.draft.clone(), restored))
    }) else {
        return;
    };
    if restored != previous {
        form::restore_fields(&previous, &restored);
        apply::submit(restored);
        update_preview();
    } else {
        sync(hwnd);
    }
}
