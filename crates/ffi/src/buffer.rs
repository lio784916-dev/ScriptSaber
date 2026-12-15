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

    fn check_capacity(&self, count: Output<u32>, required: usize) -> Result<(), Status> {
        count.write(required as u32);
        if self.capacity < required {
            return Err(Status::BufferTooSmall);
        }
        Ok(())
    }

    pub fn copy_results(&self, count: Output<u32>, data: &[T]) -> Result<(), Status> {
        self.check_capacity(count, data.len())?;
        self.copy(data);
        Ok(())
    }

    pub fn write_results(
        &self,
        count: Output<u32>,
        data: impl ExactSizeIterator<Item = T>,
    ) -> Result<(), Status> {
        let required = data.len();
        self.check_capacity(count, required)?;
        // Bound writes independently of the iterator's length guarantee.
        let mut written = 0;
        for (index, value) in (0..required).zip(data) {
            unsafe { self.ptr.add(index).write(value) };
            written += 1;
        }
        assert_eq!(written, required);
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
    output.copy_results(count, data)
}

pub unsafe fn read<'a, T>(ptr: *const T) -> Result<&'a T, Status> {
    if !valid_span(ptr, 1) {
        return Err(Status::InvalidArgument);
    }
    Ok(unsafe { &*ptr })
}

pub unsafe fn bytes<'a>(ptr: *const u8, length: u32, limit: u32) -> Result<&'a [u8], Status> {
    unsafe { read_slice(ptr, length, limit) }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_writes_respect_the_declared_iterator_length() {
        struct Miscount<I>(I);

        impl<I: Iterator> Iterator for Miscount<I> {
            type Item = I::Item;

            fn next(&mut self) -> Option<Self::Item> {
                self.0.next()
            }

            fn size_hint(&self) -> (usize, Option<usize>) {
                (1, Some(1))
            }
        }

        impl<I: Iterator> ExactSizeIterator for Miscount<I> {}

        let mut data = [0, 0];
        let mut required = 0;
        let output = unsafe { Output::new(data.as_mut_ptr(), 1).unwrap() };
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let count = unsafe { Output::new(&mut required, 1).unwrap() };
                output.write_results(count, Miscount(std::iter::empty()))
            }))
            .is_err()
        );

        let count = unsafe { Output::new(&mut required, 1).unwrap() };
        output
            .write_results(count, Miscount([3, 4].into_iter()))
            .unwrap();
        assert_eq!(data, [3, 0]);
    }
}
