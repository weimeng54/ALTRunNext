// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! On-demand shortcut editor, isolated from the resident launcher's UI thread.
use crate::{
    theme,
    ui::{make_font, report, scaled, ui, wide},
    windows::file_picker::{drop_paths, pick_path},
};
use altrun_probe::{
    Entry,
    library::{self, OpenTarget, ParamType, Snapshot},
};
use std::{
    cell::RefCell,
    mem::zeroed,
    path::PathBuf,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

mod view;
mod window;
use view::{index_of, view_order};
use window::run;
mod controls;
use controls::sync_kind_layout;
mod editor;
use editor::{
    can_test, commit_fields, confirm, publish_selection, refresh_list, refresh_list_rows,
    select_view_row, show_selected_in_list, status, supports_parameter, sync_fields, text,
};
mod commit;
pub(crate) use commit::remove_from_launcher;
mod actions;
use actions::tool;
mod export;
mod imports;
mod intake;
use intake::{add_paths, apply_intake};
mod menu;
use crate::ui::menu_style;
use menu::popup;
mod paint;
mod repair;
mod table;
const CLASS: &str = "ALTRun.Native.ShortcutManager";
const WIDTH: i32 = crate::ui::geometry::WIDTH;
const HEIGHT: i32 = crate::ui::geometry::HEIGHT;
const RAIL: i32 = 376;
const CAPTION: i32 = crate::ui::geometry::CAPTION;
const FOOTER_TOP: i32 = HEIGHT - crate::ui::geometry::FOOTER;
const FIELD_LEFT: i32 = RAIL + 41;
const FIELD_RIGHT: i32 = WIDTH - 45;
const FIELD_WIDTH: i32 = FIELD_RIGHT - FIELD_LEFT;
const HALF_FIELD: i32 = (FIELD_WIDTH - 14) / 2;
const FORM_LEFT: i32 = RAIL + 25;
const FORM_TOP: i32 = 112;
const FORM_WIDTH: i32 = WIDTH - RAIL - 51;
const COMMAND_FORM_HEIGHT: i32 = 355;
const TABLE_TOP: i32 = 148;
const LIST_TOP: i32 = 179;
const ROW_HEIGHT: i32 = 31;
const TABLE_ROW_HEIGHT_PROP: &str = "ALTRun.TableRowHeight";

const FOCUS: u32 = WM_APP + 1;
const RESTORE_TABLE_SELECTION: u32 = WM_APP + 2;
const CLEAR_INTAKE_STATUS: usize = 2180;
const STATUS: usize = 2181;
const PREPARE_BACKUP_RESTORE: u32 = WM_APP + 17;
const RELOAD_ITEMS: u32 = WM_APP + 18;
pub const UPDATED: u32 = WM_APP + 6;
pub const GEOMETRY_CHANGED: u32 = WM_APP + 16;
#[derive(Clone, Default)]
pub struct WindowState {
    pub selected: String,
}
static WINDOW_STATE: std::sync::Mutex<WindowState> = std::sync::Mutex::new(WindowState {
    selected: String::new(),
});
pub fn configure(state: WindowState) {
    if !is_open()
        && let Ok(mut current) = WINDOW_STATE.lock()
    {
        *current = state;
    }
}
pub fn window_state() -> WindowState {
    WINDOW_STATE.lock().map(|s| s.clone()).unwrap_or_default()
}
const LIST: usize = 2101;
const ALIAS: usize = 2102;
const NAME: usize = 2103;
const COMMAND: usize = 2104;
const KIND: usize = 2105;
const FILTER: usize = 2106;
const FILTER_HINT: usize = 2107;
const PARAMETER_CHOICES: [(ParamType, &str); 3] = [
    (ParamType::Raw, "ui.pass_as_entered"),
    (ParamType::Utf8Url, "ui.utf_8_url_encoding"),
    (ParamType::AnsiUrl, "ui.legacy_encoding_windows_ansi"),
];
const ADD: usize = 2110;
const DELETE: usize = 2111;
const CLOSE: usize = 2114;
const OPEN_WITH: usize = 2115;
const OPEN_DEFAULT: usize = 2118;
const FORM_HEADING: usize = 2162;
const ALIAS_LABEL: usize = 2170;
const NAME_LABEL: usize = 2171;
const COMMAND_LABEL: usize = 2172;
const FORMAT_LABEL: usize = 2173;
const OPEN_LABEL: usize = 2174;
const CHOOSE_TARGET: usize = 2175;
const RUN_AS_ADMIN: usize = 2176;
const ASK_PARAMETER: usize = 2139;
const ADD_FILE: usize = 2120;
const ADD_FOLDER: usize = 2121;
const VALIDATE: usize = 2124;
const EXPORT: usize = 2128;
const RESTORE: usize = 2129;
const SORT_ORIGINAL: usize = 2130;
const SORT_ALIAS: usize = 2132;
const SORT_NAME: usize = 2133;
const MOVE_UP: usize = 2135;
const MOVE_DOWN: usize = 2136;
const TEST: usize = 2137;
const IMPORT_BOOKMARKS: usize = 2138;
const NOTE_LABEL: usize = 2161;
const EMPTY_HELP: usize = 2163;
const CAPTION_CLOSE: usize = 2142;
const NEW_MENU: usize = 2140;
const TOOLS_MENU: usize = 2141;
static TEST_CONTEXT: std::sync::Mutex<altrun_probe::launch::LaunchContext> =
    std::sync::Mutex::new(altrun_probe::launch::LaunchContext {
        clipboard: None,
        window_id: 0,
        window_title: String::new(),
        window_class: String::new(),
        base_directory: String::new(),
        base_is_working_directory: false,
        allow_dynamic_target: false,
    });
static TEST_ENGLISH: AtomicBool = AtomicBool::new(true);

pub fn configure_context(context: altrun_probe::launch::LaunchContext, english: bool) {
    if let Ok(mut current) = TEST_CONTEXT.lock() {
        *current = context;
    }
    TEST_ENGLISH.store(english, Ordering::Relaxed);
}
static OPEN: AtomicBool = AtomicBool::new(false);
static WINDOW: AtomicUsize = AtomicUsize::new(0);

struct Editor {
    launch_enabled: bool,
    sort: usize,
    view: Vec<usize>,
    file: Snapshot,
    selected: usize,
    loading: bool,
    refreshing_list: bool,
    laid_out_kind: Option<(Option<library::EntryKind>, bool, bool, bool)>,
    list: HWND,
    filter: HWND,
    filter_hint: HWND,
    query: String,
    alias: HWND,
    name: HWND,
    command: HWND,
    kind: HWND,
    ask_parameter: HWND,
    status: HWND,
    delete: HWND,
    font: HFONT,
    heading: HFONT,
    caption: HFONT,
    dpi: i32,
    error: bool,
    parent: usize,
    sender: altrun_probe::library_updates::LibraryWriter,
}
thread_local! { static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) }; }

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

type RestoreReply = std::sync::mpsc::Sender<Result<(), &'static str>>;
static RESTORE_REPLY: std::sync::Mutex<Option<RestoreReply>> = std::sync::Mutex::new(None);

pub(crate) fn prepare_for_restore() -> Result<(), &'static str> {
    use std::{sync::mpsc, time::Duration};

    if !is_open() {
        return Ok(());
    }
    let hwnd = WINDOW.load(Ordering::Acquire) as HWND;
    if hwnd.is_null() {
        return Err("backup.busy");
    }
    let (reply, result) = mpsc::channel();
    *RESTORE_REPLY.lock().map_err(|_| "backup.busy")? = Some(reply);
    if unsafe { PostMessageW(hwnd, PREPARE_BACKUP_RESTORE, 0, 0) } == 0 {
        if let Ok(mut slot) = RESTORE_REPLY.lock() {
            slot.take();
        }
        return Err("backup.busy");
    }
    loop {
        match result.recv_timeout(Duration::from_millis(150)) {
            Ok(result) => return result,
            Err(_) if !is_open() => {
                if let Ok(mut slot) = RESTORE_REPLY.lock() {
                    slot.take();
                }
                return Ok(());
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("backup.busy"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

fn notify(show: bool) {
    let hwnd = WINDOW.load(Ordering::Acquire);
    if hwnd != 0 {
        unsafe {
            PostMessageW(hwnd as HWND, FOCUS, usize::from(show), 0);
        }
    }
}
pub fn open(
    path: PathBuf,
    initial: Vec<Entry>,
    parent: HWND,
    sender: altrun_probe::library_updates::LibraryWriter,
    launch_enabled: bool,
    show: bool,
) {
    if OPEN.swap(true, Ordering::AcqRel) {
        notify(show);
        return;
    }
    let owner = parent as usize;
    let palette = theme::Snapshot::capture();
    let language = crate::localization::current();
    std::thread::spawn(move || {
        palette.install();
        crate::localization::install_snapshot(language);
        if let Err(error) = run(path, initial, owner, sender, launch_enabled, show) {
            crate::ui::dialogs::input::notice(
                null_mut(),
                "ui.could_not_open_the_shortcut_manager",
                &error,
            );
        }
        WINDOW.store(0, Ordering::Release);
        OPEN.store(false, Ordering::Release);
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathIntake {
    SendTo,
    Direct,
}

static INTAKE: std::sync::Mutex<Vec<(PathIntake, Vec<PathBuf>)>> =
    std::sync::Mutex::new(Vec::new());
static ACTION: std::sync::Mutex<Option<(String, u16)>> = std::sync::Mutex::new(None);
pub(crate) fn enqueue_paths(paths: Vec<PathBuf>, source: PathIntake) {
    if paths.is_empty() {
        return;
    }
    if let Ok(mut list) = INTAKE.lock() {
        if let Some((previous, pending)) = list.last_mut()
            && *previous == source
        {
            pending.extend(paths);
        } else {
            list.push((source, paths));
        }
    }
    notify(false);
}

pub(crate) fn enqueue_action(id: String, action: u16) {
    if let Ok(mut pending) = ACTION.lock() {
        *pending = Some((id, action));
    }
    notify(true);
}

// Build transient native cascading menus from the current list, never cached state.
