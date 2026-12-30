// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! Settings geometry in device-independent pixels, measured from the design.
pub(super) use crate::ui::geometry::{BoxRect, CAPTION, FOOTER, HEIGHT, WIDTH};

pub const RAIL: i32 = 186;
pub const NAV_WIDTH: i32 = 160;
pub const NAV_LABEL_INSET: i32 = 15;
pub const CONTENT: i32 = 214;
pub const RIGHT: i32 = 524;
pub const PREVIEW: BoxRect = BoxRect::new(RIGHT, 180, 549, 246);
pub const IMAGE_BACKGROUND: BoxRect = BoxRect::new(CONTENT, 284, 290, 274);
pub const COLORS_PAGE: usize = 4;
pub const COLOR_CARD: BoxRect = BoxRect::new(CONTENT, 469, 290, 132);
pub const COLOR_UNDO: BoxRect = BoxRect::new(CONTENT + 128, 437, COLOR_CARD.w - 128, 26);
pub const MORE_COLOURS: BoxRect = BoxRect::new(RIGHT, 437, 549, 34);
pub const THEME_SEGMENTS: BoxRect = BoxRect::new(226, 191, 266, 38);
pub const BACKGROUND_SEGMENTS: BoxRect = BoxRect::new(226, 295, 266, 38);
pub const EXTRA_COLORS: BoxRect = BoxRect::new(RIGHT, 478, 549, 161);
pub const ABOUT_PAGE: usize = 6;
pub const HOTKEYS_PAGE: usize = 1;
pub const RESULT_DIVIDERS_Y: i32 = 568;
pub const FOOTER_BUTTON_Y: i32 = HEIGHT - FOOTER + 13;
pub const FOOTER_BUTTON_HEIGHT: i32 = 37;
pub const ABOUT_PROFILE: BoxRect = BoxRect::new(CONTENT, 132, 859, 190);
pub const ABOUT_LINKS: BoxRect = BoxRect::new(CONTENT, 382, 859, 204);

pub struct Card {
    pub page: usize,
    pub title: &'static str,
    pub bounds: BoxRect,
    pub rules: &'static [i32],
}

const fn card(page: usize, title: &'static str, bounds: BoxRect, rules: &'static [i32]) -> Card {
    Card {
        page,
        title,
        bounds,
        rules,
    }
}

pub const CARDS: &[Card] = &[
    card(
        0,
        "ui.startup_and_tray",
        BoxRect::new(CONTENT, 180, 859, 131),
        &[44, 87],
    ),
    card(
        0,
        "ui.file_explorer",
        BoxRect::new(CONTENT, 357, 859, 45),
        &[],
    ),
    card(0, "ui.sound", BoxRect::new(CONTENT, 448, 422, 93), &[44]),
    card(0, "ui.language", BoxRect::new(652, 448, 421, 45), &[]),
    card(
        1,
        "ui.global_hotkeys",
        BoxRect::new(CONTENT, 180, 859, 144),
        &[48, 96],
    ),
    card(
        2,
        "ui.matching_and_input",
        BoxRect::new(CONTENT, 180, 859, 131),
        &[44, 87],
    ),
    card(
        2,
        "ui.results_and_launch",
        BoxRect::new(CONTENT, 357, 859, 45),
        &[],
    ),
    card(3, "ui.theme", BoxRect::new(CONTENT, 180, 290, 60), &[]),
    card(3, "ui.launcher_background", IMAGE_BACKGROUND, &[]),
    card(
        3,
        "ui.panel_and_results",
        BoxRect::new(RIGHT, 486, 549, 125),
        &[41, 81],
    ),
    card(
        4,
        "ui.text",
        BoxRect::new(CONTENT, 180, 290, 247),
        &[41, 82, 123, 164, 205],
    ),
    card(COLORS_PAGE, "ui.colors", COLOR_CARD, &[44, 88]),
    card(
        5,
        "ui.launcher",
        BoxRect::new(CONTENT, 180, 859, 133),
        &[44, 88],
    ),
];

pub struct Placement {
    pub bounds: BoxRect,
    pub value_width: i32,
    pub caption: &'static str,
}

pub fn field(key: &str) -> Placement {
    let (x, y, w, h, value_width, caption) = match key {
        "ShowMeWhenStart" => (215, 181, 857, 43, 0, ""),
        "ShowTrayIcon" => (215, 224, 857, 43, 0, ""),
        "AutoRun" => (215, 267, 857, 43, 0, ""),
        "AddToSendTo" => (
            215,
            358,
            857,
            43,
            0,
            "ui.add_altrunnext_to_the_send_to_menu",
        ),
        "PlayPopupNotify" => (215, 449, 420, 43, 0, ""),
        "PopupFileName" => (215, 492, 420, 48, 230, "ui.sound_file"),
        "Lang" => (653, 449, 419, 44, 192, ""),
        "HotKey1" => (215, 181, 857, 47, 233, ""),
        "HotKey2" => (215, 228, 857, 48, 233, ""),
        "LastItemHotKey" => (215, 276, 857, 47, 243, "ui.recent_launches"),
        "MatchAnywhere" => (215, 181, 857, 43, 0, "ui.enable_fuzzy_matching"),
        "EnglishSearch" => (215, 224, 857, 43, 0, ""),
        "RememberFavouratMatch" => (215, 267, 857, 43, 0, "ui.show_the_last_opened_result_first"),
        "NumberKey" => (215, 358, 857, 43, 0, "ui.use_number_keys_to_select_results"),
        "Theme" | "ShowSkin" => (0, 0, 1, 1, 1, ""),
        "BGFileName" => (227, 337, 264, 40, 222, ""),
        "BGStrength" => (226, 386, 266, 46, 266, ""),
        "FormWidth" => (525, 487, 273, 40, 78, ""),
        "MaxRows" => (799, 487, 273, 40, 78, "ui.visible_rows"),
        "RowHeight" => (525, 527, 273, 40, 78, ""),
        "ShowCommandLine" => (799, 527, 273, 40, 0, ""),
        "VerticalResultDividers" => (758, RESULT_DIVIDERS_Y, 141, 41, 0, ""),
        "HorizontalResultDividers" => (912, RESULT_DIVIDERS_Y, 151, 41, 0, ""),
        "TitleFont" => (215, 222, 288, 40, 78, "ui.title_size"),
        "KeywordFont" => (215, 263, 288, 40, 78, "ui.search_size"),
        "ListFont" => (215, 304, 288, 40, 78, "ui.result_size"),
        "MenuFont" => (215, 386, 288, 40, 78, ""),
        "UseCustomTextColor" => (215, 470, 288, 43, 0, ""),
        "TextColor" => (215, 513, 288, 43, 130, ""),
        "ResultDividerColor" => (215, 557, 288, 43, 119, ""),
        "TitleColor" => (525, 479, 547, 39, 207, ""),
        "KeywordColor" => (525, 518, 547, 40, 207, ""),
        "ListColor" => (525, 558, 547, 40, 207, ""),
        "SelectionColor" => (525, 598, 547, 40, 207, ""),
        "PositionMode" => (215, 181, 857, 43, 0, ""),
        "AutoHide" => (215, 225, 857, 43, 0, ""),
        "HideDelay" => (215, 268, 857, 44, 78, ""),
        _ => unreachable!("No layout for {key}"),
    };
    Placement {
        bounds: BoxRect::new(x, y, w, h),
        value_width,
        caption,
    }
}
