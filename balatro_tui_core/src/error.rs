//! This module provides error definitions for this crate.

use std::num::{ParseIntError, TryFromIntError};

use strum::ParseError;
use thiserror::Error;

use crate::{shared::LockError, shop::ShopError};

/// Defines errors relating to arithmetic operation failures.
#[derive(Clone, Copy, Debug, Error)]
pub enum ArithmeticError {
    /// Signifies that an arithmetic operation has overflown. Error message
    /// provides which kind of operation is overflowing.
    #[error("Arithmetic operation {0} overflowed")]
    Overflow(&'static str),
}

/// Defines errors relating to conversion and parsing between enum, string and
/// integers for the target enum and its properties.
#[derive(Clone, Debug, Error)]
pub enum StrumError {
    /// Provides conversion from [`ParseError`] to [`StrumError`] used in
    /// [`std::str::FromStr`] trait.
    #[error("Parsing enum from string failed: {0:?}")]
    FromStringError(#[from] ParseError),

    /// Provides conversion from [`ParseError`] to [`StrumError`] using
    /// [`str::parse()`].
    #[error("Parsing integer property from enum failed: {0:?}")]
    ParseIntError(#[from] ParseIntError),

    /// Signifies that an integer property did not fit the requested type.
    #[error("Converting integer property from enum failed: {0:?}")]
    TryFromIntError(#[from] TryFromIntError),

    /// Signifies that a property defined using [`strum::EnumProperty`] was not
    /// found on a queried variant.
    #[error("Enum property {property} not found on variant: {variant}")]
    PropertyNotFound {
        /// The queried enum property.
        property: String,
        /// The associated queried variant which did not specify the property.
        variant: String,
    },

    /// Signifies failure to parse the suit when parsing a card from a string.
    #[error("Unpacking suit failed when parsing card: {0:?}")]
    SuitUnpackError(String),
}

/// Defines errors related to scorer and scoring methods.
#[derive(Clone, Debug, Error)]
pub enum ScorerError {
    /// Provides conversion from [`ArithmeticError`] to [`ScorerError`].
    #[error("Arithmetic error occurred in scorer")]
    ArithmeticError(#[from] ArithmeticError),

    /// Signifies that an empty hand (no cards) were passed in the scorer.
    #[error("Attempted to score a hand with no cards")]
    EmptyHandScoredError,

    /// Provides conversion from [`StrumError`] to [`ScorerError`].
    #[error("Error occurred in parsing enum")]
    StrumError(#[from] StrumError),
}

/// Defines top-level errors for the crate.
#[derive(Clone, Debug, Error)]
pub enum CoreError {
    /// Signifies inability to acquire write lock on shared `deck`. This should
    /// result in immediate exit and cleanup.
    #[error("Could not acquire write lock on deck: {0:?}")]
    DeckLockError(String),

    /// Signifies that a hand discard was attempted when discards were not
    /// available.
    #[error("Attempted to discard hand but no discards remaining")]
    DiscardsExhaustedError,

    /// Signifies that a hand play was attempted when hands were not available.
    #[error("Attempted to play hand but no hands remaining")]
    HandsExhaustedError,

    /// Signifies that the power of the boss blind does not allow the play.
    /// These errors are expected during play.
    #[error("{0}")]
    BlindRule(&'static str),

    /// Provides conversion from [`ArithmeticError`] to [`ScorerError`].
    #[error("Arithmetic error occurred in core")]
    ArithmeticError(#[from] ArithmeticError),

    /// Provides conversion from [`ScorerError`] to [`ScorerError`].
    #[error("Scoring error occurred in scorer")]
    ScorerError(#[from] ScorerError),

    /// Provides conversion from [`ShopError`] to [`CoreError`]. These errors
    /// are expected during play.
    #[error("{0}")]
    ShopError(#[from] ShopError),

    /// Provides conversion from [`StrumError`] to [`ScorerError`].
    #[error("Strum error occurred in parsing enum")]
    StrumError(#[from] StrumError),
}

impl From<LockError> for CoreError {
    #[inline]
    fn from(source: LockError) -> Self {
        Self::DeckLockError(source.to_string())
    }
}
