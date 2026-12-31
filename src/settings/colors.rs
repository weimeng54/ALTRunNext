// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::appearance::swatch_colour;
use super::*;
use crate::theme::{LAUNCHER_PRESETS, LauncherPreset};
use crate::ui::menu_style::{Anchor, PopupStyle};

pub(super) const UNDO: usize = 2379;
pub(super) const PRESET: usize = 2382;
pub(super) const PRESET_LABEL: usize = 2383;
const PALETTE_KEY: &str = "LauncherPalette";
const KEYS: [&str; 8] = [
    PALETTE_KEY,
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
    let Some((changed, prefs)) = EDITOR.with(|c| {
        let state = c.borrow();
        let s = state.as_ref()?;
        Some((
            s.original_colors.as_ref()?.differs(&s.draft),
            s.draft.clone(),
        ))
    }) else {
        return;
    };
    let current = LauncherPreset::read(&prefs);
    let overrides = Preferences::default();
    let customized = prefs.flag("UseCustomTextColor")
        || KEYS[3..]
            .iter()
            .any(|&key| prefs.get(key) != overrides.get(key));
    for (id, label) in [
        (
            PRESET,
            if customized {
                "ui.palette_custom"
            } else {
                current.label()
            },
        ),
        (
            PICK + spec_index("TextColor"),
            colour_label(&prefs, "TextColor"),
        ),
        (
            PICK + spec_index("ResultDividerColor"),
            colour_label(&prefs, "ResultDividerColor"),
        ),
    ] {
        let button = unsafe { GetDlgItem(hwnd, id as i32) };
        let caption = localization::tr(label);
        if text(button) != caption {
            unsafe { SetWindowTextW(button, wide(&caption).as_ptr()) };
        }
        ui::language::caption(button, label);
        unsafe { InvalidateRect(button, std::ptr::null(), 0) };
    }
    unsafe {
        let undo = GetDlgItem(hwnd, UNDO as i32);
        if (IsWindowEnabled(undo) != 0) != changed {
            if !changed && GetFocus() == undo {
                SetFocus(GetDlgItem(hwnd, PRESET as i32));
            }
            EnableWindow(undo, i32::from(changed));
        }
    }
}

fn colour_label(prefs: &Preferences, key: &str) -> &'static str {
    let customized = if key == "TextColor" {
        prefs.flag("UseCustomTextColor")
    } else {
        !prefs.get(key).is_empty()
    };
    if customized {
        "ui.palette_custom"
    } else {
        "ui.palette_follow"
    }
}

pub(super) fn draw_selector(item: &DRAWITEMSTRUCT, key: Option<&str>) {
    let (dpi, prefs, palette) = EDITOR.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        (s.dpi, s.draft.clone(), s.preview.palette)
    });
    let swatch = match key {
        Some(key) => swatch_colour(key, &prefs.get(key)),
        None => {
            let _preview = palette.enter();
            theme::selection()
        }
    };
    ui::colour_menu_button(item, dpi, swatch);
}

pub(super) fn open_menu(hwnd: HWND, id: usize, key: Option<&str>) {
    let (dpi, prefs) = EDITOR.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        (s.dpi, s.draft.clone())
    });
    let Some(mut style) = PopupStyle::with_font(dpi, &prefs.get("MenuFont")) else {
        return;
    };
    let menu = style.root();
    if let Some(key) = key {
        let follows = colour_label(&prefs, key) == "ui.palette_follow";
        style.add(menu, 1, "ui.palette_follow", follows, false);
        style.add(menu, 2, "ui.palette_pick_colour", !follows, false);
    } else {
        let selected = LauncherPreset::read(&prefs);
        for (index, preset) in LAUNCHER_PRESETS.into_iter().enumerate() {
            if matches!(preset, LauncherPreset::Garnet | LauncherPreset::Sand) {
                style.separator(menu);
            }
            style.palette(
                index + 1,
                preset.label(),
                preset == selected,
                preset.swatches(theme::is_dark()),
            );
        }
    }
    let button = unsafe { GetDlgItem(hwnd, id as i32) };
    let selected = style.track(
        hwnd,
        Anchor::Button {
            hwnd: button,
            above: false,
        },
    );
    match (key, selected) {
        (Some(key), 1) => follow_colour(key),
        (Some(key), 2) => choose_colour(hwnd, key),
        (None, selected) => {
            if let Some(preset) = selected
                .checked_sub(1)
                .and_then(|i| LAUNCHER_PRESETS.get(i))
            {
                apply_preset(*preset);
            }
        }
        _ => {}
    }
}

fn apply_preset(preset: LauncherPreset) {
    let defaults = Preferences::default();
    let old = form::draft();
    let mut next = old.clone();
    let _ = next.set(PALETTE_KEY, preset.value());
    for &key in &KEYS[1..] {
        let _ = next.set(key, &defaults.get(key));
    }
    commit(&old, next);
}

fn follow_colour(key: &str) {
    let old = form::draft();
    let mut next = old.clone();
    if key == "TextColor" {
        let _ = next.set("UseCustomTextColor", "0");
    } else {
        let _ = next.set(key, "");
    }
    commit(&old, next);
}

fn commit(previous: &Preferences, next: Preferences) {
    if previous != &next {
        form::restore_fields(previous, &next);
        apply::submit(next);
        update_preview();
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
    if restored == previous {
        sync(hwnd);
    } else {
        commit(&previous, restored);
    }
}
