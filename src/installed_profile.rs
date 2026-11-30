// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

mod storage;

use std::{
    fs,
    io::{self, ErrorKind},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;

use storage::{AUXILIARY, FILES};
pub(crate) use storage::{auxiliary, lock, write_contents};

pub struct InstalledProfile {
    pub data: PathBuf,
    pub legacy_data: Option<PathBuf>,
}

impl InstalledProfile {
    pub fn for_executable(exe: &Path) -> io::Result<Option<Self>> {
        if !exe.with_file_name("ALTRunNext.installed").try_exists()? {
            return Ok(None);
        }
        let legacy_data = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .map(|path| path.join("ALTRunNext").join("shortcuts.tsv"));
        Ok(Some(Self {
            data: exe.with_file_name(FILES[0]),
            legacy_data,
        }))
    }

    pub fn prepare(&self) -> Result<(), String> {
        let guard = lock(&self.data)?.ok_or("Invalid installed profile path")?;
        let root = self.data.with_file_name(AUXILIARY);
        let initialized = root.join("initialized");
        if initialized
            .try_exists()
            .map_err(|error| error.to_string())?
        {
            return Ok(());
        }
        let stage = root.join(crate::library::new_id());
        fs::create_dir(&stage).map_err(|error| error.to_string())?;
        let result = (|| {
            if let Some(source) = self.legacy_data.as_deref().and_then(Path::parent) {
                copy_legacy(source, &stage).map_err(|error| error.to_string())?;
                crate::backup::recover(&stage.join(FILES[0]))?;
            }
            copy_media(&stage, &root).map_err(|error| error.to_string())?;
            for name in &FILES[1..] {
                let live = self.data.with_file_name(name);
                let current = fs::read(&live).map_err(|error| error.to_string())?;
                if current.is_empty()
                    && let Some(mut old) = read_optional(&stage.join(name))?
                {
                    if *name == FILES[1] {
                        old = rebase_media(old, &root)?;
                    }
                    guard.replace(&live, &current, &old)?;
                }
            }
            let existing = fs::read(&self.data).map_err(|error| error.to_string())?;
            if existing.is_empty() {
                let items = match read_optional(&stage.join(FILES[0]))? {
                    Some(items) => items,
                    None => {
                        let settings = fs::read(self.data.with_file_name(FILES[1]))
                            .map_err(|error| error.to_string())?;
                        let settings = crate::preferences::Preferences::parse(
                            &crate::library::decode(&settings)?,
                        )?;
                        crate::localization::set_active(&settings.get("Lang"));
                        crate::library::serialize(&default_entries()?)?.into_bytes()
                    }
                };
                guard.replace(&self.data, &existing, &items)?;
            }
            crate::backup::write_atomic(&initialized, |_| Ok(()))
        })();
        let _ = fs::remove_dir_all(stage);
        result
    }
}

pub fn default_entries() -> Result<Vec<crate::Entry>, String> {
    let mut entries = crate::parse_entries(include_str!("../assets/shortcuts.tsv"))?;
    for entry in &mut entries {
        entry.name = crate::localization::tr(&entry.name);
    }
    Ok(entries)
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn rebase_media(bytes: Vec<u8>, root: &Path) -> Result<Vec<u8>, String> {
    let mut settings = crate::preferences::Preferences::parse(&crate::library::decode(&bytes)?)?;
    let mut changed = false;
    for key in ["BGFileName", "PopupFileName"] {
        let value = settings.get(key);
        let path = Path::new(&value);
        if path.parent().is_some_and(|parent| {
            parent.components().count() == 1
                && parent.to_string_lossy().starts_with("altrun-media-item-")
        }) && root.join(path).is_file()
        {
            settings.set(key, &Path::new(AUXILIARY).join(path).to_string_lossy())?;
            changed = true;
        }
    }
    if changed {
        Ok(settings.text().into_bytes())
    } else {
        Ok(bytes)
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
        FILES.contains(&name)
            || (name.starts_with("ALTRunNext-before-restore-item-") && name.ends_with(".zip"))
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

fn copy_media(stage: &Path, root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(stage)? {
        let entry = entry?;
        let name = entry.file_name();
        let name_text = name.to_string_lossy();
        if name_text.starts_with("altrun-media-item-")
            || (name_text.starts_with("ALTRunNext-before-restore-item-")
                && name_text.ends_with(".zip"))
        {
            let destination = root.join(name);
            if !destination.try_exists()? {
                fs::rename(entry.path(), &destination)?;
            }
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
