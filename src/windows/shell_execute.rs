// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

//! Windows Shell execution shared by launch, test and Send To.
use crate::ui::wide;
use altrun_probe::{
    Entry,
    launch::{LaunchContext, LaunchRequest, ShowMode, resolve_entry},
};
use std::mem::zeroed;
use windows_sys::Win32::{
    Foundation::{ERROR_CANCELLED, GetLastError},
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub(crate) fn execute_request(request: &LaunchRequest) -> Result<(), String> {
    execute_request_with(request, ShowMode::Normal, None, false)
}

pub(crate) fn execute_entry(
    entry: &Entry,
    parameter: Option<&str>,
    context: &LaunchContext,
) -> Result<(), String> {
    let (request, mode, directory) = resolve_entry(entry, parameter, context)?;
    execute_request_with(&request, mode, directory.as_deref(), entry.run_as_admin)
}

fn supports_elevation(file: &str) -> bool {
    let path = std::path::Path::new(file);
    if file.contains("://")
        || file
            .split_once(':')
            .is_some_and(|(prefix, _)| prefix.len() != 1 && !path.is_absolute())
    {
        return false;
    }
    match path.extension() {
        Some(extension) => {
            extension.eq_ignore_ascii_case("exe") || extension.eq_ignore_ascii_case("com")
        }
        None => !file.contains([':', '\\', '/']),
    }
}

fn launch_failure(code: u32, elevated: bool) -> &'static str {
    if elevated && code == ERROR_CANCELLED {
        "ui.administrator_launch_cancelled"
    } else {
        "error.launch_failed"
    }
}

fn launch_verb(file: &str, run_as_admin: bool) -> Option<&'static str> {
    if run_as_admin {
        return Some("runas");
    }
    let path = std::path::Path::new(file);
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("cpl"))
        && (!file.contains(':') || path.is_absolute())
    {
        // The Control Panel file association can register an action other than "open".
        None
    } else {
        Some("open")
    }
}

fn execute_request_with(
    request: &LaunchRequest,
    mode: ShowMode,
    directory: Option<&str>,
    run_as_admin: bool,
) -> Result<(), String> {
    use windows_sys::Win32::System::Com::*;
    if run_as_admin && !supports_elevation(&request.file) {
        return Err("ui.administrator_requires_program".into());
    }
    let file = wide(&request.file);
    let parameters = wide(&request.parameters);
    let directory = match directory {
        Some(directory) => wide(directory),
        None => {
            let profile = std::env::var_os("USERPROFILE")
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_absolute() && path.is_dir());
            let directory = profile.map_or_else(altrun_probe::windows_system_directory, Ok)?;
            wide(&directory.to_string_lossy())
        }
    };
    unsafe {
        let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        if hr < 0 {
            return Err("error.launch_failed".into());
        }
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = std::mem::size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        // lpVerb must outlive ShellExecuteExW, just like file and parameters.
        let verb = launch_verb(&request.file, run_as_admin).map(wide);
        info.lpVerb = verb
            .as_ref()
            .map_or(std::ptr::null(), |value| value.as_ptr());
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.lpDirectory = directory.as_ptr();
        info.nShow = match mode {
            ShowMode::Normal => SW_SHOWNORMAL,
            ShowMode::Maximized => SW_SHOWMAXIMIZED,
            ShowMode::Minimized => SW_SHOWMINNOACTIVE,
            ShowMode::Hidden => SW_HIDE,
        };
        let ok = ShellExecuteExW(&mut info);
        let error = GetLastError();
        CoUninitialize();
        if ok != 0 {
            Ok(())
        } else {
            Err(launch_failure(error, run_as_admin).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SXS_CANT_GEN_ACTCTX};

    #[test]
    fn control_panel_files_use_the_default_shell_action() {
        assert_eq!(launch_verb("appwiz.cpl", false), None);
        assert_eq!(launch_verb(r"C:\Windows\System32\APPWIZ.CPL", false), None);
        assert_eq!(launch_verb("notepad.exe", false), Some("open"));
        assert_eq!(
            launch_verb("https://example.com/item.cpl", false),
            Some("open")
        );
        assert_eq!(launch_verb("notepad.exe", true), Some("runas"));
    }

    #[test]
    fn launch_errors_use_short_messages_without_system_codes() {
        let cases = [
            (ERROR_SXS_CANT_GEN_ACTCTX, false, "error.launch_failed"),
            (ERROR_FILE_NOT_FOUND, false, "error.launch_failed"),
            (ERROR_CANCELLED, true, "ui.administrator_launch_cancelled"),
            (u32::MAX, false, "error.launch_failed"),
        ];
        for (code, elevated, expected) in cases {
            let key = launch_failure(code, elevated);
            assert_eq!(key, expected);
            assert!(altrun_probe::localization::is_key(key));
        }
        altrun_probe::localization::install("zh-Hans");
        assert_eq!(
            altrun_probe::localization::tr(launch_failure(ERROR_SXS_CANT_GEN_ACTCTX, false)),
            "无法启动，请检查命令或文件路径。"
        );
        altrun_probe::localization::follow_active();
    }
}
