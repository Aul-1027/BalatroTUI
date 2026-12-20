//! Shared mutable state used across the game.
//!
//! [`Shared`] is a cloneable handle to a value that several owners (for
//! example, a round and a widget) can read and write. With the
//! `multithreading` feature (enabled by default) it is backed by
//! [`std::sync::Arc`] and [`std::sync::RwLock`] and can be sent across
//! threads. Without it, a cheaper [`std::rc::Rc`] and [`std::cell::RefCell`]
//! are used.

use thiserror::Error;

#[cfg(feature = "multithreading")]
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
#[cfg(not(feature = "multithreading"))]
use std::{
    cell::{Ref, RefCell, RefMut},
    rc::Rc,
};

/// Signifies that a [`Shared`] value could not be locked, because it was
/// already borrowed in a conflicting way.
#[derive(Clone, Debug, Error, Eq, PartialEq)]
#[error("Could not lock shared state: {0}")]
pub struct LockError(String);

/// Read guard returned by [`Shared::try_read()`].
#[cfg(feature = "multithreading")]
pub type ReadGuard<'guard, T> = RwLockReadGuard<'guard, T>;
/// Write guard returned by [`Shared::try_write()`].
#[cfg(feature = "multithreading")]
pub type WriteGuard<'guard, T> = RwLockWriteGuard<'guard, T>;
/// Read guard returned by [`Shared::try_read()`].
#[cfg(not(feature = "multithreading"))]
pub type ReadGuard<'guard, T> = Ref<'guard, T>;
/// Write guard returned by [`Shared::try_write()`].
#[cfg(not(feature = "multithreading"))]
pub type WriteGuard<'guard, T> = RefMut<'guard, T>;

/// Cloneable handle to a shared, mutable value. Clones point at the same
/// value.
///
/// ```
/// # use balatro_tui_core::shared::Shared;
/// let first = Shared::new(vec![1, 2]);
/// let second = first.clone();
///
/// second.try_write().unwrap().push(3);
///
/// assert_eq!(*first.try_read().unwrap(), vec![1, 2, 3]);
/// ```
#[derive(Debug)]
pub struct Shared<T> {
    /// The shared pointer.
    #[cfg(feature = "multithreading")]
    inner: Arc<RwLock<T>>,
    /// The shared pointer.
    #[cfg(not(feature = "multithreading"))]
    inner: Rc<RefCell<T>>,
}

impl<T> Shared<T> {
    /// Wraps a value into a new shared handle.
    #[must_use = "Created shared value must be used."]
    #[inline]
    pub fn new(value: T) -> Self {
        Self {
            #[cfg(feature = "multithreading")]
            inner: Arc::new(RwLock::new(value)),
            #[cfg(not(feature = "multithreading"))]
            inner: Rc::new(RefCell::new(value)),
        }
    }

    /// Tries to read the value without blocking.
    #[inline]
    pub fn try_read(&self) -> Result<ReadGuard<'_, T>, LockError> {
        #[cfg(feature = "multithreading")]
        let guard = self.inner.try_read().map_err(|err| LockError(err.to_string()));
        #[cfg(not(feature = "multithreading"))]
        let guard = self.inner.try_borrow().map_err(|err| LockError(err.to_string()));

        guard
    }

    /// Tries to write the value without blocking.
    #[inline]
    pub fn try_write(&self) -> Result<WriteGuard<'_, T>, LockError> {
        #[cfg(feature = "multithreading")]
        let guard = self.inner.try_write().map_err(|err| LockError(err.to_string()));
        #[cfg(not(feature = "multithreading"))]
        let guard = self.inner.try_borrow_mut().map_err(|err| LockError(err.to_string()));

        guard
    }
}

impl<T> Clone for Shared<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T: Default> Default for Shared<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_the_same_value() {
        let first = Shared::new(1);
        let second = first.clone();

        *second.try_write().unwrap() = 5;

        assert_eq!(*first.try_read().unwrap(), 5);
    }

    #[test]
    fn conflicting_borrows_fail_instead_of_blocking() {
        let shared = Shared::new(1);
        let _writer = shared.try_write().unwrap();

        assert!(shared.try_read().is_err());
        assert!(shared.try_write().is_err());
    }

    #[test]
    fn multiple_readers_are_allowed() {
        let shared = Shared::new(1);
        let _first = shared.try_read().unwrap();

        assert!(shared.try_read().is_ok());
    }
}
