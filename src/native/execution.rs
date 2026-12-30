// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

mod parameter;
pub(super) use parameter::{defer_intake, focus_parameter, open_parameter, parameter_open};

const MAX_PENDING_LAUNCHES: usize = 3;

pub(super) struct LaunchAttempt {
    generation: u64,
    id: String,
    query: String,
    parameter: Option<String>,
    prompt: Option<HWND>,
    foreground: HWND,
    elevated: bool,
}

pub(super) type LaunchResult = (u64, Result<(), String>);

enum Admission {
    Ready,
    Duplicate,
    Busy(&'static str),
}

pub(super) fn delete_selected_command(hwnd: HWND) {
    let target = STATE.with(|cell| {
        let state = cell.borrow();
        let s = state.as_ref().unwrap();
        if parameter_open() || s.composing {
            return None;
        }
        let entry = s
            .hits
            .get(s.selected)
            .and_then(|&index| s.entries.get(index))?;
        Some((entry.clone(), s.data_path.clone(), s.library_sender.clone()))
    });
    let Some((entry, path, sender)) = target else {
        return;
    };
    let label = format!("{} · {}", entry.alias, entry.name);
    let message =
        move || crate::localization::message("ui.confirm_delete_command", &[("item", &label)]);
    CONFIRMING_DELETE.set(true);
    let confirmed = crate::ui::dialogs::input::confirm_details(hwnd, "ui.delete", message, None);
    CONFIRMING_DELETE.set(false);
    let delay = STATE.with(|c| c.borrow().as_ref().unwrap().preferences.auto_hide_delay());
    if delay > 0 {
        unsafe { SetTimer(hwnd, AUTO_HIDE, delay as u32 * 1000, None) };
    }
    if confirmed
        && !RESTORING_BACKUP.get()
        && let Err(error) = crate::manager::remove_from_launcher(&path, &entry, &sender, hwnd)
    {
        show_inline_error(&error);
    }
}

pub(super) fn launch_selected() {
    launch_selected_with(false);
}

pub(super) fn launch_selected_with(run_as_admin: bool) {
    let (enabled, allow, entry, hwnd, query) = STATE.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        (
            s.enabled,
            s.allow_launch,
            s.hits
                .get(s.selected)
                .map(|&index| s.entries[index].clone()),
            s.hwnd,
            s.current_query.clone(),
        )
    });
    if parameter_open() {
        return;
    }
    let Some(mut entry) = entry else {
        if !run_as_admin && enabled && !query.trim().is_empty() {
            crate::manager::enqueue_action(query, VK_INSERT);
            open_manager();
        }
        return;
    };
    entry.run_as_admin |= run_as_admin;
    if !enabled {
        if entry.run_as_admin {
            return;
        }
        if allow
            && entry.command == "notepad.exe"
            && let Ok(path) = altrun_probe::safe_notepad_path()
        {
            let _ = std::process::Command::new(path).spawn();
        }
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
        return;
    }
    let admission = STATE.with(|c| {
        let state = c.borrow();
        let launches = &state.as_ref().unwrap().launches;
        if launches.iter().any(|attempt| attempt.id == entry.id) {
            return Admission::Duplicate;
        }
        if launches.len() >= MAX_PENDING_LAUNCHES {
            return Admission::Busy("ui.launches_busy");
        }
        if entry.run_as_admin && launches.iter().any(|attempt| attempt.elevated) {
            return Admission::Busy("ui.administrator_launch_busy");
        }
        Admission::Ready
    });
    match admission {
        Admission::Ready => {}
        Admission::Duplicate => return,
        Admission::Busy(message) => {
            panel::set_inline_error(message);
            return;
        }
    }
    if altrun_probe::launch::requires_input(&entry) {
        parameter::enqueue(hwnd, entry, query);
        return;
    }
    start_launch(entry, query, None, None);
}

fn start_launch(entry: Entry, query: String, parameter: Option<String>, prompt: Option<HWND>) {
    let (hwnd, foreground, generation, mut context, result_sender) = STATE.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.generation = s.generation.wrapping_add(1);
        s.launches.push(LaunchAttempt {
            generation: s.generation,
            id: entry.id.clone(),
            query,
            parameter: parameter.clone(),
            prompt,
            foreground: null_mut(),
            elevated: entry.run_as_admin,
        });
        (
            s.hwnd,
            s.context.window_id as HWND,
            s.generation,
            s.context.clone(),
            s.launch_sender.clone(),
        )
    });
    if prompt.is_none() {
        unsafe { ShowWindow(hwnd, SW_HIDE) };
        let after_hide = unsafe { GetForegroundWindow() };
        STATE.with(|cell| {
            let mut state = cell.borrow_mut();
            if let Some(attempt) = state
                .as_mut()
                .unwrap()
                .launches
                .iter_mut()
                .find(|attempt| attempt.generation == generation)
            {
                attempt.foreground = if after_hide.is_null() {
                    foreground
                } else {
                    after_hide
                };
            }
        });
    }
    let owner = hwnd as usize;
    let language = crate::localization::current();
    let sender = result_sender.clone();
    // All path checks, environment expansion, COM initialization and shell work
    // happen off the resident UI thread. No implicit cmd.exe is introduced.
    let spawned = std::thread::Builder::new().spawn(move || {
        crate::localization::install_snapshot(language);
        if entry.open_target.is_none()
            && altrun_probe::launch::has_context(&entry.command)
            && entry.command.contains("%c")
        {
            context.clipboard = clipboard_text();
        }
        #[cfg(debug_assertions)]
        wait_for_test_gate(&entry.id);
        let result = execute_entry(&entry, parameter.as_deref(), &context);
        if sender.send((generation, result)).is_ok() {
            unsafe { PostMessageW(owner as HWND, LAUNCH_DONE, 0, 0) };
        }
    });
    if spawned.is_err() {
        let _ = result_sender.send((generation, Err("error.launch_failed".into())));
        unsafe { PostMessageW(hwnd, LAUNCH_DONE, 0, 0) };
    }
}

#[cfg(debug_assertions)]
fn wait_for_test_gate(id: &str) {
    use windows_sys::Win32::System::Threading::{OpenEventW, WaitForSingleObject};
    let Ok(prefix) = std::env::var("ALTRUN_TEST_LAUNCH_GATE_PREFIX") else {
        return;
    };
    let name = wide(&format!("{prefix}-{id}"));
    const SYNCHRONIZE: u32 = 0x0010_0000;
    unsafe {
        let gate = OpenEventW(SYNCHRONIZE, 0, name.as_ptr());
        if !gate.is_null() {
            WaitForSingleObject(gate, 15000);
            CloseHandle(gate);
        }
    }
}

pub(super) fn finish_launches() {
    while let Some((generation, result)) =
        STATE.with(|c| c.borrow().as_ref()?.launch_results.try_recv().ok())
    {
        finish_launch(generation, result);
    }
}

fn finish_launch(generation: u64, result: Result<(), String>) {
    let attempt = STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let s = state.as_mut()?;
        let index = s
            .launches
            .iter()
            .position(|attempt| attempt.generation == generation)?;
        let LaunchAttempt {
            id,
            query,
            parameter,
            prompt,
            foreground,
            ..
        } = s.launches.swap_remove(index);
        if result.is_ok() {
            for pending in &mut s.launches {
                if pending.generation < generation && pending.query == query {
                    pending.query.clear();
                }
            }
            let change = UsageChange::Launch {
                id: id.clone(),
                query,
                parameter,
                limit: s.preferences.number("ParamHistoryLimit") as usize,
            };
            change.clone().apply(&mut s.usage);
            s.usage_writer.publish(change);
            super::search::update_frequency(s, &id);
        }
        Some((generation == s.generation, prompt, foreground))
    });
    let Some((current, prompt, foreground)) = attempt else {
        return;
    };
    trace_event(if result.is_ok() {
        "launch_succeeded"
    } else {
        "launch_failed"
    });
    if let Some(prompt) = prompt {
        if unsafe { IsWindow(prompt) } != 0 {
            crate::ui::dialogs::input::finish_parameter(prompt, result);
        }
    } else if current
        && !parameter_open()
        && !CONFIRMING_DELETE.get()
        && unsafe { GetForegroundWindow() } == foreground
        && let Err(message) = result
    {
        show_inline_error(&message);
    }
}

pub(super) fn working_directory(
    preferences: &altrun_probe::preferences::Preferences,
    data_path: &std::path::Path,
) -> (String, bool) {
    let parent = data_path.parent().unwrap_or(std::path::Path::new("."));
    let configured = preferences.get("WorkingDirectory");
    if configured.is_empty() {
        (parent.to_string_lossy().into_owned(), false)
    } else {
        (parent.join(configured).to_string_lossy().into_owned(), true)
    }
}

pub(super) fn capture_context() {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_null() {
            return;
        }
        let mut process = 0;
        GetWindowThreadProcessId(foreground, &mut process);
        if process == std::process::id() {
            return;
        }
        let title = edit_text(foreground);
        let mut class = [0u16; 256];
        let n = GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32);
        STATE.with(|c| {
            let mut s = c.borrow_mut();
            let s = s.as_mut().unwrap();
            s.context.window_id = foreground as usize;
            s.context.window_title = title;
            s.context.window_class = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        });
    }
}

pub(super) fn selected_action(copy: bool) {
    let entry = STATE.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        s.hits
            .get(s.selected)
            .map(|i| (s.entries[*i].clone(), s.context.clone()))
    });
    if let Some((entry, context)) = entry {
        if copy {
            let owner = STATE.with(|c| c.borrow().as_ref().unwrap().hwnd);
            if let Err(e) = copy_text(owner, &entry.command) {
                show_inline_error(&e);
            }
        } else {
            let language = crate::localization::current();
            let palette = theme::Snapshot::capture();
            std::thread::spawn(move || {
                let base = if entry.working_directory.is_empty() {
                    context.base_directory
                } else {
                    entry.working_directory
                };
                let directory = if entry.open_target.is_some() {
                    std::path::Path::new(&entry.command)
                        .parent()
                        .map(std::path::Path::to_path_buf)
                        .ok_or_else(|| "ui.could_not_find_the_target_s_folder".to_owned())
                } else {
                    altrun_probe::local_target::directory(
                        &entry.command,
                        std::path::Path::new(&base),
                    )
                };
                match directory {
                    Ok(parent) => {
                        let _ = execute_request(&altrun_probe::launch::LaunchRequest {
                            file: parent.to_string_lossy().into_owned(),
                            parameters: String::new(),
                        });
                    }
                    Err(error) => {
                        palette.install();
                        crate::localization::install_snapshot(language);
                        crate::ui::show_error(&error);
                    }
                }
            });
        }
    }
}

fn trace_event(event: &'static str) {
    let path = STATE.with(|c| {
        let s = c.borrow();
        let s = s.as_ref().unwrap();
        s.preferences
            .flag("TraceEnable")
            .then(|| s.data_path.with_extension("diagnostic.log"))
    });
    if let Some(path) = path {
        std::thread::spawn(move || {
            use std::io::Write;
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
            {
                let _ = writeln!(f, "{stamp}\t{event}");
            }
        });
    }
}
