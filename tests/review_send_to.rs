// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

#![cfg(windows)]
mod native_snapshot;
mod review_native_support;
use altrun_probe::library::{OpenTarget, Snapshot};
use review_native_support::*;
use std::{os::windows::fs::OpenOptionsExt, process::Command};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::*,
    UI::{
        Controls::LVM_GETITEMCOUNT,
        Input::KeyboardAndMouse::{IsWindowEnabled, VK_DELETE, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::*,
    },
};

fn assert_surface(dialog: windows_sys::Win32::Foundation::HWND, expected: u32) {
    unsafe {
        RedrawWindow(
            dialog,
            std::ptr::null(),
            std::ptr::null_mut(),
            RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        );
        let status = GetDlgItem(dialog, 3108);
        let dc = GetDC(status);
        let actual = GetPixel(dc, 4, 4);
        ReleaseDC(status, dc);
        let mut position = POINT { x: 0, y: 4 };
        assert_ne!(ClientToScreen(status, &mut position), 0);
        assert_ne!(ScreenToClient(dialog, &mut position), 0);
        // The uncovered strip immediately left of the label is painted by
        // the form. Check both the dialog role and the seam on the real window.
        let dc = GetDC(dialog);
        let form = GetPixel(dc, position.x - 2, position.y);
        ReleaseDC(dialog, dc);
        assert_eq!(form, expected, "the form must use the dialog surface");
        assert_eq!(actual, form, "the empty status area must match the form");
    }
}

fn send_to(exe: &std::ffi::OsStr, data: &std::path::Path, paths: &[&std::path::Path]) {
    let mut process = Running(
        Command::new(exe)
            .arg("--data")
            .arg(data)
            .arg("--add")
            .args(paths)
            .spawn()
            .unwrap(),
    );
    wait(|| process.0.try_wait().unwrap().is_some());
    assert!(process.0.wait().unwrap().success());
}

fn confirmation(pid: u32) -> HWND {
    let mut prompt = std::ptr::null_mut();
    unsafe {
        wait(|| {
            prompt = window("ALTRun.Native.Confirmation", pid);
            !prompt.is_null() && IsWindowVisible(prompt) != 0
        });
    }
    prompt
}

fn overwrite_prompt(intake: HWND, pid: u32) -> HWND {
    unsafe { assert_ne!(PostMessageW(intake, WM_COMMAND, 1, 0), 0) };
    confirmation(pid)
}

#[test]
fn send_to_add_dialog_confirms_overwrite_before_saving_a_batch() {
    let root = std::env::current_dir()
        .unwrap()
        .join("target")
        .join("send-to-ui");
    std::fs::create_dir_all(&root).unwrap();
    let data = root.join("shortcuts.tsv");
    let original = concat!(
        "已有\tExisting\tnotepad.exe\t0\n",
        "pair\tFirst\tfirst.exe\t11\n",
        "PAIR\tSecond\tsecond.exe\t23\n"
    );
    std::fs::write(&data, original).unwrap();
    let settings = data.with_extension("settings.ini");
    std::fs::write(&settings, "[GUI]\nLang=zh-Hans\nTheme=light\n").unwrap();
    let file = root.join("已有.txt");
    let folder = root.join("资料 文件夹");
    std::fs::write(&file, "fixture").unwrap();
    std::fs::create_dir_all(&folder).unwrap();
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    let process = Running(
        Command::new(&exe)
            .args(["--show", "--safe-mode", "--ui-scale", "150", "--data"])
            .arg(&data)
            .spawn()
            .unwrap(),
    );
    wait(|| {
        let launcher = window("ALTRun.Native.PerformanceProbe", process.0.id());
        !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
    });
    send_to(&exe, &data, &[&file, &folder]);
    let mut dialog = std::ptr::null_mut();
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", process.0.id());
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    native_snapshot::save(dialog, "send-to-light");
    assert_surface(dialog, 250 | (251 << 8) | (253 << 16));
    check_edit_selection(dialog, 3103);
    unsafe {
        assert_eq!(text(GetDlgItem(dialog, 3107)), "测试打开");
        assert_eq!(text(GetDlgItem(dialog, 3103)), file.to_str().unwrap());
        let rows = GetDlgItem(dialog, 3104);
        assert_eq!(SendMessageW(rows, LB_GETCOUNT, 0, 0), 2);
        select_row(dialog, rows, 1);
        set(GetDlgItem(dialog, 3101), "已有");
        command(dialog, 1);
        assert!(text(GetDlgItem(dialog, 3108)).contains("本次添加"));
        assert_eq!(std::fs::read_to_string(&data).unwrap(), original);
        set(GetDlgItem(dialog, 3101), "资料 文件夹");
        select_row(dialog, rows, 0);
        let prompt = overwrite_prompt(dialog, process.0.id());
        assert_eq!(text(GetDlgItem(prompt, 1)), "覆盖");
        assert!(text(GetDlgItem(prompt, 10)).contains("已有"));
        assert_eq!(std::fs::read_to_string(&data).unwrap(), original);
        PostMessageW(prompt, WM_KEYDOWN, VK_RETURN as usize, 0);
        wait(|| IsWindow(prompt) == 0 && IsWindowEnabled(dialog) != 0);
        assert_eq!(std::fs::read_to_string(&data).unwrap(), original);
        assert_eq!(text(GetDlgItem(dialog, 3101)), "已有");
        set(GetDlgItem(dialog, 3101), "notes");
        assert_ne!(PostMessageW(dialog, WM_KEYDOWN, VK_RETURN as usize, 0), 0);
        wait(|| IsWindow(dialog) == 0);
    }
    let entries = Snapshot::open(&data).unwrap().entries;
    assert_eq!(entries.len(), 5);
    assert_eq!(entries[3].alias, "notes");
    assert_eq!(entries[3].command, file.to_str().unwrap());
    assert_eq!(entries[3].open_target, Some(OpenTarget::Document(None)));
    assert_eq!(entries[4].command, folder.to_str().unwrap());
    assert_eq!(entries[4].open_target, Some(OpenTarget::Path));

    let pid = process.0.id();
    let launcher = window("ALTRun.Native.PerformanceProbe", pid);
    command(launcher, 18003);
    let mut manager = std::ptr::null_mut();
    wait(|| {
        manager = window("ALTRun.Native.ShortcutManager", pid);
        !manager.is_null() && unsafe { IsWindowVisible(manager) != 0 }
    });
    unsafe {
        let status = GetDlgItem(manager, 2199);
        assert!(!status.is_null());
        assert!(text(status).is_empty());
        command(manager, 2114);
        wait(|| IsWindow(manager) == 0);
    }

    let executable = root.join("Actual Program.exe");
    std::fs::copy(altrun_probe::safe_notepad_path().unwrap(), &executable).unwrap();
    let link = root.join("Different Shortcut.lnk");
    let document = root.join("Actual Document.txt");
    let document_link = root.join("Document Shortcut.lnk");
    std::fs::write(&document, "fixture").unwrap();
    let setup = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", concat!(
            "$ErrorActionPreference='Stop';$s=New-Object -ComObject WScript.Shell;",
            "$l=$s.CreateShortcut($env:ALTRUN_TEST_LINK);$l.TargetPath=$env:ALTRUN_TEST_TARGET;",
            "$l.Arguments=$env:ALTRUN_TEST_ARGUMENTS;$l.Save();",
            "$l=$s.CreateShortcut($env:ALTRUN_TEST_DOCUMENT_LINK);",
            "$l.TargetPath=$env:ALTRUN_TEST_DOCUMENT;$l.Save()"
        )])
        .env("ALTRUN_TEST_LINK", &link)
        .env("ALTRUN_TEST_TARGET", &executable)
        .env("ALTRUN_TEST_DOCUMENT_LINK", &document_link)
        .env("ALTRUN_TEST_DOCUMENT", &document)
        .env("ALTRUN_TEST_ARGUMENTS", "--name \"two words\" %p")
        .status()
        .unwrap();
    assert!(setup.success());
    std::fs::write(&settings, "[GUI]\nLang=zh-Hans\nTheme=dark\n").unwrap();
    send_to(&exe, &data, &[&link, &document_link]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", process.0.id());
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        assert_eq!(text(GetDlgItem(dialog, 3101)), "Actual Program");
        assert_eq!(text(GetDlgItem(dialog, 3102)), "Actual Program");
        assert_eq!(text(GetDlgItem(dialog, 3103)), executable.to_str().unwrap());
        assert_eq!(IsWindowVisible(GetDlgItem(dialog, 3105)), 0);
        assert_surface(dialog, 32 | (38 << 8) | (46 << 16));
        check_edit_selection(dialog, 3103);
        native_snapshot::save(dialog, "send-to-dark-link");
        let admin = GetDlgItem(dialog, 3111);
        assert_eq!(SendMessageW(admin, BM_GETCHECK, 0, 0), 0);
        SendMessageW(admin, BM_SETCHECK, 1, 0);
        command(dialog, 3111);
        let list = GetDlgItem(dialog, 3104);
        SendMessageW(list, LB_SETCURSEL, 1, 0);
        SendMessageW(
            dialog,
            WM_COMMAND,
            3104 | ((LBN_SELCHANGE as usize) << 16),
            list as isize,
        );
        assert_eq!(text(GetDlgItem(dialog, 3101)), "Actual Document");
        assert_eq!(text(GetDlgItem(dialog, 3102)), "Actual Document.txt");
        assert_eq!(text(GetDlgItem(dialog, 3103)), document.to_str().unwrap());
        assert_ne!(IsWindowVisible(GetDlgItem(dialog, 3105)), 0);
        assert_eq!(SendMessageW(admin, BM_GETCHECK, 0, 0), 0);
        command(dialog, 1);
    }
    wait(|| unsafe { IsWindow(dialog) == 0 });
    let entries = Snapshot::open(&data).unwrap().entries;
    let (request, _, _) =
        altrun_probe::launch::resolve_entry(&entries[5], None, &Default::default()).unwrap();
    assert_eq!(request.file, executable.to_str().unwrap());
    assert_eq!(request.parameters, "--name \"two words\" %p");
    assert!(entries[5].run_as_admin);
    assert!(!entries[6].run_as_admin);
    assert_eq!(entries[6].command, document.to_str().unwrap());
    let pid = process.0.id();
    let replacement = root.join("New Target.txt");
    std::fs::write(&replacement, "fixture").unwrap();
    send_to(&exe, &data, &[&replacement]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", pid);
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        set(GetDlgItem(dialog, 3101), " pair ");
        let choice = overwrite_prompt(dialog, pid);
        let rows = GetDlgItem(choice, 11);
        assert_eq!(SendMessageW(rows, LB_GETCOUNT, 0, 0), 2);
        assert_eq!(IsWindowEnabled(GetDlgItem(choice, 1)), 0);
        SendMessageW(rows, LB_SETCURSEL, 1, 0);
        SendMessageW(
            choice,
            WM_COMMAND,
            11 | ((LBN_SELCHANGE as usize) << 16),
            rows as isize,
        );
        command(choice, 1);
        wait(|| IsWindow(choice) == 0);
        let details = confirmation(pid);
        assert_eq!(text(GetDlgItem(details, 21)), "second.exe");
        assert_eq!(text(GetDlgItem(details, 23)), replacement.to_str().unwrap());
        native_snapshot::save(details, "send-to-overwrite-dark");
        command(details, 1);
        wait(|| IsWindow(dialog) == 0);
    }
    let after = Snapshot::open(&data).unwrap().entries;
    assert_eq!(after.len(), entries.len());
    assert_eq!(after[1], entries[1]);
    assert_eq!(after[2].id, entries[2].id);
    assert_eq!(after[2].frequency, 23);
    assert_eq!(after[2].command, replacement.to_str().unwrap());

    send_to(&exe, &data, &[&replacement]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", pid);
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        set(GetDlgItem(dialog, 3101), "notes");
        let details = overwrite_prompt(dialog, pid);
        let mut external = Snapshot::open(&data).unwrap();
        let mut changed = external.entries.clone();
        changed[3].command = document.to_str().unwrap().to_owned();
        external.save(&changed).unwrap();
        command(details, 1);
        wait(|| text(GetDlgItem(dialog, 3108)).contains("已变更"));
        assert_eq!(text(GetDlgItem(dialog, 3101)), "notes");
        assert_eq!(Snapshot::open(&data).unwrap().entries, changed);
        let retry = overwrite_prompt(dialog, pid);
        assert_eq!(text(GetDlgItem(retry, 21)), document.to_str().unwrap());
        command(retry, 1);
        wait(|| IsWindow(dialog) == 0);
    }
    let saved = Snapshot::open(&data).unwrap().entries;
    assert_eq!(saved[3].id, after[3].id);
    assert_eq!(saved[3].command, replacement.to_str().unwrap());

    let unchanged = std::fs::read(&data).unwrap();
    let new_file = root.join("Not Yet Saved.txt");
    std::fs::write(&new_file, "fixture").unwrap();
    send_to(&exe, &data, &[&document]);
    send_to(&exe, &data, &[&document, &new_file]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", pid);
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        assert_eq!(text(GetDlgItem(dialog, 3103)), new_file.to_str().unwrap());
        assert!(GetDlgItem(dialog, 3104).is_null());
        command(dialog, 2);
        wait(|| IsWindow(dialog) == 0);
    }
    assert_eq!(std::fs::read(&data).unwrap(), unchanged);

    send_to(&exe, &data, &[&replacement]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", pid);
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        set(GetDlgItem(dialog, 3101), " PAIR ");
        assert_ne!(PostMessageW(dialog, WM_COMMAND, 1, 0), 0);
        wait(|| IsWindow(dialog) == 0);
        assert!(window("ALTRun.Native.Confirmation", pid).is_null());
    }
    assert_eq!(std::fs::read(&data).unwrap(), unchanged);

    send_to(&exe, &data, &[&file]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", pid);
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    unsafe {
        set(GetDlgItem(dialog, 3101), "notes");
        let details = overwrite_prompt(dialog, pid);
        let locked = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1) // Allow reads while preventing replacement of the saved file.
            .open(&data)
            .unwrap();
        command(details, 1);
        wait(|| !text(GetDlgItem(dialog, 3108)).is_empty());
        assert_eq!(Snapshot::open(&data).unwrap().entries, saved);
        assert_eq!(text(GetDlgItem(dialog, 3101)), "notes");
        drop(locked);
        PostMessageW(dialog, WM_KEYDOWN, VK_ESCAPE as usize, 0);
        wait(|| IsWindow(dialog) == 0);
    }
    let manager = window("ALTRun.Native.ShortcutManager", pid);
    let launcher = window("ALTRun.Native.PerformanceProbe", pid);
    assert!(!manager.is_null());
    unsafe {
        assert_eq!(IsWindowVisible(manager), 0);
        command(launcher, 18012);
        let search = GetDlgItem(launcher, 1001);
        set(search, "notes");
        wait(|| SendMessageW(GetDlgItem(launcher, 1002), LB_GETCOUNT, 0, 0) == 1);
        PostMessageW(search, WM_KEYDOWN, VK_DELETE as usize, 0);
        let mut confirm = std::ptr::null_mut();
        wait(|| {
            confirm = window("ALTRun.Native.Confirmation", pid);
            !confirm.is_null() && IsWindowVisible(confirm) != 0
        });
        command(confirm, 1);
        wait(|| SendMessageW(GetDlgItem(launcher, 1002), LB_GETCOUNT, 0, 0) == 0);
        assert_eq!(IsWindowVisible(manager), 0);
        assert!(file.is_file());
        assert_eq!(Snapshot::open(&data).unwrap().entries.len(), 6);
        command(launcher, 18003);
        wait(|| IsWindowVisible(manager) != 0);
        assert_eq!(
            SendMessageW(GetDlgItem(manager, 2101), LVM_GETITEMCOUNT, 0, 0),
            6
        );
    }
    let visible_fixture = root.join("Transient status fixture.txt");
    std::fs::write(&visible_fixture, "fixture").unwrap();
    command(launcher, 18003);
    wait(|| {
        manager = window("ALTRun.Native.ShortcutManager", pid);
        !manager.is_null() && unsafe { IsWindowVisible(manager) != 0 }
    });
    send_to(&exe, &data, &[&visible_fixture]);
    wait(|| {
        dialog = window("ALTRun.Native.AddShortcut", pid);
        !dialog.is_null() && unsafe { IsWindowVisible(dialog) != 0 }
    });
    command(dialog, 1);
    unsafe {
        let status = GetDlgItem(manager, 2199);
        assert_eq!(text(status), "已添加启动项。");
        wait(|| text(status).is_empty());
    }
    drop(process);
    check_overwrite_layout(&exe, &root, &file);
}

fn select_row(dialog: HWND, rows: HWND, row: usize) {
    unsafe {
        SendMessageW(rows, LB_SETCURSEL, row, 0);
        SendMessageW(
            dialog,
            WM_COMMAND,
            3104 | ((LBN_SELCHANGE as usize) << 16),
            rows as isize,
        );
    }
}

fn check_overwrite_layout(exe: &std::ffi::OsStr, root: &std::path::Path, file: &std::path::Path) {
    for theme in ["light", "dark"] {
        for scale in ["100", "125", "150", "200"] {
            let data = root.join(format!("overwrite-{theme}-{scale}.tsv"));
            let current = format!(r"C:\{}old target.exe", "Synthetic directory\\".repeat(10));
            let original = format!("已有\tExisting\t{current}\t0\n");
            std::fs::write(&data, &original).unwrap();
            std::fs::write(
                data.with_extension("settings.ini"),
                format!("[Config]\nLang=zh-Hans\nTheme={theme}\n"),
            )
            .unwrap();
            let process = Running(
                Command::new(exe)
                    .args(["--show", "--safe-mode", "--ui-scale", scale, "--data"])
                    .arg(&data)
                    .spawn()
                    .unwrap(),
            );
            let pid = process.0.id();
            wait(|| {
                let launcher = window("ALTRun.Native.PerformanceProbe", pid);
                !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
            });
            send_to(exe, &data, &[file]);
            let mut dialog = std::ptr::null_mut();
            unsafe {
                wait(|| {
                    dialog = window("ALTRun.Native.AddShortcut", pid);
                    !dialog.is_null() && IsWindowVisible(dialog) != 0
                });
                let prompt = overwrite_prompt(dialog, pid);
                let body = GetDlgItem(prompt, 10);
                let cancel = GetDlgItem(prompt, 2);
                assert_eq!(text(prompt), "覆盖启动项");
                assert_eq!(
                    GetWindowLongW(prompt, GWL_STYLE) as u32 & WS_CAPTION,
                    WS_BORDER
                );
                assert_eq!(text(GetDlgItem(prompt, 4)), "关闭");
                assert!(text(body).contains("已有"));
                assert_eq!(text(GetDlgItem(prompt, 20)), "当前目标");
                assert_eq!(text(GetDlgItem(prompt, 22)), "新目标");
                for (id, expected) in [(21, current.as_str()), (23, file.to_str().unwrap())] {
                    let value = GetDlgItem(prompt, id);
                    assert_eq!(text(value), expected);
                    assert_ne!(
                        GetWindowLongW(value, GWL_STYLE) as u32 & ES_READONLY as u32,
                        0
                    );
                }
                let thread = GetWindowThreadProcessId(prompt, std::ptr::null_mut());
                let mut gui = GUITHREADINFO {
                    cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                wait(|| GetGUIThreadInfo(thread, &mut gui) != 0 && gui.hwndFocus == cancel);
                native_snapshot::save(prompt, &format!("overwrite-{theme}-{scale}"));
                PostMessageW(prompt, WM_KEYDOWN, VK_ESCAPE as usize, 0);
                wait(|| IsWindow(prompt) == 0 && IsWindowEnabled(dialog) != 0);
                assert_eq!(std::fs::read_to_string(&data).unwrap(), original);
                command(dialog, 2);
            }
        }
    }
}
