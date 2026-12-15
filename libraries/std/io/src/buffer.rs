//! Thread-local buffer reuse for `std.io` copy operations.
//!
//! Uses an RAII wrapper to avoid allocating a fixed 64 KiB buffer on every copy.
//! Buffers are returned to the pool on drop.

use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

/// RAII wrapper for borrowing and returning copy buffers.
///
/// Returns the buffer to the thread-local pool on drop for reuse by later copies.
#[derive(Debug)]
pub(crate) struct IoCopyBuffer {
    /// Held buffer. `None` indicates that it has been returned.
    buffer: Option<Vec<u8>>,
}

thread_local! {
    /// Thread-local pool of reusable buffers.
    static BUFFER_POOL: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

impl IoCopyBuffer {
    /// Borrows a buffer with at least `min_capacity` bytes from the pool.
    pub fn lease(min_capacity: usize) -> Self {
        let mut buffer = BUFFER_POOL.with(|pool| {
            let mut pool = pool.borrow_mut();
            if let Some((index, _)) = pool
                .iter()
                .enumerate()
                .find(|(_, existing)| existing.len() >= min_capacity)
            {
                pool.swap_remove(index)
            } else {
                Vec::with_capacity(min_capacity)
            }
        });
        if buffer.len() < min_capacity {
            buffer.resize(min_capacity, 0);
        }
        Self {
            buffer: Some(buffer),
        }
    }

    /// Returns the current buffer length, which is the available capacity.
    pub fn len(&self) -> usize {
        self.buffer.as_ref().map(|buf| buf.len()).unwrap_or(0)
    }

    #[allow(dead_code)]
    /// Checks whether the buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Deref for IoCopyBuffer {
    type Target = [u8];

    fn deref(&self) -> &Self::Target {
        self.buffer
            .as_deref()
            .expect("IoCopyBuffer is always initialized")
    }
}

impl DerefMut for IoCopyBuffer {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.buffer
            .as_deref_mut()
            .expect("IoCopyBuffer is always initialized")
    }
}

impl Drop for IoCopyBuffer {
    fn drop(&mut self) {
        if let Some(mut buffer) = self.buffer.take() {
            BUFFER_POOL.with(|pool| {
                let mut pool = pool.borrow_mut();
                if pool.len() < 8 {
                    buffer.fill(0);
                    pool.push(buffer);
                }
            });
        }
    }
}
