// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

#![cfg(windows)]
use std::{
    process::{Child, Command},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        Controls::*,
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{
            IsWindowEnabled, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, VK_DELETE, VK_ESCAPE,
            VK_RETURN, mouse_event,
        },
        WindowsAndMessaging::*,
    },
};
static DESKTOP: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[path = "native_snapshot/mod.rs"]
mod native_snapshot;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[track_caller]
fn wait(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "native management action timed out"
        );
        thread::sleep(Duration::from_millis(20));
    }
}
fn window(class: &str, pid: u32) -> HWND {
    unsafe {
        let mut hwnd = std::ptr::null_mut();
        loop {
            hwnd = FindWindowExW(
                std::ptr::null_mut(),
                hwnd,
                wide(class).as_ptr(),
                std::ptr::null(),
            );
            if hwnd.is_null() {
                return hwnd;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == pid {
                return hwnd;
            }
        }
    }
}

fn set(hwnd: HWND, value: &str) {
    unsafe {
        assert_ne!(
            SendMessageW(hwnd, WM_SETTEXT, 0, wide(value).as_ptr() as isize),
            0
        );
    }
}
fn read(hwnd: HWND) -> String {
    unsafe {
        let length = SendMessageW(hwnd, WM_GETTEXTLENGTH, 0, 0) as usize;
        let mut buffer = vec![0u16; length + 1];
        SendMessageW(hwnd, WM_GETTEXT, buffer.len(), buffer.as_mut_ptr() as isize);
        String::from_utf16(&buffer[..length]).unwrap()
    }
}
fn selected(list: HWND) -> isize {
    unsafe { SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) }
}

fn resize_columns(list: HWND, header: HWND, dpi: i32) {
    unsafe {
        let column_width = |column| SendMessageW(list, LVM_GETCOLUMNWIDTH, column, 0) as i32;
        let mouse = |message, button, x: i32| {
            SendMessageW(header, message, button, ((8 << 16) | x) as isize)
        };
        let first = column_width(0);
        let divider = first - 1;
        let mut origin = POINT::default();
        assert_ne!(ClientToScreen(header, &mut origin), 0);
        let point = POINT {
            x: origin.x + divider,
            y: origin.y + 8,
        };
        assert_ne!(SetCursorPos(point.x, point.y), 0);
        assert_eq!(WindowFromPoint(point), header);
        let thread = GetWindowThreadProcessId(header, std::ptr::null_mut());
        let mut gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        let deadline = Instant::now() + Duration::from_secs(2);
        while GetGUIThreadInfo(thread, &mut gui) != 0
            && gui.hwndCapture != header
            && Instant::now() < deadline
        {
            thread::sleep(Duration::from_millis(10));
        }
        let captured = gui.hwndCapture == header;
        let moved = SetCursorPos(point.x + dpi, point.y);
        if moved != 0 && captured {
            let deadline = Instant::now() + Duration::from_secs(2);
            while column_width(0) < first + dpi - 2 && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(10));
            }
        }
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        assert!(
            captured,
            "the table header must capture the mouse at the divider"
        );
        assert_ne!(moved, 0);
        wait(|| column_width(0) >= first + dpi - 2);
        wait(|| GetGUIThreadInfo(thread, &mut gui) != 0 && gui.hwndCapture != header);
        let wider = column_width(0);
        let mut scroll = SCROLLBARINFO {
            cbSize: std::mem::size_of::<SCROLLBARINFO>() as u32,
            ..Default::default()
        };
        assert_ne!(GetScrollBarInfo(list, OBJID_HSCROLL, &mut scroll), 0);
        assert_eq!(scroll.rgstate[0] & STATE_SYSTEM_INVISIBLE, 0);
        SendMessageW(list, WM_HSCROLL, SB_RIGHT as usize, 0);
        assert!(GetScrollPos(list, SB_HORZ) > 0);
        SendMessageW(list, WM_HSCROLL, SB_LEFT as usize, 0);
        assert_eq!(GetScrollPos(list, SB_HORZ), 0);

        mouse(WM_LBUTTONDBLCLK, 1, wider - 1);
        mouse(WM_LBUTTONUP, 0, wider - 1);
        assert!(column_width(0) < wider, "double-click must fit the content");
        SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, first as isize);
    }
}

fn choose_row(list: HWND, row: usize, dpi: i32) {
    // Pointer-bearing ListView messages are local-process only. Click the
    // native row via its screen coordinates to exercise selection end to end.
    unsafe {
        SendMessageW(list, LVM_ENSUREVISIBLE, row, 0);
        let header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        let mut bounds = RECT::default();
        GetWindowRect(header, &mut bounds);
        let mut point = POINT {
            x: bounds.left,
            y: bounds.bottom,
        };
        ScreenToClient(list, &mut point);
        let top = SendMessageW(list, LVM_GETTOPINDEX, 0, 0) as usize;
        let row_height = (dpi * 31 + 48) / 96;
        let y = point.y + (row - top) as i32 * row_height + row_height / 2;
        let position = ((y << 16) | 12) as isize;
        SendMessageW(list, WM_LBUTTONDOWN, 1, position);
        SendMessageW(list, WM_LBUTTONUP, 0, position);
    }
}
fn answer_confirmation(owner: HWND, pid: u32, message: u32, command: usize, key: u16) {
    unsafe {
        assert_ne!(PostMessageW(owner, message, command, 0), 0);
    }
    close_confirmation(owner, pid, key);
}

fn close_confirmation(owner: HWND, pid: u32, key: u16) {
    let mut dialog = std::ptr::null_mut();
    wait(|| {
        dialog = window("ALTRun.Native.Confirmation", pid);
        !dialog.is_null()
            && unsafe { GetWindow(dialog, GW_OWNER) == owner && IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        assert_ne!(PostMessageW(dialog, WM_KEYDOWN, key as usize, 0), 0);
    }
    wait(|| unsafe { IsWindow(dialog) == 0 });
}

#[test]
fn consecutive_delete_keys_keep_focus_in_the_manager_list() {
    let _desktop = DESKTOP.lock().unwrap_or_else(|error| error.into_inner());
    let directory = std::env::current_dir().unwrap().join("target/delete-focus");
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("shortcuts.tsv");
    let original = concat!(
        "one\tOne\tnotepad.exe\t0\n",
        "two\tTwo\tnotepad.exe\t0\n",
        "three\tThree\tnotepad.exe\t0\n",
    );
    std::fs::write(&path, original).unwrap();
    std::fs::write(
        path.with_extension("settings.ini"),
        "[Config]\nHotKey1=\nLastItemHotKey=\nShowTrayIcon=0\n",
    )
    .unwrap();
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    let process = Running(
        Command::new(exe)
            .args(["--safe-mode", "--show", "--data"])
            .arg(&path)
            .spawn()
            .unwrap(),
    );
    let pid = process.0.id();
    let mut launcher = std::ptr::null_mut();
    wait(|| {
        launcher = window("ALTRun.Native.PerformanceProbe", pid);
        !launcher.is_null() && unsafe { !GetDlgItem(launcher, 1001).is_null() }
    });
    unsafe {
        assert_ne!(PostMessageW(launcher, WM_COMMAND, 18003, 0), 0);
        let mut manager = std::ptr::null_mut();
        wait(|| {
            manager = window("ALTRun.Native.ShortcutManager", pid);
            !manager.is_null() && IsWindowVisible(manager) != 0
        });
        let list = GetDlgItem(manager, 2101);
        assert!(!list.is_null());
        let thread = GetWindowThreadProcessId(manager, std::ptr::null_mut());
        let focused = || {
            let mut info = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            assert_ne!(GetGUIThreadInfo(thread, &mut info), 0);
            info.hwndFocus
        };
        wait(|| focused() == list && SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) == 3);
        for (key, remaining) in [(VK_ESCAPE, 3), (VK_RETURN, 2), (VK_RETURN, 1)] {
            assert_ne!(PostMessageW(list, WM_KEYDOWN, VK_DELETE as usize, 0), 0);
            close_confirmation(manager, pid, key);
            wait(|| {
                IsWindowEnabled(manager) != 0
                    && SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) == remaining
            });
            wait(|| focused() == list);
            assert_eq!(selected(list), 0);
            assert_eq!(
                altrun_probe::library::Snapshot::open(&path)
                    .unwrap()
                    .entries
                    .len(),
                remaining as usize
            );
        }
    }
    let entries = altrun_probe::library::Snapshot::open(&path)
        .unwrap()
        .entries;
    assert_eq!(entries[0].alias, "three");
}

#[test]
fn management_commits_confirmed_edits_and_refreshes_resident_search() {
    let _desktop = DESKTOP.lock().unwrap_or_else(|error| error.into_inner());
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::current_dir()
        .unwrap()
        .join(format!("target/manager-fixture-{stamp}.tsv"));
    let original = "web\t网页搜索\thttps://example.com/?q={%p}\t2\tutf8_query\nnp\t记事本\tnotepad.exe\t7\tauto\n";
    std::fs::write(&path, original).unwrap();
    let stem = path.file_stem().unwrap().to_str().unwrap();
    std::fs::write(
        path.with_file_name(format!("{stem}.settings.ini")),
        "[Config]\nManWinWidth=500\nManWinHeight=360\n",
    )
    .unwrap();
    std::fs::write(
        path.with_file_name(format!("{stem}.state.tsv")),
        "W\tmanager\t10\t10\t600\t430\n",
    )
    .unwrap();
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    let child = Running(
        Command::new(exe)
            .arg("--show")
            .arg("--data")
            .arg(&path)
            .spawn()
            .unwrap(),
    );
    let pid = child.0.id();
    let mut root = std::ptr::null_mut();
    wait(|| {
        root = window("ALTRun.Native.PerformanceProbe", pid);
        !root.is_null() && unsafe { !GetDlgItem(root, 1001).is_null() }
    });
    unsafe {
        SendMessageW(root, WM_COMMAND, 18003, 0);
    }
    let mut manager = std::ptr::null_mut();
    wait(|| {
        manager = window("ALTRun.Native.ShortcutManager", pid);
        !manager.is_null()
            && unsafe { IsWindowVisible(manager) != 0 && !GetDlgItem(manager, 2102).is_null() }
    });
    unsafe {
        // In-window toolbar and the command form stay available at the shared size.
        assert!(GetMenu(manager).is_null());
        let style = GetWindowLongW(manager, GWL_STYLE) as u32;
        assert_eq!(style & WS_THICKFRAME, 0);
        assert_ne!(style & WS_CLIPCHILDREN, 0);
        let mut monitor = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..std::mem::zeroed()
        };
        assert_ne!(
            GetMonitorInfoW(
                MonitorFromWindow(manager, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            ),
            0
        );
        let work = monitor.rcWork;
        let dpi = (GetDpiForWindow(manager).max(96) as i32)
            .min((work.right - work.left - 48) * 96 / 1102)
            .min((work.bottom - work.top - 80) * 96 / 721)
            .max(48);
        let mut client = RECT::default();
        GetClientRect(manager, &mut client);
        assert_eq!(
            (client.right, client.bottom),
            ((1102 * dpi + 48) / 96, (721 * dpi + 48) / 96),
            "stale size from the profile must not shrink the editor"
        );
        assert_ne!(IsWindowVisible(GetDlgItem(manager, 2140)), 0);
        assert_ne!(IsWindowVisible(GetDlgItem(manager, 2141)), 0);
        let mut heading = RECT::default();
        assert_ne!(GetWindowRect(GetDlgItem(manager, 2162), &mut heading), 0);
        let mut origin = POINT::default();
        ClientToScreen(manager, &mut origin);
        assert_eq!(heading.left - origin.x, (401 * dpi + 48) / 96);
        assert_eq!(heading.top - origin.y, (60 * dpi + 48) / 96);
        assert!(heading.bottom - origin.y < (112 * dpi + 48) / 96);
        let editor_list = GetDlgItem(manager, 2101);
        let header = SendMessageW(editor_list, LVM_GETHEADER, 0, 0) as HWND;
        assert!(
            !header.is_null(),
            "the editor must expose a native table header"
        );
        assert!(SendMessageW(editor_list, LVM_GETCOLUMNWIDTH, 0, 0) > 0);
        assert!(SendMessageW(editor_list, LVM_GETCOLUMNWIDTH, 1, 0) > 0);
        resize_columns(editor_list, header, dpi);
        assert!(GetDlgItem(manager, 2113).is_null());
        let alias = GetDlgItem(manager, 2102);
        let parameter_type = GetDlgItem(manager, 2105);
        let ask_parameter = GetDlgItem(manager, 2139);
        assert!(GetDlgItem(manager, 2116).is_null());
        assert_eq!(SendMessageW(parameter_type, CB_GETCOUNT, 0, 0), 3);
        let select_row = |row| choose_row(editor_list, row, dpi);
        select_row(0);
        assert_eq!(read(alias), "web");
        assert_ne!(IsWindowVisible(parameter_type), 0);
        assert_eq!(SendMessageW(parameter_type, CB_GETCURSEL, 0, 0), 1);
        SendMessageW(ask_parameter, BM_CLICK, 0, 0);
        assert_eq!(SendMessageW(ask_parameter, BM_GETCHECK, 0, 0), 1);
        SendMessageW(manager, WM_COMMAND, 2132, 0);
        assert_eq!(selected(editor_list), 1);
        assert_eq!(read(alias), "web");
        SendMessageW(manager, WM_COMMAND, 2135, 0);
        assert_eq!(selected(editor_list), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        select_row(0);
        assert_eq!(read(alias), "np");
        let commit = |field| {
            SendMessageW(
                manager,
                WM_COMMAND,
                (EN_KILLFOCUS as usize) << 16 | GetDlgCtrlID(field) as usize,
                field as LPARAM,
            );
        };
        set(alias, "zzz");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
        commit(alias);
        assert_eq!(selected(editor_list), 1);
        assert_eq!(read(alias), "zzz");
        SendMessageW(manager, WM_COMMAND, 2130, 0);
        assert_eq!(selected(editor_list), 1);
        let command = GetDlgItem(manager, 2104);
        set(command, "notepad.exe {%p}");
        commit(command);
        assert_ne!(IsWindowVisible(parameter_type), 0);
        assert_eq!(SendMessageW(parameter_type, CB_GETCURSEL, 0, 0), 0);
        set(command, "notepad.exe");
        commit(command);
        assert_eq!(IsWindowVisible(parameter_type), 0);
        set(command, "");
        commit(command);
        assert_eq!(read(command), "notepad.exe");

        let name = GetDlgItem(manager, 2103);
        set(alias, "new");
        commit(alias);
        set(name, "修改后的中文名称");
        commit(name);
        let saved = altrun_probe::library::Snapshot::open(&path).unwrap();
        assert_eq!(saved.entries[0].alias, "web");
        assert_eq!(saved.entries[1].alias, "new");
        assert_eq!(saved.entries[1].name, "修改后的中文名称");
        assert_eq!(saved.entries[1].param_type.name(), "auto");
        assert!(!path.with_extension("tsv.bak").exists());
        let edit = GetDlgItem(root, 1001);
        let list = GetDlgItem(root, 1002);
        set(edit, "new");
        wait(|| SendMessageW(list, LB_GETCOUNT, 0, 0) == 1);

        for accept in [false, true] {
            PostMessageW(manager, WM_COMMAND, 2110, 0);
            let mut dialog = std::ptr::null_mut();
            wait(|| {
                dialog = window("ALTRun.Native.AddShortcut", pid);
                !dialog.is_null() && IsWindowVisible(dialog) != 0
            });
            assert!(read(GetDlgItem(dialog, 3101)).is_empty());
            assert!(read(GetDlgItem(dialog, 3103)).is_empty());
            native_snapshot::save(dialog, "manager-add-command");
            set(GetDlgItem(dialog, 3101), "added");
            set(GetDlgItem(dialog, 3102), "新添加的快捷项");
            set(GetDlgItem(dialog, 3103), "https://example.com/?q={%p}");
            assert_eq!(
                altrun_probe::library::Snapshot::open(&path)
                    .unwrap()
                    .entries
                    .len(),
                2
            );
            SendMessageW(dialog, WM_COMMAND, if accept { 1 } else { 2 }, 0);
            wait(|| IsWindow(dialog) == 0 && IsWindowEnabled(manager) != 0);
        }
        assert_eq!(
            altrun_probe::library::Snapshot::open(&path)
                .unwrap()
                .entries
                .len(),
            3
        );
        assert_ne!(IsWindowVisible(parameter_type), 0);
        assert_eq!(SendMessageW(parameter_type, CB_GETCURSEL, 0, 0), 0);
        set(edit, "added");
        wait(|| SendMessageW(list, LB_GETCOUNT, 0, 0) == 1);
        native_snapshot::save(manager, "manager");
        let mut bounds: RECT = std::mem::zeroed();
        GetWindowRect(manager, &mut bounds);
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of_val(&monitor) as u32;
        assert_ne!(
            GetMonitorInfoW(
                MonitorFromWindow(manager, MONITOR_DEFAULTTONEAREST),
                &mut monitor
            ),
            0
        );
        assert!(
            bounds.left >= monitor.rcWork.left
                && bounds.right <= monitor.rcWork.right
                && bounds.top >= monitor.rcWork.top
                && bounds.bottom <= monitor.rcWork.bottom,
            "manager controls must fit the work area"
        );
        answer_confirmation(manager, pid, WM_COMMAND, 2111, VK_ESCAPE);
        assert_eq!(
            SendMessageW(GetDlgItem(manager, 2101), LVM_GETITEMCOUNT, 0, 0),
            3
        );
        answer_confirmation(manager, pid, WM_COMMAND, 2111, VK_RETURN);
        assert_eq!(
            SendMessageW(GetDlgItem(manager, 2101), LVM_GETITEMCOUNT, 0, 0),
            2
        );
        assert_eq!(
            altrun_probe::library::Snapshot::open(&path)
                .unwrap()
                .entries
                .len(),
            2
        );
        wait(|| SendMessageW(list, LB_GETCOUNT, 0, 0) == 0);
        let name = GetDlgItem(manager, 2103);
        set(name, "Committed on close");
        SendMessageW(manager, WM_COMMAND, 2114, 0);
        wait(|| IsWindow(manager) == 0);
        let snapshot = altrun_probe::library::Snapshot::open(&path).unwrap();
        assert!(
            snapshot
                .entries
                .iter()
                .any(|entry| entry.name == "Committed on close")
        );
        SendMessageW(root, WM_COMMAND, 18003, 0);
        wait(|| {
            manager = window("ALTRun.Native.ShortcutManager", pid);
            !manager.is_null() && IsWindowVisible(manager) != 0
        });
        assert_eq!(
            SendMessageW(GetDlgItem(manager, 2101), LVM_GETITEMCOUNT, 0, 0),
            2
        );
        SendMessageW(manager, WM_COMMAND, 2114, 0);
        wait(|| IsWindow(manager) == 0);
    }
}

#[test]
fn shortcut_table_preserves_theme_and_selection_when_resized() {
    let _desktop = DESKTOP.lock().unwrap_or_else(|error| error.into_inner());
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    for (theme, scale, header_color) in [("light", "100", 0xffffff), ("dark", "150", 0x322922)] {
        let data = std::env::current_dir()
            .unwrap()
            .join(format!("target/manager-table-{theme}.tsv"));
        let mut shortcuts =
            String::from("codex-plus-plus-manager\t快捷项管理工具\tnotepad.exe\t0\n");
        for row in 1..24 {
            shortcuts.push_str(&format!(
                "example-{row:02}\t示例快捷项 {row:02}\tnotepad.exe\t0\n"
            ));
        }
        std::fs::write(&data, &shortcuts).unwrap();
        std::fs::write(
            data.with_extension("settings.ini"),
            format!("[GUI]\nLang=zh-Hans\nTheme={theme}\n"),
        )
        .unwrap();
        let child = Running(
            Command::new(&exe)
                .args(["--show", "--safe-mode", "--ui-scale", scale, "--data"])
                .arg(&data)
                .spawn()
                .unwrap(),
        );
        let pid = child.0.id();
        let mut launcher = std::ptr::null_mut();
        let mut manager = std::ptr::null_mut();
        wait(|| {
            launcher = window("ALTRun.Native.PerformanceProbe", pid);
            !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
        });
        unsafe {
            SendMessageW(launcher, WM_COMMAND, 18003, 0);
            wait(|| {
                manager = window("ALTRun.Native.ShortcutManager", pid);
                !manager.is_null() && IsWindowVisible(manager) != 0
            });
            let list = GetDlgItem(manager, 2101);
            let header = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
            let alias = GetDlgItem(manager, 2102);
            assert_eq!(selected(list), 0);
            assert_eq!(read(alias), "codex-plus-plus-manager");
            assert!(GetDlgItem(manager, 2113).is_null());
            let width = SendMessageW(list, LVM_GETCOLUMNWIDTH, 0, 0);
            assert_ne!(SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, width + 460), 0);
            for (id, axis) in [(2164, SB_VERT), (2165, SB_HORZ)] {
                let gutter = GetDlgItem(manager, id);
                wait(|| IsWindowVisible(gutter) != 0);
                let mut bounds = RECT::default();
                GetClientRect(gutter, &mut bounds);
                let (x, y) = if axis == SB_VERT {
                    (1, bounds.bottom - 2)
                } else {
                    (bounds.right - bounds.bottom, 1)
                };
                let point = ((y << 16) | x) as LPARAM;
                SendMessageW(gutter, WM_LBUTTONDOWN, 1, point);
                let mut info = SCROLLINFO {
                    cbSize: size_of::<SCROLLINFO>() as u32,
                    fMask: SIF_POS,
                    ..Default::default()
                };
                assert_ne!(GetScrollInfo(list, axis, &mut info), 0);
                SendMessageW(gutter, WM_LBUTTONUP, 0, point);
                assert!(
                    info.nPos > 0,
                    "the styled gutter must scroll the report on axis {axis} at {theme} {scale}%"
                );
            }
            SendMessageW(list, LVM_SCROLL, (-460_i32) as usize, 0);
            SendMessageW(list, LVM_ENSUREVISIBLE, 0, 0);
            native_snapshot::save(manager, &format!("manager-table-{theme}-{scale}"));
            let dc = GetDC(header);
            let color = GetPixel(dc, 4, 4);
            ReleaseDC(header, dc);
            assert_eq!(color, header_color, "the header must use the manager theme");
            assert_eq!(selected(list), 0);
            assert_eq!(read(alias), "codex-plus-plus-manager");
            assert!(GetDlgItem(manager, 2113).is_null());
            assert_eq!(std::fs::read_to_string(data).unwrap(), shortcuts);
            SendMessageW(manager, WM_COMMAND, 2114, 0);
            wait(|| IsWindow(manager) == 0);
        }
    }
}

#[test]
fn edit_command_targets_the_selected_id_after_an_immediate_edit() {
    let _desktop = DESKTOP.lock().unwrap_or_else(|error| error.into_inner());
    let data = std::env::current_dir()
        .unwrap()
        .join("target/edit-command-fixture.tsv");
    let original = "same\tExample\tnotepad.exe\t0\nsame\tExample\tcalc.exe\t0\n";
    std::fs::write(&data, original).unwrap();
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    let child = Running(
        Command::new(exe)
            .args(["--show", "--safe-mode", "--data"])
            .arg(&data)
            .spawn()
            .unwrap(),
    );
    let pid = child.0.id();
    let mut launcher = std::ptr::null_mut();
    wait(|| {
        launcher = window("ALTRun.Native.PerformanceProbe", pid);
        !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
    });
    unsafe {
        SendMessageW(launcher, WM_COMMAND, 18003, 0);
        let mut manager = std::ptr::null_mut();
        wait(|| {
            manager = window("ALTRun.Native.ShortcutManager", pid);
            !manager.is_null() && IsWindowVisible(manager) != 0
        });
        let command = GetDlgItem(manager, 2104);
        assert_eq!(read(command), "notepad.exe");
        set(command, "notepad.exe --updated");
        SendMessageW(
            manager,
            WM_COMMAND,
            (EN_KILLFOCUS as usize) << 16 | 2104,
            command as LPARAM,
        );
        // Reopen the launcher, select the second of two identical aliases,
        // and dispatch the command used by its context menu.
        SendMessageW(launcher, WM_COMMAND, 18012, 0);
        let edit = GetDlgItem(launcher, 1001);
        SendMessageW(edit, WM_KEYDOWN, 0x28, 0);
        SendMessageW(launcher, WM_COMMAND, 18013, 0);
        wait(|| read(command) == "calc.exe");
        assert_eq!(selected(GetDlgItem(manager, 2101)), 1);
        assert!(GetDlgItem(manager, 2113).is_null());
        let mut gui = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let thread = GetWindowThreadProcessId(manager, std::ptr::null_mut());
        wait(|| GetGUIThreadInfo(thread, &mut gui) != 0 && gui.hwndFocus == command);
        SendMessageW(launcher, WM_COMMAND, 18012, 0);
        SendMessageW(edit, WM_KEYDOWN, 0x71, 0);
        wait(|| read(command) == "notepad.exe --updated");
        wait(|| GetGUIThreadInfo(thread, &mut gui) != 0 && gui.hwndFocus == command);
        set(command, "notepad.exe --enter");
        PostMessageW(command, WM_KEYDOWN, VK_RETURN as usize, 0);
        wait(|| {
            altrun_probe::library::Snapshot::open(&data).is_ok_and(|snapshot| {
                snapshot.entries[0].command == "notepad.exe --enter"
                    && snapshot.entries[1].command == "calc.exe"
            })
        });
    }
}
