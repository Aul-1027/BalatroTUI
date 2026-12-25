//! Round comprises of one single game with a selected blind.
//!
//! Once the [`Round::score`] crosses the target score of [`Round::blind`], the
//! round is considered to be won and the reward from [`Round::blind`] is added
//! to the enclosing [`super::run::RunProperties`]. If [`Round::hands_count`]
//! reaches zero and the [`Round::score`] does not cross the target score of
//! [`Round::blind`], the round is considered as lost, returning the user to
//! game over screen.

use std::num::NonZeroUsize;

use rand::{RngCore, SeedableRng, rngs::StdRng, thread_rng};

use super::{
    blind::{Blind, Bosses},
    card::{Card, Enhancement, Seal, Sortable},
    joker::Joker,
    deck::{Deck, DeckExt},
    scorer::{HandLevels, ScoreBreakdown, ScoreRules, Scorer, ScoringHand},
    shared::Shared,
};
use crate::error::{ArithmeticError, CoreError, ScorerError};

/// Source of randomness used for shuffling and drawing cards.
#[derive(Clone, Debug)]
pub enum ShuffleSource {
    /// Deterministic shuffle, reproducible from the run seed.
    Seeded(StdRng),
    /// True shuffle backed by the thread rng.
    Thread,
}

impl ShuffleSource {
    /// Creates a deterministic source from a run seed string.
    ///
    /// Uses FNV-1a so that the same seed yields the same shuffle across
    /// platforms and toolchain versions.
    #[must_use = "Created shuffle source must be used."]
    pub fn from_seed(seed: &str) -> Self {
        let hash = seed.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |acc, byte| {
            (acc ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Self::Seeded(StdRng::seed_from_u64(hash))
    }
}

impl RngCore for ShuffleSource {
    fn next_u32(&mut self) -> u32 {
        match self {
            Self::Seeded(rng) => rng.next_u32(),
            Self::Thread => thread_rng().next_u32(),
        }
    }

    fn next_u64(&mut self) -> u64 {
        match self {
            Self::Seeded(rng) => rng.next_u64(),
            Self::Thread => thread_rng().next_u64(),
        }
    }

    fn fill_bytes(&mut self, dest: &mut [u8]) {
        match self {
            Self::Seeded(rng) => rng.fill_bytes(dest),
            Self::Thread => thread_rng().fill_bytes(dest),
        }
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand::Error> {
        match self {
            Self::Seeded(rng) => rng.try_fill_bytes(dest),
            Self::Thread => thread_rng().try_fill_bytes(dest),
        }
    }
}

/// Abstracts properties that remain persistent across played hands within a
/// round.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RoundProperties {
    /// Current ante of the rounds. Game ends after beating ante `8`, unless
    /// the run is endless.
    pub ante: NonZeroUsize,
    /// Number of total cards that will be available in hand in a fresh turn.
    pub hand_size: usize,
    /// Current round number.
    pub round_number: NonZeroUsize,
}

/// [`Round`] struct carries the running state of a particular round.
///
/// Once the round is over, this struct is destroyed and a new one is created
/// when a blind is selected again. The deck is owned by the enclosing
/// [`super::run::Run`] and is passed in to the methods that need it.
#[derive(Clone, Debug)]
pub struct Round {
    /// Persistent properties for the round.
    properties: RoundProperties,
    /// An instance of a [`Blind`].
    blind: Blind,
    /// Number of hands that can be discarded and replaced with newly drawn
    /// cards in the round.
    discards_count: usize,
    /// Number of hands that can be played in the round.
    hands_count: usize,
    /// Score accumulated in a round.
    score: usize,
    /// An internal state for handling the hover and selection of cards in hand.
    hand: Shared<Deck>,
    /// A drainage for played cards; to be flushed into the main deck at the end
    /// of the round.
    history: Deck,
    /// Hands that were played this round, in order.
    played_hands: Vec<ScoringHand>,
    /// Whether a hand was played or cards were discarded yet.
    acted: bool,
}

/// Why cards are being drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DrawReason {
    /// The first hand of the round.
    Start,
    /// Replacing cards that were played.
    Play,
    /// Replacing cards that were discarded.
    Discard,
}

/// Chance, as `1 in N`, that [`Bosses::Wheel`] draws a card face down.
const WHEEL_ODDS: u32 = 7;
/// Cards that [`Bosses::Hook`] discards after every hand.
const HOOK_DISCARDS: usize = 2;
/// Cards that [`Bosses::Serpent`] draws after every play or discard.
const SERPENT_DRAW: usize = 3;
/// Cards that must be played against [`Bosses::Psychic`].
const PSYCHIC_CARDS: usize = 5;

impl Round {
    /// Creates a fresh round. Call [`Self::start()`] to draw the first hand.
    #[must_use = "Created round must be used."]
    #[inline]
    pub fn new(
        mut properties: RoundProperties,
        blind: Blind,
        mut discards_count: usize,
        mut hands_count: usize,
    ) -> Self {
        // Powers that change the rules of the round.
        match blind {
            Blind::Boss(Bosses::Needle) => hands_count = 1,
            Blind::Boss(Bosses::Water) => discards_count = 0,
            Blind::Boss(Bosses::Manacle) => {
                properties.hand_size = properties.hand_size.saturating_sub(1).max(1);
            }
            Blind::Small | Blind::Big | Blind::Boss(_) => (),
        }

        Self {
            properties,
            blind,
            discards_count,
            hands_count,
            score: 0,
            hand: Shared::new(vec![]),
            history: vec![],
            played_hands: vec![],
            acted: false,
        }
    }

    /// Rules of the blind that change how cards score.
    #[must_use = "Rules must be used."]
    pub fn score_rules(&self) -> ScoreRules {
        ScoreRules::for_blind(self.blind)
    }

    /// Hands that were played this round, in order.
    #[must_use = "Hands must be used."]
    #[inline]
    pub fn played_hands(&self) -> &[ScoringHand] {
        &self.played_hands
    }

    /// The rule of the blind that playing these cards would break, if any. Such
    /// a hand can be played, but scores nothing.
    pub fn broken_rule(&self, cards: &[Card]) -> Result<Option<&'static str>, CoreError> {
        let Blind::Boss(boss) = self.blind else {
            return Ok(None);
        };

        Ok(match boss {
            Bosses::Psychic => {
                (cards.len() != PSYCHIC_CARDS).then_some("The Psychic: you must play 5 cards")
            }
            Bosses::Eye => Scorer::get_scoring_hand(cards)?
                .0
                .filter(|hand| self.played_hands.contains(hand))
                .map(|_| "The Eye: this hand was already played this round"),
            Bosses::Mouth => Scorer::get_scoring_hand(cards)?
                .0
                .filter(|hand| self.played_hands.first().is_some_and(|first| first != hand))
                .map(|_| "The Mouth: only one hand type can be played this round"),
            _ => None,
        })
    }

    /// Persistent properties for the round.
    #[must_use = "Properties must be used."]
    #[inline]
    pub const fn properties(&self) -> RoundProperties {
        self.properties
    }

    /// The blind being played.
    #[must_use = "Blind must be used."]
    #[inline]
    pub const fn blind(&self) -> Blind {
        self.blind
    }

    /// Remaining discards.
    #[must_use = "Count must be used."]
    #[inline]
    pub const fn discards_count(&self) -> usize {
        self.discards_count
    }

    /// Remaining hands.
    #[must_use = "Count must be used."]
    #[inline]
    pub const fn hands_count(&self) -> usize {
        self.hands_count
    }

    /// Score accumulated so far.
    #[must_use = "Score must be used."]
    #[inline]
    pub const fn score(&self) -> usize {
        self.score
    }

    /// Shared handle to the cards currently in hand.
    #[must_use = "Hand must be used."]
    #[inline]
    pub const fn hand(&self) -> &Shared<Deck> {
        &self.hand
    }

    /// Overrides the score. Only for tests.
    #[cfg(any(test, feature = "test-util"))]
    pub(crate) const fn set_score(&mut self, score: usize) {
        self.score = score;
    }

    /// Overrides the remaining hands. Only for tests.
    #[cfg(test)]
    pub(crate) const fn set_hands_count(&mut self, hands_count: usize) {
        self.hands_count = hands_count;
    }

    /// Target score required to win this round.
    pub fn target_score(&self) -> Result<usize, ScorerError> {
        self.blind.get_target_score(self.properties.ante)
    }

    /// Whether the target score has been reached.
    pub fn is_won(&self) -> Result<bool, ScorerError> {
        Ok(self.score >= self.target_score()?)
    }

    /// Whether the round can no longer be won, because there are no hands or no
    /// cards left to play.
    pub fn is_lost(&self) -> Result<bool, CoreError> {
        let stuck = self.hands_count == 0 || self.hand.try_read()?.is_empty();

        Ok(stuck && !self.is_won()?)
    }

    /// Main entrypoint of the round. Once called, this method prepares the
    /// initial state of the round and initializes internal states.
    ///
    /// If the deck is smaller than the hand, all of it is drawn.
    pub fn start<R: rand::Rng + ?Sized>(
        &mut self,
        deck: &Shared<Deck>,
        rng: &mut R,
    ) -> Result<(), CoreError> {
        self.hand = Shared::new(vec![]);
        self.draw_cards(self.properties.hand_size, deck, DrawReason::Start, rng)
    }

    /// Draws a new hand if there are no cards left in it, for example because
    /// they were destroyed. Otherwise there would be nothing left to play.
    pub fn refill_empty_hand<R: rand::Rng + ?Sized>(
        &mut self,
        deck: &Shared<Deck>,
        rng: &mut R,
    ) -> Result<(), CoreError> {
        if !self.hand.try_read()?.is_empty() {
            return Ok(());
        }

        self.draw_cards(self.properties.hand_size, deck, DrawReason::Discard, rng)
    }

    /// Draws up to `count` cards into the hand, or as many as the deck has.
    fn draw_cards<R: rand::Rng + ?Sized>(
        &self,
        count: usize,
        deck: &Shared<Deck>,
        reason: DrawReason,
        rng: &mut R,
    ) -> Result<(), CoreError> {
        let mut deck = deck.try_write()?;
        let draw_size = count.min(deck.len());
        let mut cards = deck.draw_random(draw_size, rng)?;
        self.apply_face_down(&mut cards, reason, rng);
        self.hand.try_write()?.append(&mut cards);

        self.arrange_hand()
    }

    /// Sorts the hand by rank. Cards that are face down stay behind the others
    /// in the order they were drawn, so that their position does not give away
    /// what they are.
    pub(crate) fn arrange_hand(&self) -> Result<(), CoreError> {
        let mut hand = self.hand.try_write()?;
        let (mut hidden, mut visible) = hand
            .drain(..)
            .partition::<Vec<_>, _>(|card| card.face_down);
        visible.sort_by_rank();
        hand.append(&mut visible);
        hand.append(&mut hidden);

        Ok(())
    }

    /// Number of gold cards currently held in hand.
    pub fn gold_cards_held(&self) -> Result<usize, CoreError> {
        Ok(self
            .hand
            .try_read()?
            .iter()
            .filter(|card| card.enhancement == Some(Enhancement::Gold))
            .count())
    }

    /// Number of cards with the given seal currently held in hand.
    pub fn seals_held(&self, seal: Seal) -> Result<usize, CoreError> {
        Ok(self
            .hand
            .try_read()?
            .iter()
            .filter(|card| card.seal == Some(seal))
            .count())
    }

    /// Permanently enhances the card at `index` of the hand.
    ///
    /// Returns `false` if there is no card at that index.
    pub fn enhance_hand_card(
        &mut self,
        index: usize,
        enhancement: Enhancement,
    ) -> Result<bool, CoreError> {
        Ok(self
            .hand
            .try_write()?
            .get_mut(index)
            .map(|card| card.enhancement = Some(enhancement))
            .is_some())
    }

    /// Ends the round, returning every card from the hand and history back to
    /// the deck.
    pub fn finish(&mut self, deck: &Shared<Deck>) -> Result<(), CoreError> {
        let mut deck = deck.try_write()?;
        deck.append(&mut *self.hand.try_write()?);
        deck.append(&mut self.history);
        for card in deck.iter_mut() {
            card.face_down = false;
        }

        Ok(())
    }

    /// Turns newly drawn cards face down, if the boss calls for it.
    fn apply_face_down<R: rand::Rng + ?Sized>(
        &self,
        cards: &mut [Card],
        reason: DrawReason,
        rng: &mut R,
    ) {
        let Blind::Boss(boss) = self.blind else {
            return;
        };

        for card in cards {
            card.face_down = match boss {
                Bosses::House => reason == DrawReason::Start,
                Bosses::Fish => reason == DrawReason::Play,
                Bosses::Mark => card.is_face(),
                Bosses::Wheel => rng.gen_range(0..WHEEL_ODDS) == 0,
                _ => false,
            };
        }
    }

    /// Turns every card in hand face up.
    fn reveal_hand(&self) -> Result<(), CoreError> {
        for card in self.hand.try_write()?.iter_mut() {
            card.face_down = false;
        }

        Ok(())
    }

    /// Refills the hand up to its size at the end of a hand played or discarded
    /// and adds previous cards to history drain.
    ///
    /// If the deck is running low, only as many cards as remain are drawn.
    fn deal_cards<R: rand::Rng + ?Sized>(
        &mut self,
        last_cards: &mut Vec<Card>,
        deck: &Shared<Deck>,
        reason: DrawReason,
        rng: &mut R,
    ) -> Result<(), CoreError> {
        // Played and discarded cards, and the hand of a first action, are
        // turned face up.
        for card in last_cards.iter_mut() {
            card.face_down = false;
        }
        if !self.acted {
            self.acted = true;
            if self.blind == Blind::Boss(Bosses::House) {
                self.reveal_hand()?;
            }
        }

        self.history.append(last_cards);

        // The Hook discards random cards after a hand was played. They are
        // replaced like any other discarded card.
        if self.blind == Blind::Boss(Bosses::Hook) && reason == DrawReason::Play {
            let mut hand = self.hand.try_write()?;
            for _ in 0..HOOK_DISCARDS.min(hand.len()) {
                let index = rng.gen_range(0..hand.len());
                let mut card = hand.remove(index);
                card.face_down = false;
                self.history.push(card);
            }
        }

        let wanted = if self.blind == Blind::Boss(Bosses::Serpent) {
            SERPENT_DRAW
        } else {
            let held = self.hand.try_read()?.len();
            self.properties.hand_size.saturating_sub(held)
        };

        self.draw_cards(wanted, deck, reason, rng)
    }

    /// Plays the selected cards and scores the hand.
    ///
    /// A hand that breaks the rule of the blind is used up but scores nothing,
    /// see [`Self::broken_rule()`].
    pub fn play_hand<R: rand::Rng + ?Sized>(
        &mut self,
        played_cards: &mut Vec<Card>,
        deck: &Shared<Deck>,
        levels: &HandLevels,
        jokers: &[Joker],
        rng: &mut R,
    ) -> Result<ScoreBreakdown, CoreError> {
        if self.hands_count == 0 {
            return Err(CoreError::HandsExhaustedError);
        }
        let (scoring_hand, _) = Scorer::get_scoring_hand(played_cards)?;
        let mut breakdown =
            Scorer::score_breakdown(played_cards, levels, jokers, &self.score_rules())?;
        if self.broken_rule(played_cards)?.is_some() {
            breakdown = breakdown.scoring_nothing();
        }
        let gained = breakdown.total;

        self.hands_count = self
            .hands_count
            .checked_sub(1)
            .ok_or(ArithmeticError::Overflow("subtraction"))?;
        self.score = self.score.saturating_add(gained);
        self.played_hands.extend(scoring_hand);

        self.deal_cards(played_cards, deck, DrawReason::Play, rng)?;

        Ok(breakdown)
    }

    /// Discards the selected cards and draws equal number of cards as the ones
    /// discarded.
    pub fn discard_hand<R: rand::Rng + ?Sized>(
        &mut self,
        discarded_cards: &mut Vec<Card>,
        deck: &Shared<Deck>,
        rng: &mut R,
    ) -> Result<(), CoreError> {
        if self.discards_count == 0 {
            return Err(CoreError::DiscardsExhaustedError);
        }

        self.discards_count = self
            .discards_count
            .checked_sub(1)
            .ok_or(ArithmeticError::Overflow("subtraction"))?;

        self.deal_cards(discarded_cards, deck, DrawReason::Discard, rng)?;

        Ok(())
    }

    /// Changes the cards at the given indices of the hand. Returns how many
    /// cards were changed.
    pub fn edit_hand_cards(
        &mut self,
        indices: &[usize],
        mut edit: impl FnMut(&mut Card),
    ) -> Result<usize, CoreError> {
        let mut hand = self.hand.try_write()?;
        let mut changed = 0_usize;
        for index in indices {
            if let Some(card) = hand.get_mut(*index) {
                edit(card);
                changed = changed.saturating_add(1);
            }
        }

        Ok(changed)
    }

    /// Destroys the cards at the given indices of the hand. Returns how many
    /// cards were destroyed.
    pub fn destroy_hand_cards(&mut self, indices: &[usize]) -> Result<usize, CoreError> {
        let mut hand = self.hand.try_write()?;
        let mut indices = indices.to_vec();
        indices.sort_unstable();
        indices.dedup();
        let mut destroyed = 0_usize;
        for index in indices.into_iter().rev() {
            if index < hand.len() {
                let _ = hand.remove(index);
                destroyed = destroyed.saturating_add(1);
            }
        }

        Ok(destroyed)
    }

    /// Copies the card at `from` onto the card at `to`. Returns whether both
    /// cards exist.
    pub fn copy_hand_card(&mut self, from: usize, to: usize) -> Result<bool, CoreError> {
        let mut hand = self.hand.try_write()?;
        let Some(source) = hand.get(from).copied() else {
            return Ok(false);
        };
        let Some(target) = hand.get_mut(to) else {
            return Ok(false);
        };
        *target = source;

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        card::{Rank, Suit},
        deck::DeckConstExt,
    };

    fn round(hand_size: usize) -> Round {
        Round::new(
            RoundProperties {
                ante: NonZeroUsize::MIN,
                hand_size,
                round_number: NonZeroUsize::MIN,
            },
            Blind::Small,
            2,
            2,
        )
    }

    #[test]
    fn dealing_from_a_nearly_empty_deck_draws_what_is_left() {
        let deck = Shared::new(vec![
            Card::new(Rank::Two, Suit::Club),
            Card::new(Rank::Three, Suit::Club),
            Card::new(Rank::Four, Suit::Club),
        ]);
        let mut rng = ShuffleSource::from_seed("low");
        let mut round = round(2);
        round.start(&deck, &mut rng).unwrap();
        let mut played = round.hand().try_write().unwrap().drain(..2).collect::<Vec<_>>();

        let _breakdown = round
            .play_hand(&mut played, &deck, &HandLevels::default(), &[], &mut rng)
            .unwrap();

        assert_eq!(round.hand().try_read().unwrap().len(), 1);
        assert!(deck.try_read().unwrap().is_empty());
    }

    #[test]
    fn a_deck_smaller_than_the_hand_is_drawn_completely() {
        let deck = Shared::new(Vec::standard()[..4].to_vec());
        let mut round = round(8);

        round
            .start(&deck, &mut ShuffleSource::from_seed("small"))
            .unwrap();

        assert_eq!(round.hand().try_read().unwrap().len(), 4);
        assert!(!round.is_lost().unwrap());
    }

    #[test]
    fn a_round_without_any_cards_left_is_lost() {
        let deck = Shared::new(vec![]);
        let mut round = round(8);

        round
            .start(&deck, &mut ShuffleSource::from_seed("none"))
            .unwrap();

        assert!(round.is_lost().unwrap());
    }

    #[test]
    fn face_down_cards_do_not_reveal_their_rank_by_position() {
        let deck = Shared::new(Vec::standard());
        let mut rng = ShuffleSource::from_seed("hidden");
        let mut round = round(8);
        round.blind = Blind::Boss(Bosses::Mark);
        // Draw everything, so that all twelve face cards are in hand.
        round.properties.hand_size = 52;
        round.start(&deck, &mut rng).unwrap();
        let hand = round.hand().try_read().unwrap().clone();
        let (visible, hidden) = hand.split_at(40);

        assert!(visible.iter().all(|card| !card.face_down));
        assert_eq!(visible.to_vec(), visible.sorted_by_rank());
        assert!(hidden.iter().all(|card| card.face_down));
        assert_ne!(hidden.to_vec(), hidden.sorted_by_rank());

        // Arranging again keeps them where they are.
        round.arrange_hand().unwrap();
        assert_eq!(*round.hand().try_read().unwrap(), hand);
    }

    #[test]
    fn a_score_that_is_too_large_wins_instead_of_failing() {
        let deck = Shared::new(Vec::standard());
        let mut rng = ShuffleSource::from_seed("large");
        let mut round = round(8);
        round.start(&deck, &mut rng).unwrap();
        round.set_score(usize::MAX - 1);
        let mut cards = round.hand().try_write().unwrap().drain(..1).collect::<Vec<_>>();

        let _breakdown = round
            .play_hand(&mut cards, &deck, &HandLevels::default(), &[], &mut rng)
            .unwrap();

        assert_eq!(round.score(), usize::MAX);
        assert!(round.is_won().unwrap());
    }

    #[test]
    fn hands_and_discards_run_out() {
        let deck = Shared::new(Vec::standard());
        let mut rng = ShuffleSource::from_seed("exhaust");
        let mut round = round(5);
        round.start(&deck, &mut rng).unwrap();

        for _ in 0..2 {
            let mut cards = round.hand().try_write().unwrap().drain(..1).collect::<Vec<_>>();
            round.discard_hand(&mut cards, &deck, &mut rng).unwrap();
        }
        let mut cards = round.hand().try_write().unwrap().drain(..1).collect::<Vec<_>>();

        assert!(matches!(
            round.discard_hand(&mut cards, &deck, &mut rng),
            Err(CoreError::DiscardsExhaustedError)
        ));
        assert_eq!(round.discards_count(), 0);
    }

    #[test]
    fn finishing_returns_every_card_to_the_deck() {
        let deck = Shared::new(Vec::standard());
        let mut rng = ShuffleSource::from_seed("finish");
        let mut round = round(5);
        round.start(&deck, &mut rng).unwrap();
        let mut cards = round.hand().try_write().unwrap().drain(..2).collect::<Vec<_>>();
        let _breakdown = round
            .play_hand(&mut cards, &deck, &HandLevels::default(), &[], &mut rng)
            .unwrap();

        round.finish(&deck).unwrap();

        assert_eq!(deck.try_read().unwrap().len(), 52);
        assert!(round.hand().try_read().unwrap().is_empty());
    }
}
