// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use super::{Backup, Contents, RestoreSelection};
use crate::{Entry, localization::io_reason};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

const FILES: [&str; 3] = ["shortcuts.tsv", "settings.ini", "state.tsv"];

fn write_file(
    path: &Path,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(io_reason)?;
    writer(&mut file)
        .and_then(|()| file.sync_all())
        .map_err(io_reason)
}

#[cfg(windows)]
pub(crate) fn move_into_place(path: &Path, stage: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
    };
    let wide = |p: &Path| {
        p.as_os_str()
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let result = unsafe {
        MoveFileExW(
            wide(stage).as_ptr(),
            wide(path).as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn move_into_place(path: &Path, stage: &Path) -> std::io::Result<()> {
    fs::rename(stage, path)
}

pub(crate) fn write_atomic(
    path: &Path,
    writer: impl FnOnce(&mut File) -> std::io::Result<()>,
) -> Result<(), String> {
    let stage = path.with_file_name(format!(".altrun-write-{}", crate::library::new_id()));
    let result =
        write_file(&stage, writer).and_then(|()| move_into_place(path, &stage).map_err(io_reason));
    let _ = fs::remove_file(stage);
    result
}

fn target(data: &Path, index: usize) -> PathBuf {
    match index {
        0 => data.to_path_buf(),
        _ => data.with_extension(FILES[index]),
    }
}

fn journal(data: &Path) -> PathBuf {
    let mut name = data
        .file_name()
        .unwrap_or_else(|| std::ffi::OsStr::new("shortcuts.tsv"))
        .to_os_string();
    name.push(".restore");
    adjacent(data).join(name)
}

fn adjacent(data: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(path) = crate::installed_profile::auxiliary(data) {
        return path;
    }
    data.parent().unwrap_or_else(|| Path::new(".")).into()
}

fn replace_target(path: &Path, stage: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if crate::installed_profile::auxiliary(path).is_some() {
        let bytes = fs::read(stage).map_err(io_reason)?;
        return crate::installed_profile::write_contents(path, &bytes).map_err(io_reason);
    }
    move_into_place(path, stage).map_err(io_reason)
}

fn regular(path: &Path, directory: bool) -> Result<bool, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(io_reason(err)),
    };
    if (if directory {
        meta.is_dir()
    } else {
        meta.is_file()
    }) && !meta.file_type().is_symlink()
    {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes()
                & windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT
                != 0
            {
                return Err(super::invalid());
            }
        }
        return Ok(true);
    }
    Err(super::invalid())
}

fn ready_marker(dir: &Path) -> PathBuf {
    dir.join("prepared")
}

fn clean(dir: &Path) -> Result<(), String> {
    // Detach the journal atomically so a crash during cleanup cannot cause a rollback.
    let done = dir.with_file_name(format!(
        ".altrun-restore-finished-{}",
        crate::library::new_id()
    ));
    move_into_place(&done, dir).map_err(io_reason)?;
    let _ = fs::remove_dir_all(done);
    Ok(())
}

fn checkpoint(dir: &Path, data: &Path) -> Result<[Option<Vec<u8>>; 3], String> {
    let mut originals = [None, None, None];
    for (i, file) in FILES.iter().enumerate() {
        let live = target(data, i);
        if regular(&live, false)? {
            let old = super::required(&live, file)?;
            write_file(&dir.join(format!("old-{i}")), |f| f.write_all(&old))?;
            originals[i] = Some(old);
        } else {
            write_file(&dir.join(format!("absent-{i}")), |_| Ok(()))?;
        }
    }
    Ok(originals)
}

pub fn recover(data: &Path) -> Result<(), String> {
    #[cfg(windows)]
    if crate::installed_profile::lock(data)?.is_some() {
        return Ok(());
    }
    recover_unlocked(data)
}

pub(crate) fn recover_unlocked(data: &Path) -> Result<(), String> {
    let dir = journal(data);
    if !regular(&dir, true)? {
        return Ok(());
    }
    if regular(&ready_marker(&dir), false)? {
        if regular(&dir.join("committed"), false)? {
            return clean(&dir);
        }
        // Validate the entire journal before changing any live file.
        let mut originals = Vec::new();
        for (i, file) in FILES.iter().enumerate() {
            let old = dir.join(format!("old-{i}"));
            let absent = dir.join(format!("absent-{i}"));
            let exists = regular(&old, false)?;
            if exists == regular(&absent, false)? {
                return Err(super::invalid());
            }
            originals.push(if exists {
                Some(super::required(&old, file)?)
            } else {
                None
            });
        }
        for (i, old) in originals.into_iter().enumerate() {
            // A portable replacement consumes its stage. Installed writes keep
            // the stage since replacing the directory entry requires elevation.
            let live = target(data, i);
            #[cfg(windows)]
            let in_place = crate::installed_profile::auxiliary(&live).is_some();
            #[cfg(not(windows))]
            let in_place = false;
            if !regular(&dir.join(format!("pending-{i}")), false)?
                || (!in_place && regular(&dir.join(format!("next-{i}")), false)?)
            {
                continue;
            }
            let actual = if regular(&live, false)? {
                super::file(&live, FILES[i])?
            } else {
                None
            };
            if old != actual {
                if let Some(bytes) = old {
                    #[cfg(windows)]
                    if in_place {
                        crate::installed_profile::write_contents(&live, &bytes)
                            .map_err(io_reason)?;
                        continue;
                    }
                    write_atomic(&live, |f| f.write_all(&bytes))?;
                } else {
                    fs::remove_file(&live).map_err(io_reason)?;
                }
            }
        }
        let media_name = super::required(&dir.join("media"), super::MANIFEST)?;
        let name = std::str::from_utf8(&media_name).map_err(|_| super::invalid())?;
        if let Some(suffix) = name.strip_prefix("altrun-media-")
            && !suffix.is_empty()
            && suffix
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            let media = adjacent(data).join(name);
            if regular(&media, true)? {
                for name in [super::BACKGROUND, super::SOUND] {
                    let path = media.join(name);
                    if regular(&path, false)? {
                        fs::remove_file(path).map_err(io_reason)?;
                    }
                }
                fs::remove_dir(media).map_err(io_reason)?;
            }
        }
    }
    clean(&dir)
}

pub fn recovery_pending(data: &Path) -> bool {
    let dir = journal(data);
    dir.join("prepared").exists() && !dir.join("committed").exists()
}

pub fn apply(data: &Path, backup: Backup, integrations: (bool, bool)) -> Result<PathBuf, String> {
    if backup.contents() != Contents::ALL {
        return Err(super::invalid());
    }
    apply_restore(data, backup, integrations, None)
}

pub fn apply_selected(
    data: &Path,
    backup: Backup,
    integrations: (bool, bool),
    selection: RestoreSelection,
    expected: &[Entry],
) -> Result<PathBuf, String> {
    apply_restore(data, backup, integrations, Some((selection, expected)))
}

fn apply_restore(
    data: &Path,
    backup: Backup,
    integrations: (bool, bool),
    selected: Option<(RestoreSelection, &[Entry])>,
) -> Result<PathBuf, String> {
    let dir = journal(data);
    #[cfg(windows)]
    let installed = crate::installed_profile::lock(data)?;
    #[cfg(windows)]
    let needs_recovery = installed.is_none();
    #[cfg(not(windows))]
    let needs_recovery = true;
    if needs_recovery {
        recover_unlocked(data)?;
    }
    let root = adjacent(data);
    let current_zip = root.join(format!(
        "ALTRunNext-before-restore-{}.zip",
        crate::library::new_id()
    ));
    fs::create_dir(&dir).map_err(io_reason)?;
    let media_name = format!("altrun-media-{}", crate::library::new_id());
    let media_path = root.join(&media_name);
    let media_relative = media_path
        .strip_prefix(data.parent().unwrap_or_else(|| Path::new(".")))
        .unwrap_or_else(|_| Path::new(&media_name));
    let result = (|| {
        let originals = checkpoint(&dir, data)?;
        let [items, history] = if let Some((selection, expected)) = selected {
            selection.prepare(
                &backup,
                expected,
                originals[0].as_deref().unwrap_or_default(),
                originals[2].as_deref().unwrap_or_default(),
            )?
        } else {
            [Some(backup.shortcuts), Some(backup.history)]
        };
        // The automatic backup and the journal refer to the very same saved bytes.
        Backup::from_profile(data, originals, Contents::ALL)?.write(&current_zip)?;
        write_file(&dir.join("media"), |file| {
            file.write_all(media_name.as_bytes())
        })?;
        let (settings, bg, sound) = if selected.is_none_or(|(s, _)| s.contents.settings) {
            let mut settings = backup.settings;
            settings.set("AutoRun", if integrations.0 { "1" } else { "0" })?;
            settings.set("AddToSendTo", if integrations.1 { "1" } else { "0" })?;
            if backup.background.is_some() {
                let path = media_relative.join(super::BACKGROUND);
                settings.set("BGFileName", &path.to_string_lossy())?;
            } else {
                settings.set("BGFileName", "")?;
                settings.set("ShowSkin", "0")?;
            }
            if backup.sound.is_some() {
                let path = media_relative.join(super::SOUND);
                settings.set("PopupFileName", &path.to_string_lossy())?;
            } else if !crate::popup_sound::uses_packaged_audio(&settings.get("PopupFileName")) {
                settings.set("PopupFileName", crate::preferences::DEFAULT_POPUP_SOUND)?;
            }
            (
                Some(settings.text().into_bytes()),
                backup.background,
                backup.sound,
            )
        } else {
            (None, None, None)
        };
        let updates = [items, settings, history];
        for (i, bytes) in updates.iter().enumerate() {
            if let Some(bytes) = bytes {
                super::validate_size(&target(data, i), bytes.len(), super::entry_limit(FILES[i]))?;
                write_file(&dir.join(format!("next-{i}")), |f| f.write_all(bytes))?;
            }
        }
        write_atomic(&ready_marker(&dir), |_| Ok(()))?;
        if bg.is_some() || sound.is_some() {
            fs::create_dir(&media_path).map_err(io_reason)?;
            if let Some(bytes) = bg {
                write_file(&media_path.join(super::BACKGROUND), |f| f.write_all(&bytes))?;
            }
            if let Some(bytes) = sound {
                write_file(&media_path.join(super::SOUND), |f| f.write_all(&bytes))?;
            }
        }
        for (i, file) in FILES.iter().enumerate() {
            let live = target(data, i);
            let old = super::file(&dir.join(format!("old-{i}")), file)?;
            let actual = if regular(&live, false)? {
                super::file(&live, file)?
            } else {
                None
            };
            if actual != old {
                return Err("backup.changed_since_prepare".into());
            }
            if updates[i].is_some() {
                write_atomic(&dir.join(format!("pending-{i}")), |_| Ok(()))?;
                replace_target(&live, &dir.join(format!("next-{i}")))?;
            }
        }
        write_atomic(&dir.join("committed"), |_| Ok(()))
    })();
    match result {
        Ok(()) => {
            let _ = clean(&dir);
            Ok(current_zip)
        }
        Err(error) => match recover_unlocked(data) {
            Ok(()) => Err(error),
            Err(rollback) => Err(crate::localization::message(
                "backup.recovery_pending",
                &[(
                    "detail",
                    &format!(
                        "{} · {}",
                        crate::localization::tr(&error),
                        crate::localization::tr(&rollback)
                    ),
                )],
            )),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_restore_recovers_existing_and_absent_files() {
        let root =
            std::env::temp_dir().join(format!("altrun-recovery-{}", crate::library::new_id()));
        fs::create_dir(&root).unwrap();
        let data = root.join("shortcuts.tsv");
        fs::write(&data, b"original shortcuts").unwrap();
        let dir = journal(&data);
        fs::create_dir(&dir).unwrap();
        checkpoint(&dir, &data).unwrap();
        fs::write(dir.join("media"), b"altrun-media-test").unwrap();
        fs::write(ready_marker(&dir), "").unwrap();
        fs::write(dir.join("pending-0"), "").unwrap();
        fs::write(dir.join("pending-1"), "").unwrap();
        // The third replacement was about to start when the process stopped.
        fs::write(dir.join("pending-2"), "").unwrap();
        fs::write(dir.join("next-2"), "replacement state").unwrap();
        let state = data.with_extension("state.tsv");
        fs::write(&state, b"external state").unwrap();
        fs::write(&data, b"replacement shortcuts").unwrap();
        fs::write(data.with_extension("settings.ini"), b"replacement settings").unwrap();
        let media = root.join("altrun-media-test");
        fs::create_dir(&media).unwrap();
        recover(&data).unwrap();
        assert_eq!(fs::read(&data).unwrap(), b"original shortcuts");
        assert!(!data.with_extension("settings.ini").exists());
        assert_eq!(fs::read(&state).unwrap(), b"external state");
        assert!(!media.exists() && !dir.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[cfg(windows)]
    #[test]
    fn installed_restore_keeps_the_flat_files_and_recovers_a_partial_write() {
        let root = std::env::temp_dir().join(crate::library::new_id());
        let storage = root.join(".altrun-storage");
        fs::create_dir_all(&storage).unwrap();
        crate::installed_profile::set_test_directory(&root);
        let data = root.join("shortcuts.tsv");
        let source = root.join("source.tsv");
        let shortcuts = b"np\tNotepad\tnotepad.exe\t0\n";
        fs::write(&source, shortcuts).unwrap();
        fs::write(&data, b"calc\tCalculator\tcalc.exe\t0\n").unwrap();
        fs::write(data.with_extension("settings.ini"), []).unwrap();
        fs::write(data.with_extension("state.tsv"), []).unwrap();
        let backup = Backup::capture(&source).unwrap();

        let before_restore = apply(&data, backup, (false, false)).unwrap();
        assert_eq!(before_restore.parent(), Some(storage.as_path()));
        assert_eq!(fs::read(&data).unwrap(), shortcuts);
        assert!(!storage.join("shortcuts.tsv").exists());

        let journal = journal(&data);
        fs::create_dir(&journal).unwrap();
        checkpoint(&journal, &data).unwrap();
        fs::write(ready_marker(&journal), []).unwrap();
        fs::write(journal.join("media"), b"altrun-media-test").unwrap();
        fs::write(journal.join("pending-0"), []).unwrap();
        fs::write(journal.join("next-0"), b"replacement").unwrap();
        fs::write(&data, b"replac").unwrap();
        recover(&data).unwrap();
        assert_eq!(fs::read(&data).unwrap(), shortcuts);
        assert!(!journal.exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn locked_settings_roll_back_shortcuts_without_touching_the_lock() {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

        let root = std::env::temp_dir().join(format!("altrun-locked-{}", crate::library::new_id()));
        fs::create_dir(&root).unwrap();
        let source = root.join("source.tsv");
        let data = root.join("shortcuts.tsv");
        let settings = data.with_extension("settings.ini");
        let shortcuts = b"calc\tCalculator\tcalc.exe\t0\n";
        let preferences = crate::preferences::Preferences::default().text();
        fs::write(&source, b"np\tNotepad\tnotepad.exe\t0\n").unwrap();
        fs::write(&data, shortcuts).unwrap();
        fs::write(&settings, &preferences).unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&settings)
            .unwrap();

        let backup = Backup::capture(&source).unwrap();
        assert!(apply(&data, backup, (false, false)).is_err());
        assert!(!journal(&data).exists());
        assert_eq!(fs::read(&data).unwrap(), shortcuts);
        assert_eq!(fs::read_to_string(&settings).unwrap(), preferences);
        assert!(!data.with_extension("state.tsv").exists());
        drop(lock);
        let _ = fs::remove_dir_all(root);
    }
}
