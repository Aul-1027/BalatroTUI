//! This module provides error definitions for this crate.

use balatro_tui_core::shared::LockError;
use thiserror::Error;

/// Defines errors relating to arithmetic operation failures.
#[derive(Clone, Copy, Debug, Error)]
pub enum ArithmeticError {
    /// Signifies that an arithmetic operation has overflown. Error message
    /// provides which kind of operation is overflowing.
    #[error("Arithmetic operation {0} overflowed")]
    Overflow(&'static str),
}

/// Defines errors relating to card list widget.
#[derive(Clone, Debug, Error)]
pub enum WidgetError {
    /// Provides conversion from [`ArithmeticError`] to [`WidgetError`].
    #[error("Arithmetic error occurred in widget")]
    ArithmeticError(#[from] ArithmeticError),

    /// Signifies that the selection limit has overflown the source container
    /// size. Error message provides attempted selection limit and maximum
    /// allowed limit.
    #[error("Cannot reduce selection limit if number of selected cards is more than it.")]
    SelectionLimitOverflow {
        /// The attempted value of selection limit
        attempted_selection_limit: usize,
        /// The maximum allowed valid value for selection limit
        max_allowed: usize,
    },

    /// Signifies inability to acquire write lock on shared widget state. This
    /// should result in immediate exit and cleanup.
    #[error("Could not acquire write lock on widget state")]
    WidgetStateLockError(String),
}

impl From<LockError> for WidgetError {
    fn from(source: LockError) -> Self {
        Self::WidgetStateLockError(source.to_string())
    }
}
