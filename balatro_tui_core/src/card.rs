//! This module contains implementation of a card and its corresponding
//! attributes.
//!
//! This module does not provide Joker as a card. Jokers are
//! provided in their own module and are not expected to be used with cards. A
//! deck can still be created by enum composition that can contain these
//! variants.

use std::{
    cmp::{Ordering, Reverse},
    collections::HashMap,
    fmt::{Display, Formatter, Result as FmtResult},
    str::FromStr,
};

use itertools::Itertools;
use strum::{Display as EnumDisplay, EnumCount, EnumIter, EnumProperty, EnumString, IntoStaticStr};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    enum_property_ext::EnumPropertyExt,
    error::{ArithmeticError, StrumError},
};

/// Represents the suit of a card.
///
/// There are conversion methods for creating a [`Suit`] instance from unicode
/// and first letter notation.
///
/// ```
/// # use std::str::FromStr;
/// # use balatro_tui_core::card::Suit;
/// let parsed_suits = ["♣", "♦", "♥", "♠"].map(|suit| Suit::from_str(suit).unwrap());
/// let expected_suits = [Suit::Club, Suit::Diamond, Suit::Heart, Suit::Spade];
///
/// assert_eq!(parsed_suits, expected_suits);
/// ```
///
/// ```
/// # use std::str::FromStr;
/// # use balatro_tui_core::card::Suit;
/// let parsed_suits = ["C", "D", "H", "S"].map(|suit| Suit::from_str(suit).unwrap());
/// let expected_suits = [Suit::Club, Suit::Diamond, Suit::Heart, Suit::Spade];
///
/// assert_eq!(parsed_suits, expected_suits);
/// ```
///
/// Suit provides `Suit::iter()` method that can be used to create an iterator
/// over suit values.
///
/// ```
/// # use strum::IntoEnumIterator;
/// # use balatro_tui_core::card::Suit;
/// assert_eq!(Suit::iter().collect::<Vec<Suit>>(), vec![
///     Suit::Club,
///     Suit::Diamond,
///     Suit::Heart,
///     Suit::Spade
/// ]);
/// ```
#[derive(
    Clone,
    Copy,
    Debug,
    EnumDisplay,
    EnumCount,
    EnumIter,
    EnumProperty,
    EnumString,
    Eq,
    Hash,
    IntoStaticStr,
    Ord,
    PartialEq,
    PartialOrd,
)]
pub enum Suit {
    /// Club suit (♣/C)
    #[strum(serialize = "\u{2663}", serialize = "C", props(display = "\u{2663}"))]
    Club,
    /// Diamond suit (♦/D)
    #[strum(serialize = "\u{2666}", serialize = "D", props(display = "\u{2666}"))]
    Diamond,
    /// Heart suit (♥/H)
    #[strum(serialize = "\u{2665}", serialize = "H", props(display = "\u{2665}"))]
    Heart,
    /// Spade suit (♠/S)
    #[strum(serialize = "\u{2660}", serialize = "S", props(display = "\u{2660}"))]
    Spade,
}

impl Suit {
    /// Returns deterministic display value for the rank.
    #[inline]
    pub fn get_display(&self) -> String {
        self.get_str("display")
            .map_or_else(|| self.to_string(), Into::into)
    }
}

/// Represents the rank of the card.
///
/// There are conversion method to create a rank instance from serialized
/// representation.
///
/// ```
/// # use std::str::FromStr;
/// # use balatro_tui_core::card::Rank;
/// let parsed_ranks = ["A", "3", "10", "J", "Q", "K"].map(|rank| Rank::from_str(rank).unwrap());
/// let expected_ranks = [
///     Rank::Ace,
///     Rank::Three,
///     Rank::Ten,
///     Rank::Jack,
///     Rank::Queen,
///     Rank::King,
/// ];
///
/// assert_eq!(parsed_ranks, expected_ranks);
/// ```
///
/// There are different ordering and properties attached that can be used for
/// comparing, sorting and scoring.
///
/// ## Ordering and Representation
/// The ordinal representation represents the underlying index of the rank. In
/// this context, [`Rank::Ace`] has ordinal `1`, [`Rank::Jack`] has ordinal
/// `11`, [`Rank::Queen`] has ordinal `12` and [`Rank::King`] has ordinal `13`.
///
/// This ordinal is only used for representation purposes. For comparison and
/// sorting, a custom comparison is implemented that keeps [`Rank::Ace`] greater
/// than [`Rank::King`].
///
/// This is useful for sorting in most games. Although scoring must implement
/// custom checks for wrap-around instances (like straights).
///
/// ```
/// # use balatro_tui_core::card::Rank;
/// let mut unsorted_ranks = [Rank::Seven, Rank::King, Rank::Two, Rank::Ace];
/// let sorted_ranks = [Rank::Ace, Rank::King, Rank::Seven, Rank::Two];
///
/// unsorted_ranks.sort();
/// unsorted_ranks.reverse();
///
/// assert_eq!(unsorted_ranks, sorted_ranks);
/// ```
///
/// Since the scoring is independent of the ordinal, the rank carries additional
/// property of score that equates to ordinal value of a card from 2 through 10.
/// Ace scores for 11 points and all face cards for 10 points. The score for a
/// rank can be fetched using [`Self::get_score()`].
///
/// Since, the cards are comparable values, [`std::ops::Add`] and
/// [`std::ops::Sub`] implementations are provided for rank using their ordinal
/// representation. `High Ace` must be considered by scoring implementation as
/// it won't be wrapping.
///
/// <div class="warning">The rank ordinals are only used for internal use. For
/// parsing use [`Rank::from_str()`] instead </div>
#[derive(
    Clone,
    Copy,
    Debug,
    EnumDisplay,
    EnumCount,
    EnumIter,
    EnumProperty,
    EnumString,
    Eq,
    Hash,
    IntoStaticStr,
    PartialEq,
)]
pub enum Rank {
    /// Ace rank (A)
    #[strum(serialize = "A", serialize = "1", props(score = 11, display = "A"))]
    Ace = 0,
    /// Two rank (2)
    #[strum(serialize = "2", props(score = 2))]
    Two,
    /// Three rank (3)
    #[strum(serialize = "3", props(score = 3))]
    Three,
    /// Four rank (4)
    #[strum(serialize = "4", props(score = 4))]
    Four,
    /// Five rank (5)
    #[strum(serialize = "5", props(score = 5))]
    Five,
    /// Six rank (6)
    #[strum(serialize = "6", props(score = 6))]
    Six,
    /// Seven rank (7)
    #[strum(serialize = "7", props(score = 7))]
    Seven,
    /// Eight rank (8)
    #[strum(serialize = "8", props(score = 8))]
    Eight,
    /// Nine rank (9)
    #[strum(serialize = "9", props(score = 9))]
    Nine,
    /// Ten rank (10)
    #[strum(serialize = "10", props(score = 10))]
    Ten,
    /// Jack rank (11)
    #[strum(serialize = "J", serialize = "11", props(score = 10, display = "J"))]
    Jack,
    /// Queen rank (12)
    #[strum(serialize = "Q", serialize = "12", props(score = 10, display = "Q"))]
    Queen,
    /// King rank (13)
    #[strum(serialize = "K", serialize = "13", props(score = 10, display = "K"))]
    King,
}

impl Rank {
    /// Whether the rank is a face rank (jack, queen or king).
    #[must_use = "Result must be used."]
    #[inline]
    pub const fn is_face(&self) -> bool {
        matches!(self, Self::Jack | Self::Queen | Self::King)
    }

    /// The rank one above this one. Kings wrap around to aces, and aces to
    /// twos.
    #[must_use = "Next rank must be used."]
    pub const fn next(&self) -> Self {
        match self {
            Self::Ace => Self::Two,
            Self::Two => Self::Three,
            Self::Three => Self::Four,
            Self::Four => Self::Five,
            Self::Five => Self::Six,
            Self::Six => Self::Seven,
            Self::Seven => Self::Eight,
            Self::Eight => Self::Nine,
            Self::Nine => Self::Ten,
            Self::Ten => Self::Jack,
            Self::Jack => Self::Queen,
            Self::Queen => Self::King,
            Self::King => Self::Ace,
        }
    }

    /// Returns score for given rank to be used in card scoring.
    #[inline]
    pub fn get_score(&self) -> Result<usize, StrumError> {
        self.get_int_property("score")
    }

    /// Returns deterministic display value for the rank.
    #[inline]
    pub fn get_display(&self) -> String {
        self.get_str("display")
            .map_or_else(|| self.to_string(), Into::into)
    }

    /// Finds the ordinal distance between two ranks.
    #[inline]
    pub fn distance(&self, other: &Self) -> Result<usize, ArithmeticError> {
        Ok((*self as isize)
            .checked_sub(*other as isize)
            .ok_or(ArithmeticError::Overflow("subtraction"))?
            .unsigned_abs())
    }
}

impl PartialOrd for Rank {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Rank {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Ace, Self::Ace) => Ordering::Equal,
            (Self::Ace, _) => Ordering::Greater,
            (_, Self::Ace) => Ordering::Less,
            _ => (*self as usize).cmp(&(*other as usize)),
        }
    }
}

/// Represents a card unit. Card is made of a [`Rank`] and a [`Suit`].
///
/// A standard pack of 52 cards can be expressed using this representation.
///
/// Card can also be created by parsing from unicode or representational string.
///
/// ```
/// # use std::str::FromStr;
/// # use balatro_tui_core::card::{Card, Rank, Suit};
/// assert_eq!(Card::from_str("J♣").unwrap(), Card::new(Rank::Jack, Suit::Club));
/// assert_eq!(Card::from_str("10♥").unwrap(), Card::new(Rank::Ten, Suit::Heart));
/// assert_eq!(Card::from_str("12♣").unwrap(), Card::new(Rank::Queen, Suit::Club));
/// assert_eq!(Card::from_str("5H").unwrap(), Card::new(Rank::Five, Suit::Heart));
/// assert_eq!(Card::from_str("7S").unwrap(), Card::new(Rank::Seven, Suit::Spade));
/// assert_eq!(Card::from_str("11D").unwrap(), Card::new(Rank::Jack, Suit::Diamond));
/// ```
#[derive(Clone, Copy, Debug, Ord, PartialOrd, PartialEq, Eq, Hash)]
pub struct Card {
    /// Rank of the card
    pub rank: Rank,
    /// Suit of the card
    pub suit: Suit,
    /// Permanent enhancement of the card, if any.
    pub enhancement: Option<Enhancement>,
    /// Seal of the card, if any.
    pub seal: Option<Seal>,
    /// Whether the card is currently face down, so its value is hidden from
    /// the player. Cards are turned face up when played or discarded.
    pub face_down: bool,
    /// Whether this very card was played in the small or big blind of the
    /// current ante. Such cards are debuffed by [`Bosses::Pillar`].
    ///
    /// [`Bosses::Pillar`]: crate::blind::Bosses::Pillar
    pub played_this_ante: bool,
}

/// A seal is a permanent mark on a [`Card`] that has an effect of its own,
/// next to the card's [`Enhancement`].
#[derive(Clone, Copy, Debug, Ord, PartialOrd, PartialEq, Eq, Hash)]
pub enum Seal {
    /// Pays [`Seal::GOLD_PAYOUT`] when the card is scored.
    Gold,
    /// The card is scored a second time.
    Red,
    /// Creates the planet of the last hand played, if the card is held in hand
    /// at the end of the round.
    Blue,
    /// Creates a random tarot card when the card is discarded.
    Purple,
}

impl Seal {
    /// Money paid when a card with a gold seal is scored.
    pub const GOLD_PAYOUT: usize = 3;

    /// Display name of the seal.
    #[must_use = "Name must be used."]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Gold => "Gold Seal",
            Self::Red => "Red Seal",
            Self::Blue => "Blue Seal",
            Self::Purple => "Purple Seal",
        }
    }

    /// What the seal does.
    #[must_use = "Description must be used."]
    pub const fn description(&self) -> &'static str {
        match self {
            Self::Gold => "$3 when this card is scored",
            Self::Red => "Scores this card a second time",
            Self::Blue => "Planet card of your last hand if held at the end of the round",
            Self::Purple => "Creates a Tarot card when discarded",
        }
    }
}

/// Permanent modifiers that a [`Card`] can carry.
#[derive(Clone, Copy, Debug, Ord, PartialOrd, PartialEq, Eq, Hash)]
pub enum Enhancement {
    /// A gold card pays [`Enhancement::GOLD_PAYOUT`] if it is still held in
    /// hand at the end of a round.
    Gold,
    /// A bonus card gives [`Enhancement::BONUS_CHIPS`] extra chips when scored.
    Bonus,
    /// A mult card gives [`Enhancement::MULT_BONUS`] extra multiplier when
    /// scored.
    Mult,
}

impl Enhancement {
    /// Money paid for each gold card held in hand at the end of a round.
    pub const GOLD_PAYOUT: usize = 3;
    /// Chips added when a bonus card is scored.
    pub const BONUS_CHIPS: usize = 30;
    /// Multiplier added when a mult card is scored.
    pub const MULT_BONUS: usize = 4;

    /// What the enhancement does.
    #[must_use = "Description must be used."]
    pub const fn description(&self) -> &'static str {
        match self {
            Self::Gold => "$3 if held in hand at the end of the round",
            Self::Bonus => "+30 Chips when scored",
            Self::Mult => "+4 Mult when scored",
        }
    }

    /// Display name of the enhancement.
    #[must_use = "Name must be used."]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Gold => "Gold Card",
            Self::Bonus => "Bonus Card",
            Self::Mult => "Mult Card",
        }
    }
}

impl Card {
    /// Creates a plain card without any enhancement.
    #[must_use = "Created card must be used."]
    #[inline]
    pub const fn new(rank: Rank, suit: Suit) -> Self {
        Self {
            rank,
            suit,
            enhancement: None,
            seal: None,
            face_down: false,
            played_this_ante: false,
        }
    }

    /// Whether the card is a face card (jack, queen or king).
    #[must_use = "Result must be used."]
    #[inline]
    pub const fn is_face(&self) -> bool {
        self.rank.is_face()
    }
}

impl Display for Card {
    #[inline]
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}{}", self.suit, self.rank)
    }
}

impl FromStr for Card {
    type Err = StrumError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut chars = s.graphemes(true).collect::<Vec<_>>();
        let suit_str = chars
            .pop()
            .ok_or_else(|| StrumError::SuitUnpackError(s.to_owned()))?;
        Ok(Self::new(
            Rank::from_str(&chars.join(""))?,
            Suit::from_str(suit_str)?,
        ))
    }
}

/// Trait that defines sorting methods for cards. This trait is implemented over
/// a slice of cards and thus methods can be used over `[Card; N]`,
/// `&[Card]` and `Vec<Card>`
pub trait Sortable {
    /// In-place sorts the cards by [`Suit`] first and then by descending order
    /// of [`Rank`].
    fn sort_by_suit(&mut self);
    /// In-place sorts the cards by descending order of [`Rank`] first and then
    /// by [`Suit`].
    fn sort_by_rank(&mut self);
    /// Creates a new sorted `Vec<Card>` using the rules from
    /// [`Sortable::sort_by_suit()`].
    #[must_use = "Sorted cards must be used."]
    fn sorted_by_suit(&self) -> Vec<Card>;
    /// Creates a new sorted `Vec<Card>` using the rules from
    /// [`Sortable::sort_by_rank()`].
    #[must_use = "Sorted cards must be used."]
    fn sorted_by_rank(&self) -> Vec<Card>;
    /// Groups the played cards by their [`Suit`], gets the count of each group,
    /// sorts them in descending order based on the count and then the suit, and
    /// returns the `Vec<(Suit, usize)>`
    #[must_use = "Grouped suits must be used."]
    fn grouped_by_suit(&self) -> Result<Vec<(Suit, usize)>, ArithmeticError>;
    /// Groups the played cards by their [`Rank`], gets the count of each group,
    /// sorts them in descending order based on the count and then the rank, and
    /// returns the `Vec<(Rank, usize)>`
    #[must_use = "Grouped ranks must be used."]
    fn grouped_by_rank(&self) -> Result<Vec<(Rank, usize)>, ArithmeticError>;
}

impl Sortable for [Card] {
    #[inline]
    fn sort_by_suit(&mut self) {
        self.sort_by_key(|card| (card.suit, Reverse(card.rank)));
    }

    #[inline]
    fn sort_by_rank(&mut self) {
        self.sort_by_key(|card| (Reverse(card.rank), card.suit));
    }

    #[inline]
    fn sorted_by_suit(&self) -> Vec<Card> {
        let mut cards = self.to_vec();
        cards.sort_by_suit();
        cards
    }

    #[inline]
    fn sorted_by_rank(&self) -> Vec<Card> {
        let mut cards = self.to_vec();
        cards.sort_by_rank();
        cards
    }

    #[expect(
        clippy::unwrap_used,
        clippy::unwrap_in_result,
        reason = "Refactor: Cannot propagate error out of `HashMap::and_modify`"
    )]
    fn grouped_by_suit(&self) -> Result<Vec<(Suit, usize)>, ArithmeticError> {
        Ok(self
            .iter()
            .fold(HashMap::new(), |mut groups, card| {
                _ = groups
                    .entry(card.suit)
                    .and_modify(|entry: &mut usize| {
                        *entry = entry
                            .checked_add(1)
                            .ok_or(ArithmeticError::Overflow("addition"))
                            .unwrap();
                    })
                    .or_insert(1);
                groups
            })
            .into_iter()
            .sorted_by_key(|&(group, count)| (count, group))
            .rev()
            .collect())
    }

    #[expect(
        clippy::unwrap_used,
        clippy::unwrap_in_result,
        reason = "Refactor: Cannot propagate error out of `HashMap::and_modify`"
    )]
    fn grouped_by_rank(&self) -> Result<Vec<(Rank, usize)>, ArithmeticError> {
        Ok(self
            .iter()
            .fold(HashMap::new(), |mut groups, card| {
                _ = groups
                    .entry(card.rank)
                    .and_modify(|entry: &mut usize| {
                        *entry = entry
                            .checked_add(1)
                            .ok_or(ArithmeticError::Overflow("addition"))
                            .unwrap();
                    })
                    .or_insert(1);
                groups
            })
            .into_iter()
            .sorted_by_key(|&(group, count)| (count, group))
            .rev()
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suit_from_unicode() {
        let parsed_suits = ["♣", "♦", "♥", "♠"].map(|suit| Suit::from_str(suit).unwrap());

        let expected_suits = [Suit::Club, Suit::Diamond, Suit::Heart, Suit::Spade];

        assert_eq!(parsed_suits, expected_suits);
    }

    #[test]
    fn suit_from_str() {
        let parsed_suits = ["C", "D", "H", "S"].map(|suit| Suit::from_str(suit).unwrap());

        let expected_suits = [Suit::Club, Suit::Diamond, Suit::Heart, Suit::Spade];

        assert_eq!(parsed_suits, expected_suits);
    }

    #[test]
    fn rank_from_str() {
        let parsed_ranks = [
            "A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K",
        ]
        .map(|rank| Rank::from_str(rank).unwrap());

        let expected_ranks = [
            Rank::Ace,
            Rank::Two,
            Rank::Three,
            Rank::Four,
            Rank::Five,
            Rank::Six,
            Rank::Seven,
            Rank::Eight,
            Rank::Nine,
            Rank::Ten,
            Rank::Jack,
            Rank::Queen,
            Rank::King,
        ];

        assert_eq!(parsed_ranks, expected_ranks);
    }

    #[test]
    fn rank_from_repr() {
        let parsed_ranks = [
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13",
        ]
        .map(|rank| Rank::from_str(rank).unwrap());

        let expected_ranks = [
            Rank::Ace,
            Rank::Two,
            Rank::Three,
            Rank::Four,
            Rank::Five,
            Rank::Six,
            Rank::Seven,
            Rank::Eight,
            Rank::Nine,
            Rank::Ten,
            Rank::Jack,
            Rank::Queen,
            Rank::King,
        ];

        assert_eq!(parsed_ranks, expected_ranks);
    }

    #[test]
    fn card_from_repr_rank_str_suit() {
        let parsed_cards = [
            "1C", "2D", "3H", "4S", "5C", "6D", "7H", "8S", "9C", "10D", "11H", "12S", "13C",
        ]
        .map(|card| Card::from_str(card).unwrap());

        let expected_cards = [
            Card::new(Rank::Ace, Suit::Club),
            Card::new(Rank::Two, Suit::Diamond),
            Card::new(Rank::Three, Suit::Heart),
            Card::new(Rank::Four, Suit::Spade),
            Card::new(Rank::Five, Suit::Club),
            Card::new(Rank::Six, Suit::Diamond),
            Card::new(Rank::Seven, Suit::Heart),
            Card::new(Rank::Eight, Suit::Spade),
            Card::new(Rank::Nine, Suit::Club),
            Card::new(Rank::Ten, Suit::Diamond),
            Card::new(Rank::Jack, Suit::Heart),
            Card::new(Rank::Queen, Suit::Spade),
            Card::new(Rank::King, Suit::Club),
        ];

        assert_eq!(parsed_cards, expected_cards);
    }

    #[test]
    fn card_from_repr_rank_unicode_suit() {
        let parsed_cards = [
            "1♣", "2♦", "3♥", "4♠", "5♣", "6♦", "7♥", "8♠", "9♣", "10♦", "11♥", "12♠", "13♣",
        ]
        .map(|card| Card::from_str(card).unwrap());

        let expected_cards = [
            Card::new(Rank::Ace, Suit::Club),
            Card::new(Rank::Two, Suit::Diamond),
            Card::new(Rank::Three, Suit::Heart),
            Card::new(Rank::Four, Suit::Spade),
            Card::new(Rank::Five, Suit::Club),
            Card::new(Rank::Six, Suit::Diamond),
            Card::new(Rank::Seven, Suit::Heart),
            Card::new(Rank::Eight, Suit::Spade),
            Card::new(Rank::Nine, Suit::Club),
            Card::new(Rank::Ten, Suit::Diamond),
            Card::new(Rank::Jack, Suit::Heart),
            Card::new(Rank::Queen, Suit::Spade),
            Card::new(Rank::King, Suit::Club),
        ];

        assert_eq!(parsed_cards, expected_cards);
    }

    #[test]
    fn card_from_str_rank_and_str_suit() {
        let parsed_cards = ["AC", "JD", "QH", "KS"].map(|card| Card::from_str(card).unwrap());

        let expected_cards = [
            Card::new(Rank::Ace, Suit::Club),
            Card::new(Rank::Jack, Suit::Diamond),
            Card::new(Rank::Queen, Suit::Heart),
            Card::new(Rank::King, Suit::Spade),
        ];

        assert_eq!(parsed_cards, expected_cards);
    }

    #[test]
    fn card_from_str_rank_and_unicode_suit() {
        let parsed_cards = ["A♣", "J♦", "Q♥", "K♠"].map(|card| Card::from_str(card).unwrap());

        let expected_cards = [
            Card::new(Rank::Ace, Suit::Club),
            Card::new(Rank::Jack, Suit::Diamond),
            Card::new(Rank::Queen, Suit::Heart),
            Card::new(Rank::King, Suit::Spade),
        ];

        assert_eq!(parsed_cards, expected_cards);
    }

    #[test]
    fn aces_are_equal_to_each_other_and_above_the_rest() {
        assert_eq!(Rank::Ace.cmp(&Rank::Ace), Ordering::Equal);
        assert_eq!(Rank::Ace.cmp(&Rank::King), Ordering::Greater);
        assert_eq!(Rank::King.cmp(&Rank::Ace), Ordering::Less);
    }

    #[test]
    fn groups_of_the_same_size_are_ordered_by_rank() {
        let cards = [Rank::Two, Rank::King, Rank::Eight, Rank::Ace, Rank::Eight]
            .map(|rank| Card::new(rank, Suit::Club));

        for _ in 0..50 {
            assert_eq!(cards.grouped_by_rank().unwrap(), vec![
                (Rank::Eight, 2),
                (Rank::Ace, 1),
                (Rank::King, 1),
                (Rank::Two, 1),
            ]);
        }
    }

    #[test]
    fn sort_ranks() {
        let mut unsorted_ranks = [Rank::Seven, Rank::King, Rank::Two, Rank::Ace];

        let sorted_ranks = [Rank::Ace, Rank::King, Rank::Seven, Rank::Two];

        unsorted_ranks.sort();
        unsorted_ranks.reverse();

        assert_eq!(unsorted_ranks, sorted_ranks);
    }

    #[test]
    fn ranks_step_up_and_wrap() {
        assert_eq!(Rank::Two.next(), Rank::Three);
        assert_eq!(Rank::King.next(), Rank::Ace);
        assert_eq!(Rank::Ace.next(), Rank::Two);
        assert!(Rank::Queen.is_face());
        assert!(!Rank::Ten.is_face());
    }
}
