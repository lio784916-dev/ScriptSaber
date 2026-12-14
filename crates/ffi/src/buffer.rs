use std::{mem, ptr, slice};

use crate::Status;

pub struct Output<T> {
    ptr: *mut T,
    pub capacity: usize,
}

impl<T: Copy> Output<T> {
    // The host promises that nonempty buffers are writable and don't overlap.
    pub unsafe fn new(ptr: *mut T, capacity: u32) -> Result<Self, Status> {
        let capacity = capacity as usize;
        if capacity != 0 && !valid_span(ptr, capacity) {
            return Err(Status::InvalidArgument);
        }
        Ok(Self { ptr, capacity })
    }

    pub fn copy(&self, data: &[T]) {
        assert!(data.len() <= self.capacity);
        if !data.is_empty() {
            unsafe { ptr::copy_nonoverlapping(data.as_ptr(), self.ptr, data.len()) };
        }
    }

    pub fn write(&self, value: T) {
        self.copy(slice::from_ref(&value));
    }

    pub fn write_results(
        &self,
        count: Output<u32>,
        data: impl ExactSizeIterator<Item = T>,
    ) -> Result<(), Status> {
        let required = data.len();
        count.write(required as u32);
        if self.capacity < required {
            return Err(Status::BufferTooSmall);
        }
        // Bound writes independently of the iterator's length guarantee.
        for (index, value) in (0..required).zip(data) {
            unsafe { self.ptr.add(index).write(value) };
        }
        Ok(())
    }
}

/// # Safety
/// The count and nonempty data buffers must be writable for the declared
/// lengths and must not overlap each other or the source slice.
pub unsafe fn copy_count<T: Copy>(
    ptr: *mut T,
    capacity: u32,
    count: *mut u32,
    data: &[T],
) -> Result<(), Status> {
    let count = unsafe { Output::new(count, 1)? };
    let output = unsafe { Output::new(ptr, capacity)? };
    count.write(data.len() as u32);
    if output.capacity < data.len() {
        return Err(Status::BufferTooSmall);
    }
    output.copy(data);
    Ok(())
}

pub unsafe fn read<'a, T>(ptr: *const T) -> Result<&'a T, Status> {
    if !valid_span(ptr, 1) {
        return Err(Status::InvalidArgument);
    }
    Ok(unsafe { &*ptr })
}

pub unsafe fn bytes<'a>(ptr: *const u8, length: u32, limit: u32) -> Result<&'a [u8], Status> {
    if length == 0 {
        return Ok(&[]);
    }
    if length > limit || !valid_span(ptr, length as usize) {
        return Err(Status::InvalidArgument);
    }
    Ok(unsafe { slice::from_raw_parts(ptr, length as usize) })
}

pub unsafe fn read_slice<'a, T>(ptr: *const T, count: u32, limit: u32) -> Result<&'a [T], Status> {
    if count == 0 {
        return Ok(&[]);
    }
    if count > limit || !valid_span(ptr, count as usize) {
        return Err(Status::InvalidArgument);
    }
    Ok(unsafe { slice::from_raw_parts(ptr, count as usize) })
}

fn valid_span<T>(ptr: *const T, count: usize) -> bool {
    let Some(bytes) = count.checked_mul(mem::size_of::<T>()) else {
        return false;
    };
    !ptr.is_null()
        && ptr.is_aligned()
        && bytes <= isize::MAX as usize
        && ptr.addr().checked_add(bytes).is_some()
}
