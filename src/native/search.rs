// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::*;

fn selected_text() -> (HWND, HWND, Vec<u16>, Vec<u16>) {
    STATE.with(|cell| {
        let s = cell.borrow();
        let s = s.as_ref().unwrap();
        let e = s.hits.get(s.selected).map(|&i| &s.entries[i]);
        (
            s.title,
            s.command,
            wide(e.map(|e| e.name.as_str()).unwrap_or("ALTRunNext")),
            wide(
                &e.map(|e| {
                    format!(
                        "{}  {}",
                        crate::localization::tr("ui.command_label"),
                        e.command
                    )
                })
                .unwrap_or_default(),
            ),
        )
    })
}

pub(super) fn update_selection() {
    let changed = STATE.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.generation = s.generation.wrapping_add(1);
        std::mem::take(&mut s.error)
    });
    if changed {
        layout_inline_error();
    }
    refresh_selection_text();
}

pub(super) fn refresh_selection_text() {
    let (title, command, name, line) = selected_text();
    unsafe {
        SetWindowTextW(title, name.as_ptr());
        SetWindowTextW(command, line.as_ptr());
        InvalidateRect(command, std::ptr::null(), 1);
    }
}

pub(super) fn refresh() {
    let edit = STATE.with(|c| c.borrow().as_ref().unwrap().edit);
    let query = unsafe {
        let mut buffer = vec![0_u16; GetWindowTextLengthW(edit) as usize + 1];
        let len = GetWindowTextW(edit, buffer.as_mut_ptr(), buffer.len() as i32);
        String::from_utf16_lossy(&buffer[..len as usize])
    };
    // Release RefCell before calling native controls, which may synchronously
    // reenter WM_DRAWITEM. Never keep a mutable state borrow across SendMessage.
    STATE.with(|c| {
        let mut s = c.borrow_mut();
        let s = s.as_mut().unwrap();
        s.generation = s.generation.wrapping_add(1);
        s.current_query = query;
        let query = &s.current_query;
        s.default_list_ready = query.is_empty();
        let mut hits = s
            .index
            .query_options(query, s.preferences.flag("MatchAnywhere"));
        if !s.default_list_ready {
            promote_preference(s, &mut hits);
        }
        s.list_dirty |= hits != s.hits;
        s.hits = hits;
        s.selected = 0;
    });
    render_hits();
}

fn promote_preference(s: &State, hits: &mut [usize]) {
    if s.preferences.flag("RememberFavouratMatch")
        && let Some(id) = s.usage.favourites.get(&s.current_query)
        && let Some(pos) = hits.iter().position(|i| &s.entries[*i].id == id)
        && pos != 0
        && s.index.same_match_priority(
            &s.current_query,
            s.preferences.flag("MatchAnywhere"),
            hits[0],
            hits[pos],
        )
    {
        hits[..=pos].rotate_right(1);
    }
}

pub(super) fn move_selection(delta: isize) {
    let (list, selected) = STATE.with(|c| {
        let mut s = c.borrow_mut();
        let s = s.as_mut().unwrap();
        s.selected = advance(s.selected, s.hits.len(), delta);
        (s.list, s.selected)
    });
    unsafe {
        SendMessageW(list, LB_SETCURSEL, selected, 0);
    }
    update_selection();
}

pub(super) fn reset_search() {
    let (edit, needs_refresh) = STATE.with(|c| {
        let mut state = c.borrow_mut();
        let s = state.as_mut().unwrap();
        s.last_key = 0;
        s.composing = false;
        s.generation = s.generation.wrapping_add(1);
        (s.edit, !s.default_list_ready || s.selected != 0 || s.error)
    });
    unsafe {
        if GetWindowTextLengthW(edit) != 0 {
            // The single-line edit sends EN_CHANGE synchronously.
            SetWindowTextW(edit, [0_u16].as_ptr());
        } else if needs_refresh {
            refresh();
        }
    }
}

pub(super) fn rebuild_index(s: &mut State) {
    panel::invalidate_result_frame();
    s.default_list_ready = false;
    s.list_dirty = true;
    s.index = index_with_usage(&s.entries, &s.usage);
}

pub(super) fn index_with_usage(
    entries: &[Entry],
    usage: &altrun_probe::usage::Usage,
) -> SearchIndex {
    SearchIndex::with_frequencies(entries, |entry| frequency(entry, usage))
}

fn frequency(entry: &Entry, usage: &altrun_probe::usage::Usage) -> i64 {
    let count = usage.counts.get(&entry.id).copied().unwrap_or(0);
    entry
        .frequency
        .saturating_add(count.min(i64::MAX as u64) as i64)
}

pub(super) fn update_frequency(s: &mut State, id: &str) {
    if let Some(index) = s.entries.iter().position(|entry| entry.id == id) {
        s.index
            .set_frequency(index, frequency(&s.entries[index], &s.usage));
        s.default_list_ready = false;
    }
}

pub(super) fn choose_number(digit: usize) {
    let chosen = STATE.with(|c| {
        let mut s = c.borrow_mut();
        let s = s.as_mut().unwrap();
        let index = (digit + 9) % 10;
        if index < s.hits.len() {
            s.selected = index;
            Some((s.list, index))
        } else {
            None
        }
    });
    if let Some((list, index)) = chosen {
        unsafe { SendMessageW(list, LB_SETCURSEL, index, 0) };
        update_selection();
        launch_selected();
    }
}

pub(super) fn recent() {
    reset_search();
    STATE.with(|c| {
        let mut s = c.borrow_mut();
        let s = s.as_mut().unwrap();
        s.default_list_ready = false;
        let hits = s
            .usage
            .recent
            .iter()
            .filter_map(|id| {
                s.entries.iter().position(|e| {
                    &e.id == id && e.kind == altrun_probe::library::EntryKind::Command
                })
            })
            .collect();
        s.list_dirty |= hits != s.hits;
        s.hits = hits;
        s.selected = 0;
    });
    render_hits();
}
