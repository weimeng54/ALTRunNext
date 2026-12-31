// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

#![cfg(windows)]

mod native_snapshot;
mod review_native_support;

use review_native_support::*;
use std::{fs, process::Command, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, RECT, SIZE},
    Graphics::Gdi::*,
    UI::{
        Controls::{WM_MOUSEHOVER, WM_MOUSELEAVE},
        WindowsAndMessaging::*,
    },
};

// Compare the presented frame with one clean native draw at the same DPI.
fn assert_single_draw(control: HWND) {
    unsafe {
        assert!(!control.is_null());
        let actual = native_snapshot::capture(control, None);
        let dc = GetDC(control);
        let mut bounds = RECT::default();
        GetClientRect(control, &mut bounds);
        let background = GetPixel(dc, bounds.right - 1, 0);
        let brush = CreateSolidBrush(background);
        FillRect(dc, &bounds, brush);
        GdiFlush();
        DeleteObject(brush);
        ReleaseDC(control, dc);
        RedrawWindow(
            control,
            std::ptr::null(),
            null_mut(),
            RDW_INVALIDATE | RDW_UPDATENOW | RDW_NOERASE | RDW_FRAME,
        );
        let reference = native_snapshot::capture(control, None);
        let differences = actual
            .bgra
            .as_chunks::<4>()
            .0
            .iter()
            .zip(reference.bgra.as_chunks::<4>().0)
            // ClearType can round a channel by one between a memory DC and a window DC.
            .filter(|(a, b)| (0..3).any(|channel| a[channel].abs_diff(b[channel]) > 1))
            .count();
        assert_eq!(
            differences,
            0,
            "extra or misaligned pixels on {}",
            text(control)
        );
    }
}

#[test]
fn portable_language_pack_is_used_by_settings_and_presets() {
    let root = std::env::current_dir()
        .unwrap()
        .join("target/localized-portable");
    let languages = root.join("languages");
    fs::create_dir_all(&languages).unwrap();
    for code in ["de", "es", "fr", "ja", "ko", "zh-Hant"] {
        let file = format!("{code}.json");
        fs::copy(
            std::path::Path::new("languages").join(&file),
            languages.join(&file),
        )
        .unwrap();
    }
    let source = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    let exe = root.join("ALTRunNext.exe");
    fs::copy(source, &exe).unwrap();

    for (code, theme, scale, palette) in [
        ("ja", "light", "100", "lemon"),
        ("de", "dark", "125", "clay"),
        ("fr", "light", "150", "clay"),
        ("ko", "dark", "200", "lagoon"),
        ("es", "light", "100", "lemon"),
        ("zh-Hant", "dark", "150", "garnet"),
        ("en", "light", "200", "garnet"),
        ("zh-Hans", "dark", "125", "lagoon"),
    ] {
        let data = root.join("shortcuts.tsv");
        if data.exists() {
            fs::remove_file(&data).unwrap();
        }
        fs::write(
            root.join("shortcuts.settings.ini"),
            format!("[GUI]\nLang={code}\nTheme={theme}\nLauncherPalette={palette}\n"),
        )
        .unwrap();
        let child = Running(
            Command::new(&exe)
                .args(["--show", "--safe-mode", "--ui-scale", scale])
                .spawn()
                .unwrap(),
        );
        let mut launcher = null_mut();
        wait(|| {
            launcher = window("ALTRun.Native.PerformanceProbe", child.0.id());
            !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
        });
        let saved = altrun_probe::library::Snapshot::open(&data).unwrap();
        let expected = altrun_probe::localization::Catalog::load(&languages).resolve(code, []);
        let title = expected.text("settings.window_title");
        assert_eq!(saved.entries[0].name, expected.text("ui.notepad"));
        command(launcher, 18005);
        let mut settings = null_mut();
        wait(|| {
            settings = window("ALTRun.Native.Settings", child.0.id());
            !settings.is_null() && unsafe { IsWindowVisible(settings) != 0 }
        });
        assert_eq!(text(settings), title);
        let language = altrun_probe::preferences::SPECS
            .iter()
            .position(|spec| spec.key == "Lang")
            .unwrap();
        let original_choice;
        unsafe {
            let combo = GetDlgItem(settings, (2400 + language) as i32);
            assert_eq!(SendMessageW(combo, CB_GETCOUNT, 0, 0), 9);
            let selected = SendMessageW(combo, CB_GETCURSEL, 0, 0);
            original_choice = selected as usize;
            let mut label = [0u16; 64];
            let length = SendMessageW(
                combo,
                CB_GETLBTEXT,
                selected as usize,
                label.as_mut_ptr() as isize,
            );
            assert!(length > 0);
            assert_eq!(
                String::from_utf16_lossy(&label[..length as usize]),
                match code {
                    "ja" => "日本語",
                    "de" => "Deutsch",
                    "fr" => "Français",
                    "ko" => "한국어",
                    "zh-Hant" => "繁體中文",
                    "en" => "English",
                    "zh-Hans" => "简体中文",
                    _ => "Español",
                },
            );
        }
        if code == "ja" {
            unsafe {
                let id = 2400 + language;
                let combo = GetDlgItem(settings, id as i32);
                SendMessageW(combo, CB_SETCURSEL, 1, 0);
                SendMessageW(
                    settings,
                    WM_COMMAND,
                    id | ((CBN_SELENDOK as usize) << 16),
                    combo as isize,
                );
                wait(|| text(settings) == "ALTRunNext · Settings");
                // The title changes during translation. Wait for the paint to finish.
                SendMessageW(settings, WM_NULL, 0, 0);
                for label in ["General", "Startup and tray"] {
                    let child = FindWindowExW(
                        settings,
                        null_mut(),
                        wide("Static").as_ptr(),
                        wide(label).as_ptr(),
                    );
                    assert_single_draw(child);
                }
                let tabs = GetDlgItem(settings, 2301);
                let select_page = |page| {
                    SendMessageW(tabs, LB_SETCURSEL, page, 0);
                    SendMessageW(
                        settings,
                        WM_COMMAND,
                        2301 | ((LBN_SELCHANGE as usize) << 16),
                        tabs as isize,
                    );
                };
                select_page(3);
                for id in [2331, 2333, 2350, 2354] {
                    assert_single_draw(GetDlgItem(settings, id));
                }
                for key in ["FormWidth", "MaxRows", "RowHeight"] {
                    let index = altrun_probe::preferences::SPECS
                        .iter()
                        .position(|s| s.key == key)
                        .unwrap();
                    assert_single_draw(GetDlgItem(settings, 2400 + index as i32));
                }
                select_page(0);
                SendMessageW(combo, CB_SETCURSEL, original_choice, 0);
                SendMessageW(
                    settings,
                    WM_COMMAND,
                    id | ((CBN_SELENDOK as usize) << 16),
                    combo as isize,
                );
                wait(|| text(settings) == title);
            }
        }
        assert_settings_actions(
            settings,
            child.0.id(),
            code,
            scale,
            [
                expected.text("ui.choose"),
                expected.text("ui.sound_select"),
                expected.text(&format!("ui.palette_{palette}")),
            ],
            expected.text("ui.result_divider_color"),
        );
        native_snapshot::save(settings, &format!("language-{code}-{scale}-settings"));
        command(launcher, 18007);
        let tabs = unsafe { GetDlgItem(settings, 2301) };
        wait(|| unsafe { SendMessageW(tabs, LB_GETCURSEL, 0, 0) == 6 });
        assert!(has_text(
            settings,
            "https://github.com/weimeng54/ALTRunNext/releases"
        ));
        native_snapshot::save(settings, &format!("language-{code}-{scale}-about"));
        command(settings, 2314);
        wait(|| unsafe { IsWindow(settings) == 0 });
    }
}

fn assert_settings_actions(
    settings: HWND,
    pid: u32,
    code: &str,
    scale: &str,
    [choose, sound_select, palette]: [&str; 3],
    divider: &str,
) {
    let index = |key| {
        altrun_probe::preferences::SPECS
            .iter()
            .position(|spec| spec.key == key)
            .unwrap() as i32
    };
    unsafe {
        let tab = GetDlgItem(settings, 2301);
        let page = |index| {
            SendMessageW(tab, LB_SETCURSEL, index, 0);
            SendMessageW(
                settings,
                WM_COMMAND,
                2301 | ((LBN_SELCHANGE as usize) << 16),
                tab as isize,
            );
        };
        let check_control = |button, extra: i32| {
            assert_ne!(IsWindowVisible(button), 0, "{code}: invisible control");
            let caption = wide(&text(button));
            let dc = GetDC(button);
            // The settings process owns its HFONT. Measure with a local copy.
            let mut face = LOGFONTW::default();
            let bytes = size_of::<LOGFONTW>() as i32;
            assert_eq!(
                GetObjectW(
                    SendMessageW(button, WM_GETFONT, 0, 0) as HFONT,
                    bytes,
                    (&raw mut face).cast(),
                ),
                bytes
            );
            let font = CreateFontIndirectW(&face);
            assert!(!font.is_null());
            let old = SelectObject(dc, font);
            let mut extent = SIZE::default();
            let mut bounds = RECT::default();
            GetTextExtentPoint32W(dc, caption.as_ptr(), caption.len() as i32 - 1, &mut extent);
            GetClientRect(button, &mut bounds);
            SelectObject(dc, old);
            DeleteObject(font);
            ReleaseDC(button, dc);
            assert!(
                extent.cx + extra <= bounds.right,
                "{code} {scale}: text fits {} ({} in {} px)",
                text(button),
                extent.cx + extra,
                bounds.right
            );
        };
        let check = |id, extra| check_control(GetDlgItem(settings, id), extra);
        page(0);
        let sound = index("PopupFileName");
        assert_eq!(text(GetDlgItem(settings, 2500 + sound)), sound_select);
        check(2500 + sound, 27);
        if code == "de" {
            assert_file_tip(settings, pid, 2400 + sound, "sound", "wav");
        }
        page(1);
        for key in ["HotKey1", "HotKey2", "LastItemHotKey"] {
            check(2600 + index(key), 4);
        }
        page(3);
        for id in 2330..=2334 {
            check(id, 4);
        }
        command(settings, 2333);
        check(2354, 23);
        command(settings, 2334);
        let image = index("BGFileName");
        assert_eq!(text(GetDlgItem(settings, 2500 + image)), choose);
        check(2500 + image, 4);
        check(2372, 4);
        check(2373, 4);
        if code == "es" {
            assert_file_tip(settings, pid, 2400 + image, "wallpaper", "png");
        }
        page(4);
        check(2341, 16);
        check(2342, 16);
        check(2343, 30);
        check(2379, 4);
        assert_eq!(text(GetDlgItem(settings, 2382)), palette);
        check(2383, 2);
        for button in [
            2382,
            2500 + index("TextColor"),
            2500 + index("ResultDividerColor"),
        ] {
            check(button, 45);
        }
        check_control(
            FindWindowExW(
                settings,
                null_mut(),
                wide("Static").as_ptr(),
                wide(divider).as_ptr(),
            ),
            2,
        );
        page(6);
        for id in 2361..=2363 {
            check(id, 4);
        }
        for (id, extra) in [(2311, 4), (2312, 24), (2314, 4)] {
            check(id, extra);
        }
        page(0);
    }
}

unsafe fn assert_file_tip(settings: HWND, pid: u32, id: i32, fixture: &str, extension: &str) {
    unsafe {
        let value = GetDlgItem(settings, id);
        let path = format!(
            r"C:\Synthetic data\{fixture} with a long name for the filename tooltip verification.{extension}"
        );
        let tip = || window("tooltips_class32", pid);
        set(value, &path);
        assert_ne!(GetWindowLongW(value, GWL_STYLE) as u32 & WS_TABSTOP, 0);
        SendMessageW(value, WM_MOUSEHOVER, 0, (6 << 16) | 6);
        assert_ne!(IsWindowVisible(tip()), 0);
        native_snapshot::save(tip(), &format!("filename-tip-{fixture}"));
        SendMessageW(value, WM_MOUSELEAVE, 0, 0);
        assert_eq!(IsWindowVisible(tip()), 0);
        SendMessageW(value, WM_SETFOCUS, 0, 0);
        assert_ne!(IsWindowVisible(tip()), 0);
        SendMessageW(value, WM_KILLFOCUS, 0, 0);
        assert_eq!(IsWindowVisible(tip()), 0);
        set(value, &format!("short.{extension}"));
        assert_eq!(GetWindowLongW(value, GWL_STYLE) as u32 & WS_TABSTOP, 0);
        SendMessageW(value, WM_MOUSEHOVER, 0, (6 << 16) | 6);
        assert_eq!(IsWindowVisible(tip()), 0);
    }
}
