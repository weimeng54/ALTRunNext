// Copyright (c) 2026 GPT-6.1 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use std::{
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::ERROR_SUCCESS,
    Globalization::{CSTR_EQUAL, CompareStringOrdinal},
    System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW},
};

pub(super) fn matches_install_directory(path: &Path) -> bool {
    #[cfg(test)]
    if let Some(root) = TEST_DIRECTORY.with(|directory| directory.borrow().clone()) {
        return matches_path(path, &root);
    }
    static DIRECTORY: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIRECTORY
        .get_or_init(read_install_location)
        .as_deref()
        .is_some_and(|directory| matches_path(path, directory))
}

fn read_install_location() -> Option<PathBuf> {
    let key = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ALTRunNext_is1"
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let value = "InstallLocation"
        .encode_utf16()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut buffer = vec![0u16; 32768];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let length = buffer.iter().position(|unit| *unit == 0)?;
    let path = PathBuf::from(OsString::from_wide(&buffer[..length]));
    path.is_absolute().then_some(path)
}

fn matches_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    let left = left.as_os_str().encode_wide().collect::<Vec<_>>();
    let right = right.as_os_str().encode_wide().collect::<Vec<_>>();
    unsafe {
        CompareStringOrdinal(
            left.as_ptr(),
            left.len() as i32,
            right.as_ptr(),
            right.len() as i32,
            1,
        ) == CSTR_EQUAL
    }
}

#[cfg(test)]
thread_local! {
    static TEST_DIRECTORY: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn set_test_directory(path: &Path) {
    TEST_DIRECTORY.with(|directory| *directory.borrow_mut() = Some(path.to_path_buf()));
}
