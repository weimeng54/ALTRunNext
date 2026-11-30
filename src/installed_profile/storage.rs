// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read, Seek, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub(crate) const AUXILIARY: &str = ".altrun-storage";
pub(crate) const FILES: [&str; 3] = [
    "shortcuts.tsv",
    "shortcuts.settings.ini",
    "shortcuts.state.tsv",
];

pub(crate) fn auxiliary(path: &Path) -> Option<PathBuf> {
    let filename = path.file_name()?.to_str()?;
    (FILES.iter().any(|name| filename.eq_ignore_ascii_case(name))
        && path.with_file_name("ALTRunNext.installed").is_file())
    .then(|| path.with_file_name(AUXILIARY))
}

pub(crate) struct Guard {
    _file: File,
    directory: PathBuf,
}

pub(crate) fn lock(path: &Path) -> Result<Option<Guard>, String> {
    let Some(directory) = auxiliary(path) else {
        return Ok(None);
    };
    let metadata = fs::symlink_metadata(&directory).map_err(|error| error.to_string())?;
    if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(format!(
            "Invalid installed storage: {}",
            directory.display()
        ));
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("profile.lock"))
        .map_err(|error| error.to_string())?;
    file.lock().map_err(|error| error.to_string())?;
    let guard = Guard {
        _file: file,
        directory,
    };
    for name in FILES {
        guard.recover_write(&path.with_file_name(name))?;
    }
    crate::backup::recover_unlocked(&path.with_file_name(FILES[0]))?;
    Ok(Some(guard))
}

impl Guard {
    fn journal(&self, target: &Path) -> PathBuf {
        let mut name = target.file_name().expect("profile filename").to_os_string();
        name.push(".pending");
        self.directory.join(name)
    }

    fn finish(&self, journal: &Path) -> Result<(), String> {
        // Detach the intent after the new contents have reached disk.
        let retired = self.directory.join("write-finished");
        crate::backup::move_into_place(&retired, journal).map_err(|error| error.to_string())?;
        let _ = fs::remove_file(retired);
        Ok(())
    }

    fn recover_write(&self, target: &Path) -> Result<(), String> {
        let journal = self.journal(target);
        let original = match fs::read(&journal) {
            Ok(original) => original,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error.to_string()),
        };
        write_contents(target, &original).map_err(|error| error.to_string())?;
        self.finish(&journal)
    }

    pub(crate) fn replace(
        &self,
        target: &Path,
        original: &[u8],
        contents: &[u8],
    ) -> Result<(), String> {
        if contents == original {
            return Ok(());
        }
        let mut file = open_profile_file(target).map_err(|error| error.to_string())?;
        let mut actual = Vec::new();
        file.read_to_end(&mut actual)
            .map_err(|error| error.to_string())?;
        if actual != original {
            return Err(crate::localization::message(
                "ui.file_changed_outside_altrunnext_the_file_was",
                &[("file", &target.to_string_lossy())],
            ));
        }
        let journal = self.journal(target);
        crate::backup::write_atomic(&journal, |pending| pending.write_all(original))?;
        let result = write_to(&mut file, contents)
            .map_err(|error| error.to_string())
            .and_then(|()| self.finish(&journal));
        if let Err(error) = result {
            write_to(&mut file, original).map_err(|error| error.to_string())?;
            self.finish(&journal)?;
            return Err(error);
        }
        Ok(())
    }
}

// Keep the directory entry and its ACL intact. The caller supplies the rollback journal.
pub(crate) fn write_contents(path: &Path, contents: &[u8]) -> io::Result<()> {
    write_to(&mut open_profile_file(path)?, contents)
}

fn open_profile_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(0)
        .open(path)
}

fn write_to(file: &mut File, contents: &[u8]) -> io::Result<()> {
    file.rewind()?;
    file.write_all(contents)?;
    file.set_len(contents.len() as u64)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_settings_recover_an_interrupted_save() {
        let root = std::env::temp_dir().join(crate::library::new_id());
        let storage = root.join(AUXILIARY);
        fs::create_dir_all(&storage).unwrap();
        fs::write(root.join("ALTRunNext.installed"), []).unwrap();
        let settings = root.join(FILES[1]);
        let saved = "Lang=en\n";
        fs::write(storage.join("shortcuts.settings.ini.pending"), saved).unwrap();
        fs::write(&settings, "Lang=brok").unwrap();

        let (mut file, restored) = crate::state_store::TextFile::open(&settings).unwrap();
        assert_eq!(restored, saved);
        file.save("Lang=de\n").unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), "Lang=de\n");
        assert!(!storage.join("shortcuts.settings.ini.pending").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
