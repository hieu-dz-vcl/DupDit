//! Global byte-based memory budget shared by image decoders.

use std::sync::{Arc, Condvar, Mutex};

#[derive(Debug)]
struct State {
    used: u64,
}

/// A cloneable semaphore that limits the total amount of decoder memory in use.
///
/// Requests larger than the configured limit are allowed to run exclusively.
/// A very large image waits for all other reservations, but is not rejected
/// solely because it exceeds the normal concurrency budget.
#[derive(Debug, Clone)]
pub struct MemoryBudget {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    limit: u64,
    state: Mutex<State>,
    available: Condvar,
}

/// RAII reservation. The reserved byte count is released when this value drops.
#[derive(Debug)]
pub struct MemoryPermit {
    inner: Arc<Inner>,
    bytes: u64,
}

impl MemoryBudget {
    /// Creates a shared budget. A zero limit is valid.
    pub fn new(limit_bytes: u64) -> Self {
        Self {
            inner: Arc::new(Inner {
                limit: limit_bytes,
                state: Mutex::new(State { used: 0 }),
                available: Condvar::new(),
            }),
        }
    }

    /// Blocks until bytes can be reserved and returns an RAII permit.
    ///
    /// Oversized requests are admitted only when no other reservation is live.
    pub fn acquire(&self, bytes: u64) -> MemoryPermit {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());

        loop {
            let fits = if bytes > self.inner.limit {
                state.used == 0
            } else {
                state
                    .used
                    .checked_add(bytes)
                    .is_some_and(|total| total <= self.inner.limit)
            };

            if fits {
                state.used += bytes;
                return MemoryPermit {
                    inner: Arc::clone(&self.inner),
                    bytes,
                };
            }

            state = self
                .inner
                .available
                .wait(state)
                .unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Returns the configured global limit.
    pub fn limit_bytes(&self) -> u64 {
        self.inner.limit
    }

    /// Returns the number of bytes currently reserved.
    pub fn used_bytes(&self) -> u64 {
        self.inner
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .used
    }
}

impl MemoryPermit {
    /// Returns the number of bytes held by this permit.
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl Drop for MemoryPermit {
    fn drop(&mut self) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        state.used = state.used.saturating_sub(self.bytes);
        self.inner.available.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reservations_share_one_global_limit() {
        let budget = MemoryBudget::new(100);
        let first = budget.acquire(60);
        assert_eq!(budget.used_bytes(), 60);

        let second = budget.acquire(40);
        assert_eq!(budget.used_bytes(), 100);
        assert_eq!(first.bytes(), 60);
        assert_eq!(second.bytes(), 40);

        drop(first);
        assert_eq!(budget.used_bytes(), 40);
        drop(second);
        assert_eq!(budget.used_bytes(), 0);
    }

    #[test]
    fn oversized_request_is_allowed_exclusively() {
        let budget = MemoryBudget::new(100);
        let permit = budget.acquire(256);
        assert_eq!(permit.bytes(), 256);
        assert_eq!(budget.used_bytes(), 256);
        drop(permit);
        assert_eq!(budget.used_bytes(), 0);
    }

    #[test]
    fn zero_byte_reservation_is_valid() {
        let budget = MemoryBudget::new(0);
        let permit = budget.acquire(0);
        assert_eq!(permit.bytes(), 0);
        assert_eq!(budget.used_bytes(), 0);
    }

    #[test]
    fn cloned_budgets_share_the_same_counter() {
        let budget = MemoryBudget::new(128);
        let other = budget.clone();
        let _permit = other.acquire(96);
        assert_eq!(budget.used_bytes(), 96);
    }
}
