// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

mod dialog;

use super::{EDITOR, commit, show_selected_in_list, status};
use crate::{
    localization,
    windows::file_picker::{file_types, open_file},
};
use altrun_probe::{Entry, browser_bookmarks, library};
use windows_sys::Win32::Foundation::HWND;

enum Preview {
    LaunchItems {
        existing: usize,
        rows: Vec<Incoming>,
        replace: bool,
        ignored: usize,
    },
    Bookmarks {
        current: Vec<Entry>,
        rows: Vec<browser_bookmarks::PreviewRow>,
    },
}

struct Incoming {
    entry: Entry,
    conflict: &'static str,
}

struct Accepted {
    entries: Vec<Entry>,
    replace: bool,
}

impl Preview {
    fn launch(current: &[Entry], import: library::ShortcutImport) -> Self {
        let conflicts = library::append_conflicts(current, &import.entries);
        let rows = import
            .entries
            .into_iter()
            .zip(conflicts)
            .map(|(entry, conflict)| Incoming { entry, conflict })
            .collect();
        Self::LaunchItems {
            existing: current.len(),
            rows,
            replace: false,
            ignored: import.ignored_lines,
        }
    }
}

fn current_items() -> Vec<Entry> {
    EDITOR.with(|state| state.borrow().as_ref().unwrap().file.entries.clone())
}

fn apply(result: Accepted) {
    let count = result.entries.len();
    if count == 0 {
        return;
    }
    let replace = result.replace;
    if let Err(error) = commit::change(|entries, selected| {
        if replace {
            *entries = result.entries;
            *selected = 0;
        } else {
            *selected = entries.len();
            entries.extend(result.entries);
        }
        Ok(())
    }) {
        status(&error, true);
        return;
    }
    show_selected_in_list();
    let key = if replace {
        "ui.import_replaced"
    } else {
        "ui.import_appended"
    };
    status(
        &localization::message(key, &[("count", &count.to_string())]),
        false,
    );
}

pub(super) fn launch_items(owner: HWND) {
    import(owner, false);
}

pub(super) fn bookmarks(owner: HWND) {
    import(owner, true);
}

fn import(owner: HWND, bookmarks: bool) {
    let (title, filters) = if bookmarks {
        (
            "ui.browser_bookmarks_title",
            file_types(&[("ui.browser_bookmarks_html", "*.html;*.htm")]),
        )
    } else {
        (
            "ui.import_launch_items_title",
            file_types(&[
                ("ui.import_launch_items_files", "*.tsv;*.txt"),
                ("ui.all_files", "*.*"),
            ]),
        )
    };
    while let Some(path) = open_file(owner, &filters) {
        let current = current_items();
        let preview = if bookmarks {
            browser_bookmarks::read(&path).map(|items| Preview::Bookmarks {
                rows: browser_bookmarks::preview(items, &current),
                current,
            })
        } else {
            library::import_shortcuts(&path).map(|items| Preview::launch(&current, items))
        };
        let filename = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        match preview {
            Ok(preview) => {
                match dialog::open(owner, title, &filename, Some(preview), "") {
                    dialog::Outcome::Accepted(result) => apply(result),
                    dialog::Outcome::Retry => continue,
                    dialog::Outcome::Cancelled => {}
                }
                break;
            }
            Err(error) => {
                if !matches!(
                    dialog::open(owner, title, &filename, None, &localization::tr(&error)),
                    dialog::Outcome::Retry
                ) {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_reserves_only_importable_aliases_and_preserves_order() {
        let rows =
            altrun_probe::parse_entries("calc\tCalculator\tcalc.exe\t0\na\ta\ta.exe\t0\n").unwrap();
        let mut incoming = altrun_probe::parse_entries(
            " CALC \tReplacement\tx.exe\t0\npaint\tPaint\tmspaint.exe\t0\npaint\tPaint clone\tx.exe\t0\nterm\tTerminal\twt.exe\t0\n",
        ).unwrap();
        incoming[3].id = rows[1].id.clone();
        let Preview::LaunchItems { rows, replace, .. } = Preview::launch(
            &rows,
            library::ShortcutImport {
                entries: incoming,
                ignored_lines: 0,
            },
        ) else {
            unreachable!()
        };
        assert!(!replace);
        assert_eq!(
            rows.iter().map(|row| row.conflict).collect::<Vec<_>>(),
            [
                "ui.import_conflict_alias",
                "",
                "ui.import_conflict_alias",
                "ui.import_conflict_id"
            ]
        );
        assert_eq!(rows[1].entry.alias, "paint");
    }
}
