//! This module provides [`Deck`] as a primitive alias.
//!
//! This module also provides deck management methods and card tracking for UI
//! states. To utilize methods described on [`Deck`],
//! [`DeckConstExt`] and [`DeckExt`] traits must be brought into scope.

use std::sync::LazyLock;

use itertools::Itertools;
use rand::{Rng, seq::SliceRandom};
use strum::IntoEnumIterator;

use super::card::{Card, Rank, Suit};
use crate::error::{ArithmeticError, CoreError};

/// Lazy initializer for default deck.
///
/// More decks can be added using lazy initialization with use of
/// [`super::card::SuitIter`] and [`super::card::RankIter`].
pub static DEFAULT_DECK: LazyLock<Deck> = LazyLock::new(|| {
    Rank::iter()
        .cartesian_product(Suit::iter())
        .map(|(rank, suit)| Card::new(rank, suit))
        .collect()
});

/// [`Deck`] type is re-exported as an alias to [`Vec<Card>`] for better
/// contextual understanding.
pub type Deck = Vec<Card>;

/// Constructor extension trait for [`Deck`].
///
/// This trait only consists of construction function for various decks. Since,
/// this trait is implemented directly on foreign type [`Vec<Card>`], it gains
/// static methods to create decks on import.
pub trait DeckConstExt {
    /// Return a standard 52 card deck.
    #[must_use = "Created deck must be used."]
    fn standard() -> Deck;
}

/// Extension methods for [`Deck`], directly implemented on top of
/// [`Vec<Card>`].
pub trait DeckExt {
    /// In-place shuffle a deck using the provided rng.
    ///
    /// Passing a seeded rng makes the shuffle deterministic.
    fn shuffle<R: Rng + ?Sized>(&mut self, rng: &mut R);
    /// Draw random cards from the deck and return new deck.
    #[must_use = "Drawn cards must be used."]
    fn draw_random<R: Rng + ?Sized>(
        &mut self,
        draw_size: usize,
        rng: &mut R,
    ) -> Result<Deck, CoreError>;
}

impl DeckConstExt for Deck {
    #[inline]
    fn standard() -> Self {
        DEFAULT_DECK.to_vec()
    }
}

impl DeckExt for Deck {
    #[inline]
    fn shuffle<R: Rng + ?Sized>(&mut self, rng: &mut R) {
        self.as_mut_slice().shuffle(rng);
    }

    fn draw_random<R: Rng + ?Sized>(
        &mut self,
        draw_size: usize,
        rng: &mut R,
    ) -> Result<Deck, CoreError> {
        if draw_size > self.len() {
            return Err(CoreError::HandsExhaustedError);
        }
        self.shuffle(rng);

        let drain_size = self
            .len()
            .checked_sub(draw_size)
            .ok_or(ArithmeticError::Overflow("subtraction"))?;
        let drawn_cards = self.drain(drain_size..).collect();

        Ok(drawn_cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::round::ShuffleSource;

    #[test]
    fn same_seed_shuffles_identically() {
        let mut first = Deck::standard();
        let mut second = Deck::standard();
        first.shuffle(&mut ShuffleSource::from_seed("seed"));
        second.shuffle(&mut ShuffleSource::from_seed("seed"));
        assert_eq!(first, second);
    }

    #[test]
    fn different_seeds_shuffle_differently() {
        let mut first = Deck::standard();
        let mut second = Deck::standard();
        first.shuffle(&mut ShuffleSource::from_seed("seed-a"));
        second.shuffle(&mut ShuffleSource::from_seed("seed-b"));
        assert_ne!(first, second);
    }

    #[test]
    fn draw_random_removes_drawn_cards_from_deck() {
        let mut deck = Deck::standard();

        let drawn = deck.draw_random(5, &mut ShuffleSource::from_seed("draw")).unwrap();

        assert_eq!(drawn.len(), 5);
        assert_eq!(deck.len(), 47);
        assert!(drawn.iter().all(|card| !deck.contains(card)));
    }

    #[test]
    fn drawing_more_than_available_is_an_error() {
        let mut deck = Deck::standard();

        assert!(matches!(
            deck.draw_random(53, &mut ShuffleSource::from_seed("draw")),
            Err(CoreError::HandsExhaustedError)
        ));
        assert_eq!(deck.len(), 52);
    }

    #[test]
    fn standard_deck_has_fifty_two_unique_cards() {
        let deck = Deck::standard();

        assert_eq!(deck.len(), 52);
        assert_eq!(deck.iter().unique().count(), 52);
    }
}
