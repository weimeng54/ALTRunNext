// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! Native settings pages, created only while the settings window is open.
use crate::{
    localization, theme,
    ui::{self, make_font, scaled, ui, wide},
};
use altrun_probe::{
    preferences::{Kind, Preferences, SPECS},
    state_store::TextFile,
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    ptr::null_mut,
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::*,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, SetWindowSubclass, ShellExecuteW},
        WindowsAndMessaging::*,
    },
};

mod action_layout;
mod colors;
mod commands;
mod controls;
mod pages;
mod window;
use pages::{
    choices, image_control, open_about_link, show_page, shows_in_background_mode, solid_control,
    switch_field,
};
mod form;
use form::{
    field, fields, load_form, report_language_packs, spec_index, status, sync_sound_picker, text,
};
mod hotkeys;
use hotkeys::{cancel_capture, hotkey_proc, modifier_bits, record_key, stop_capture};
mod appearance;
use appearance::{
    adjust_number, align_preview, background_image, choose_colour, choose_font_family,
    chrome_colors, extra_color, preset, refresh_font_family, refresh_style, set_colour,
    strength_label, toggle_extra_colors, update_background_mode, update_preview, update_visibility,
};
mod apply;
mod framing;

mod backup;
mod layout;
mod paint;
mod pickers;
mod preview;
mod sound;
use layout::BoxRect;
pub(crate) use layout::{ABOUT_PAGE, HOTKEYS_PAGE};
use preview::Preview;
pub(crate) use window::open;
pub const UPDATED: u32 = WM_APP + 12;
const RECORDED: u32 = WM_APP + 1;
const TAB: usize = 2301;
const STATUS: usize = 2303;
const PREVIEW: usize = 2305;
const PREVIEW_QUERY: usize = 2306;
const TITLE_CLOSE: usize = 2307;
const SEGMENT: usize = 2330;
const FONT_FAMILY: usize = 2341;
const PANEL_FONT_LABEL: usize = 2380;
const MENU_FONT_LABEL: usize = 2381;
const MENU_FONT_FAMILY: usize = 2342;
const MORE_COLORS: usize = 2343;
const IMAGE_THUMB: usize = 2344;
const STRENGTH_VALUE: usize = 2346;
const STRENGTH_LABEL: usize = 2347;
const SOLID_LABEL: usize = 2349;
const SOLID_DEFAULT: usize = 2350;
const SOLID_PICK: usize = 2354;
const STATIC_NOTIFY: u32 = 0x0100;
// Trackbar messages start at WM_USER. windows-sys omits TBM_GETPOS.
const TBM_GETPOS: u32 = WM_USER;
const FIELD: usize = 2400;
const PICK: usize = 2500;
const CLEAR: usize = 2600;
const STRENGTH_UNIT: usize = 2355;
const OWNER_STATIC: u32 = 0x0d;
const OPEN_PAGE: u32 = WM_APP + 3;
const EMAIL_LINK: usize = 2360;
const OPEN_RELEASES: usize = 2361;
const OPEN_SOURCE: usize = 2362;
const OPEN_ISSUES: usize = 2363;
const ABOUT_SECONDARY: usize = 2364;
const BACKUP_MENU: usize = 2312;
const CREATE_BACKUP: usize = 2365;
const RESTORE_BACKUP: usize = 2366;
const BACKUP_RESULT: u32 = WM_APP + 20;
const CONTACT_EMAIL: &str = "weimeng54@qq.com";
const CONTACT_URI: &str = "mailto:weimeng54@qq.com";
const PROJECT_LINKS: [(usize, &str, &str, &str); 3] = [
    (
        OPEN_RELEASES,
        "about.latest_version",
        "about.open_releases",
        "https://github.com/weimeng54/ALTRunNext/releases",
    ),
    (
        OPEN_SOURCE,
        "about.view_source",
        "about.open_repository",
        "https://github.com/weimeng54/ALTRunNext",
    ),
    (
        OPEN_ISSUES,
        "about.report_issue",
        "about.open_issues",
        "https://github.com/weimeng54/ALTRunNext/issues",
    ),
];

pub enum Change {
    Reopen(Option<usize>),
    PreviewPopupSound(String),
    Prepare(u64, Preferences, mpsc::Sender<Result<(), String>>),
    Finish(u64, bool, mpsc::Sender<()>),
    FlushHistory(mpsc::Sender<mpsc::Receiver<Result<(), String>>>),
    BeginRestore(mpsc::Sender<Result<mpsc::Receiver<Result<(), String>>, String>>),
    CancelRestore,
    FinishRestore,
    ExitForRecovery,
}

struct Page {
    name: &'static str,
    keys: &'static [&'static str],
}

const PAGES: &[Page] = &[
    Page {
        name: "ui.general",
        keys: &[
            "ShowMeWhenStart",
            "ShowTrayIcon",
            "AutoRun",
            "AddToSendTo",
            "PlayPopupNotify",
            "PopupFileName",
            "Lang",
        ],
    },
    Page {
        name: "ui.hotkeys",
        keys: &["HotKey1", "HotKey2", "LastItemHotKey"],
    },
    Page {
        name: "ui.search_and_launch",
        keys: &[
            "MatchAnywhere",
            "EnglishSearch",
            "RememberFavouratMatch",
            "NumberKey",
        ],
    },
    Page {
        name: "ui.appearance",
        keys: &[
            "Theme",
            "ShowSkin",
            "BGFileName",
            "BGStrength",
            "FormWidth",
            "RowHeight",
            "MaxRows",
            "ShowCommandLine",
            "VerticalResultDividers",
            "HorizontalResultDividers",
        ],
    },
    Page {
        name: "ui.fonts_and_colors",
        keys: &[
            "TitleFont",
            "KeywordFont",
            "ListFont",
            "MenuFont",
            "TitleColor",
            "KeywordColor",
            "ListColor",
            "UseCustomTextColor",
            "TextColor",
            "ResultDividerColor",
            "SelectionColor",
        ],
    },
    Page {
        name: "ui.window_position",
        keys: &["PositionMode", "AutoHide", "HideDelay"],
    },
    Page {
        name: "about.title",
        keys: &[],
    },
];

// Keep an open request until an editor actually handles it. The HWND may
// already be closing when the launcher posts the request.
struct WindowSlot {
    handle: usize,
    requested_page: Option<usize>,
    exiting: bool,
}

static WINDOW: std::sync::Mutex<WindowSlot> = std::sync::Mutex::new(WindowSlot {
    handle: 0,
    requested_page: None,
    exiting: false,
});
#[derive(Clone, Copy)]
struct Field {
    page: usize,
    label: HWND,
    value: HWND,
    pick: HWND,
    clear: HWND,
}

struct Editor {
    hwnd: HWND,
    tabs: HWND,
    title: HWND,
    status: HWND,
    background: HBRUSH,
    paper: HBRUSH,
    rail: HBRUSH,
    font: HFONT,
    heading_font: HFONT,
    about_font: HFONT,
    section_font: HFONT,
    small_font: HFONT,
    caption_font: HFONT,
    filename_font: HFONT,
    hotkey_font: HFONT,
    sections: Vec<(usize, HWND)>,
    extra_controls: Vec<(usize, HWND)>,
    appearance_children: Vec<HWND>,
    dpi: i32,
    page: usize,
    height: i32,
    more_colors: bool,
    original_colors: Option<colors::Snapshot>,
    preview: Preview,
    preview_controls: [HWND; 3],
    preview_font: HFONT,
    preview_paper: HBRUSH,
    preview_font_key: String,
    preview_position: Option<(i32, i32, i32, i32, i32, i32)>,
    loading_form: bool,
    chrome_colors: [u32; 5],
    saved: Preferences,
    draft: Preferences,
    fields: Vec<Field>,
    languages: Vec<(String, String)>,
    writes: apply::Writes,
    data: PathBuf,
    sender: mpsc::Sender<Change>,
    owner: usize,
}

#[derive(Clone, Copy)]
struct Capture {
    window: HWND,
    index: usize,
    hook: HHOOK,
}

thread_local! {
    static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) };
    static CAPTURE: Cell<Option<Capture>> = const { Cell::new(None) };
}

fn preview_edit_colours() -> (u32, u32) {
    EDITOR.with(|c| {
        c.borrow().as_ref().map_or_else(
            || (theme::surface(), theme::paper()),
            |s| (s.preview.input_colours.0, s.preview.input_colours.1),
        )
    })
}

const PRESETS: [(&str, &str, &str); 3] = [
    ("ui.mist_blue", "#DCE7F4", "#263B53"),
    ("ui.sage_gray", "#E0EBE7", "#253B37"),
    ("ui.lavender_gray", "#E9E4F1", "#383149"),
];

pub fn is_open() -> bool {
    WINDOW.lock().unwrap().handle != 0
}

pub(crate) fn finish_before_exit() -> bool {
    let mut slot = WINDOW.lock().unwrap();
    slot.exiting = true;
    if slot.handle > 1 {
        unsafe {
            PostMessageW(slot.handle as HWND, apply::EXIT, 0, 0);
        }
    }
    slot.handle != 0
}
