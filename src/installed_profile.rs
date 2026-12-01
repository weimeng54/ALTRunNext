// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

mod registration;
mod storage;

use std::{
    fs,
    path::{Path, PathBuf},
};

#[cfg(test)]
pub(crate) use registration::set_test_directory;
use registration::matches_install_directory;
use storage::{AUXILIARY, FILES};
pub(crate) use storage::{auxiliary, lock, write_contents};

pub struct InstalledProfile {
    pub data: PathBuf,
}

impl InstalledProfile {
    pub fn for_executable(exe: &Path) -> Option<Self> {
        let filename = exe.file_name()?.to_str()?;
        (filename.eq_ignore_ascii_case("ALTRunNext.exe") && matches_install_directory(exe.parent()?))
            .then(|| Self {
                data: exe.with_file_name(FILES[0]),
            })
    }

    pub fn prepare(&self) -> Result<(), String> {
        let guard = lock(&self.data)?.ok_or("Invalid installed profile path")?;
        let initialized = self.data.with_file_name(AUXILIARY).join("initialized");
        if initialized
            .try_exists()
            .map_err(|error| error.to_string())?
        {
            return Ok(());
        }
        let entries = fs::read(&self.data).map_err(|error| error.to_string())?;
        if entries.is_empty() {
            let settings =
                fs::read(self.data.with_file_name(FILES[1])).map_err(|error| error.to_string())?;
            let settings =
                crate::preferences::Preferences::parse(&crate::library::decode(&settings)?)?;
            crate::localization::set_active(&settings.get("Lang"));
            let defaults = crate::library::serialize(&default_entries()?)?;
            guard.replace(&self.data, &entries, defaults.as_bytes())?;
        }
        crate::backup::write_atomic(&initialized, |_| Ok(()))
    }
}

pub fn default_entries() -> Result<Vec<crate::Entry>, String> {
    let mut entries = crate::parse_entries(include_str!("../assets/shortcuts.tsv"))?;
    for entry in &mut entries {
        entry.name = crate::localization::tr(&entry.name);
    }
    Ok(entries)
}
