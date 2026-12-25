//! Scorer provides generic scoring mechanism for a set of cards played.
//!
//! It extends the normal deck scoring to scoring hands available in biased
//! decks as well with [`ScoringHand::FlushFive`], [`ScoringHand::FlushHouse`]
//! and [`ScoringHand::FiveOfAKind`].

use std::{collections::HashMap, num::NonZeroUsize};

use strum::{Display, EnumCount, EnumIter, EnumProperty, EnumString, IntoStaticStr};

use super::card::{Card, Enhancement, Rank, Seal, Sortable, Suit};
use crate::{
    blind::{Blind, Bosses},
    joker::{HandContents, Joker},
};
use crate::{
    enum_property_ext::EnumPropertyExt,
    error::{ArithmeticError, ScorerError},
};

/// Bit masks for scoring a straight.
///
/// 0th mask represents a high ace straight, ie, A-K-Q-J-10
/// 1st mask represents a low ace straight, ie, A-2-3-4-5
///
/// <div class="warning">Straight scoring operation relies on consistency of
/// this constant and thus must not be changed</div>
const STRAIGHT_BIT_MASKS: [u16; 10] = [
    0b0001_1110_0000_0001,
    0b0000_0000_0001_1111,
    0b0000_0000_0011_1110,
    0b0000_0000_0111_1100,
    0b0000_0000_1111_1000,
    0b0000_0001_1111_0000,
    0b0000_0011_1110_0000,
    0b0000_0111_1100_0000,
    0b0000_1111_1000_0000,
    0b0001_1111_0000_0000,
];

/// [`ScoringHand`] represents which kind of hand is made when playing a set of
/// cards.
///
/// A scoring hand has associated values of base `chips` and `multiplier` to be
/// used when scoring the hand.
///
/// [`ScoringHand`] also implements conversion from string representation.
///
/// ```
/// # use std::str::FromStr;
/// # use balatro_tui_core::scorer::ScoringHand;
/// assert_eq!(ScoringHand::from_str("Flush").unwrap(), ScoringHand::Flush);
/// assert_eq!(
///     ScoringHand::from_str("Four of a Kind").unwrap(),
///     ScoringHand::FourOfAKind
/// );
/// assert_eq!(
///     ScoringHand::from_str("Two Pair").unwrap(),
///     ScoringHand::TwoPair,
/// );
/// ```
///
/// The scoring hands are provided in order of scoring precedence (reverse in
/// ordinal).
///
/// When scoring, the order of cards doesn't matter. It is internally sorted by
/// [`Rank`] and [`super::card::Suit`] as necessary.
#[derive(
    Clone,
    Copy,
    Debug,
    Display,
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
pub enum ScoringHand {
    /// [`ScoringHand::FlushFive`] is scored when played cards have five cards
    /// of the same [`Rank`] and same [`super::card::Suit`].
    ///
    /// ## Examples
    /// - A♥, A♥, A♥, A♥, A♥
    /// - 9♣, 9♣, 9♣, 9♣, 9♣
    #[strum(serialize = "Flush Five", props(chips = 160, multiplier = 16, level_chips = 50, level_multiplier = 3))]
    FlushFive,
    /// [`ScoringHand::FlushHouse`] is scored when played cards have five cards
    /// of the same [`super::card::Suit`] which have two of same [`Rank`] and
    /// three of same [`Rank`].
    ///
    /// ## Examples
    /// - K♥, K♥, K♥, 10♥, 10♥
    /// - 5♣, 7♣, 5♣, 7♣, 5♣
    #[strum(serialize = "Flush House", props(chips = 140, multiplier = 14, level_chips = 40, level_multiplier = 4))]
    FlushHouse,
    /// [`ScoringHand::FiveOfAKind`] is scored when played cards have five cards
    /// of the same [`Rank`] regardless of the [`super::card::Suit`].
    ///
    /// ## Examples
    /// - Q♥, Q♣, Q♦, Q♠, Q♥
    /// - 6♣, 6♣, 6♣, 6♣, 6♣
    #[strum(serialize = "Five of a Kind", props(chips = 120, multiplier = 12, level_chips = 35, level_multiplier = 3))]
    FiveOfAKind,
    /// [`ScoringHand::RoyalFlush`] is scored when played cards have five cards
    /// of the same [`super::card::Suit`] and they form a straight with a high
    /// ace.
    ///
    /// ## Examples
    /// - A♥, K♥, Q♥, J♥, 10♥
    #[strum(serialize = "Royal Flush", props(chips = 100, multiplier = 8, level_chips = 40, level_multiplier = 4))]
    RoyalFlush,
    /// [`ScoringHand::StraightFlush`] is scored when played cards have five
    /// cards of the same [`super::card::Suit`] and they form a straight.
    ///
    /// ## Examples
    /// - 7♣, 6♣, 8♣, 5♣, 4♣
    /// - K♥, Q♥, J♥, 10♥, 9♥
    #[strum(serialize = "Straight Flush", props(chips = 100, multiplier = 8, level_chips = 40, level_multiplier = 4))]
    StraightFlush,
    /// [`ScoringHand::FourOfAKind`] is scored when played cards have four cards
    /// of the same [`Rank`]. The remaining card isn't scored.
    ///
    /// ## Examples
    /// - 7♣, 7♥, 7♦, 7♣, 4♦
    /// - 6♦, 6♥, 5♦, 6♣, 6♥
    #[strum(serialize = "Four of a Kind", props(chips = 60, multiplier = 7, level_chips = 30, level_multiplier = 3))]
    FourOfAKind,
    /// [`ScoringHand::FullHouse`] is scored when played cards have two cards of
    /// the same [`Rank`] and another three of the same [`Rank`].
    ///
    /// ## Examples
    /// 6♣, 5♥, 5♦, 6♣, 5♦
    /// 3♥, A♥, A♦, A♣, 3♣
    #[strum(serialize = "Full House", props(chips = 40, multiplier = 4, level_chips = 25, level_multiplier = 2))]
    FullHouse,
    /// [`ScoringHand::Flush`] is scored when played cards have five cards of
    /// the same [`super::card::Suit`] regardless of their [`Rank`].
    ///
    /// ## Examples
    /// A♦, 3♦, 5♦, 8♦, 10♦
    #[strum(serialize = "Flush", props(chips = 35, multiplier = 4, level_chips = 15, level_multiplier = 2))]
    Flush,
    /// [`ScoringHand::Straight`] is scored when played cards have five cards
    /// that form a sequence of consecutive [`Rank`] regardless of their
    /// [`super::card::Suit`].
    ///
    /// ## Examples
    /// 4♣, 6♥, 5♦, 3♣, 7♦
    #[strum(serialize = "Straight", props(chips = 30, multiplier = 4, level_chips = 30, level_multiplier = 3))]
    Straight,
    #[strum(serialize = "Three of a Kind", props(chips = 30, multiplier = 3, level_chips = 20, level_multiplier = 2))]
    /// [`ScoringHand::ThreeOfAKind`] is scored when played cards have three
    /// cards that have the same [`Rank`]. Rest of the cards are not scored.
    ///
    /// ## Examples
    /// K♥, 6♣, 6♦, 6♥, 10♥
    ThreeOfAKind,
    #[strum(serialize = "Two Pair", props(chips = 20, multiplier = 2, level_chips = 20, level_multiplier = 1))]
    /// [`ScoringHand::TwoPair`] is scored when played cards have two cards of
    /// the same [`Rank`] and another two of the same [`Rank`]. Remaining card
    /// isn't scored.
    ///
    /// ## Examples
    /// 9♣, 9♥, 5♦, J♣, J♦
    TwoPair,
    /// [`ScoringHand::Pair`] is scored when played cards have two cards of the
    /// same [`Rank`]. Remaining cards are not scored.
    ///
    /// ## Examples
    /// 6♣, 6♥, 5♦, 8♣, K♦
    #[strum(serialize = "Pair", props(chips = 10, multiplier = 2, level_chips = 15, level_multiplier = 1))]
    Pair,
    /// [`ScoringHand::HighCard`] is scored when played cards does not satisfy
    /// any other scoring criteria. Only the card with highest [`Rank`] is
    /// scored. In this case, [`Rank::Ace`] is always scored as a high ace.
    ///
    /// ## Examples
    /// 2♥, 8♣, 7♦, K♥, 4♥
    #[strum(serialize = "High Card", props(chips = 5, multiplier = 1, level_chips = 10, level_multiplier = 1))]
    HighCard,
}

/// Tracks the level of each [`ScoringHand`] over a run.
///
/// Every hand starts at level `1`. Each level above `1` adds the hand's
/// `level_chips` and `level_multiplier` on top of its base values.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HandLevels(HashMap<ScoringHand, NonZeroUsize>);

impl HandLevels {
    /// Royal flushes are straight flushes and share their level.
    const fn normalize(scoring_hand: ScoringHand) -> ScoringHand {
        match scoring_hand {
            ScoringHand::RoyalFlush => ScoringHand::StraightFlush,
            other => other,
        }
    }

    /// Returns the current level of a hand, defaulting to level `1`.
    #[must_use = "Level must be used."]
    pub fn get(&self, scoring_hand: ScoringHand) -> NonZeroUsize {
        self.0
            .get(&Self::normalize(scoring_hand))
            .copied()
            .unwrap_or(NonZeroUsize::MIN)
    }

    /// Increases the level of a hand by `1`.
    pub fn level_up(&mut self, scoring_hand: ScoringHand) -> Result<(), ArithmeticError> {
        let next = self
            .get(scoring_hand)
            .checked_add(1)
            .ok_or(ArithmeticError::Overflow("addition"))?;
        _ = self.0.insert(Self::normalize(scoring_hand), next);
        Ok(())
    }

    /// Decreases the level of a hand by `1`, down to level `1`.
    pub fn level_down(&mut self, scoring_hand: ScoringHand) {
        if let Some(previous) = NonZeroUsize::new(self.get(scoring_hand).get().saturating_sub(1)) {
            _ = self.0.insert(Self::normalize(scoring_hand), previous);
        }
    }
}

/// Holds information regarding testing for a straight in the played hand.
#[derive(Clone, Debug)]
struct StraightTestReport {
    /// A optional boolean that can indicate the following:
    /// - [`None`]: No ace was counted in the the straight scoring.
    /// - [`Some(false)`]: Ace was counted in the the straight scoring and was a
    ///   low ace, ie, straight was made from ranks `5, 4, 3, 2, A`
    /// - [`Some(true)`]: Ace was counted in the the straight scoring and was a
    ///   high ace, ie, straight was made from ranks `A, K, Q, J, 10`
    pub high_ace: Option<bool>,
    /// Collection of scored ranks.
    pub scored_ranks: Vec<Rank>,
}

/// Rules of the blind that change how cards are scored.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScoreRules {
    /// Cards of this suit are debuffed.
    pub debuffed_suit: Option<Suit>,
    /// Face cards are debuffed.
    pub debuff_faces: bool,
    /// The base chips and multiplier of hands are halved.
    pub halve_base: bool,
    /// Cards that were played earlier in the ante are debuffed.
    pub debuff_played: bool,
}

impl ScoreRules {
    /// Rules of a blind.
    #[must_use = "Created rules must be used."]
    pub fn for_blind(blind: Blind) -> Self {
        let Blind::Boss(boss) = blind else {
            return Self::default();
        };
        let mut rules = Self::default();

        match boss {
            Bosses::Club => rules.debuffed_suit = Some(Suit::Club),
            Bosses::Goad => rules.debuffed_suit = Some(Suit::Spade),
            Bosses::Window => rules.debuffed_suit = Some(Suit::Diamond),
            Bosses::Head => rules.debuffed_suit = Some(Suit::Heart),
            Bosses::Plant => rules.debuff_faces = true,
            Bosses::Flint => rules.halve_base = true,
            Bosses::Pillar => rules.debuff_played = true,
            _ => (),
        }

        rules
    }

    /// Whether a card is debuffed: it scores no chips and has no effect.
    #[must_use = "Result must be used."]
    pub fn is_debuffed(&self, card: &Card) -> bool {
        self.debuffed_suit == Some(card.suit)
            || (self.debuff_faces && card.is_face())
            || (self.debuff_played && card.played_this_ante)
    }
}

/// A joker that fired while scoring a hand, and what it added.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JokerTrigger {
    /// Position of the joker among the held jokers.
    pub index: usize,
    /// Chips the joker added.
    pub chips: usize,
    /// Multiplier the joker added.
    pub multiplier: usize,
    /// Factor the multiplier was multiplied by, `1` for none.
    pub x_mult: usize,
}

/// Step-by-step breakdown of how a played hand was scored. Useful for
/// presenting the scoring one step at a time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScoreBreakdown {
    /// The hand that was made.
    pub scoring_hand: ScoringHand,
    /// Level of the hand at the time it was scored.
    pub level: NonZeroUsize,
    /// Base chips of the hand at its level.
    pub base_chips: usize,
    /// Chips contributed by each scored card, in scoring order. Debuffed
    /// cards contribute nothing.
    pub card_chips: Vec<usize>,
    /// Position among the played cards of the card behind each entry of
    /// [`Self::card_chips`]. A card that scores twice is listed twice.
    pub card_indices: Vec<usize>,
    /// Multiplier added along with each entry of [`Self::card_chips`], `0` for
    /// all but mult cards.
    pub card_multipliers: Vec<usize>,
    /// Multiplier of the hand at its level, including
    /// [`Self::card_multipliers`], before jokers.
    pub multiplier: usize,
    /// Jokers that fired, from left to right. Jokers that did not apply to
    /// the hand are left out.
    pub joker_triggers: Vec<JokerTrigger>,
    /// Chips added by jokers.
    pub joker_chips: usize,
    /// Multiplier added by jokers (before any multiplying).
    pub joker_multiplier: usize,
    /// Money earned while scoring, from gold seals.
    pub money: usize,
    /// Final score, at most [`usize::MAX`]. Without jokers that multiply, this is `(base_chips +
    /// sum(card_chips) + joker_chips) * (multiplier + joker_multiplier)`.
    pub total: usize,
}

impl ScoreBreakdown {
    /// The same hand, but scoring nothing at all.
    #[must_use = "Breakdown must be used."]
    pub fn scoring_nothing(self) -> Self {
        Self {
            base_chips: 0,
            card_chips: vec![],
            card_indices: vec![],
            card_multipliers: vec![],
            multiplier: 0,
            joker_triggers: vec![],
            joker_chips: 0,
            joker_multiplier: 0,
            money: 0,
            total: 0,
            ..self
        }
    }
}

/// Container for static scoring methods.
///
/// [`Scorer::score_cards`] is a wrapper that handles scoring for cards. It
/// should satisfy most requirements.
#[derive(Clone, Copy, Debug, Default, Ord, PartialOrd, Eq, Hash, PartialEq)]
pub struct Scorer;

impl Scorer {
    /// Returns chips and multiplier for a [`ScoringHand`] at a given level.
    ///
    /// Both saturate at [`usize::MAX`].
    #[inline]
    pub fn get_chips_and_multiplier(
        scoring_hand: ScoringHand,
        level: NonZeroUsize,
    ) -> Result<(usize, usize), ScorerError> {
        let extra_levels = level.get().saturating_sub(1);
        let scale = |base: &str, per_level: &str| -> Result<usize, ScorerError> {
            Ok(scoring_hand
                .get_int_property(base)?
                .saturating_add(
                    scoring_hand
                        .get_int_property(per_level)?
                        .saturating_mul(extra_levels),
                ))
        };

        Ok((
            scale("chips", "level_chips")?,
            scale("multiplier", "level_multiplier")?,
        ))
    }

    /// Returns chips and multiplier that a [`ScoringHand`] starts with at a
    /// given level, under the rules of the blind.
    pub fn get_base(
        scoring_hand: ScoringHand,
        level: NonZeroUsize,
        rules: &ScoreRules,
    ) -> Result<(usize, usize), ScorerError> {
        let (chips, multiplier) = Self::get_chips_and_multiplier(scoring_hand, level)?;

        Ok(if rules.halve_base {
            ((chips / 2).max(1), (multiplier / 2).max(1))
        } else {
            (chips, multiplier)
        })
    }

    /// Tests for a straight in a slice of [`Card`] and returns a
    /// [`StraightTestReport`].
    fn test_straight(cards: &[Card]) -> Option<StraightTestReport> {
        let ranks = cards.iter().map(|card| card.rank).collect::<Vec<_>>();
        let rank_bit_mask = ranks
            .iter()
            .fold(0, |bit_mask, rank| bit_mask | (1 << (*rank as usize)));

        let is_straight = STRAIGHT_BIT_MASKS
            .iter()
            .any(|matcher| matcher == &rank_bit_mask);

        let high_ace = if rank_bit_mask == STRAIGHT_BIT_MASKS[0] {
            Some(true)
        } else if rank_bit_mask == STRAIGHT_BIT_MASKS[1] {
            Some(false)
        } else {
            None
        };

        is_straight.then_some(StraightTestReport {
            high_ace,
            scored_ranks: ranks,
        })
    }

    /// Returns [`ScoringHand`] for played cards.
    #[expect(
        clippy::indexing_slicing,
        reason = "Refactor: Current implementation guarantees index accesses are safe, but this can be refactored."
    )]
    pub fn get_scoring_hand(
        cards: &[Card],
    ) -> Result<(Option<ScoringHand>, Vec<Rank>), ScorerError> {
        let sorted_cards = cards.sorted_by_rank();
        let suit_groups = sorted_cards.grouped_by_suit()?;
        let rank_groups = sorted_cards.grouped_by_rank()?;
        let straight_test_result = Self::test_straight(&sorted_cards);

        if suit_groups.is_empty() || rank_groups.is_empty() {
            return Ok((None, vec![]));
        }

        if suit_groups[0].1 == 5 && rank_groups[0].1 == 5 {
            return Ok((Some(ScoringHand::FlushFive), vec![
                rank_groups[0].0;
                rank_groups[0].1
            ]));
        }

        if rank_groups.len() >= 2
            && suit_groups[0].1 == 5
            && rank_groups[0].1 == 3
            && rank_groups[1].1 == 2
        {
            let mut played_ranks = vec![];
            played_ranks.append(&mut vec![rank_groups[0].0; rank_groups[0].1]);
            played_ranks.append(&mut vec![rank_groups[1].0; rank_groups[1].1]);
            return Ok((Some(ScoringHand::FlushHouse), played_ranks));
        }

        if rank_groups[0].1 == 5 {
            return Ok((Some(ScoringHand::FiveOfAKind), vec![
                rank_groups[0].0;
                rank_groups[0].1
            ]));
        }

        if suit_groups[0].1 == 5 {
            if let Some(result) = straight_test_result {
                if result.high_ace.unwrap_or(false) {
                    return Ok((Some(ScoringHand::RoyalFlush), result.scored_ranks));
                }

                return Ok((Some(ScoringHand::StraightFlush), result.scored_ranks));
            }
        }

        if rank_groups[0].1 == 4 {
            return Ok((Some(ScoringHand::FourOfAKind), vec![
                rank_groups[0].0;
                rank_groups[0].1
            ]));
        }

        if rank_groups.len() >= 2 && rank_groups[0].1 == 3 && rank_groups[1].1 == 2 {
            let mut played_ranks = vec![];
            played_ranks.append(&mut vec![rank_groups[0].0; rank_groups[0].1]);
            played_ranks.append(&mut vec![rank_groups[1].0; rank_groups[1].1]);
            return Ok((Some(ScoringHand::FullHouse), played_ranks));
        }

        if suit_groups[0].1 == 5 {
            return Ok((
                Some(ScoringHand::Flush),
                cards.iter().map(|card| card.rank).collect(),
            ));
        }

        if let Some(result) = straight_test_result {
            return Ok((Some(ScoringHand::Straight), result.scored_ranks));
        }

        if rank_groups[0].1 == 3 {
            return Ok((Some(ScoringHand::ThreeOfAKind), vec![
                rank_groups[0].0;
                rank_groups[0].1
            ]));
        }

        if rank_groups.len() >= 2 && rank_groups[0].1 == 2 && rank_groups[1].1 == 2 {
            let mut played_ranks = vec![];
            played_ranks.append(&mut vec![rank_groups[0].0; rank_groups[0].1]);
            played_ranks.append(&mut vec![rank_groups[1].0; rank_groups[1].1]);
            return Ok((Some(ScoringHand::TwoPair), played_ranks));
        }

        if rank_groups[0].1 == 2 {
            return Ok((Some(ScoringHand::Pair), vec![
                rank_groups[0].0;
                rank_groups[0].1
            ]));
        }

        Ok((Some(ScoringHand::HighCard), vec![
            rank_groups[0].0;
            rank_groups[0].1
        ]))
    }

    /// Score played cards and return the computed score.
    #[inline]
    pub fn score_cards(
        cards: &[Card],
        levels: &HandLevels,
        jokers: &[Joker],
        rules: &ScoreRules,
    ) -> Result<usize, ScorerError> {
        Ok(Self::score_breakdown(cards, levels, jokers, rules)?.total)
    }

    /// Picks the positions of the cards that score, given the ranks that
    /// scored.
    fn pick_scored_indices(cards: &[Card], scored_ranks: &[Rank]) -> Vec<usize> {
        let mut used = vec![false; cards.len()];

        scored_ranks
            .iter()
            .filter_map(|rank| {
                let index = cards
                    .iter()
                    .enumerate()
                    .find(|(index, card)| {
                        card.rank == *rank && !used.get(*index).copied().unwrap_or(true)
                    })
                    .map(|(index, _)| index)?;
                *used.get_mut(index)? = true;
                Some(index)
            })
            .collect()
    }

    /// Returns what a hand contains, regardless of which hand is scored.
    fn get_hand_contents(
        cards: &[Card],
        scored_cards: &[Card],
        scoring_hand: ScoringHand,
        jokers_held: usize,
        rules: &ScoreRules,
    ) -> Result<HandContents, ScorerError> {
        let rank_groups = cards.sorted_by_rank().grouped_by_rank()?;
        let pairs = rank_groups.iter().filter(|(_, count)| *count >= 2).count();
        let counted = scored_cards
            .iter()
            .filter(|card| !rules.is_debuffed(card))
            .collect::<Vec<_>>();
        let suit_count = |suit: Suit| counted.iter().filter(|card| card.suit == suit).count();

        Ok(HandContents {
            pair: pairs >= 1,
            two_pair: pairs >= 2,
            three_of_a_kind: rank_groups.iter().any(|(_, count)| *count >= 3),
            four_of_a_kind: rank_groups.iter().any(|(_, count)| *count >= 4),
            flush: matches!(
                scoring_hand,
                ScoringHand::Flush
                    | ScoringHand::StraightFlush
                    | ScoringHand::RoyalFlush
                    | ScoringHand::FlushHouse
                    | ScoringHand::FlushFive
            ),
            straight: matches!(
                scoring_hand,
                ScoringHand::Straight | ScoringHand::StraightFlush | ScoringHand::RoyalFlush
            ),
            cards_played: cards.len(),
            jokers_held,
            face_cards: counted.iter().filter(|card| card.is_face()).count(),
            diamonds: suit_count(Suit::Diamond),
            hearts: suit_count(Suit::Heart),
            spades: suit_count(Suit::Spade),
            clubs: suit_count(Suit::Club),
        })
    }

    /// Score played cards and return every step that went into the score.
    ///
    /// Jokers are applied from left to right after the cards have scored.
    pub fn score_breakdown(
        cards: &[Card],
        levels: &HandLevels,
        jokers: &[Joker],
        rules: &ScoreRules,
    ) -> Result<ScoreBreakdown, ScorerError> {
        let (scoring_hand, scored_ranks) = Self::get_scoring_hand(cards)?;
        let scoring_hand = scoring_hand.ok_or(ScorerError::EmptyHandScoredError)?;
        let level = levels.get(scoring_hand);
        let (base_chips, hand_multiplier) = Self::get_base(scoring_hand, level, rules)?;

        let scored_indices = Self::pick_scored_indices(cards, &scored_ranks);
        let scored_cards = scored_indices
            .iter()
            .filter_map(|index| cards.get(*index).copied())
            .collect::<Vec<_>>();
        let mut card_chips = vec![];
        let mut card_indices = vec![];
        let mut card_multipliers = vec![];
        let mut multiplier = hand_multiplier;
        let mut money = 0_usize;
        for (card, index) in scored_cards.iter().zip(scored_indices) {
            if rules.is_debuffed(card) {
                card_chips.push(0);
                card_indices.push(index);
                card_multipliers.push(0);
                continue;
            }
            // A red seal scores the card a second time.
            let times = if card.seal == Some(Seal::Red) { 2 } else { 1 };
            for _ in 0..times {
                let mut chips = card.rank.get_score()?;
                let mut added = 0;
                match card.enhancement {
                    Some(Enhancement::Bonus) => {
                        chips = chips.saturating_add(Enhancement::BONUS_CHIPS);
                    }
                    Some(Enhancement::Mult) => {
                        added = Enhancement::MULT_BONUS;
                    }
                    Some(Enhancement::Gold) | None => (),
                }
                multiplier = multiplier.saturating_add(added);
                card_chips.push(chips);
                card_indices.push(index);
                card_multipliers.push(added);
            }
            if card.seal == Some(Seal::Gold) {
                money = money.saturating_add(Seal::GOLD_PAYOUT);
            }
        }

        let contents =
            Self::get_hand_contents(cards, &scored_cards, scoring_hand, jokers.len(), rules)?;
        let mut chips_total = card_chips
            .iter()
            .fold(base_chips, |total, chips| total.saturating_add(*chips));
        let mut multiplier_total = multiplier;
        let mut joker_triggers = vec![];
        for (index, joker) in jokers.iter().enumerate() {
            let bonus = joker.bonus(&contents);
            if bonus.is_active() {
                (chips_total, multiplier_total) = bonus.apply(chips_total, multiplier_total);
                joker_triggers.push(JokerTrigger {
                    index,
                    chips: bonus.chips,
                    multiplier: bonus.mult,
                    x_mult: bonus.x_mult,
                });
            }
        }
        let joker_chips = joker_triggers
            .iter()
            .fold(0_usize, |total, trigger| total.saturating_add(trigger.chips));
        let joker_multiplier = joker_triggers
            .iter()
            .fold(0_usize, |total, trigger| total.saturating_add(trigger.multiplier));
        let total = chips_total.saturating_mul(multiplier_total);

        Ok(ScoreBreakdown {
            scoring_hand,
            level,
            base_chips,
            card_chips,
            card_indices,
            card_multipliers,
            multiplier,
            joker_triggers,
            joker_chips,
            joker_multiplier,
            money,
            total,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn score_flush_five() {
        let test_cards = [
            Card::new(Rank::Ten, Suit::Club),
            Card::new(Rank::Ten, Suit::Club),
            Card::new(Rank::Ten, Suit::Club),
            Card::new(Rank::Ten, Suit::Club),
            Card::new(Rank::Ten, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::FlushFive
        );
    }

    #[test]
    fn score_flush_house() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Three, Suit::Club),
            Card::new(Rank::Three, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::FlushHouse
        );
    }

    #[test]
    fn score_five_of_a_kind() {
        let test_cards = vec![
            Card::new(Rank::Ten, Suit::Club),
            Card::new(Rank::Ten, Suit::Heart),
            Card::new(Rank::Ten, Suit::Diamond),
            Card::new(Rank::Ten, Suit::Spade),
            Card::new(Rank::Ten, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::FiveOfAKind
        );
    }

    #[test]
    fn score_royal_flush() {
        let test_cards = vec![
            Card::new(Rank::Queen, Suit::Club),
            Card::new(Rank::Ten, Suit::Club),
            Card::new(Rank::Ace, Suit::Club),
            Card::new(Rank::Jack, Suit::Club),
            Card::new(Rank::King, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::RoyalFlush
        );
    }

    #[test]
    fn score_straight_flush() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Five, Suit::Club),
            Card::new(Rank::Four, Suit::Club),
            Card::new(Rank::Six, Suit::Club),
            Card::new(Rank::Seven, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::StraightFlush
        );
    }

    #[test]
    fn score_four_of_a_kind() {
        let test_cards = vec![
            Card::new(Rank::Seven, Suit::Club),
            Card::new(Rank::Seven, Suit::Heart),
            Card::new(Rank::Seven, Suit::Diamond),
            Card::new(Rank::Seven, Suit::Spade),
            Card::new(Rank::Three, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::FourOfAKind
        );
    }

    #[test]
    fn score_full_house() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Three, Suit::Diamond),
            Card::new(Rank::Three, Suit::Diamond),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::FullHouse
        );
    }

    #[test]
    fn score_flush() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Five, Suit::Club),
            Card::new(Rank::Jack, Suit::Club),
            Card::new(Rank::Seven, Suit::Club),
            Card::new(Rank::Three, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::Flush
        );
    }

    #[test]
    fn score_non_ace_straight() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Diamond),
            Card::new(Rank::Five, Suit::Club),
            Card::new(Rank::Four, Suit::Spade),
            Card::new(Rank::Six, Suit::Heart),
            Card::new(Rank::Seven, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::Straight
        );
    }

    #[test]
    fn score_low_ace_straight() {
        let test_cards = vec![
            Card::new(Rank::Four, Suit::Diamond),
            Card::new(Rank::Three, Suit::Club),
            Card::new(Rank::Ace, Suit::Spade),
            Card::new(Rank::Two, Suit::Heart),
            Card::new(Rank::Five, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::Straight
        );
    }

    #[test]
    fn score_high_ace_straight() {
        let test_cards = vec![
            Card::new(Rank::Ten, Suit::Diamond),
            Card::new(Rank::Queen, Suit::Club),
            Card::new(Rank::Ace, Suit::Spade),
            Card::new(Rank::King, Suit::Heart),
            Card::new(Rank::Jack, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::Straight
        );
    }

    #[test]
    fn score_mid_ace_straight_false_positive() {
        let test_cards = vec![
            Card::new(Rank::Two, Suit::Diamond),
            Card::new(Rank::Ace, Suit::Club),
            Card::new(Rank::Three, Suit::Spade),
            Card::new(Rank::King, Suit::Heart),
            Card::new(Rank::Queen, Suit::Club),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::HighCard
        );
    }

    #[test]
    fn score_three_of_a_kind() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Diamond),
            Card::new(Rank::Eight, Suit::Heart),
            Card::new(Rank::Six, Suit::Spade),
            Card::new(Rank::Three, Suit::Diamond),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::ThreeOfAKind
        );
    }

    #[test]
    fn score_two_pair() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Diamond),
            Card::new(Rank::Six, Suit::Heart),
            Card::new(Rank::Six, Suit::Spade),
            Card::new(Rank::Three, Suit::Diamond),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::TwoPair
        );
    }

    #[test]
    fn score_pair() {
        let test_cards = vec![
            Card::new(Rank::Eight, Suit::Club),
            Card::new(Rank::Eight, Suit::Diamond),
            Card::new(Rank::Seven, Suit::Heart),
            Card::new(Rank::Six, Suit::Spade),
            Card::new(Rank::Three, Suit::Diamond),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::Pair
        );
    }

    #[test]
    fn score_high_card() {
        let test_cards = vec![
            Card::new(Rank::Jack, Suit::Club),
            Card::new(Rank::Eight, Suit::Diamond),
            Card::new(Rank::Seven, Suit::Heart),
            Card::new(Rank::Six, Suit::Spade),
            Card::new(Rank::Three, Suit::Diamond),
        ];

        assert_eq!(
            Scorer::get_scoring_hand(&test_cards).unwrap().0.unwrap(),
            ScoringHand::HighCard
        );
    }

    fn card(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    fn pair() -> [Card; 2] {
        [card(Rank::Nine, Suit::Club), card(Rank::Nine, Suit::Heart)]
    }

    #[test]
    fn chips_and_multiplier_grow_with_level() {
        let level_one = Scorer::get_chips_and_multiplier(ScoringHand::Pair, NonZeroUsize::MIN)
            .unwrap();
        let level_three = Scorer::get_chips_and_multiplier(
            ScoringHand::Pair,
            NonZeroUsize::new(3).unwrap(),
        )
        .unwrap();

        assert_eq!(level_one, (10, 2));
        assert_eq!(level_three, (10 + 2 * 15, 2 + 2));
    }

    #[test]
    fn hand_levels_start_at_one_and_never_drop_below() {
        let mut levels = HandLevels::default();
        assert_eq!(levels.get(ScoringHand::Flush).get(), 1);

        levels.level_up(ScoringHand::Flush).unwrap();
        levels.level_up(ScoringHand::Flush).unwrap();
        assert_eq!(levels.get(ScoringHand::Flush).get(), 3);
        assert_eq!(levels.get(ScoringHand::Pair).get(), 1);

        for _ in 0..5 {
            levels.level_down(ScoringHand::Flush);
        }
        assert_eq!(levels.get(ScoringHand::Flush).get(), 1);
    }

    #[test]
    fn leveled_hands_score_higher() {
        let mut levels = HandLevels::default();
        let base = Scorer::score_cards(&pair(), &levels, &[], &ScoreRules::default()).unwrap();

        levels.level_up(ScoringHand::Pair).unwrap();

        assert_eq!(base, (10 + 9 + 9) * 2);
        assert_eq!(
            Scorer::score_cards(&pair(), &levels, &[], &ScoreRules::default()).unwrap(),
            (10 + 15 + 9 + 9) * 3
        );
    }

    #[test]
    fn breakdown_matches_total_score() {
        let levels = HandLevels::default();

        let breakdown = Scorer::score_breakdown(&pair(), &levels, &[], &ScoreRules::default()).unwrap();

        assert_eq!(breakdown.scoring_hand, ScoringHand::Pair);
        assert_eq!(breakdown.base_chips, 10);
        assert_eq!(breakdown.card_chips, vec![9, 9]);
        assert_eq!(breakdown.multiplier, 2);
        assert_eq!(breakdown.total, Scorer::score_cards(&pair(), &levels, &[], &ScoreRules::default()).unwrap());
    }

    #[test]
    fn scoring_nothing_is_an_error() {
        assert!(Scorer::score_cards(&[], &HandLevels::default(), &[], &ScoreRules::default()).is_err());
    }

    #[test]
    fn royal_flush_shares_the_straight_flush_level() {
        let mut levels = HandLevels::default();

        levels.level_up(ScoringHand::StraightFlush).unwrap();

        assert_eq!(levels.get(ScoringHand::RoyalFlush).get(), 2);
    }

    #[test]
    fn jokers_add_to_chips_and_multiplier() {
        let levels = HandLevels::default();

        let breakdown =
            Scorer::score_breakdown(&pair(), &levels, &[Joker::Basic, Joker::Jolly, Joker::Sly], &ScoreRules::default())
                .unwrap();

        assert_eq!(breakdown.joker_chips, 50);
        assert_eq!(breakdown.joker_multiplier, 4 + 8);
        assert_eq!(
            breakdown.joker_triggers,
            vec![
                JokerTrigger { index: 0, chips: 0, multiplier: 4, x_mult: 1 },
                JokerTrigger { index: 1, chips: 0, multiplier: 8, x_mult: 1 },
                JokerTrigger { index: 2, chips: 50, multiplier: 0, x_mult: 1 },
            ]
        );
        assert_eq!(breakdown.total, (10 + 9 + 9 + 50) * (2 + 12));
    }

    #[test]
    fn jokers_only_trigger_for_matching_hands() {
        let levels = HandLevels::default();
        let high_card = [card(Rank::Two, Suit::Club), card(Rank::Nine, Suit::Heart)];

        let breakdown =
            Scorer::score_breakdown(&high_card, &levels, &[Joker::Jolly, Joker::Crafty], &ScoreRules::default()).unwrap();

        assert_eq!((breakdown.joker_chips, breakdown.joker_multiplier), (0, 0));
        assert!(breakdown.joker_triggers.is_empty());
    }

    #[test]
    fn hands_contain_smaller_hands() {
        let full_house = [
            card(Rank::Nine, Suit::Club),
            card(Rank::Nine, Suit::Heart),
            card(Rank::Nine, Suit::Spade),
            card(Rank::Four, Suit::Heart),
            card(Rank::Four, Suit::Club),
        ];

        let breakdown = Scorer::score_breakdown(
            &full_house,
            &HandLevels::default(),
            &[Joker::Jolly, Joker::Zany, Joker::Mad],
            &ScoreRules::default(),
        )
        .unwrap();

        assert_eq!(breakdown.scoring_hand, ScoringHand::FullHouse);
        assert_eq!(breakdown.joker_multiplier, 8 + 12 + 10);
    }

    fn score(cards: &[Card], jokers: &[Joker], rules: &ScoreRules) -> ScoreBreakdown {
        Scorer::score_breakdown(cards, &HandLevels::default(), jokers, rules).unwrap()
    }

    #[test]
    fn multiplying_jokers_apply_after_the_ones_before_them() {
        // Pair: 10 chips x 2, plus two nines (18 chips).
        let nines = [card(Rank::Nine, Suit::Club), card(Rank::Nine, Suit::Heart)];
        let rules = ScoreRules::default();

        let plain = score(&nines, &[], &rules);
        assert_eq!(plain.total, 28 * 2);

        // Adding first: (2 + 4) * 2. Multiplying first: 2 * 2 + 4.
        let add_then_multiply = score(&nines, &[Joker::Basic, Joker::Duo], &rules);
        let multiply_then_add = score(&nines, &[Joker::Duo, Joker::Basic], &rules);
        assert_eq!(add_then_multiply.total, 28 * 12);
        assert_eq!(multiply_then_add.total, 28 * 8);
        assert_eq!(add_then_multiply.joker_triggers[1].x_mult, 2);
    }

    #[test]
    fn card_jokers_count_scored_cards() {
        let hearts = [card(Rank::King, Suit::Heart), card(Rank::King, Suit::Heart)];
        let rules = ScoreRules::default();

        let lusty = score(&hearts, &[Joker::Lusty, Joker::Greedy], &rules);

        // Two scored hearts: +6 Mult. No diamonds, so Greedy stays silent.
        assert_eq!(lusty.joker_triggers.len(), 1);
        assert_eq!(lusty.joker_multiplier, 6);
        let scary = score(&hearts, &[Joker::ScaryFace], &rules);
        assert_eq!(scary.joker_chips, 60);
    }

    #[test]
    fn enhanced_cards_add_chips_and_multiplier_when_scored() {
        let mut bonus = card(Rank::Nine, Suit::Club);
        bonus.enhancement = Some(Enhancement::Bonus);
        let mut mult = card(Rank::Nine, Suit::Heart);
        mult.enhancement = Some(Enhancement::Mult);

        let breakdown = score(&[bonus, mult], &[], &ScoreRules::default());

        assert_eq!(breakdown.card_chips, vec![39, 9]);
        assert_eq!(breakdown.multiplier, 2 + 4);
        assert_eq!(breakdown.total, (10 + 39 + 9) * 6);
    }

    #[test]
    fn debuffed_cards_score_nothing_and_trigger_nothing() {
        let hearts = [card(Rank::Nine, Suit::Heart), card(Rank::Nine, Suit::Heart)];
        let rules = ScoreRules::for_blind(Blind::Boss(Bosses::Head));

        let breakdown = score(&hearts, &[Joker::Lusty], &rules);

        assert_eq!(breakdown.card_chips, vec![0, 0]);
        assert!(breakdown.joker_triggers.is_empty());
        assert_eq!(breakdown.total, 10 * 2);
    }

    #[test]
    fn each_debuffing_boss_hits_what_it_says() {
        let king = card(Rank::King, Suit::Spade);
        let mut five = card(Rank::Five, Suit::Club);
        five.played_this_ante = true;
        let rules = |boss| ScoreRules::for_blind(Blind::Boss(boss));

        assert!(rules(Bosses::Goad).is_debuffed(&king));
        assert!(!rules(Bosses::Goad).is_debuffed(&five));
        assert!(rules(Bosses::Club).is_debuffed(&five));
        assert!(rules(Bosses::Plant).is_debuffed(&king));
        assert!(!rules(Bosses::Plant).is_debuffed(&five));
        assert!(rules(Bosses::Pillar).is_debuffed(&five), "played earlier");
        assert!(!rules(Bosses::Pillar).is_debuffed(&king));
        assert!(!rules(Bosses::Hook).is_debuffed(&king));
        assert!(!ScoreRules::for_blind(Blind::Big).is_debuffed(&five));
    }

    #[test]
    fn hands_are_worth_what_they_are_in_the_original() {
        let expected = [
            (ScoringHand::FlushFive, 160, 16),
            (ScoringHand::FlushHouse, 140, 14),
            (ScoringHand::FiveOfAKind, 120, 12),
            (ScoringHand::RoyalFlush, 100, 8),
            (ScoringHand::StraightFlush, 100, 8),
            (ScoringHand::FourOfAKind, 60, 7),
            (ScoringHand::FullHouse, 40, 4),
            (ScoringHand::Flush, 35, 4),
            (ScoringHand::Straight, 30, 4),
            (ScoringHand::ThreeOfAKind, 30, 3),
            (ScoringHand::TwoPair, 20, 2),
            (ScoringHand::Pair, 10, 2),
            (ScoringHand::HighCard, 5, 1),
        ];

        assert_eq!(expected.len(), ScoringHand::COUNT);
        for (hand, chips, multiplier) in expected {
            assert_eq!(
                Scorer::get_chips_and_multiplier(hand, NonZeroUsize::MIN).unwrap(),
                (chips, multiplier),
                "{hand}"
            );
        }
        assert_eq!(Rank::Ace.get_score().unwrap(), 11);
    }

    #[test]
    fn scores_that_are_too_large_saturate() {
        let mut levels = HandLevels::default();
        _ = levels.0.insert(ScoringHand::Pair, NonZeroUsize::MAX);
        let nines = [card(Rank::Nine, Suit::Club), card(Rank::Nine, Suit::Heart)];

        let breakdown =
            Scorer::score_breakdown(&nines, &levels, &[], &ScoreRules::default()).unwrap();

        assert_eq!(breakdown.total, usize::MAX);
    }

    #[test]
    fn flint_halves_the_base_of_the_hand() {
        let nines = [card(Rank::Nine, Suit::Club), card(Rank::Nine, Suit::Heart)];
        let rules = ScoreRules::for_blind(Blind::Boss(Bosses::Flint));

        let breakdown = score(&nines, &[], &rules);

        assert_eq!(breakdown.base_chips, 5);
        assert_eq!(breakdown.multiplier, 1);
        assert_eq!(breakdown.total, (5 + 18) * 1);
    }

    #[test]
    fn a_red_seal_scores_the_card_twice_and_a_gold_seal_pays() {
        let mut red = card(Rank::Nine, Suit::Club);
        red.seal = Some(Seal::Red);
        red.enhancement = Some(Enhancement::Mult);
        let mut gold = card(Rank::Nine, Suit::Heart);
        gold.seal = Some(Seal::Gold);

        let breakdown = score(&[red, gold], &[], &ScoreRules::default());

        assert_eq!(breakdown.card_chips, vec![9, 9, 9]);
        assert_eq!(breakdown.card_indices, vec![0, 0, 1]);
        assert_eq!(breakdown.card_multipliers, vec![4, 4, 0]);
        assert_eq!(breakdown.multiplier, 2 + 4 + 4, "the mult card triggers twice");
        assert_eq!(breakdown.money, 3);
        assert_eq!(breakdown.total, (10 + 27) * 10);
    }

    #[test]
    fn a_high_card_always_scores_the_highest_card() {
        let cards = [
            card(Rank::Two, Suit::Spade),
            card(Rank::King, Suit::Heart),
            card(Rank::Eight, Suit::Club),
        ];

        for _ in 0..50 {
            let breakdown = score(&cards, &[], &ScoreRules::default());
            assert_eq!(breakdown.total, 5 + 10);
            assert_eq!(breakdown.card_indices, vec![1]);
        }
    }

    #[test]
    fn debuffed_cards_ignore_their_seals() {
        let mut gold = card(Rank::Nine, Suit::Heart);
        gold.seal = Some(Seal::Gold);
        let mut red = card(Rank::Nine, Suit::Heart);
        red.seal = Some(Seal::Red);
        let rules = ScoreRules::for_blind(Blind::Boss(Bosses::Head));

        let breakdown = score(&[gold, red], &[], &rules);

        assert_eq!(breakdown.money, 0);
        assert_eq!(breakdown.card_chips, vec![0, 0]);
    }
}
