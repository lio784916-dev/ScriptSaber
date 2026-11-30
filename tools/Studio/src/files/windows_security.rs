use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    ACL, DACL_SECURITY_INFORMATION, GetSecurityDescriptorControl,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SE_DACL_PROTECTED,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_GENERIC_WRITE, FILE_SHARE_DELETE, WRITE_DAC};

pub(super) fn create_replacement(
    original: &File,
    parent: &Path,
) -> io::Result<tempfile::NamedTempFile> {
    let (descriptor, acl) = SecurityDescriptor::read_dacl(original)?;
    let replacement = tempfile::Builder::new().make_in(parent, |path| {
        OpenOptions::new()
            .access_mode(FILE_GENERIC_WRITE | WRITE_DAC)
            .write(true)
            .create_new(true)
            // Deny data handles until ACL assignment, writing and publication are complete.
            .share_mode(FILE_SHARE_DELETE)
            .open(path)
    })?;
    // Apply the same access rules before the temporary file holds any source data.
    descriptor.apply_dacl(replacement.as_file(), acl)?;
    Ok(replacement)
}

struct SecurityDescriptor(PSECURITY_DESCRIPTOR);

impl SecurityDescriptor {
    fn read_dacl(file: &File) -> io::Result<(Self, *mut ACL)> {
        let mut descriptor = null_mut();
        let mut acl = null_mut();
        // The output ACL is owned by the output descriptor allocation.
        let error = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut acl,
                null_mut(),
                &mut descriptor,
            )
        };
        check_error(error)?;
        Ok((Self(descriptor), acl))
    }

    fn apply_dacl(&self, file: &File, acl: *const ACL) -> io::Result<()> {
        let mut control = 0;
        let mut revision = 0;
        // The descriptor and both output fields are valid for this call.
        if unsafe { GetSecurityDescriptorControl(self.0, &mut control, &mut revision) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let inheritance = if control & SE_DACL_PROTECTED != 0 {
            PROTECTED_DACL_SECURITY_INFORMATION
        } else {
            UNPROTECTED_DACL_SECURITY_INFORMATION
        };
        // The caller holds the descriptor that owns `acl` and a WRITE_DAC file handle.
        let error = unsafe {
            SetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | inheritance,
                null_mut(),
                null_mut(),
                acl,
                null(),
            )
        };
        check_error(error)
    }
}

impl Drop for SecurityDescriptor {
    fn drop(&mut self) {
        // Win32 allocated the self-relative security descriptor with LocalAlloc.
        unsafe { LocalFree(self.0) };
    }
}

fn check_error(error: u32) -> io::Result<()> {
    if error == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(error as i32))
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::Globalization::lstrlenW;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{GetSecurityDescriptorDacl, OWNER_SECURITY_INFORMATION};
    use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};

    use super::*;

    fn dacl_policy(file: &File) -> (bool, String) {
        let (descriptor, _) = SecurityDescriptor::read_dacl(file).unwrap();
        let mut sddl = null_mut();
        // The descriptor remains live, and Win32 returns a NUL-terminated UTF-16 allocation.
        let converted = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor.0,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut sddl,
                null_mut(),
            )
        };
        assert_ne!(converted, 0, "{}", io::Error::last_os_error());
        let length = unsafe { lstrlenW(sddl) };
        let encoded =
            String::from_utf16(unsafe { std::slice::from_raw_parts(sddl, length as usize) })
                .unwrap();
        unsafe { LocalFree(sddl.cast()) };
        // Win32 can add the informational auto-inherited bit after SetSecurityInfo.
        let (flags, entries) = encoded.split_once('(').unwrap();
        (flags.contains('P'), entries.to_owned())
    }

    fn make_owner_only(file: &File) {
        // A protected DACL grants full access to the temporary file's owner only.
        let mut owner = null_mut();
        let mut owner_descriptor = null_mut();
        let error = unsafe {
            GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                null_mut(),
                null_mut(),
                &mut owner_descriptor,
            )
        };
        check_error(error).unwrap();
        let _owner_descriptor = SecurityDescriptor(owner_descriptor);
        let mut owner_string = null_mut();
        assert_ne!(
            unsafe { ConvertSidToStringSidW(owner, &mut owner_string) },
            0
        );
        let len = unsafe { lstrlenW(owner_string) };
        let owner =
            String::from_utf16(unsafe { std::slice::from_raw_parts(owner_string, len as usize) })
                .unwrap();
        unsafe { LocalFree(owner_string.cast()) };
        let acl_sddl: Vec<_> = format!("D:P(A;;FA;;;{owner})")
            .encode_utf16()
            .chain([0])
            .collect();
        let mut raw_descriptor = null_mut();
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                acl_sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut raw_descriptor,
                null_mut(),
            )
        };
        assert_ne!(converted, 0, "{}", io::Error::last_os_error());
        let descriptor = SecurityDescriptor(raw_descriptor);
        let mut present = 0;
        let mut acl = null_mut();
        let mut defaulted = 0;
        // The returned ACL points into the live, successfully converted descriptor.
        let read = unsafe {
            GetSecurityDescriptorDacl(descriptor.0, &mut present, &mut acl, &mut defaulted)
        };
        assert!(read != 0 && present != 0 && !acl.is_null());
        descriptor.apply_dacl(file, acl).unwrap();
    }

    #[test]
    fn atomic_overwrite_keeps_the_protected_dacl_on_both_temporary_and_saved_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("private.scriptsaber");
        std::fs::write(&path, "previous").unwrap();
        let original = OpenOptions::new()
            .access_mode(FILE_GENERIC_WRITE | WRITE_DAC)
            .open(&path)
            .unwrap();
        let inherited = dacl_policy(&original);
        let prepared = create_replacement(&original, directory.path()).unwrap();
        assert!(dacl_policy(prepared.as_file()) == inherited);
        prepared.close().unwrap();
        make_owner_only(&original);
        let private = dacl_policy(&original);
        assert!(private.0 && private != inherited);

        let prepared = create_replacement(&original, directory.path()).unwrap();
        assert_eq!(prepared.as_file().metadata().unwrap().len(), 0);
        assert!(dacl_policy(prepared.as_file()) == private);
        prepared.close().unwrap();
        drop(original);

        let edited = "\u{feff}// 刃\r\nblade {\r\n    let body = box(1mm, 1mm, 1mm)\r\n}\r\n";
        // Allow the write-access check but block replacement at the final move.
        let lock = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .open(&path)
            .unwrap();
        assert!(super::super::write_text(&path, edited).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"previous");
        assert!(dacl_policy(&lock) == private);
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
        drop(lock);

        super::super::write_text(&path, edited).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), edited.as_bytes());
        assert!(dacl_policy(&File::open(&path).unwrap()) == private);
    }
}
