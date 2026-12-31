// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

#![cfg(windows)]
use std::os::windows::io::AsRawHandle;
use std::{
    process::{Child, Command},
    ptr::null_mut,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::System::{DataExchange::*, Memory::*};
use windows_sys::Win32::UI::Controls::{
    LVM_GETITEMCOUNT, TB_ENDTRACK, TB_THUMBTRACK, TBM_SETPOS, WM_MOUSEHOVER, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_MOUSE, IsWindowEnabled, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEINPUT, RegisterHotKey, SendInput, SetFocus, UnregisterHotKey,
};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
#[repr(C)]
#[derive(Default)]
struct Memory {
    size: u32,
    faults: u32,
    peak_working: usize,
    working: usize,
    peak_paged: usize,
    paged: usize,
    peak_nonpaged: usize,
    nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
    private: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(process: HANDLE, memory: *mut Memory, size: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetGuiResources(process: HANDLE, flags: u32) -> u32;
}
fn resources(child: &Child) -> (usize, u32, u32) {
    unsafe {
        let process = child.as_raw_handle() as HANDLE;
        let mut memory = Memory {
            size: std::mem::size_of::<Memory>() as u32,
            ..Default::default()
        };
        assert_ne!(
            K32GetProcessMemoryInfo(process, &mut memory, std::mem::size_of::<Memory>() as u32),
            0
        );
        (
            memory.private,
            GetGuiResources(process, 0),
            GetGuiResources(process, 1),
        )
    }
}
#[path = "complete_native/live_settings.rs"]
mod live_settings;
mod native_snapshot;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
#[track_caller]
fn wait(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "native operation timed out");
        thread::sleep(Duration::from_millis(15));
    }
}
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn window(class: &str, pid: u32) -> HWND {
    unsafe {
        let mut hwnd = FindWindowExW(
            null_mut(),
            null_mut(),
            wide(class).as_ptr(),
            std::ptr::null(),
        );
        while !hwnd.is_null() {
            let mut owner = 0;
            GetWindowThreadProcessId(hwnd, &mut owner);
            if owner == pid {
                return hwnd;
            }
            hwnd = FindWindowExW(null_mut(), hwnd, wide(class).as_ptr(), std::ptr::null());
        }
        null_mut()
    }
}
fn set(hwnd: HWND, value: &str) {
    unsafe {
        SendMessageW(hwnd, WM_SETTEXT, 0, wide(value).as_ptr() as isize);
    }
}
fn text(hwnd: HWND) -> String {
    unsafe {
        let n = SendMessageW(hwnd, WM_GETTEXTLENGTH, 0, 0).max(0) as usize;
        let mut b = vec![0u16; n + 1];
        let n = SendMessageW(hwnd, WM_GETTEXT, b.len(), b.as_mut_ptr() as isize);
        String::from_utf16_lossy(&b[..n.max(0) as usize])
    }
}
fn command(hwnd: HWND, id: usize) {
    unsafe {
        SendMessageW(hwnd, WM_COMMAND, id, 0);
    }
}
fn notify_control(dialog: HWND, control: HWND, code: u32) {
    unsafe {
        SendMessageW(
            dialog,
            WM_COMMAND,
            ((code as usize) << 16) | GetDlgCtrlID(control) as usize,
            control as LPARAM,
        );
    }
}
fn setting_index(key: &str) -> usize {
    altrun_probe::preferences::SPECS
        .iter()
        .position(|spec| spec.key == key)
        .unwrap()
}
fn setting(hwnd: HWND, key: &str) -> HWND {
    unsafe { GetDlgItem(hwnd, (2400 + setting_index(key)) as i32) }
}
fn select_page(hwnd: HWND, page: usize) {
    unsafe {
        let tabs = GetDlgItem(hwnd, 2301);
        assert_eq!(SendMessageW(tabs, LB_SETCURSEL, page, 0) as usize, page);
        SendMessageW(
            hwnd,
            WM_COMMAND,
            (LBN_SELCHANGE as usize) << 16 | 2301,
            tabs as isize,
        );
    }
}

fn bounds(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    assert_ne!(unsafe { GetWindowRect(hwnd, &mut rect) }, 0);
    rect
}

fn pixel(hwnd: HWND, x: i32, y: i32) -> u32 {
    unsafe {
        let dc = GetWindowDC(hwnd);
        let result = GetPixel(dc, x, y);
        ReleaseDC(hwnd, dc);
        result
    }
}

fn launcher_is_revealed(hwnd: HWND) -> bool {
    let mut cloaked = 0_u32;
    unsafe {
        IsWindowVisible(hwnd) != 0
            && DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED as u32,
                (&raw mut cloaked).cast(),
                std::mem::size_of::<u32>() as u32,
            ) >= 0
            && cloaked == 0
    }
}

fn wallpaper_samples(list: HWND) -> [u32; 3] {
    let rect = bounds(list);
    let width = rect.right - rect.left;
    let y = (rect.bottom - rect.top) * 3 / 4;
    [2, 5, 8].map(|part| pixel(list, width * part / 10, y))
}

fn launcher_wallpaper_reaches_controls_and_empty_rows() {
    let root = std::env::current_dir()
        .unwrap()
        .join("target/full-panel-background");
    std::fs::create_dir_all(&root).unwrap();
    let data = root.join("shortcuts.tsv");
    std::fs::write(&data, "example\tSynthetic app\tnotepad.exe\t0\n").unwrap();
    // Use three vertical bands so the artwork can be detected in each child
    // window independently, including below the last matching launch item.
    let mut bmp = vec![0; 54];
    bmp[..2].copy_from_slice(b"BM");
    bmp[2..6].copy_from_slice(&(54u32 + 96 * 72 * 3).to_le_bytes());
    bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
    bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
    bmp[18..22].copy_from_slice(&96u32.to_le_bytes());
    bmp[22..26].copy_from_slice(&72u32.to_le_bytes());
    bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
    bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
    for _ in 0..72 {
        for colour in [[45, 75, 245], [95, 221, 42], [240, 150, 75]] {
            for _ in 0..32 {
                bmp.extend(colour);
            }
        }
    }
    std::fs::write(root.join("fixture.bmp"), bmp).unwrap();
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    for (theme, scale) in [
        ("dark", "100"),
        ("dark", "125"),
        ("dark", "150"),
        ("dark", "200"),
        ("light", "100"),
        ("light", "125"),
        ("light", "150"),
        ("light", "200"),
    ] {
        let lang = if theme == "dark" { "zh-Hans" } else { "en" };
        std::fs::write(
            data.with_extension("settings.ini"),
            format!(
                "[Config]\nLang={lang}\nTheme={theme}\nMaxRows=10\nShowSkin=1\nBGStrength=90\nBGFileName=fixture.bmp\nBGCrop=top\n"
            ),
        )
        .unwrap();
        let child = Running(
            Command::new(&exe)
                .args(["--show", "--safe-mode", "--ui-scale", scale, "--data"])
                .arg(&data)
                .spawn()
                .unwrap(),
        );
        let mut hwnd = null_mut();
        wait(|| {
            hwnd = window("ALTRun.Native.PerformanceProbe", child.0.id());
            !hwnd.is_null() && unsafe { IsWindowVisible(hwnd) != 0 }
        });
        let mut saved_samples = None;
        unsafe {
            let list = GetDlgItem(hwnd, 1002);
            let edit = GetDlgItem(hwnd, 1001);
            let command_field = GetDlgItem(hwnd, 1003);
            let textured = |control: HWND, p: i32, q: i32, y: i32| {
                let rect = bounds(control);
                let width = rect.right - rect.left;
                let a = pixel(control, width * p / 10, y);
                let b = pixel(control, width * q / 10, y);
                a != b && a != u32::MAX && b != u32::MAX
            };
            let list_surface = || {
                let rect = bounds(list);
                textured(list, 2, 8, (rect.bottom - rect.top) * 3 / 4)
            };
            native_snapshot::save(hwnd, &format!("launcher-wallpaper-initial-{theme}-{scale}"));
            wait(list_surface);
            wait(|| textured(edit, 5, 9, 2));
            wait(|| textured(command_field, 5, 9, 2));
            let row_height = SendMessageW(list, LB_GETITEMHEIGHT, 0, 0) as i32;
            assert_eq!(SendMessageW(list, LB_GETCURSEL, 0, 0), 0);
            // Sample beyond the alias and the name on either side of the row.
            wait(|| textured(list, 3, 8, row_height - 2));
            let rect = bounds(list);
            let sample = (rect.right - rect.left) * 8 / 10;
            let selected_pixel = pixel(list, sample, row_height - 2);
            native_snapshot::save(hwnd, &format!("launcher-wallpaper-{theme}-{scale}"));
            set(edit, "no_results");
            wait(|| SendMessageW(list, LB_GETCOUNT, 0, 0) == 0);
            wait(list_surface);
            wait(|| pixel(list, sample, row_height - 2) != selected_pixel);

            // Inspect the reopened frame before requesting any native repaint.
            command(hwnd, 18001);
            wait(|| IsWindowVisible(hwnd) == 0);
            assert_ne!(PostMessageW(hwnd, WM_HOTKEY, 17001, 0), 0);
            wait(|| launcher_is_revealed(hwnd));
            assert!(
                list_surface(),
                "reopened list lost its wallpaper at {scale}%"
            );
            assert!(textured(edit, 5, 9, 2));
            assert!(textured(command_field, 5, 9, 2));
            assert_eq!(pixel(list, sample, row_height - 2), selected_pixel);
            if scale == "100" {
                let before = wallpaper_samples(list);
                check_wallpaper_preview(hwnd, child.0.id(), theme, &data);
                if theme == "dark" {
                    command(hwnd, 18012);
                    wait(|| launcher_is_revealed(hwnd) && list_surface());
                    wait(|| wallpaper_samples(list) != before);
                    saved_samples = Some(wallpaper_samples(list));
                }
            }
        }
        drop(child);
        if let Some(expected) = saved_samples {
            let restarted = Running(
                Command::new(&exe)
                    .args(["--show", "--safe-mode", "--ui-scale", scale, "--data"])
                    .arg(&data)
                    .spawn()
                    .unwrap(),
            );
            wait(|| {
                let panel = window("ALTRun.Native.PerformanceProbe", restarted.0.id());
                !panel.is_null()
                    && launcher_is_revealed(panel)
                    && wallpaper_samples(unsafe { GetDlgItem(panel, 1002) }) == expected
            });
        }
    }
}

fn check_wallpaper_preview(launcher: HWND, pid: u32, theme: &str, data: &std::path::Path) {
    command(launcher, 18005);
    let mut settings = null_mut();
    wait(|| {
        settings = window("ALTRun.Native.Settings", pid);
        !settings.is_null() && unsafe { !GetDlgItem(settings, 2301).is_null() }
    });
    select_page(settings, 3);
    let preview = unsafe { GetDlgItem(settings, 2305) };
    let snapshot = format!("wallpaper-preview-{theme}");
    let has_wallpaper = |image: &native_snapshot::Bitmap| {
        let window = bounds(settings);
        let panel = bounds(preview);
        let height = panel.bottom - panel.top;
        let width = panel.right - panel.left;
        let has_band = |start, end, red: bool| {
            let (primary, other) = if red { (2, 0) } else { (0, 2) };
            let left = panel.left - window.left + width * start / 100;
            let right = panel.left - window.left + width * end / 100;
            let first = panel.top - window.top + height * 62 / 100;
            let last = panel.top - window.top + height * 77 / 100;
            let mut tinted = 0;
            for y in first..last {
                for x in left..right {
                    let pixel = ((y * image.width + x) * 4) as usize;
                    if image.bgra[pixel + primary] > image.bgra[pixel + other].saturating_add(12) {
                        tinted += 1;
                    }
                }
            }
            tinted > 40
        };
        has_band(22, 30, true) && has_band(70, 80, false)
    };
    let started = Instant::now();
    wait(|| {
        let image = native_snapshot::capture(settings, Some(2));
        let ready = has_wallpaper(&image);
        if ready || started.elapsed() > Duration::from_secs(9) {
            image.save(&snapshot);
        }
        ready
    });
    unsafe {
        use altrun_probe::preferences::{Preferences, WallpaperFraming};

        let slider = GetDlgItem(settings, 2371);
        let undo = GetDlgItem(settings, 2373);
        let zoom = GetDlgItem(settings, 2377);
        let hint = GetDlgItem(settings, 2376);
        let query = GetDlgItem(settings, 2306);
        let ini = data.with_extension("settings.ini");
        let saved = || {
            let text = std::fs::read_to_string(&ini).ok()?;
            Preferences::parse(&text).ok()
        };
        let saved_frame = || WallpaperFraming::parse(&saved()?.get("BGFraming"));
        wait(|| IsWindowEnabled(slider) != 0);
        assert_ne!(IsWindowVisible(slider), 0);
        assert_slider_hover_is_stable(setting(settings, "BGStrength"));
        assert_slider_hover_is_stable(slider);
        assert_ne!(IsWindowVisible(hint), 0);
        assert_eq!(IsWindowVisible(query), 0);
        assert_eq!(IsWindowEnabled(undo), 0);
        assert!(bounds(hint).bottom < bounds(preview).top);
        let instruction = if theme == "dark" {
            "拖动图片调整位置"
        } else {
            "Drag the image to reposition it"
        };
        assert_eq!(text(hint), instruction);

        RedrawWindow(
            settings,
            std::ptr::null(),
            null_mut(),
            RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
        let zoom_bounds = bounds(zoom);
        let x = zoom_bounds.right - zoom_bounds.left - 6;
        let y = (zoom_bounds.bottom - zoom_bounds.top) / 2;
        let marker = 0x00fe01f7;
        let dc = GetWindowDC(zoom);
        assert_eq!(SetPixel(dc, x, y, marker), marker);
        ReleaseDC(zoom, dc);
        let set_zoom = |value, event| {
            SendMessageW(slider, TBM_SETPOS, 1, value);
            SendMessageW(settings, WM_HSCROLL, event as usize, slider as LPARAM);
        };
        set_zoom(55, TB_THUMBTRACK);
        wait(|| pixel(zoom, x, y) != marker);
        assert_eq!(text(zoom), "55%");
        std::thread::sleep(Duration::from_millis(250));
        assert!(saved_frame().is_none(), "slider drag saved before release");
        set_zoom(55, TB_ENDTRACK);
        wait(|| saved_frame().is_some_and(|frame| frame.zoom == 55));

        let point = |x, y| ((y << 16) | x) as LPARAM;
        SendMessageW(preview, WM_LBUTTONDOWN, 1, point(140, 80));
        SendMessageW(preview, WM_MOUSEMOVE, 1, point(177, 80));
        SendMessageW(preview, WM_LBUTTONUP, 0, point(177, 80));
        wait(|| saved_frame().is_some_and(|frame| frame.zoom == 55 && frame.x > 5000));
        native_snapshot::save(settings, &format!("wallpaper-framing-{theme}"));

        let composed = saved_frame().unwrap();
        select_page(settings, 0);
        assert_eq!(IsWindowVisible(hint), 0);
        select_page(settings, 3);
        assert_eq!(IsWindowEnabled(undo), 0);
        command(settings, 2372);
        wait(|| {
            saved().is_some_and(|prefs| {
                prefs.get("BGCrop") == "center" && prefs.get("BGFraming").is_empty()
            })
        });
        assert_eq!(text(zoom), "100%");
        assert_ne!(IsWindowEnabled(undo), 0);
        command(settings, 2373);
        wait(|| saved_frame() == Some(composed));
        assert_eq!(saved().unwrap().get("BGCrop"), "top");
        assert_eq!(text(zoom), "55%");
        assert_eq!(IsWindowEnabled(undo), 0);

        set_zoom(65, TB_THUMBTRACK);
        command(settings, 2314);
        wait(|| IsWindow(settings) == 0);
        assert!(saved_frame().is_some_and(|frame| frame.zoom == 65 && frame.x == composed.x));
    }
}

fn assert_slider_hover_is_stable(slider: HWND) {
    unsafe {
        let mut client = RECT::default();
        assert_ne!(GetClientRect(slider, &mut client), 0);
        let x = client.right / 2;
        let y = client.bottom / 2;
        let point = |x, y| ((y << 16) | x) as LPARAM;
        let marker = 0x00fe01f7;
        let repaint = || {
            RedrawWindow(
                slider,
                null_mut(),
                null_mut(),
                RDW_INVALIDATE | RDW_UPDATENOW,
            );
        };

        repaint();
        let dc = GetWindowDC(slider);
        assert_eq!(SetPixel(dc, x, y, marker), marker);
        ReleaseDC(slider, dc);
        GdiFlush();
        for x in (0..client.right).step_by(4) {
            SendMessageW(slider, WM_MOUSEMOVE, 0, point(x, y));
        }
        SendMessageW(slider, WM_MOUSEHOVER, 0, point(client.right - 1, y));
        SendMessageW(slider, WM_MOUSELEAVE, 0, 0);
        UpdateWindow(slider);
        assert_eq!(pixel(slider, x, y), marker, "hover repainted the slider");
        repaint();
    }
}

fn click_tab_and_wait_for_pixels(hwnd: HWND, page: usize, field: &str, screenshot: &str) {
    unsafe {
        let tabs = GetDlgItem(hwnd, 2301);
        let mut row = RECT::default();
        assert_ne!(
            SendMessageW(tabs, LB_GETITEMRECT, page, &mut row as *mut RECT as isize),
            -1
        );
        let footer = [2311, 2312, 2314].map(|id| GetDlgItem(hwnd, id));
        let marker = 0x00fe01f7;
        // Start in mouse mode so the click only measures page-navigation paint.
        SendMessageW(
            hwnd,
            WM_CHANGEUISTATE,
            (UIS_SET | (UISF_HIDEFOCUS << 16)) as usize,
            0,
        );
        RedrawWindow(
            hwnd,
            null_mut(),
            null_mut(),
            RDW_UPDATENOW | RDW_ALLCHILDREN,
        );
        for button in footer {
            let dc = GetWindowDC(button);
            assert_eq!(SetPixel(dc, 12, 10, marker), marker);
            ReleaseDC(button, dc);
        }
        GdiFlush();
        let point = ((row.top + row.bottom) / 2) << 16 | 20;
        assert_ne!(PostMessageW(tabs, WM_LBUTTONDOWN, 1, point as isize), 0);
        assert_ne!(PostMessageW(tabs, WM_LBUTTONUP, 0, point as isize), 0);
        let control = setting(hwnd, field);
        let dark_accent = 0x00ffc79a;
        wait(|| {
            let window = bounds(hwnd);
            let rect = bounds(control);
            let inset = (window.right - window.left) * 33 / 1102;
            SendMessageW(tabs, LB_GETCURSEL, 0, 0) == page as isize
                && IsWindowVisible(control) != 0
                && pixel(
                    control,
                    rect.right - rect.left - inset,
                    (rect.bottom - rect.top) / 2,
                ) == dark_accent
        });
        for button in footer {
            assert_eq!(
                pixel(button, 12, 10),
                marker,
                "page {page} repainted footer button {}",
                GetDlgCtrlID(button)
            );
            RedrawWindow(
                button,
                null_mut(),
                null_mut(),
                RDW_INVALIDATE | RDW_UPDATENOW,
            );
        }
        native_snapshot::save_painted(hwnd, screenshot);
    }
}

fn choose_settings_menu(hwnd: HWND, button: i32, shot: &str, position: impl Fn(i32) -> i32) {
    unsafe {
        let mut pid = 0;
        let target_thread = GetWindowThreadProcessId(hwnd, &mut pid);
        let current_thread = GetCurrentThreadId();
        let foreground_thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        let attach_foreground = foreground_thread != 0
            && foreground_thread != target_thread
            && foreground_thread != current_thread;
        if attach_foreground {
            AttachThreadInput(current_thread, foreground_thread, 1);
        }
        assert_ne!(AttachThreadInput(current_thread, target_thread, 1), 0);
        SetForegroundWindow(hwnd);
        SetFocus(GetDlgItem(hwnd, button));
        AttachThreadInput(current_thread, target_thread, 0);
        if attach_foreground {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
        assert_ne!(PostMessageW(hwnd, WM_COMMAND, button as usize, 0), 0);
        let mut menu = null_mut();
        wait(|| {
            let class = wide("#32768");
            let mut previous = null_mut();
            loop {
                let next = FindWindowExW(null_mut(), previous, class.as_ptr(), std::ptr::null());
                if next.is_null() {
                    return false;
                }
                let mut owner = 0;
                GetWindowThreadProcessId(next, &mut owner);
                if owner == pid && IsWindowVisible(next) != 0 {
                    menu = next;
                    return true;
                }
                previous = next;
            }
        });
        native_snapshot::save(menu, shot);
        let mut cursor = POINT::default();
        assert_ne!(GetCursorPos(&mut cursor), 0);
        let row = bounds(menu);
        assert_ne!(
            SetCursorPos(
                (row.left + row.right) / 2,
                row.top + position(row.bottom - row.top)
            ),
            0
        );
        thread::sleep(Duration::from_millis(150));
        let click = [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP].map(|flags| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
        let sent = SendInput(
            click.len() as u32,
            click.as_ptr(),
            size_of::<INPUT>() as i32,
        );
        assert_eq!(sent, click.len() as u32);
        wait(|| IsWindowVisible(menu) == 0);
        SetCursorPos(cursor.x, cursor.y);
    }
}

fn settings_design(hwnd: HWND) {
    let pages = [
        "general",
        "hotkeys",
        "search",
        "appearance",
        "type",
        "position",
        "about",
    ];
    for (theme, segment) in [("light", 2331), ("dark", 2332)] {
        select_page(hwnd, 3);
        command(hwnd, segment);
        unsafe {
            command(hwnd, 2333);
            assert_ne!(IsWindowVisible(GetDlgItem(hwnd, 2351)), 0);
            assert_eq!(IsWindowVisible(setting(hwnd, "BGStrength")), 0);
            assert_eq!(IsWindowVisible(GetDlgItem(hwnd, 2371)), 0);
            command(hwnd, 2351);
            assert_eq!(
                text(setting(hwnd, "TitleColor")),
                if theme == "dark" {
                    "#263B53"
                } else {
                    "#DCE7F4"
                },
            );
            command(hwnd, 2350);
            command(hwnd, 2334);
            assert_eq!(IsWindowVisible(GetDlgItem(hwnd, 2351)), 0);
            assert_ne!(IsWindowVisible(setting(hwnd, "BGStrength")), 0);
            assert_ne!(IsWindowVisible(GetDlgItem(hwnd, 2371)), 0);
            assert_ne!(IsWindowVisible(GetDlgItem(hwnd, 2376)), 0);
            assert!(setting(hwnd, "BGCrop").is_null());
            assert!(GetDlgItem(hwnd, 2370).is_null());
            native_snapshot::save(hwnd, &format!("settings-image-{theme}"));
            command(hwnd, 2333);
            select_page(hwnd, 4);
            let undo_colors = GetDlgItem(hwnd, 2379);
            let custom_color = setting(hwnd, "UseCustomTextColor");
            let preset = GetDlgItem(hwnd, 2382);
            let original_palette = text(preset);
            assert_ne!(IsWindowVisible(undo_colors), 0);
            assert_eq!(IsWindowEnabled(undo_colors), 0);
            for (row, key, label) in [
                (1, "garnet", "石榴红"),
                (2, "clay", "陶橙"),
                (3, "lemon", "柠黄"),
                (5, "lagoon", "湖青"),
            ] {
                choose_settings_menu(
                    hwnd,
                    2382,
                    &format!("settings-palette-menu-{key}-{theme}"),
                    |height| height * (2 * row + 1) / 20,
                );
                wait(|| text(preset) == label && IsWindowEnabled(undo_colors) != 0);
                native_snapshot::save(hwnd, &format!("settings-palette-{key}-{theme}"));
            }
            let title = setting(hwnd, "TitleFont");
            let size = text(title).parse::<i32>().unwrap();
            SendMessageW(title, WM_KEYDOWN, 0x26, 0);
            assert_eq!(text(title), (size + 1).to_string());
            command(hwnd, 2379);
            assert_eq!(text(preset), original_palette);
            assert_eq!(IsWindowEnabled(undo_colors), 0);
            assert_eq!(text(title), (size + 1).to_string());
            SendMessageW(title, WM_KEYDOWN, 0x28, 0);
            assert_eq!(text(title), size.to_string());
            let menu_size = setting(hwnd, "MenuFont");
            assert_ne!(IsWindowVisible(menu_size), 0);
            assert_eq!(text(menu_size), "12");
            SendMessageW(menu_size, WM_KEYDOWN, 0x26, 0);
            assert_eq!(text(menu_size), "13");
            assert_eq!(text(title), size.to_string());
            SendMessageW(menu_size, WM_KEYDOWN, 0x28, 0);
            command(hwnd, 2343);
            assert_eq!(IsWindowVisible(setting(hwnd, "TitleColor")), 0);
            assert_eq!(IsWindowVisible(custom_color), 0);
            assert_ne!(
                IsWindowVisible(GetDlgItem(hwnd, (2500 + setting_index("TextColor")) as i32)),
                0
            );
            assert_ne!(
                IsWindowVisible(GetDlgItem(
                    hwnd,
                    (2500 + setting_index("TitleColor")) as i32
                )),
                0
            );
            native_snapshot::save(hwnd, &format!("settings-colors-{theme}"));
            command(hwnd, 2343);
            let sidebar = GetDlgItem(hwnd, 2301);
            let sidebar_bounds = bounds(sidebar);
            let row_height = SendMessageW(sidebar, LB_GETITEMHEIGHT, 0, 0);
            select_page(hwnd, 5);
            let position_sidebar = bounds(sidebar);
            assert_eq!(
                (
                    position_sidebar.left,
                    position_sidebar.top,
                    position_sidebar.right,
                    position_sidebar.bottom
                ),
                (
                    sidebar_bounds.left,
                    sidebar_bounds.top,
                    sidebar_bounds.right,
                    sidebar_bounds.bottom
                ),
            );
            assert_eq!(SendMessageW(sidebar, LB_GETITEMHEIGHT, 0, 0), row_height);
            let switch = setting(hwnd, "PositionMode");
            assert_eq!(SendMessageW(switch, BM_GETCHECK, 0, 0), 0);
            let rect = bounds(switch);
            let height = rect.bottom - rect.top;
            let switch_center = rect.right - rect.left - height / 3;
            let click = |from, to| {
                let center_y = (height / 2) << 16;
                SendMessageW(switch, WM_LBUTTONDOWN, 1, (from | center_y) as isize);
                SendMessageW(switch, WM_LBUTTONUP, 0, (to | center_y) as isize);
            };
            let checked = SendMessageW(switch, BM_GETCHECK, 0, 0);
            click(8, 8);
            assert_eq!(SendMessageW(switch, BM_GETCHECK, 0, 0), checked);
            click(switch_center, 8);
            assert_eq!(SendMessageW(switch, BM_GETCHECK, 0, 0), checked);
            click(switch_center, switch_center);
            assert_ne!(SendMessageW(switch, BM_GETCHECK, 0, 0), checked);
            SendMessageW(switch, BM_CLICK, 0, 0);
            assert_eq!(SendMessageW(switch, BM_GETCHECK, 0, 0), checked);
        }
        for (page, name) in pages.iter().enumerate() {
            select_page(hwnd, page);
            native_snapshot::save(hwnd, &format!("settings-design-{theme}-{name}"));
        }
    }
    select_page(hwnd, 0);
    let language = bounds(setting(hwnd, "Lang"));
    let sound = bounds(setting(hwnd, "PlayPopupNotify"));
    assert!(language.left > sound.right && (language.top - sound.top).abs() < 20);
    select_page(hwnd, 2);
    let last_input = bounds(setting(hwnd, "RememberFavouratMatch"));
    let first_result = bounds(setting(hwnd, "NumberKey"));
    assert!(
        first_result.top - last_input.bottom > 24,
        "search settings need separate cards"
    );
    select_page(hwnd, 3);
    unsafe {
        assert!(GetDlgItem(hwnd, 2340).is_null());
        let footer = bounds(GetDlgItem(hwnd, 2314));
        let option = setting(hwnd, "HorizontalResultDividers");
        assert_ne!(IsWindowVisible(option), 0);
        assert!(
            bounds(option).bottom < footer.top,
            "result divider options overlap footer"
        );
    }
    command(hwnd, 2331);
    select_page(hwnd, 0);
}
#[test]
fn complete_native_settings_history_matching_and_instance_regression() {
    let root = std::env::current_dir()
        .unwrap()
        .join("target/complete-native");
    std::fs::create_dir_all(&root).unwrap();
    let data = root.join("shortcuts.tsv");
    let sounds = altrun_probe::popup_sound::default_directory(&data);
    std::fs::create_dir_all(&sounds).unwrap();
    for (name, bytes) in [
        ("Popup.wav", &include_bytes!("../assets/Popup.wav")[..]),
        (
            "clear-ping.wav",
            &include_bytes!("../assets/popup-sounds/clear-ping.wav")[..],
        ),
    ] {
        std::fs::write(sounds.join(name), bytes).unwrap();
    }
    let state = data.with_extension("state.tsv");
    let settings = data.with_extension("settings.ini");
    let marker = root.join("launched.txt");
    for p in [&state, &settings, &marker] {
        let _ = std::fs::remove_file(p);
    }
    // Reserve the secondary action before launch to reproduce the user's
    // unrelated occupied hotkey while changing appearance and primary hotkey.
    assert_ne!(unsafe { RegisterHotKey(null_mut(), 22221, 3, 0x78) }, 0);
    std::fs::write(
        &settings,
        "[Config]\nLastItemHotKey=Ctrl+Alt+F9\nTheme=dark\nMaxRows=2\nLang=简体中文\n[Legacy]\nExtraSetting=keep\n",
    )
    .unwrap();
    let shell = altrun_probe::safe_notepad_path()
        .unwrap()
        .with_file_name("cmd.exe");
    std::fs::write(&data,format!("self\tSynthetic launch\t\"{}\" /D /C echo ok>\"{}\"\t0\nabab\tRepeated alias\t__missing__.exe\t0\nparam\tParameter fixture\t__missing__.exe %p\t0\n",shell.display(),marker.display())).unwrap();
    let exe = std::env::var_os("ALTRUN_RELEASE_SMOKE_EXE")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ALTRunNext").into());
    let child = Running(
        Command::new(&exe)
            .args(["--show", "--enable-launch", "--data"])
            .arg(&data)
            .spawn()
            .unwrap(),
    );
    let pid = child.0.id();
    let mut launcher = null_mut();
    wait(|| {
        launcher = window("ALTRun.Native.PerformanceProbe", pid);
        !launcher.is_null() && unsafe { IsWindowVisible(launcher) != 0 }
    });
    unsafe {
        let edit = GetDlgItem(launcher, 1001);
        let list = GetDlgItem(launcher, 1002);
        let original_dpi = GetDpiForWindow(launcher) as usize;
        let mut suggested = bounds(launcher);
        SendMessageW(
            launcher,
            WM_DPICHANGED,
            120 | (120 << 16),
            &mut suggested as *mut RECT as LPARAM,
        );
        let mut list_client = RECT::default();
        assert_ne!(GetClientRect(list, &mut list_client), 0);
        assert_eq!(SendMessageW(list, LB_GETITEMHEIGHT, 0, 0), 28);
        assert_eq!(
            list_client.bottom, 56,
            "125% should display two complete rows"
        );
        SendMessageW(
            launcher,
            WM_DPICHANGED,
            original_dpi | (original_dpi << 16),
            &mut suggested as *mut RECT as LPARAM,
        );
        let button = GetDlgItem(launcher, 18001);
        for id in [18003, 18005, 18001] {
            assert_ne!(
                IsWindowVisible(GetDlgItem(launcher, id)),
                0,
                "default button {id}"
            );
        }
        assert_eq!(
            GetWindowLongW(button, GWL_STYLE) as u32 & 15,
            BS_OWNERDRAW as u32
        );
        let mut bar = SCROLLBARINFO {
            cbSize: std::mem::size_of::<SCROLLBARINFO>() as u32,
            ..Default::default()
        };
        assert_ne!(GetScrollBarInfo(list, OBJID_VSCROLL, &mut bar), 0);
        let track = GetDlgItem(launcher, 1006);
        assert!(!track.is_null());
        wait(|| {
            let track_bounds = bounds(track);
            let x = (track_bounds.right - track_bounds.left) / 2;
            let colour = pixel(track, x, 2);
            matches!(colour, 0x00241d17 | 0x00251e19)
        });
        SendMessageW(list, WM_VSCROLL, SB_LINEDOWN as usize, 0);
        assert_eq!(SendMessageW(list, LB_GETTOPINDEX, 0, 0), 1);
        assert_eq!(SendMessageW(track, WM_NCHITTEST, 0, 0), HTCLIENT as isize);
        // The outer edge of the gutter is clickable, even outside the painted thumb.
        let mut cursor = POINT { x: 1, y: 2 };
        assert_ne!(ClientToScreen(track, &mut cursor), 0);
        assert_ne!(SetCursorPos(cursor.x, cursor.y), 0);
        SendMessageW(track, WM_LBUTTONDOWN, 1, (2 << 16) | 1);
        SendMessageW(track, WM_LBUTTONUP, 0, (2 << 16) | 1);
        assert_eq!(SendMessageW(list, LB_GETTOPINDEX, 0, 0), 0);
        native_snapshot::save_painted(launcher, "launcher-dark-scrollbar");
        set(edit, "^(ab)\\1$");
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 0);
        set(edit, "ab");
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 1);
        set(edit, "self");
        thread::sleep(Duration::from_millis(250));
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 1);
        assert!(text(GetDlgItem(launcher, 1003)).contains("cmd.exe"));
        command(launcher, 18010);
        assert_ne!(OpenClipboard(null_mut()), 0);
        let handle = GetClipboardData(13);
        let copied = if handle.is_null() {
            None
        } else {
            let p = GlobalLock(handle) as *const u16;
            if p.is_null() {
                None
            } else {
                let data = std::slice::from_raw_parts(p, GlobalSize(handle) / 2);
                let s = String::from_utf16(data.split(|c| *c == 0).next().unwrap_or_default()).ok();
                GlobalUnlock(handle);
                s
            }
        };
        CloseClipboard();
        assert!(
            copied.is_some_and(|s| s.contains("cmd.exe")),
            "copy command must transfer Unicode text to the clipboard"
        );
        command(launcher, 18005);
        let mut dialog = null_mut();
        wait(|| {
            dialog = window("ALTRun.Native.Settings", pid);
            !dialog.is_null() && IsWindowVisible(dialog) != 0
        });
        assert_ne!(IsWindowVisible(setting(dialog, "AddToSendTo")), 0);
        assert_eq!(
            SendMessageW(setting(dialog, "PlayPopupNotify"), BM_GETCHECK, 0, 0),
            1
        );
        assert_eq!(
            std::path::Path::new(&text(setting(dialog, "PopupFileName"))),
            sounds.join("Popup.wav")
        );
        let sound_picker = GetDlgCtrlID(setting(dialog, "PopupFileName")) + 100;
        // Clear Drop is the first file and the second actionable row.
        choose_settings_menu(dialog, sound_picker, "settings-sound-menu", |h| h * 3 / 8);
        wait(|| text(setting(dialog, "PopupFileName")) == "亮滴");
        assert_eq!(IsWindowVisible(setting(dialog, "HotKey1")), 0);
        assert!(SendMessageW(setting(dialog, "Lang"), CB_GETCOUNT, 0, 0) >= 3);
        let size = |rect: RECT| (rect.right - rect.left, rect.bottom - rect.top);
        let initial_size = size(bounds(dialog));
        for page in 1..=6 {
            select_page(dialog, page);
            assert_eq!(size(bounds(dialog)), initial_size, "settings page {page}");
            assert_eq!(
                SendMessageW(GetDlgItem(dialog, 2301), LB_GETTOPINDEX, 0, 0),
                0
            );
        }
        assert_eq!(SendMessageW(GetDlgItem(dialog, 2301), LB_GETCOUNT, 0, 0), 7);
        let saved = |line: &str| {
            std::fs::read_to_string(&settings)
                .is_ok_and(|doc| doc.lines().any(|entry| entry == line))
        };
        wait(|| saved("PopupFileName=sounds\\clear-ping.wav"));
        select_page(dialog, 5);
        let auto_hide = setting(dialog, "AutoHide");
        let hide_delay = setting(dialog, "HideDelay");
        assert_eq!(SendMessageW(auto_hide, BM_GETCHECK, 0, 0), 0);
        assert_eq!(text(hide_delay), "3");
        assert_eq!(IsWindowEnabled(hide_delay), 0);
        let disabled = native_snapshot::capture(hide_delay, Some(PW_RENDERFULLCONTENT));
        let colour = |x, y| {
            let index = ((y * disabled.width + x) * 4) as usize;
            &disabled.bgra[index..index + 3]
        };
        let middle = disabled.width / 2;
        let paper = colour(middle, disabled.height / 2);
        let inset = disabled.height / 7;
        assert!(
            (inset..disabled.height - inset).all(|y| colour(middle, y) == paper),
            "a line crosses the disabled number field"
        );
        let mut text_band = disabled.height / 4..disabled.height * 3 / 4;
        assert!(
            text_band.any(|y| (inset..middle).any(|x| colour(x, y) != paper)),
            "the disabled number should remain visible"
        );
        SendMessageW(auto_hide, BM_CLICK, 0, 0);
        assert_ne!(IsWindowEnabled(hide_delay), 0);
        wait(|| saved("AutoHide=1"));
        let commit_delay = |value| {
            set(hide_delay, value);
            notify_control(dialog, hide_delay, EN_KILLFOCUS);
        };
        commit_delay("60");
        assert_eq!(text(hide_delay), "3");
        commit_delay("5");
        wait(|| saved("HideDelay=5"));
        SendMessageW(auto_hide, BM_CLICK, 0, 0);
        assert_eq!(IsWindowEnabled(hide_delay), 0);
        assert_eq!(text(hide_delay), "5");
        wait(|| saved("AutoHide=0"));
        select_page(dialog, 6);
        assert!(GetDlgItem(dialog, 2310).is_null());
        for id in 2360..=2363 {
            assert_ne!(IsWindowVisible(GetDlgItem(dialog, id)), 0);
        }
        let email = GetDlgItem(dialog, 2360);
        let mut class = [0u16; 16];
        let len = GetClassNameW(email, class.as_mut_ptr(), class.len() as i32);
        assert_eq!(String::from_utf16_lossy(&class[..len as usize]), "SysLink");
        assert!(text(email).contains("mailto:weimeng54@qq.com"));
        let releases = FindWindowExW(
            dialog,
            null_mut(),
            wide("Static").as_ptr(),
            wide("https://github.com/weimeng54/ALTRunNext/releases").as_ptr(),
        );
        assert!(!releases.is_null() && IsWindowVisible(releases) != 0);
        select_page(dialog, 0);
        assert_eq!(IsWindowVisible(GetDlgItem(dialog, 2360)), 0);
        command(launcher, 18007);
        wait(|| SendMessageW(GetDlgItem(dialog, 2301), LB_GETCURSEL, 0, 0) == 6);
        for key in [
            "WorkingDirectory",
            "ParamHistoryLimit",
            "AllowDynamicTarget",
            "TraceEnable",
        ] {
            assert!(setting(dialog, key).is_null(), "{key}");
        }
        let region = CreateRectRgn(0, 0, 1, 1);
        wait(|| GetWindowRgn(dialog, region) != 0);
        assert_eq!(PtInRegion(region, 0, 0), 0);
        assert_ne!(PtInRegion(region, 60, 20), 0);
        DeleteObject(region);
        command(dialog, 2314);
        wait(|| IsWindow(dialog) == 0);
        wait(|| {
            dialog = window("ALTRun.Native.Settings", pid);
            if dialog.is_null() {
                // A closed window's UI thread can still be releasing its slot.
                command(launcher, 18005);
                false
            } else {
                IsWindowVisible(dialog) != 0
            }
        });
        select_page(dialog, 0);
        click_tab_and_wait_for_pixels(dialog, 2, "NumberKey", "settings-live-search");
        click_tab_and_wait_for_pixels(dialog, 3, "ShowCommandLine", "settings-live-appearance");
        settings_design(dialog);
        native_snapshot::save(dialog, "settings-general");
        select_page(dialog, 3);
        let preview = GetDlgItem(dialog, 2306);
        assert_ne!(IsWindowVisible(preview), 0);
        set(preview, "cl");
        command(dialog, 2332);
        native_snapshot::save(dialog, "settings-dark-appearance");
        command(dialog, 2331);
        let row = setting(dialog, "RowHeight");
        assert_ne!(IsWindowVisible(row), 0);
        for value in ["2", "26", "025", "024 "] {
            set(row, value);
        }
        notify_control(dialog, row, EN_KILLFOCUS);
        wait(|| SendMessageW(list, LB_GETITEMHEIGHT, 0, 0) == 24);
        wait(|| saved("RowHeight=24"));
        set(row, "99");
        notify_control(dialog, row, EN_KILLFOCUS);
        assert_eq!(text(row), "24");
        assert!(saved("RowHeight=24"));
        command(dialog, 2334);
        let slider = setting(dialog, "BGStrength");
        assert_ne!(IsWindowVisible(slider), 0);
        for value in [42, 55] {
            SendMessageW(slider, TBM_SETPOS, 1, value);
            SendMessageW(dialog, WM_HSCROLL, TB_THUMBTRACK as usize, slider as LPARAM);
        }
        wait(|| saved("BGStrength=55"));
        assert_eq!(text(GetDlgItem(dialog, 2346)), "55");
        SendMessageW(slider, TBM_SETPOS, 1, 74);
        SendMessageW(dialog, WM_HSCROLL, TB_ENDTRACK as usize, slider as LPARAM);
        wait(|| saved("BGStrength=74"));
        command(dialog, 2333);
        native_snapshot::save(dialog, "settings");
        select_page(dialog, 2);
        SendMessageW(setting(dialog, "MatchAnywhere"), BM_CLICK, 0, 0);
        wait(|| saved("MatchAnywhere=0"));
        SendMessageW(setting(dialog, "MatchAnywhere"), BM_CLICK, 0, 0);
        wait(|| saved("MatchAnywhere=1"));
        assert_ne!(RegisterHotKey(null_mut(), 22222, 0, 0x76), 0);
        select_page(dialog, 1);
        let main_key = setting(dialog, "HotKey1");
        assert_ne!(IsWindowVisible(setting(dialog, "LastItemHotKey")), 0);
        native_snapshot::save(dialog, "settings-hotkeys");
        let prior_key = text(main_key);
        SendMessageW(main_key, WM_SETFOCUS, 0, 0);
        SendMessageW(dialog, WM_KEYDOWN, 0x76, 0);
        wait(|| text(GetDlgItem(dialog, 2303)).contains("占用"));
        wait(|| text(main_key) == prior_key);
        assert!(saved(&format!("HotKey1={prior_key}")));
        UnregisterHotKey(null_mut(), 22222);
        assert!(GetDlgItem(dialog, (2500 + setting_index("HotKey1")) as i32).is_null());
        let previous = text(main_key);
        SendMessageW(main_key, WM_SETFOCUS, 0, 0);
        assert_eq!(text(main_key), previous);
        SendMessageW(dialog, WM_KEYDOWN, 0x10, 0);
        assert_eq!(text(main_key), previous);
        SendMessageW(dialog, WM_KEYDOWN, 0x77, 0);
        assert_eq!(text(main_key), "F8");
        SendMessageW(main_key, 0x02a3, 0, 0);
        SendMessageW(dialog, WM_KEYDOWN, 0x76, 0);
        assert_eq!(text(main_key), "F8");
        wait(|| saved("HotKey1=F8"));
        assert!(saved("LastItemHotKey=Ctrl+Alt+F9"));
        assert!(saved("ExtraSetting=keep"));
        select_page(dialog, 0);
        let integration = altrun_probe::integration::Integration::for_data(&data).unwrap();
        assert!(!integration.send_to.exists());
        SendMessageW(setting(dialog, "AddToSendTo"), BM_CLICK, 0, 0);
        wait(|| integration.send_to.exists() && saved("AddToSendTo=1"));
        SendMessageW(setting(dialog, "AddToSendTo"), BM_CLICK, 0, 0);
        wait(|| !integration.send_to.exists() && saved("AddToSendTo=0"));
        command(dialog, 2314);
        wait(|| IsWindow(dialog) == 0);
        UnregisterHotKey(null_mut(), 22221);
        let mut second = Command::new(&exe).arg("--data").arg(&data).spawn().unwrap();
        wait(|| second.try_wait().unwrap().is_some());
        assert!(second.wait().unwrap().success());
        wait(|| IsWindowVisible(launcher) != 0);
        assert!(text(edit).is_empty());
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 3);
        set(edit, "self");
        SendMessageW(edit, WM_KEYDOWN, 13, 0);
        wait(|| marker.exists());
        wait(|| std::fs::read_to_string(&state).is_ok_and(|t| t.contains("F\titem-")));
        command(launcher, 18006);
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 1);
        command(launcher, 18012);
        assert!(text(edit).is_empty());
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 3);
        command(launcher, 18006);
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 1);
        command(launcher, 18003);
        let mut manager = null_mut();
        wait(|| {
            manager = window("ALTRun.Native.ShortcutManager", pid);
            !manager.is_null() && !GetDlgItem(manager, 2115).is_null()
        });
        command(manager, 2122);
        assert_eq!(
            SendMessageW(GetDlgItem(manager, 2101), LVM_GETITEMCOUNT, 0, 0),
            3
        );
        assert!(GetDlgItem(manager, 2151).is_null());
        command(manager, 2114);
        wait(|| IsWindow(manager) == 0);
        for i in 0..100 {
            set(edit, if i % 2 == 0 { "ab" } else { "self" });
        }
        let before = resources(&child.0);
        for i in 0..500 {
            set(edit, if i % 2 == 0 { "ab" } else { "self" });
        }
        assert_eq!(SendMessageW(list, LB_GETCOUNT, 0, 0), 1);
        assert_eq!(SendMessageW(launcher, WM_NULL, 0, 0), 0);
        let after = resources(&child.0);
        assert!(
            after.0 <= before.0 + 8 * 1024 * 1024,
            "private commit grew during ordinary search: {before:?} -> {after:?}"
        );
        assert!(
            after.1 <= before.1 + 8,
            "GDI resource leak: {before:?} -> {after:?}"
        );
        assert!(
            after.2 <= before.2 + 4,
            "USER resource leak: {before:?} -> {after:?}"
        );
        std::fs::create_dir_all("target/ui").unwrap();
        std::fs::write(
            "target/ui/resident-resources.txt",
            format!(
                "synthetic fixture; private commit, GDI, USER\nbefore={before:?}\nafter={after:?}\n"
            ),
        )
        .unwrap();

        command(launcher, 18005);
        let mut settings_window = null_mut();
        wait(|| {
            settings_window = window("ALTRun.Native.Settings", pid);
            !settings_window.is_null() && IsWindowVisible(settings_window) != 0
        });
        command(launcher, 18003);
        wait(|| {
            manager = window("ALTRun.Native.ShortcutManager", pid);
            !manager.is_null()
                && IsWindowVisible(manager) != 0
                && !GetDlgItem(manager, 2114).is_null()
        });
        let name = GetDlgItem(manager, 2103);
        let disk_before = std::fs::read(&data).unwrap();
        set(name, "Synthetic unconfirmed field");
        let lang = setting(settings_window, "Lang");
        SendMessageW(lang, CB_SETCURSEL, 1, 0);
        notify_control(settings_window, lang, CBN_SELENDOK);
        wait(|| saved("Lang=en"));
        wait(|| {
            text(settings_window) == "ALTRunNext · Settings"
                && text(GetDlgItem(settings_window, 2314)) == "Close"
                && text(GetDlgItem(launcher, 18005)) == "Settings"
                && text(GetDlgItem(manager, 2114)) == "Close"
        });
        assert_eq!(text(name), "Synthetic unconfirmed field");
        assert_eq!(std::fs::read(&data).unwrap(), disk_before);
        select_page(settings_window, 3);
        let system_theme = GetDlgItem(settings_window, 2330);
        let light_theme = GetDlgItem(settings_window, 2331);
        let backup = GetDlgItem(settings_window, 2312);
        for (button, label, margin) in [
            (system_theme, "Follow system", 0),
            (backup, "Backup and restore", 28),
        ] {
            let caption = wide(label);
            let dc = GetDC(button);
            let previous = SelectObject(dc, SendMessageW(button, WM_GETFONT, 0, 0) as HFONT);
            let mut extent = SIZE::default();
            assert_ne!(
                GetTextExtentPoint32W(dc, caption.as_ptr(), caption.len() as i32 - 1, &mut extent),
                0
            );
            SelectObject(dc, previous);
            ReleaseDC(button, dc);
            assert_eq!(text(button), label);
            let rect = bounds(button);
            assert!(rect.right - rect.left > extent.cx + margin);
        }
        assert!(bounds(system_theme).right < bounds(light_theme).left);
        assert!(bounds(backup).right < bounds(GetDlgItem(settings_window, 2303)).left);
        native_snapshot::save(settings_window, "settings-segments-en");
        notify_control(manager, name, EN_KILLFOCUS);
        wait(|| {
            altrun_probe::library::Snapshot::open(&data).is_ok_and(|saved| {
                saved
                    .entries
                    .iter()
                    .any(|entry| entry.name == "Synthetic unconfirmed field")
            })
        });
        command(settings_window, 2314);
        wait(|| IsWindow(settings_window) == 0);
        wait(|| {
            settings_window = window("ALTRun.Native.Settings", pid);
            if settings_window.is_null() {
                PostMessageW(launcher, WM_COMMAND, 18005, 0);
            }
            !settings_window.is_null() && IsWindowVisible(settings_window) != 0
        });
        assert_eq!(text(settings_window), "ALTRunNext · Settings");
        assert_eq!(text(GetDlgItem(settings_window, 2314)), "Close");
        for choice in [2, 1] {
            assert_ne!(PostMessageW(settings_window, WM_COMMAND, 2311, 0), 0);
            let mut confirm = null_mut();
            wait(|| {
                confirm = window("ALTRun.Native.Confirmation", pid);
                !confirm.is_null() && !GetDlgItem(confirm, 1).is_null()
            });
            command(confirm, choice);
            wait(|| IsWindow(confirm) == 0);
            if choice == 2 {
                assert!(saved("RowHeight=24"));
            } else {
                wait(|| saved("RowHeight=22") && saved("BGStrength=68"));
                assert_eq!(text(setting(settings_window, "RowHeight")), "22");
            }
        }
        command(settings_window, 2314);
        wait(|| IsWindow(settings_window) == 0);
    }
    drop(child);
    live_settings::slow_writes_and_conflict();
    launcher_wallpaper_reaches_controls_and_empty_rows();
}
