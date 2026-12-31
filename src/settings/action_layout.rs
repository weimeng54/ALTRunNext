// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

pub(super) fn place(hwnd: HWND, dpi: i32, fields: &[Field]) {
    let control = |id| unsafe { GetDlgItem(hwnd, id as i32) };
    let width = |id, base, chrome| ui::action_width(control(id), dpi, base, chrome);
    let place = |id, x, y, w, h| {
        ui::move_action(control(id), BoxRect::new(x, y, w, h), dpi);
    };
    let row = |key: &str| {
        let index = spec_index(key);
        let field = fields[index];
        let bounds = layout::field(key).bounds;
        (index, field, bounds)
    };

    for key in ["PopupFileName", "BGFileName"] {
        let (_, field, bounds) = row(key);
        let right = bounds.x + bounds.w - if key == "BGFileName" { 0 } else { 13 };
        let chrome = if key == "PopupFileName" { 40 } else { 24 };
        let button_width = ui::action_width(field.pick, dpi, 73, chrome);
        let button_x = right - button_width;
        ui::move_action(
            field.pick,
            BoxRect::new(button_x, bounds.y + (bounds.h - 34) / 2, button_width, 34),
            dpi,
        );

        let value_x = if key == "BGFileName" {
            bounds.x + 37
        } else {
            right - layout::field(key).value_width
        };
        ui::move_action(
            field.value,
            BoxRect::new(
                value_x,
                bounds.y + (bounds.h - 20) / 2,
                button_x - value_x - 10,
                20,
            ),
            dpi,
        );
    }

    let clear = width(CLEAR + spec_index("HotKey1"), 56, 24);
    for key in ["HotKey1", "HotKey2", "LastItemHotKey"] {
        let (index, _, bounds) = row(key);
        let right = bounds.x + bounds.w - 13;
        let y = bounds.y + (bounds.h - 34) / 2;
        place(CLEAR + index, right - clear, y, clear, 34);
        place(FIELD + index, right - 258, y, 250 - clear, 34);
    }

    let font_labels = width(PANEL_FONT_LABEL, 70, 0).max(width(MENU_FONT_LABEL, 70, 0));
    let font_x = 228 + (font_labels + 10).min(112);
    for (label, button, y) in [
        (PANEL_FONT_LABEL, FONT_FAMILY, 184),
        (MENU_FONT_LABEL, MENU_FONT_FAMILY, 348),
    ] {
        place(label, 228, y + 5, font_x - 232, 24);
        place(button, font_x, y, 490 - font_x, 34);
    }

    let selector_width = |button, labels: &[&str]| {
        let font = unsafe { SendMessageW(button, WM_GETFONT, 0, 0) as HFONT };
        labels
            .iter()
            .map(|label| ui::caption_width(hwnd, font, dpi, label) + 52)
            .fold(128, i32::max)
    };
    let mut preset_labels = theme::LAUNCHER_PRESETS
        .map(theme::LauncherPreset::label)
        .to_vec();
    preset_labels.push("ui.palette_custom");
    let palette_width = selector_width(control(colors::PRESET), &preset_labels);
    let right = 490;
    let label_width = |label, button_width| {
        let available = right - button_width - 228;
        ui::action_width(label, dpi, 0, 2).clamp(available - 8, available - 4)
    };
    place(
        colors::PRESET_LABEL,
        228,
        480,
        label_width(control(colors::PRESET_LABEL), palette_width),
        23,
    );
    place(
        colors::PRESET,
        right - palette_width,
        478,
        palette_width,
        27,
    );
    for key in ["TextColor", "ResultDividerColor"] {
        let (_, colour, bounds) = row(key);
        let center = bounds.y + bounds.h / 2;
        let width = selector_width(colour.pick, &["ui.palette_follow", "ui.palette_custom"]);
        ui::move_action(
            colour.label,
            BoxRect::new(228, center - 10, label_width(colour.label, width), 23),
            dpi,
        );
        ui::move_action(
            colour.pick,
            BoxRect::new(right - width, center - 13, width, 27),
            dpi,
        );
    }

    let custom = width(SOLID_PICK, 104, 34);
    let chips = (264 - custom - 4 * 6) / 4;
    for id in SOLID_DEFAULT..SOLID_PICK {
        place(
            id,
            227 + (id - SOLID_DEFAULT) as i32 * (chips + 6),
            367,
            chips,
            27,
        );
    }
    place(SOLID_PICK, 491 - custom, 367, custom, 27);

    let reset = width(framing::RESET, 100, 14);
    let undo = width(framing::UNDO, 130, 14);
    let reset = reset + (258 - reset - undo).max(0) / 2;
    place(framing::RESET, 226, 511, reset, 33);
    place(framing::UNDO, 234 + reset, 511, (258 - reset).max(undo), 33);

    for (row, (id, _, _, _)) in PROJECT_LINKS.into_iter().enumerate() {
        let w = width(id, 126, 24);
        place(
            id,
            1057 - w,
            layout::ABOUT_LINKS.y + row as i32 * 68 + 16,
            w,
            36,
        );
    }

    let close = width(2314, 85, 24);
    let close_x = 1085 - close;
    let reset_x = 17;
    let reset = width(2311, 132, 24);
    let backup_x = reset_x + reset + 8;
    let backup = width(BACKUP_MENU, 132, 40);
    let status_x = backup_x + backup + 9;
    for (id, x, w) in [
        (2311, reset_x, reset),
        (BACKUP_MENU, backup_x, backup),
        (STATUS, status_x, close_x - 8 - status_x),
        (2314, close_x, close),
    ] {
        place(
            id,
            x,
            layout::FOOTER_BUTTON_Y,
            w,
            layout::FOOTER_BUTTON_HEIGHT,
        );
    }
}
