// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

mod directory;

use std::{
    fs,
    io::{self, ErrorKind},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

pub struct InstalledProfile {
    pub data: PathBuf,
    pub legacy_data: Option<PathBuf>,
    sid: String,
}

impl InstalledProfile {
    pub fn for_executable(exe: &Path) -> io::Result<Option<Self>> {
        if !exe.with_file_name("ALTRunNext.installed").try_exists()? {
            return Ok(None);
        }
        let sid = directory::current_user_sid()?;
        let legacy_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| path.join("ALTRunNext").join("shortcuts.tsv"));
        Ok(Some(Self {
            data: exe.with_file_name("data").join(&sid).join("shortcuts.tsv"),
            legacy_data,
            sid,
        }))
    }

    pub fn prepare(&self) -> Result<(), String> {
        let destination = self.data.parent().expect("installed profile directory");
        let root = destination.parent().expect("installed data directory");
        if !plain_directory(root).map_err(|error| error.to_string())? {
            return Err(format!(
                "Installed data directory is missing: {}",
                root.display()
            ));
        }
        if directory::is_owned_profile(destination, &self.sid).map_err(|error| error.to_string())? {
            return Ok(());
        }

        let stage = root.join(crate::library::new_id());
        directory::create_private(&stage, &self.sid).map_err(|error| error.to_string())?;
        let result = (|| {
            if let Some(source) = self.legacy_data.as_deref().and_then(Path::parent) {
                copy_legacy(source, &stage).map_err(|error| error.to_string())?;
                crate::backup::recover(&stage.join("shortcuts.tsv"))?;
            }
            fs::rename(&stage, destination).map_err(|error| error.to_string())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(stage);
        }
        result
    }
}

fn plain_directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !is_redirected(&metadata) => Ok(true),
        Ok(_) => Err(io::Error::other(format!(
            "Invalid data directory: {}",
            path.display()
        ))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn is_redirected(metadata: &fs::Metadata) -> bool {
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn copy_legacy(source: &Path, destination: &Path) -> io::Result<()> {
    if !plain_directory(source)? {
        return Ok(());
    }
    copy_entries(source, destination, |name| {
        matches!(
            name,
            "shortcuts.tsv"
                | "shortcuts.settings.ini"
                | "shortcuts.state.tsv"
                | "shortcuts.tsv.bak"
                | "shortcuts.settings.ini.bak"
                | "shortcuts.state.tsv.bak"
        ) || (name.starts_with("ALTRunNext-before-restore-item-") && name.ends_with(".zip"))
    })?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !(name.starts_with("altrun-media-item-") || name == "shortcuts.tsv.restore") {
            continue;
        }
        let path = entry.path();
        if !plain_directory(&path)? {
            continue;
        }
        let target = destination.join(name);
        fs::create_dir(&target)?;
        if name == "shortcuts.tsv.restore" {
            copy_entries(&path, &target, |_| true)?;
        } else {
            copy_entries(&path, &target, |name| {
                matches!(name, "background.bin" | "notify.wav")
            })?;
        }
    }
    Ok(())
}

fn copy_entries(
    source: &Path,
    destination: &Path,
    include: impl Fn(&str) -> bool,
) -> io::Result<()> {
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if !name.to_str().is_some_and(&include) {
            continue;
        }
        let metadata = fs::symlink_metadata(entry.path())?;
        if metadata.is_file() && !is_redirected(&metadata) {
            fs::copy(entry.path(), destination.join(name))?;
        }
    }
    Ok(())
}
