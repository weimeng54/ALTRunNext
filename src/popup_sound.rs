// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use crate::preferences::DEFAULT_POPUP_SOUND;
use std::path::{Path, PathBuf};

const FOLDER: &str = "sounds";
const PACKAGED: [(&str, &str, &str); 5] = [
    ("", DEFAULT_POPUP_SOUND, "ui.sound_original"),
    ("builtin:ceramic", "ceramic.wav", "ui.sound_ceramic"),
    ("builtin:clear-ping", "clear-ping.wav", "ui.sound_ping"),
    ("builtin:snap", "snap.wav", "ui.sound_snap"),
    ("builtin:glass", "glass.wav", "ui.sound_glass"),
];

fn legacy_file(value: &str) -> Option<&'static str> {
    if value.eq_ignore_ascii_case(DEFAULT_POPUP_SOUND) {
        return Some(DEFAULT_POPUP_SOUND);
    }
    PACKAGED
        .iter()
        .find(|(id, _, _)| *id == value)
        .map(|(_, file, _)| *file)
}

fn profile_dir(data: &Path) -> &Path {
    data.parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

pub fn default_directory(data: &Path) -> PathBuf {
    profile_dir(data).join(FOLDER)
}

pub fn path(data: &Path, value: &str) -> Option<PathBuf> {
    if let Some(file) = legacy_file(value) {
        return Some(default_directory(data).join(file));
    }
    let path = Path::new(value);
    (is_wave(path) && !value.ends_with(['\\', '/'])).then(|| profile_dir(data).join(path))
}

pub fn directory(data: &Path, value: &str) -> PathBuf {
    if value.ends_with(['\\', '/']) {
        return profile_dir(data).join(value);
    }
    path(data, value)
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| default_directory(data))
}

pub fn files(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(directory)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| is_wave(path))
        .collect();
    files.sort_by_cached_key(|path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase()
    });
    files
}

fn is_wave(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
}

pub fn label(data: &Path, path: &Path) -> Option<&'static str> {
    let file = path.file_name()?;
    if path.parent()? != default_directory(data) {
        return None;
    }
    PACKAGED
        .iter()
        .find(|(_, name, _)| file.eq_ignore_ascii_case(name))
        .map(|(_, _, label)| *label)
}

pub fn setting_value(data: &Path, path: &Path) -> String {
    path.strip_prefix(profile_dir(data))
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

pub(crate) fn uses_packaged_audio(data: &Path, value: &str) -> bool {
    path(data, value).is_some_and(|path| label(data, &path).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn sound_folder_lists_only_current_wav_files() {
        let root = std::env::temp_dir().join(crate::library::new_id());
        let data = root.join("shortcuts.tsv");
        let sounds = default_directory(&data);
        assert!(files(&sounds).is_empty());
        fs::create_dir_all(sounds.join("folder.wav")).unwrap();
        let renamed = sounds.join("My sound.WAV");
        fs::write(&renamed, []).unwrap();
        fs::write(sounds.join("note.txt"), []).unwrap();
        assert_eq!(files(&sounds), std::slice::from_ref(&renamed));
        let value = setting_value(&data, &renamed);
        assert_eq!(path(&data, &value).as_ref(), Some(&renamed));
        assert_eq!(directory(&data, &value), sounds);
        assert_eq!(
            path(&data, "builtin:clear-ping"),
            Some(sounds.join("clear-ping.wav"))
        );
        fs::remove_file(renamed).unwrap();
        assert!(files(&sounds).is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
