use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

#[cfg(windows)]
mod windows_security;

pub fn read_text(path: &Path) -> io::Result<String> {
    fs::read_to_string(path).map_err(|error| with_path(path, error))
}

pub fn resolve(path: &Path) -> io::Result<PathBuf> {
    std::path::absolute(path)
        .and_then(|path| resolve_absolute(&path, 0))
        .map_err(|error| with_path(path, error))
}

// A restore destination can be absent. Resolve its existing ancestors and
// dangling links as well so an ensuing save targets the selected file.
fn resolve_absolute(path: &Path, links: usize) -> io::Result<PathBuf> {
    match dunce::canonicalize(path) {
        Ok(path) => return Ok(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    let Some(parent) = path.parent() else {
        return Ok(path.to_owned());
    };
    let mut base = resolve_absolute(parent, links)?;
    if let Some(Component::ParentDir) = path.components().next_back() {
        base.pop();
        return Ok(base);
    }
    let Some(name) = path.file_name() else {
        return Ok(base);
    };
    let candidate = base.join(name);
    if let Ok(target) = fs::read_link(&candidate) {
        if links >= 40 {
            return Err(io::Error::other("too many symbolic links"));
        }
        return resolve_absolute(&base.join(target), links + 1);
    }
    Ok(candidate)
}

pub fn same_file(first: &Path, second: &Path) -> io::Result<bool> {
    if first == second {
        return Ok(true);
    }
    match same_existing_file(first, second) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            Ok(equivalent_missing_path(first, second))
        }
        result => result,
    }
}

#[cfg(unix)]
fn same_existing_file(first: &Path, second: &Path) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;

    let first = fs::metadata(first)?;
    let second = fs::metadata(second)?;
    Ok((first.dev(), first.ino()) == (second.dev(), second.ino()))
}

#[cfg(windows)]
fn same_existing_file(first: &Path, second: &Path) -> io::Result<bool> {
    use std::fs::File;
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_INFO, FileIdInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx,
    };

    let mut options = OpenOptions::new();
    options
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    let first = options.open(first)?;
    let second = options.open(second)?;

    let full_id = |file: &File| {
        let mut id = FILE_ID_INFO::default();
        // Windows writes at most the specified size into this live FILE_ID_INFO.
        let success = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                (&mut id as *mut FILE_ID_INFO).cast(),
                std::mem::size_of::<FILE_ID_INFO>() as u32,
            )
        };
        (success != 0).then_some((id.VolumeSerialNumber, id.FileId.Identifier))
    };
    if let (Some(first), Some(second)) = (full_id(&first), full_id(&second)) {
        return Ok(first == second);
    }

    // Some filesystems only provide the older 64-bit identifier.
    let legacy_id = |file: &File| {
        let mut id = BY_HANDLE_FILE_INFORMATION::default();
        // The file handle and the writable buffer remain live during the call.
        let success = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut id) };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((id.dwVolumeSerialNumber, id.nFileIndexHigh, id.nFileIndexLow))
    };
    Ok(legacy_id(&first)? == legacy_id(&second)?)
}

#[cfg(windows)]
fn equivalent_missing_path(first: &Path, second: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Globalization::{CSTR_EQUAL, CompareStringOrdinal};

    let first: Vec<_> = first.as_os_str().encode_wide().collect();
    let second: Vec<_> = second.as_os_str().encode_wide().collect();
    // Without two existing file handles, use Windows' ordinal case comparison.
    let (Ok(first_len), Ok(second_len)) = (i32::try_from(first.len()), i32::try_from(second.len()))
    else {
        return false;
    };
    // Both UTF-16 buffers remain valid for the length supplied to Windows.
    (unsafe { CompareStringOrdinal(first.as_ptr(), first_len, second.as_ptr(), second_len, 1) })
        == CSTR_EQUAL
}

#[cfg(not(windows))]
fn equivalent_missing_path(_first: &Path, _second: &Path) -> bool {
    false
}

pub fn write_text(path: &Path, text: &str) -> io::Result<()> {
    write_atomic(path, text.as_bytes()).map_err(|error| with_path(path, error))
}

pub fn write_new(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let result = (|| {
        let parent = path
            .parent()
            .ok_or_else(|| io::Error::other("destination has no parent"))?;
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        temporary.write_all(bytes)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(path)
            .map_err(|error| error.error)?;
        Ok(())
    })();
    result.map_err(|error| with_path(path, error))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let existing = match fs::metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not a regular file",
                ));
            }
            if metadata.permissions().readonly() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "destination is read-only",
                ));
            }
            // Replacing a directory entry alone tests the directory's permissions.
            let mut options = OpenOptions::new();
            options.write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NONBLOCK);
            }
            Some((options.open(path)?, metadata.permissions()))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("destination has no parent"))?;
    #[cfg(not(windows))]
    let permissions = existing.map(|(_, permissions)| permissions);
    #[cfg(windows)]
    let mut temporary = match &existing {
        Some((file, _)) => windows_security::create_replacement(file, parent)?,
        None => tempfile::NamedTempFile::new_in(parent)?,
    };
    #[cfg(not(windows))]
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    #[cfg(unix)]
    if let Some(permissions) = permissions {
        temporary.as_file().set_permissions(permissions)?;
    }
    temporary.as_file().sync_all()?;
    #[cfg(windows)]
    let temporary = {
        let exists = existing.is_some();
        drop(existing);
        let temporary = temporary.into_temp_path();
        if !exists {
            // Another process may have created the destination with a private DACL.
            temporary
                .persist_noclobber(path)
                .map_err(|error| error.error)?;
            return Ok(());
        }
        temporary
    };
    #[cfg(not(any(windows, unix)))]
    let _ = permissions;
    temporary.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn with_path(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}
