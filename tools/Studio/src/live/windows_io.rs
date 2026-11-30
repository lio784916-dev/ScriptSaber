use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::Instant;

use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
    PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, WriteFile,
};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PeekNamedPipe, WaitNamedPipeW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::core::BOOL;

use super::security::with_user_only_security;

pub(super) const BUFFER_BYTES: u32 = 64 * 1024;

pub(super) struct Event(OwnedHandle);

impl Event {
    pub(super) fn new() -> io::Result<Self> {
        owned_handle(unsafe { CreateEventW(null(), 1, 0, null()) }).map(Self)
    }

    pub(super) fn signal(&self) {
        // The manual-reset event remains owned by the caller until the worker has joined.
        unsafe { SetEvent(self.0.as_raw_handle()) };
    }

    pub(super) fn is_signaled(&self) -> bool {
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }
}

pub(super) struct Pipe {
    handle: OwnedHandle,
    completed: Event,
    shutdown: Option<Arc<Event>>,
}

impl Pipe {
    pub(super) fn server(path: &[u16], shutdown: Arc<Event>) -> io::Result<Self> {
        let handle = with_user_only_security(|security| {
            owned_handle(unsafe {
                CreateNamedPipeW(
                    path.as_ptr(),
                    PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                    PIPE_TYPE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
                    1,
                    BUFFER_BYTES,
                    BUFFER_BYTES,
                    0,
                    security,
                )
            })
        })?;
        Self::new(handle, Some(shutdown))
    }

    pub(super) fn client(path: &[u16], deadline: Instant) -> io::Result<Self> {
        loop {
            let handle = owned_handle(unsafe {
                CreateFileW(
                    path.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    null_mut(),
                )
            });
            match handle {
                Ok(handle) => return Self::new(handle, None),
                Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                    let milliseconds = wait_time(Some(deadline))?;
                    check(unsafe { WaitNamedPipeW(path.as_ptr(), milliseconds) })?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn new(handle: OwnedHandle, shutdown: Option<Arc<Event>>) -> io::Result<Self> {
        Ok(Self {
            handle,
            completed: Event::new()?,
            shutdown,
        })
    }

    pub(super) fn raw(&self) -> HANDLE {
        self.handle.as_raw_handle()
    }

    pub(super) fn accept(&self) -> io::Result<()> {
        let result = self.perform(None, |overlapped, _| unsafe {
            ConnectNamedPipe(self.raw(), overlapped)
        });
        match result {
            Err(error) if error.raw_os_error() == Some(ERROR_PIPE_CONNECTED as i32) => Ok(()),
            other => other.map(|_| ()),
        }
    }

    pub(super) fn disconnect(&self) {
        unsafe { DisconnectNamedPipe(self.raw()) };
    }

    pub(super) fn peer_waiting(&self) -> io::Result<()> {
        // Our pipe is overlapped. Peek observes a broken connection without starting a read.
        let mut unread = 0;
        check(unsafe {
            PeekNamedPipe(
                self.raw(),
                null_mut(),
                0,
                null_mut(),
                &mut unread,
                null_mut(),
            )
        })?;
        if unread != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected pipe data",
            ));
        }
        Ok(())
    }

    pub(super) fn read_exact(&self, mut buffer: &mut [u8], deadline: Instant) -> io::Result<()> {
        while !buffer.is_empty() {
            let length = buffer.len().min(BUFFER_BYTES as usize) as u32;
            let count = self.perform(Some(deadline), |overlapped, transferred| unsafe {
                ReadFile(
                    self.raw(),
                    buffer.as_mut_ptr(),
                    length,
                    transferred,
                    overlapped,
                )
            })?;
            if count == 0 {
                return Err(io::Error::from(io::ErrorKind::UnexpectedEof));
            }
            buffer = &mut buffer[count..];
        }
        Ok(())
    }

    pub(super) fn write_all(&self, mut buffer: &[u8], deadline: Instant) -> io::Result<()> {
        while !buffer.is_empty() {
            let length = buffer.len().min(BUFFER_BYTES as usize) as u32;
            let count = self.perform(Some(deadline), |overlapped, transferred| unsafe {
                WriteFile(self.raw(), buffer.as_ptr(), length, transferred, overlapped)
            })?;
            if count == 0 {
                return Err(io::Error::from(io::ErrorKind::WriteZero));
            }
            buffer = &buffer[count..];
        }
        Ok(())
    }

    fn perform(
        &self,
        deadline: Option<Instant>,
        start: impl FnOnce(*mut OVERLAPPED, *mut u32) -> BOOL,
    ) -> io::Result<usize> {
        if self
            .shutdown
            .as_ref()
            .is_some_and(|event| event.is_signaled())
        {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        let milliseconds = wait_time(deadline)?;
        let completed = self.completed.0.as_raw_handle();
        let mut overlapped = OVERLAPPED {
            hEvent: completed,
            ..OVERLAPPED::default()
        };
        let operation = &raw mut overlapped;
        check(unsafe { ResetEvent(completed) })?;
        let mut transferred = 0;
        let count = &raw mut transferred;
        if start(operation, count) != 0 {
            return Ok(transferred as usize);
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() != Some(ERROR_IO_PENDING as i32) {
            return Err(error);
        }

        let waited = match &self.shutdown {
            Some(shutdown) => {
                let handles = [completed, shutdown.0.as_raw_handle()];
                unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, milliseconds) }
            }
            None => unsafe { WaitForSingleObject(completed, milliseconds) },
        };
        if waited == WAIT_OBJECT_0 {
            check(unsafe { GetOverlappedResult(self.raw(), operation, count, 0) })?;
            return Ok(transferred as usize);
        }

        let error = match waited {
            result if result == WAIT_OBJECT_0 + 1 => io::Error::from(io::ErrorKind::Interrupted),
            WAIT_TIMEOUT => timed_out(),
            _ => io::Error::last_os_error(),
        };
        // CancelIoEx only requests cancellation. Reap the I/O before allowing either
        // the OVERLAPPED structure or the borrowed read/write buffer to go out of scope.
        unsafe {
            CancelIoEx(self.raw(), operation);
            GetOverlappedResult(self.raw(), operation, count, 1);
        }
        Err(error)
    }
}

pub(super) fn owned_handle(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

pub(super) fn check(result: BOOL) -> io::Result<()> {
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

fn wait_time(deadline: Option<Instant>) -> io::Result<u32> {
    let Some(deadline) = deadline else {
        return Ok(INFINITE);
    };
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .ok_or_else(timed_out)?;
    Ok(remaining.as_millis().min(u128::from(INFINITE - 2)) as u32 + 1)
}

pub(super) fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "Studio pipe timed out")
}
