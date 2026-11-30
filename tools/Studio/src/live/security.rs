use std::io;
use std::os::windows::io::AsRawHandle;
use std::ptr::{null_mut, slice_from_raw_parts};

use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HANDLE, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_FILE_OBJECT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, OWNER_SECURITY_INFORMATION, PSID, SECURITY_ATTRIBUTES,
    TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::windows_io::{check, owned_handle};

pub(super) fn with_user_only_security<T>(
    create: impl FnOnce(&SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    with_current_user_sid(|sid| {
        let mut sid_text = null_mut();
        check(unsafe { ConvertSidToStringSidW(sid, &mut sid_text) })?;
        let sid_text = LocalAllocation(sid_text);
        // Windows provides a null-terminated numeric SID owned by sid_text.
        let mut length = 0;
        while unsafe { *sid_text.0.add(length) } != 0 {
            length += 1;
        }
        let sid = unsafe { &*slice_from_raw_parts(sid_text.0, length) };
        // The process's default owner can be a group. Set the actual account SID
        // explicitly so a client can authenticate this pipe from its connected handle.
        let mut sddl: Vec<u16> = "O:".encode_utf16().collect();
        sddl.extend_from_slice(sid);
        sddl.extend("D:P(A;;GA;;;".encode_utf16());
        sddl.extend_from_slice(sid);
        sddl.extend([u16::from(b')'), 0]);

        let mut descriptor = null_mut();
        check(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                null_mut(),
            )
        })?;
        let descriptor = LocalAllocation(descriptor);
        create(&SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0,
            bInheritHandle: 0,
        })
    })
}

pub(super) fn verify_current_user_owner(pipe: HANDLE) -> io::Result<()> {
    with_current_user_sid(|user| unsafe { require_owner(pipe, user) })
}

/// The expected SID must refer to a valid SID for the duration of the call.
pub(super) unsafe fn require_owner(pipe: HANDLE, expected: PSID) -> io::Result<()> {
    let mut owner = null_mut();
    let mut descriptor = null_mut();
    let status = unsafe {
        GetSecurityInfo(
            pipe,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let _descriptor = LocalAllocation(descriptor);
    // owner is part of the returned descriptor and remains valid until it is freed.
    if owner.is_null() || unsafe { EqualSid(owner, expected) } == 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the Studio pipe is not owned by the current Windows user",
        ));
    }
    Ok(())
}

pub(super) fn with_current_user_sid<T>(
    use_sid: impl FnOnce(PSID) -> io::Result<T>,
) -> io::Result<T> {
    let mut token = null_mut();
    check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
    let token = owned_handle(token)?;
    let mut length = 0;
    let result = check(unsafe {
        GetTokenInformation(token.as_raw_handle(), TokenUser, null_mut(), 0, &mut length)
    });
    match result {
        Err(error) if error.raw_os_error() == Some(ERROR_INSUFFICIENT_BUFFER as i32) => {}
        _ => {
            return Err(io::Error::other(
                "could not determine the size of the Windows user SID",
            ));
        }
    }
    // usize provides the alignment needed for TOKEN_USER. The SID points inside this buffer.
    let mut buffer = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
    check(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        )
    })?;
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    use_sid(user.User.Sid)
}

pub(super) struct LocalAllocation<T>(pub(super) *mut T);

impl<T> Drop for LocalAllocation<T> {
    fn drop(&mut self) {
        unsafe { LocalFree(self.0.cast()) };
    }
}
