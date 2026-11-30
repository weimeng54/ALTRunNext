// Copyright (c) 2026 GPT-6.2 Sol
// Licensed under the MIT License. See LICENSE file in the project root for full license information.

use std::{io, os::windows::ffi::OsStrExt, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, HANDLE, LocalFree},
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
        },
        GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES, TOKEN_USER,
        TokenUser,
    },
    Storage::FileSystem::CreateDirectoryW,
};

pub(super) fn current_user_sid() -> io::Result<String> {
    // GetCurrentProcessToken is an inline SDK helper for this pseudo handle.
    const CURRENT_PROCESS_TOKEN: HANDLE = -4isize as HANDLE;
    // TOKEN_USER plus the maximum-sized SID. Use the ABI alignment of TOKEN_USER.
    let mut buffer = [0usize; 32];
    let mut size = 0;
    unsafe {
        if GetTokenInformation(
            CURRENT_PROCESS_TOKEN,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            &mut size,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        sid_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = null_mut();
    unsafe {
        if ConvertSidToStringSidW(sid, &mut text) == 0 {
            return Err(io::Error::last_os_error());
        }
        let length = (0..).take_while(|&index| *text.add(index) != 0).count();
        let value = String::from_utf16_lossy(std::slice::from_raw_parts(text, length));
        LocalFree(text.cast());
        Ok(value)
    }
}

pub(super) fn is_owned_profile(path: &Path, sid: &str) -> io::Result<bool> {
    if !super::plain_directory(path)? {
        return Ok(false);
    }
    let path = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    let owner = unsafe {
        let status = GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        );
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let result = sid_text(owner);
        LocalFree(descriptor);
        result?
    };
    if owner == sid || matches!(owner.as_str(), "S-1-5-18" | "S-1-5-32-544") {
        Ok(true)
    } else {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "The installed profile belongs to another account",
        ))
    }
}

pub(super) fn create_private(path: &Path, sid: &str) -> io::Result<()> {
    // SYSTEM and administrators get full control. This account gets Modify.
    let acl = format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;{sid})");
    let acl = acl.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let path = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut descriptor = null_mut();
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = if CreateDirectoryW(path.as_ptr(), &attributes) == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        };
        LocalFree(descriptor);
        result
    }
}
