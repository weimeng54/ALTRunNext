// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

#![cfg(all(windows, debug_assertions))]

mod review_native_support;

use review_native_support::*;
use std::{fs, process::Command, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND},
    System::Threading::{CreateEventW, SetEvent},
    UI::{
        Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN},
        WindowsAndMessaging::*,
    },
};

struct Gate(HANDLE);

impl Gate {
    fn new(prefix: &str, id: &str) -> Self {
        let name = wide(&format!("{prefix}-{id}"));
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, name.as_ptr()) };
        assert!(!event.is_null());
        Self(event)
    }

    fn release(&self) {
        assert_ne!(unsafe { SetEvent(self.0) }, 0);
    }
}

impl Drop for Gate {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn show_query(launcher: HWND, edit: HWND, query: &str) {
    command(launcher, 18012);
    wait(|| unsafe { IsWindowVisible(launcher) != 0 });
    set(edit, query);
}

fn key(hwnd: HWND, key: u16) {
    unsafe { SendMessageW(hwnd, WM_KEYDOWN, key as usize, 0) };
}

#[test]
fn a_slow_launch_does_not_block_other_shortcuts() {
    let prefix = format!("ALTRunNext-test-launch-{}", std::process::id());
    let root = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(&prefix);
    fs::create_dir_all(&root).unwrap();
    let data = root.join("shortcuts.tsv");
    let marker = root.join("fast.txt");
    let _ = fs::remove_file(&marker);
    let _ = fs::remove_file(data.with_extension("diagnostic.log"));
    let _ = fs::remove_file(data.with_extension("state.tsv"));
    let mut rows = String::new();
    for id in ["slow", "one", "two", "still-a", "still-b"] {
        rows.push_str(&format!(
            "{id}\t{id}\t__altrun_missing_test__.exe\t0\tauto\t{id}\n"
        ));
    }
    for id in ["admin-one", "admin-two"] {
        // This target fails the elevation eligibility check before Windows shows UAC.
        rows.push_str(&format!("{id}\t{id}\tappwiz.cpl\t0\tauto\t{id}\n"));
    }
    rows.push_str(&format!(
        "fast\tfast\t\"{}\" /D /C echo ok>\"{}\"\t0\tauto\tfast\n",
        shell().display(),
        marker.display()
    ));
    fs::write(&data, rows).unwrap();
    fs::write(
        data.with_extension("settings.ini"),
        "[Config]\nTraceEnable=1\nPlayPopupNotify=0\nShowTrayIcon=0\n[GUI]\nLang=en\n",
    )
    .unwrap();
    let slow = Gate::new(&prefix, "slow");
    let admin = Gate::new(&prefix, "admin-one");
    let one = Gate::new(&prefix, "one");
    let two = Gate::new(&prefix, "two");
    let process = Running(
        Command::new(env!("CARGO_BIN_EXE_ALTRunNext"))
            .args(["--show", "--enable-launch", "--data"])
            .arg(&data)
            .env("ALTRUN_TEST_LAUNCH_GATE_PREFIX", &prefix)
            .spawn()
            .unwrap(),
    );
    let mut launcher = null_mut();
    wait(|| {
        launcher = window("ALTRun.Native.PerformanceProbe", process.0.id());
        !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
    });
    let edit = unsafe { GetDlgItem(launcher, 1001) };
    let list = unsafe { GetDlgItem(launcher, 1002) };
    let notice = unsafe { GetDlgItem(launcher, 1005) };
    let enter = |query| {
        show_query(launcher, edit, query);
        key(edit, VK_RETURN);
    };
    let trace = |message| {
        fs::read_to_string(data.with_extension("diagnostic.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.ends_with(message))
            .count()
    };

    enter("slow");
    assert_eq!(unsafe { IsWindowVisible(launcher) }, 0);
    enter("slow");
    assert_ne!(
        unsafe { IsWindowVisible(launcher) },
        0,
        "duplicate hid the launcher"
    );
    enter("fast");
    wait(|| fs::read_to_string(&marker).is_ok_and(|value| value.trim() == "ok"));
    wait(|| trace("launch_succeeded") == 1);
    assert_eq!(trace("launch_failed"), 0);

    show_query(launcher, edit, "still");
    key(edit, VK_DOWN);
    let selection = unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) };
    assert_eq!(selection, 1);
    slow.release();
    wait(|| trace("launch_failed") == 1);
    assert_eq!(text(edit), "still");
    assert_eq!(unsafe { SendMessageW(list, LB_GETCURSEL, 0, 0) }, selection);
    assert_ne!(unsafe { IsWindowVisible(launcher) }, 0);
    assert_eq!(
        unsafe { IsWindowVisible(notice) },
        0,
        "stale failure appeared"
    );

    show_query(launcher, edit, "admin-one");
    command(launcher, 18015);
    show_query(launcher, edit, "admin-two");
    command(launcher, 18015);
    assert_eq!(
        text(notice),
        "An administrator launch is already in progress."
    );
    enter("one");
    enter("two");
    enter("fast");
    assert_ne!(unsafe { IsWindowVisible(launcher) }, 0);
    assert_eq!(
        text(notice),
        "Several items are still opening. Try again in a moment."
    );
    admin.release();
    one.release();
    two.release();
    wait(|| trace("launch_failed") == 4);
    assert_eq!(
        trace("launch_succeeded"),
        1,
        "an unaccepted request was queued"
    );
    fs::remove_file(&marker).unwrap();
    enter("fast");
    wait(|| marker.exists() && trace("launch_succeeded") == 2);
    command(launcher, 18002);
}
