//! Run is a complete play-through of the game until game over.
//!
//! Across a run, there are multiple rounds played. If any round is failed, the
//! run is over.
//!
//! A run moves through [`RunStage`]s: after the run starts, the player plays a
//! [`Round`], is paid out and visits the [`Shop`], then lands on a
//! [`RoundSelection`] for the upcoming blind, and so on until the run is won or
//! lost.

use std::{collections::HashMap, num::NonZeroUsize, ops::RangeInclusive};

use rand::seq::SliceRandom;
use strum::{IntoEnumIterator, VariantArray};

use super::{
    blind::{Blind, Bosses, FINAL_ANTE},
    card::{Card, Enhancement, Seal},
    consumable::{Consumable, MAX_CONSUMABLES, Planet, Spectral, Tarot},
    deck::Deck,
    joker::{Joker, MAX_JOKERS},
    pack::{OpenPack, PackItem},
    round::{Round, RoundProperties, ShuffleSource},
    scorer::{HandLevels, ScoreBreakdown, ScoreRules, Scorer, ScoringHand},
    shared::Shared,
    shop::{
        BASE_REROLL_COST, CARD_SLOTS, CashOut, INTEREST_CAP, SEED_MONEY_INTEREST_CAP, Shop,
        ShopConfig, ShopError, ShopItem,
    },
    voucher::Voucher,
};
use crate::error::{ArithmeticError, CoreError};

/// Tracks the active state of the run
#[derive(Copy, Clone, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum RunState {
    /// Represents that the run is ongoing
    #[default]
    Running,
    /// Represents that the run is over. If the run was won, variant value is
    /// set to true, else false
    Finished(bool),
}

/// Persistent details about the run.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct RunProperties {
    /// When set, the run does not end after beating the final ante and instead
    /// continues with ever-increasing target scores.
    pub endless: bool,
    /// The number of cards to be fetched in hand during the round.
    pub hand_size: usize,
    /// Maximum discards available per round.
    pub max_discards: usize,
    /// Maximum hands that can be made per round.
    pub max_hands: usize,
    /// Random seed for the run.
    pub seed: String,
    /// Initial amount of money that the run starts with.
    pub starting_money: usize,
}

impl RunProperties {
    /// What a regular run starts with.
    #[must_use = "Created properties must be used."]
    pub const fn standard(seed: String, endless: bool) -> Self {
        Self {
            endless,
            hand_size: 8,
            max_discards: 3,
            max_hands: 4,
            seed,
            starting_money: 4,
        }
    }
}

/// Details about the upcoming round, shown between rounds.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct RoundSelection {
    /// Properties the upcoming round will be created with.
    pub properties: RoundProperties,
    /// Blind that will be faced in the upcoming round.
    pub blind: Blind,
}

/// The container for what the run is currently doing.
#[derive(Clone, Debug)]
pub enum RunStage {
    /// A round is being played.
    Round(Round),
    /// A round was just cleared and the shop is open.
    Shop(Shop),
    /// The next round is waiting to be started.
    RoundSelection(RoundSelection),
}

/// [`Run`] struct maintains the working state of a run, along with the stage
/// that the run is currently in.
///
/// A single run is maintained from the point a deck is selected to the point of
/// game over.
#[derive(Clone, Debug)]
pub struct Run {
    /// Persistent properties for the run.
    properties: RunProperties,
    /// Holds the operational state of the run.
    run_state: RunState,
    /// Current money held by the user.
    money: usize,
    /// Deck of cards shared across rounds. Rounds draw from this deck and
    /// return their cards when finished.
    deck: Shared<Deck>,
    /// Current stage of the run.
    stage: RunStage,
    /// Levels of each scoring hand over the run.
    hand_levels: HandLevels,
    /// Jokers held, at most [`MAX_JOKERS`].
    jokers: Vec<Joker>,
    /// Consumables held, at most [`MAX_CONSUMABLES`].
    consumables: Vec<Consumable>,
    /// Vouchers bought so far.
    vouchers: Vec<Voucher>,
    /// How often each hand was played in the run.
    hand_play_counts: HashMap<ScoringHand, usize>,
    /// Source of randomness for shuffling and picking bosses.
    shuffle_source: ShuffleSource,
}

/// Text asking for the right number of cards.
const fn select_text(range: &RangeInclusive<usize>) -> &'static str {
    match (*range.start(), *range.end()) {
        (1, 1) => "Select exactly 1 card",
        (2, 2) => "Select exactly 2 cards",
        (1, 2) => "Select 1 or 2 cards",
        _ => "Select 1 to 3 cards",
    }
}

impl Run {
    /// Creates a new run that starts at the first round (ante `1`, small
    /// blind). Call [`Self::start()`] to begin playing.
    pub fn new(
        properties: RunProperties,
        deck: Deck,
        shuffle_source: ShuffleSource,
    ) -> Result<Self, CoreError> {
        let round_properties = RoundProperties {
            ante: NonZeroUsize::MIN,
            hand_size: properties.hand_size,
            round_number: NonZeroUsize::MIN,
        };
        let round = Round::new(
            round_properties,
            Blind::Small,
            properties.max_discards,
            properties.max_hands,
        );

        Ok(Self {
            money: properties.starting_money,
            properties,
            run_state: RunState::Running,
            deck: Shared::new(deck),
            stage: RunStage::Round(round),
            hand_levels: HandLevels::default(),
            jokers: vec![],
            consumables: vec![],
            vouchers: vec![],
            hand_play_counts: HashMap::new(),
            shuffle_source,
        })
    }

    /// Persistent properties for the run.
    #[must_use = "Properties must be used."]
    #[inline]
    pub const fn properties(&self) -> &RunProperties {
        &self.properties
    }

    /// Operational state of the run.
    #[must_use = "State must be used."]
    #[inline]
    pub const fn run_state(&self) -> RunState {
        self.run_state
    }

    /// Money currently held.
    #[must_use = "Money must be used."]
    #[inline]
    pub const fn money(&self) -> usize {
        self.money
    }

    /// Levels of each scoring hand.
    #[must_use = "Levels must be used."]
    #[inline]
    pub const fn hand_levels(&self) -> &HandLevels {
        &self.hand_levels
    }

    /// Current stage of the run.
    #[must_use = "Stage must be used."]
    #[inline]
    pub const fn stage(&self) -> &RunStage {
        &self.stage
    }

    /// The round being played, if the run is currently in a round.
    #[must_use = "Round must be used."]
    #[inline]
    pub const fn round(&self) -> Option<&Round> {
        match &self.stage {
            RunStage::Round(round) => Some(round),
            RunStage::Shop(_) | RunStage::RoundSelection(_) => None,
        }
    }

    /// The upcoming round, if the run is currently between rounds.
    #[must_use = "Selection must be used."]
    #[inline]
    pub const fn round_selection(&self) -> Option<&RoundSelection> {
        match &self.stage {
            RunStage::RoundSelection(selection) => Some(selection),
            RunStage::Round(_) | RunStage::Shop(_) => None,
        }
    }

    /// The shop, if the run is currently in the shop.
    #[must_use = "Shop must be used."]
    #[inline]
    pub const fn shop(&self) -> Option<&Shop> {
        match &self.stage {
            RunStage::Shop(shop) => Some(shop),
            RunStage::Round(_) | RunStage::RoundSelection(_) => None,
        }
    }

    /// Jokers currently held.
    #[must_use = "Jokers must be used."]
    #[inline]
    pub fn jokers(&self) -> &[Joker] {
        &self.jokers
    }

    /// Consumables currently held.
    #[must_use = "Consumables must be used."]
    #[inline]
    pub fn consumables(&self) -> &[Consumable] {
        &self.consumables
    }

    /// Vouchers bought so far.
    #[must_use = "Vouchers must be used."]
    #[inline]
    pub fn vouchers(&self) -> &[Voucher] {
        &self.vouchers
    }

    /// Whether a voucher was bought.
    #[must_use = "Result must be used."]
    pub fn has_voucher(&self, voucher: Voucher) -> bool {
        self.vouchers.contains(&voucher)
    }

    /// Number of consumable slots.
    #[must_use = "Count must be used."]
    pub fn consumable_slots(&self) -> usize {
        MAX_CONSUMABLES + usize::from(self.has_voucher(Voucher::CrystalBall))
    }

    /// Price to pay for something that costs `cost` in the shop.
    #[must_use = "Price must be used."]
    pub fn price(&self, cost: usize) -> usize {
        if self.has_voucher(Voucher::ClearanceSale) {
            // 25% off, rounded to the nearest dollar.
            (cost.saturating_mul(3).saturating_add(2) / 4).max(1)
        } else {
            cost
        }
    }

    /// Most interest that is paid out.
    fn interest_cap(&self) -> usize {
        if self.has_voucher(Voucher::SeedMoney) {
            SEED_MONEY_INTEREST_CAP
        } else {
            INTEREST_CAP
        }
    }

    /// Sets up the next shop.
    fn shop_config(&mut self) -> ShopConfig {
        let offered = Voucher::VARIANTS
            .iter()
            .copied()
            .filter(|voucher| !self.has_voucher(*voucher))
            .collect::<Vec<_>>();
        let reroll_cost = if self.has_voucher(Voucher::RerollSurplus) {
            BASE_REROLL_COST.saturating_sub(Voucher::REROLL_DISCOUNT)
        } else {
            BASE_REROLL_COST
        };

        ShopConfig {
            card_slots: CARD_SLOTS + usize::from(self.has_voucher(Voucher::Overstock)),
            reroll_cost,
            voucher: offered.choose(&mut self.shuffle_source).copied(),
        }
    }

    /// Main entrypoint of the run. It initializes the internal state and starts
    /// the first round.
    #[inline]
    pub fn start(&mut self) -> Result<(), CoreError> {
        match &mut self.stage {
            RunStage::Round(round) => round.start(&self.deck, &mut self.shuffle_source),
            RunStage::Shop(_) | RunStage::RoundSelection(_) => self.begin_round(),
        }
    }

    /// Starts the upcoming round. No-op unless the run is between rounds.
    pub fn begin_round(&mut self) -> Result<(), CoreError> {
        if let RunStage::RoundSelection(selection) = self.stage {
            let mut properties = selection.properties;
            properties.hand_size = self
                .properties
                .hand_size
                .saturating_add(usize::from(self.has_voucher(Voucher::PaintBrush)));
            let mut round = Round::new(
                properties,
                selection.blind,
                self.properties
                    .max_discards
                    .saturating_add(usize::from(self.has_voucher(Voucher::Wasteful))),
                self.properties
                    .max_hands
                    .saturating_add(usize::from(self.has_voucher(Voucher::Grabber))),
            );
            if selection.blind == Blind::Small {
                // A new ante starts.
                for card in self.deck.try_write()?.iter_mut() {
                    card.played_this_ante = false;
                }
            }
            round.start(&self.deck, &mut self.shuffle_source)?;
            self.stage = RunStage::Round(round);
        }

        Ok(())
    }

    /// Hand levels as they apply to the cards about to be played. The Arm
    /// lowers the level of the hand that is played.
    fn levels_for(&self, blind: Blind, scoring_hand: ScoringHand) -> HandLevels {
        let mut levels = self.hand_levels.clone();
        if blind == Blind::Boss(Bosses::Arm) {
            levels.level_down(scoring_hand);
        }

        levels
    }

    /// Level, chips and multiplier that a hand would start with if it was
    /// played now, before any card is scored. The power of the boss blind
    /// applies.
    pub fn preview_base(
        &self,
        scoring_hand: ScoringHand,
    ) -> Result<(NonZeroUsize, usize, usize), CoreError> {
        let (levels, rules) = self.round().map_or_else(
            || (self.hand_levels.clone(), ScoreRules::default()),
            |round| (self.levels_for(round.blind(), scoring_hand), round.score_rules()),
        );
        let level = levels.get(scoring_hand);
        let (chips, multiplier) = Scorer::get_base(scoring_hand, level, &rules)?;

        Ok((level, chips, multiplier))
    }

    /// Returns how the cards would score in the current round. Does not change
    /// anything.
    ///
    /// A hand that breaks the rule of the boss blind scores nothing, see
    /// [`Round::broken_rule()`].
    pub fn preview_play(&self, cards: &[Card]) -> Result<ScoreBreakdown, CoreError> {
        let RunStage::Round(round) = &self.stage else {
            return Err(ShopError::CannotUse("Not in a round").into());
        };
        let (scoring_hand, _) = Scorer::get_scoring_hand(cards)?;
        let scoring_hand = scoring_hand.ok_or(crate::error::ScorerError::EmptyHandScoredError)?;
        let levels = self.levels_for(round.blind(), scoring_hand);

        let breakdown =
            Scorer::score_breakdown(cards, &levels, &self.jokers, &round.score_rules())?;

        Ok(if round.broken_rule(cards)?.is_some() {
            breakdown.scoring_nothing()
        } else {
            breakdown
        })
    }

    /// Plays the given cards (already removed from hand) in the current round.
    ///
    /// The power of the boss blind applies: the Arm lowers the level of the
    /// hand, the Tooth takes $1 per card and the Ox takes all money when the
    /// most played hand is played. A hand that breaks the rule of the Psychic,
    /// the Eye or the Mouth is used up but scores nothing.
    ///
    /// No-op if the run is not in a round.
    pub fn play_hand(&mut self, played_cards: &mut Vec<Card>) -> Result<(), CoreError> {
        let RunStage::Round(round) = &self.stage else {
            return Ok(());
        };
        let blind = round.blind();
        let (scoring_hand, _) = Scorer::get_scoring_hand(played_cards)?;
        let scoring_hand = scoring_hand.ok_or(crate::error::ScorerError::EmptyHandScoredError)?;

        if blind == Blind::Boss(Bosses::Arm) {
            self.hand_levels.level_down(scoring_hand);
        }
        let most_played = self.hand_play_counts.values().copied().max().unwrap_or(0);
        let was_most_played = most_played > 0
            && self.hand_play_counts.get(&scoring_hand).copied().unwrap_or(0) == most_played;
        let count = played_cards.len();
        if matches!(blind, Blind::Small | Blind::Big) {
            for card in played_cards.iter_mut() {
                card.played_this_ante = true;
            }
        }

        if let RunStage::Round(round) = &mut self.stage {
            let breakdown = round.play_hand(
                played_cards,
                &self.deck,
                &self.hand_levels,
                &self.jokers,
                &mut self.shuffle_source,
            )?;
            self.money = self.money.saturating_add(breakdown.money);
        }

        let counter = self.hand_play_counts.entry(scoring_hand).or_insert(0);
        *counter = counter.saturating_add(1);
        match blind {
            Blind::Boss(Bosses::Tooth) => self.money = self.money.saturating_sub(count),
            Blind::Boss(Bosses::Ox) if was_most_played => self.money = 0,
            Blind::Boss(_) | Blind::Small | Blind::Big => (),
        }

        Ok(())
    }

    /// Discards the given cards (already removed from hand) in the current
    /// round.
    ///
    /// No-op if the run is not in a round.
    pub fn discard_hand(&mut self, discarded_cards: &mut Vec<Card>) -> Result<(), CoreError> {
        let purple = discarded_cards
            .iter()
            .filter(|card| card.seal == Some(Seal::Purple))
            .count();

        if let RunStage::Round(round) = &mut self.stage {
            round.discard_hand(discarded_cards, &self.deck, &mut self.shuffle_source)?;
        }

        // Every purple seal creates a tarot, as long as there is room.
        for _ in 0..purple {
            if self.consumables.len() >= self.consumable_slots() {
                break;
            }
            let tarot = *Tarot::VARIANTS
                .choose(&mut self.shuffle_source)
                .unwrap_or(&Tarot::Devil);
            self.consumables.push(Consumable::Tarot(tarot));
        }

        Ok(())
    }

    /// Advances the run based on the state of the current round.
    ///
    /// Should be called regularly (every tick). Moves to the next stage when a
    /// round was won, or finishes the run when a round was lost or the final
    /// ante was beaten (unless the run is endless).
    pub fn update(&mut self) -> Result<(), CoreError> {
        if self.run_state != RunState::Running {
            return Ok(());
        }

        let interest_cap = self.interest_cap();
        let RunStage::Round(round) = &mut self.stage else {
            return Ok(());
        };

        if round.is_won()? {
            let properties = round.properties();
            let blind = round.blind();
            let cash_out = CashOut::new(
                blind.get_reward()?,
                round.hands_count(),
                round.gold_cards_held()?,
                self.money,
                interest_cap,
            );
            // Blue seals held in hand give the planet of the last hand played.
            let blue_seals = round.seals_held(Seal::Blue)?;
            let last_planet = round
                .played_hands()
                .last()
                .copied()
                .and_then(Planet::for_hand);
            round.finish(&self.deck)?;
            if let Some(planet) = last_planet {
                for _ in 0..blue_seals {
                    if self.consumables.len() < self.consumable_slots() {
                        self.consumables.push(Consumable::Planet(planet));
                    }
                }
            }
            self.money = self.money.saturating_add(cash_out.total());

            let beat_final_ante = properties.ante.get() >= FINAL_ANTE
                && matches!(blind, Blind::Boss(_));
            if beat_final_ante && !self.properties.endless {
                self.run_state = RunState::Finished(true);
            } else {
                let next = self.next_selection(properties, blind)?;
                let config = self.shop_config();
                self.stage = RunStage::Shop(Shop::new(
                    cash_out,
                    next,
                    config,
                    &mut self.shuffle_source,
                ));
            }
        } else if round.is_lost()? {
            self.run_state = RunState::Finished(false);
        }

        Ok(())
    }

    /// Sets the score of the current round to its target, so that the next
    /// [`Self::update()`] wins it. Only for tests.
    #[cfg(feature = "test-util")]
    pub fn force_round_win(&mut self) -> Result<(), CoreError> {
        if let RunStage::Round(round) = &mut self.stage {
            round.set_score(round.target_score()?);
        }

        Ok(())
    }

    /// Wins the round and returns its cards. Only for tests.
    #[cfg(test)]
    fn force_round_win_for_test(&mut self) {
        if let RunStage::Round(round) = &mut self.stage {
            round.finish(&self.deck).unwrap();
        }
    }

    /// Starts a round against `blind` as if it had been selected. Only for
    /// tests.
    #[cfg(test)]
    fn begin_round_as(&mut self, blind: Blind) {
        let properties = self.round().map(Round::properties).unwrap();
        if let RunStage::Round(round) = &mut self.stage {
            round.finish(&self.deck).unwrap();
        }
        self.stage = RunStage::RoundSelection(RoundSelection { properties, blind });
        self.begin_round().unwrap();
    }

    /// Replaces the round by a fresh one against the given boss. Only for
    /// tests.
    #[cfg(feature = "test-util")]
    pub fn set_boss_for_test(&mut self, boss: Bosses) {
        let properties = self.round().map(Round::properties).unwrap_or(RoundProperties {
            ante: NonZeroUsize::MIN,
            hand_size: self.properties.hand_size,
            round_number: NonZeroUsize::MIN,
        });
        if let RunStage::Round(round) = &mut self.stage {
            drop(round.finish(&self.deck));
        }
        let mut round = Round::new(
            properties,
            Blind::Boss(boss),
            self.properties.max_discards,
            self.properties.max_hands,
        );
        drop(round.start(&self.deck, &mut self.shuffle_source));
        self.stage = RunStage::Round(round);
    }

    /// Gives a consumable without paying. Only for tests.
    #[cfg(feature = "test-util")]
    pub fn grant_consumable(&mut self, consumable: Consumable) {
        self.consumables.push(consumable);
    }

    /// Gives a joker without paying. Only for tests.
    #[cfg(feature = "test-util")]
    pub fn grant_joker(&mut self, joker: Joker) {
        self.jokers.push(joker);
    }

    /// Gives money. Only for tests.
    #[cfg(feature = "test-util")]
    pub const fn grant_money(&mut self, amount: usize) {
        self.money = self.money.saturating_add(amount);
    }

    /// The shop, if the run is in one.
    fn shop_mut(&mut self) -> Result<&mut Shop, CoreError> {
        match &mut self.stage {
            RunStage::Shop(shop) => Ok(shop),
            RunStage::Round(_) | RunStage::RoundSelection(_) => Err(ShopError::NotInShop.into()),
        }
    }

    /// Like [`Self::shop_mut()`], but also fails if a pack is open.
    fn shop_mut_without_pack(&mut self) -> Result<&mut Shop, CoreError> {
        let shop = self.shop_mut()?;
        if shop.open_pack().is_some() {
            return Err(ShopError::PackOpen.into());
        }

        Ok(shop)
    }

    /// Fails if the player cannot pay `price`.
    const fn check_money(&self, price: usize) -> Result<(), ShopError> {
        if price > self.money {
            Err(ShopError::NotEnoughMoney {
                needed: price,
                have: self.money,
            })
        } else {
            Ok(())
        }
    }

    /// Buys the item in a shop slot.
    ///
    /// Jokers go into joker slots and consumables into consumable slots. Fails
    /// without changing anything if the money or the slots are not there.
    pub fn buy(&mut self, slot: usize) -> Result<(), CoreError> {
        let item = self.shop_mut_without_pack()?.take(slot)?;
        let price = self.price(item.cost()?);

        let result = self.check_money(price).and_then(|()| match item {
            ShopItem::Joker(_) if self.jokers.len() >= MAX_JOKERS => Err(ShopError::JokerSlotsFull),
            ShopItem::Consumable(_) if self.consumables.len() >= self.consumable_slots() => {
                Err(ShopError::ConsumableSlotsFull)
            }
            ShopItem::Joker(joker) => {
                self.jokers.push(joker);
                Ok(())
            }
            ShopItem::Consumable(consumable) => {
                self.consumables.push(consumable);
                Ok(())
            }
        });

        match result {
            Ok(()) => {
                self.money = self.money.saturating_sub(price);
                Ok(())
            }
            Err(error) => {
                self.shop_mut()?.put_back(slot, item);
                Err(error.into())
            }
        }
    }

    /// Buys the voucher on offer. Its upgrade applies right away.
    pub fn buy_voucher(&mut self) -> Result<(), CoreError> {
        let voucher = self.shop_mut_without_pack()?.take_voucher()?;
        let price = self.price(voucher.cost());

        if let Err(error) = self.check_money(price) {
            self.shop_mut()?.put_back_voucher(voucher);
            return Err(error.into());
        }

        self.money = self.money.saturating_sub(price);
        self.vouchers.push(voucher);
        match voucher {
            Voucher::Overstock => {
                if let RunStage::Shop(shop) = &mut self.stage {
                    shop.add_card_slot(&mut self.shuffle_source);
                }
            }
            Voucher::RerollSurplus => self.shop_mut()?.reduce_reroll_cost(Voucher::REROLL_DISCOUNT),
            Voucher::ClearanceSale
            | Voucher::Grabber
            | Voucher::Wasteful
            | Voucher::PaintBrush
            | Voucher::SeedMoney
            | Voucher::CrystalBall => (),
        }

        Ok(())
    }

    /// Pays for a new set of items in the shop. Every reroll costs `$1` more.
    pub fn reroll(&mut self) -> Result<(), CoreError> {
        let cost = self.shop_mut_without_pack()?.reroll_cost();
        self.check_money(cost)?;

        self.money = self.money.saturating_sub(cost);
        if let RunStage::Shop(shop) = &mut self.stage {
            shop.reroll(&mut self.shuffle_source);
        }

        Ok(())
    }

    /// Sells a held joker for half of its price. Only possible in the shop.
    pub fn sell_joker(&mut self, index: usize) -> Result<(), CoreError> {
        if self.shop().is_none() {
            return Err(ShopError::NotInShop.into());
        }
        if index >= self.jokers.len() {
            return Err(ShopError::NothingThere.into());
        }

        let joker = self.jokers.remove(index);
        self.money = self.money.saturating_add(joker.sell_value());

        Ok(())
    }

    /// Leaves the shop and moves on to the next round selection. Does nothing
    /// while a booster pack is open.
    pub fn leave_shop(&mut self) {
        if let RunStage::Shop(shop) = &self.stage {
            if shop.open_pack().is_none() {
                self.stage = RunStage::RoundSelection(shop.next());
            }
        }
    }

    /// Buys a booster pack and opens it right away.
    pub fn buy_pack(&mut self, slot: usize) -> Result<(), CoreError> {
        let pack = self.shop_mut_without_pack()?.take_pack(slot)?;
        let price = self.price(pack.cost());

        if let Err(error) = self.check_money(price) {
            self.shop_mut()?.put_back_pack(slot, pack);
            return Err(error.into());
        }

        self.money = self.money.saturating_sub(price);
        let open = OpenPack::new(pack, &mut self.shuffle_source);
        self.shop_mut()?.set_open_pack(Some(open));

        Ok(())
    }

    /// Picks a card from the open booster pack.
    ///
    /// Jokers go into joker slots, playing cards into the deck, and
    /// consumables that need no cards in hand (planets and most tarots) take
    /// effect right away. Consumables that need cards go into a consumable
    /// slot. Fails without using up the pick if the slots are full.
    pub fn pick_pack_item(&mut self, index: usize) -> Result<(), CoreError> {
        let item = self
            .shop_mut()?
            .open_pack_mut()
            .ok_or(ShopError::NoPackOpen)?
            .take(index)
            .ok_or(ShopError::NothingThere)?;

        let result = match item {
            PackItem::Joker(joker) => {
                if self.jokers.len() >= MAX_JOKERS {
                    Err(ShopError::JokerSlotsFull.into())
                } else {
                    self.jokers.push(joker);
                    Ok(())
                }
            }
            PackItem::Card(card) => self
                .deck
                .try_write()
                .map(|mut deck| deck.push(card))
                .map_err(CoreError::from),
            PackItem::Consumable(consumable) if consumable.needs_round() => {
                if self.consumables.len() >= self.consumable_slots() {
                    Err(ShopError::ConsumableSlotsFull.into())
                } else {
                    self.consumables.push(consumable);
                    Ok(())
                }
            }
            PackItem::Consumable(consumable) => self.apply_consumable(consumable, &[]),
        };

        let shop = self.shop_mut()?;
        match result {
            Err(error) => {
                if let Some(open) = shop.open_pack_mut() {
                    open.put_back(index, item);
                }
                Err(error)
            }
            Ok(()) => {
                if shop.open_pack().is_some_and(|open| open.picks_left() == 0) {
                    shop.set_open_pack(None);
                }
                Ok(())
            }
        }
    }

    /// Closes the open booster pack without picking the remaining cards.
    pub fn skip_pack(&mut self) -> Result<(), CoreError> {
        let shop = self.shop_mut()?;
        if shop.open_pack().is_none() {
            return Err(ShopError::NoPackOpen.into());
        }
        shop.set_open_pack(None);

        Ok(())
    }

    /// Uses a held consumable.
    ///
    /// `target_cards` are indices of cards in hand that the consumable acts on,
    /// see [`Consumable::targets()`]. Such consumables can only be used during
    /// a round. Fails without using up the consumable if it cannot be used.
    pub fn use_consumable(
        &mut self,
        index: usize,
        target_cards: &[usize],
    ) -> Result<(), CoreError> {
        let consumable = *self
            .consumables
            .get(index)
            .ok_or(ShopError::NothingThere)?;

        // The card leaves its slot first, so that it frees room for what it
        // creates.
        let _ = self.consumables.remove(index);
        let result = self.apply_consumable(consumable, target_cards);
        if result.is_err() {
            self.consumables.insert(index, consumable);
        } else if let RunStage::Round(round) = &mut self.stage {
            round.refill_empty_hand(&self.deck, &mut self.shuffle_source)?;
        }

        result
    }

    /// Picks a random joker.
    fn random_joker(&mut self) -> Joker {
        *Joker::VARIANTS
            .choose(&mut self.shuffle_source)
            .unwrap_or(&Joker::Basic)
    }

    /// Applies the effect of a consumable. Changes nothing if it fails.
    #[expect(
        clippy::too_many_lines,
        reason = "One arm per consumable."
    )]
    fn apply_consumable(
        &mut self,
        consumable: Consumable,
        target_cards: &[usize],
    ) -> Result<(), CoreError> {
        let mut targets = target_cards.to_vec();
        targets.sort_unstable();
        targets.dedup();

        if consumable.needs_round() && self.round().is_none() {
            return Err(ShopError::CannotUse("Can only be used during a round").into());
        }
        if let Some(range) = consumable.targets() {
            if !range.contains(&targets.len()) {
                return Err(ShopError::CannotUse(select_text(&range)).into());
            }
        }

        match consumable {
            Consumable::Planet(planet) => self.hand_levels.level_up(planet.scoring_hand())?,
            Consumable::Tarot(Tarot::Hermit) => {
                self.money = self.money.saturating_add(self.money.min(Tarot::HERMIT_LIMIT));
            }
            Consumable::Tarot(Tarot::Temperance) => {
                let value = self.jokers.iter().map(Joker::sell_value).sum::<usize>();
                self.money = self.money.saturating_add(value.min(Tarot::TEMPERANCE_LIMIT));
            }
            Consumable::Tarot(Tarot::HighPriestess) => {
                let hands = ScoringHand::iter().collect::<Vec<_>>();
                let picked = hands
                    .choose_multiple(&mut self.shuffle_source, 2)
                    .copied()
                    .collect::<Vec<_>>();
                for hand in picked {
                    self.hand_levels.level_up(hand)?;
                }
            }
            Consumable::Tarot(Tarot::Emperor) => {
                let free = self.consumable_slots().saturating_sub(self.consumables.len());
                if free == 0 {
                    return Err(ShopError::ConsumableSlotsFull.into());
                }
                for _ in 0..free.min(2) {
                    let tarot = *Tarot::VARIANTS
                        .choose(&mut self.shuffle_source)
                        .unwrap_or(&Tarot::Devil);
                    self.consumables.push(Consumable::Tarot(tarot));
                }
            }
            Consumable::Tarot(Tarot::Judgement) | Consumable::Spectral(Spectral::Wraith) => {
                if self.jokers.len() >= MAX_JOKERS {
                    return Err(ShopError::JokerSlotsFull.into());
                }
                let joker = self.random_joker();
                self.jokers.push(joker);
                if consumable == Consumable::Spectral(Spectral::Wraith) {
                    self.money = 0;
                }
            }
            Consumable::Spectral(Spectral::BlackHole) => {
                // The royal flush shares the level of the straight flush.
                for hand in ScoringHand::iter().filter(|hand| *hand != ScoringHand::RoyalFlush) {
                    self.hand_levels.level_up(hand)?;
                }
            }
            Consumable::Spectral(Spectral::Ankh) => {
                let Some(joker) = self.jokers.choose(&mut self.shuffle_source).copied() else {
                    return Err(ShopError::CannotUse("You need a Joker to copy").into());
                };
                self.jokers = vec![joker, joker];
            }
            Consumable::Spectral(Spectral::Immolate) => {
                let RunStage::Round(round) = &mut self.stage else {
                    return Err(ShopError::CannotUse("Can only be used during a round").into());
                };
                let hand_len = round.hand().try_read()?.len();
                let mut indices = (0..hand_len).collect::<Vec<_>>();
                indices.shuffle(&mut self.shuffle_source);
                indices.truncate(Spectral::IMMOLATE_CARDS);
                let _ = round.destroy_hand_cards(&indices)?;
                self.money = self.money.saturating_add(Spectral::IMMOLATE_PAYOUT);
            }
            Consumable::Spectral(spectral) => self.apply_seal_spectral(spectral, &targets)?,
            Consumable::Tarot(tarot) => self.apply_card_tarot(tarot, &targets)?,
        }

        Ok(())
    }

    /// Applies a spectral card that adds a seal to a card in hand.
    fn apply_seal_spectral(
        &mut self,
        spectral: Spectral,
        targets: &[usize],
    ) -> Result<(), CoreError> {
        let seal = match spectral {
            Spectral::Talisman => Seal::Gold,
            Spectral::DejaVu => Seal::Red,
            Spectral::Trance => Seal::Blue,
            Spectral::Medium => Seal::Purple,
            // The other spectral cards are handled by `apply_consumable()`.
            Spectral::BlackHole | Spectral::Immolate | Spectral::Ankh | Spectral::Wraith => {
                return Ok(());
            }
        };
        let RunStage::Round(round) = &mut self.stage else {
            return Err(ShopError::CannotUse("Can only be used during a round").into());
        };
        let hand_len = round.hand().try_read()?.len();
        if targets.iter().any(|index| *index >= hand_len) {
            return Err(ShopError::NothingThere.into());
        }
        let _ = round.edit_hand_cards(targets, |card| card.seal = Some(seal))?;

        Ok(())
    }

    /// Applies a tarot that acts on cards in hand.
    fn apply_card_tarot(&mut self, tarot: Tarot, targets: &[usize]) -> Result<(), CoreError> {
        use crate::card::Suit;

        let RunStage::Round(round) = &mut self.stage else {
            return Err(ShopError::CannotUse("Can only be used during a round").into());
        };
        let hand_len = round.hand().try_read()?.len();
        if targets.iter().any(|index| *index >= hand_len) {
            return Err(ShopError::NothingThere.into());
        }

        let enhance = |enhancement| move |card: &mut Card| card.enhancement = Some(enhancement);
        let to_suit = |suit| move |card: &mut Card| card.suit = suit;

        match tarot {
            Tarot::Devil => _ = round.edit_hand_cards(targets, enhance(Enhancement::Gold))?,
            Tarot::Hierophant => _ = round.edit_hand_cards(targets, enhance(Enhancement::Bonus))?,
            Tarot::Empress => _ = round.edit_hand_cards(targets, enhance(Enhancement::Mult))?,
            Tarot::Strength => {
                _ = round.edit_hand_cards(targets, |card| card.rank = card.rank.next())?;
            }
            Tarot::Star => _ = round.edit_hand_cards(targets, to_suit(Suit::Diamond))?,
            Tarot::Moon => _ = round.edit_hand_cards(targets, to_suit(Suit::Club))?,
            Tarot::Sun => _ = round.edit_hand_cards(targets, to_suit(Suit::Heart))?,
            Tarot::World => _ = round.edit_hand_cards(targets, to_suit(Suit::Spade))?,
            Tarot::HangedMan => _ = round.destroy_hand_cards(targets)?,
            Tarot::Death => {
                if let [left, right] = targets {
                    let _ = round.copy_hand_card(*right, *left)?;
                }
            }
            Tarot::Hermit
            | Tarot::Temperance
            | Tarot::HighPriestess
            | Tarot::Emperor
            | Tarot::Judgement => (),
        }
        round.arrange_hand()?;

        Ok(())
    }

    /// Computes the upcoming round after finishing a round with the given
    /// properties and blind.
    fn next_selection(
        &mut self,
        previous: RoundProperties,
        previous_blind: Blind,
    ) -> Result<RoundSelection, CoreError> {
        let (ante, blind) = match previous_blind {
            Blind::Small => (previous.ante, Blind::Big),
            Blind::Big => (previous.ante, Blind::Boss(self.pick_boss())),
            Blind::Boss(_) => (
                previous
                    .ante
                    .checked_add(1)
                    .ok_or(ArithmeticError::Overflow("addition"))?,
                Blind::Small,
            ),
        };

        Ok(RoundSelection {
            properties: RoundProperties {
                ante,
                hand_size: self.properties.hand_size,
                round_number: previous
                    .round_number
                    .checked_add(1)
                    .ok_or(ArithmeticError::Overflow("addition"))?,
            },
            blind,
        })
    }

    /// Picks a random boss using the run's shuffle source.
    fn pick_boss(&mut self) -> Bosses {
        Bosses::VARIANTS
            .choose(&mut self.shuffle_source)
            .copied()
            .unwrap_or(Bosses::Hook)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        deck::DeckConstExt,
        pack::{Pack, PackKind, PackSize},
    };

    fn run(endless: bool) -> Run {
        let properties = RunProperties {
            endless,
            hand_size: 8,
            max_discards: 3,
            max_hands: 3,
            seed: "test".to_owned(),
            starting_money: 10,
        };
        let mut run = Run::new(properties, Deck::standard(), ShuffleSource::from_seed("test"))
            .unwrap();
        run.start().unwrap();
        run
    }

    /// Wins the current round by directly setting the score.
    fn win_round(run: &mut Run) {
        let RunStage::Round(round) = &mut run.stage else {
            panic!("Expected the run to be in a round");
        };
        round.set_score(round.target_score().unwrap());
        run.update().unwrap();
    }

    fn deck_size(run: &Run) -> usize {
        run.deck.try_read().unwrap().len()
    }

    #[test]
    fn starting_a_run_draws_a_hand() {
        let run = run(false);

        assert_eq!(run.round().unwrap().hand().try_read().unwrap().len(), 8);
        assert_eq!(deck_size(&run), 52 - 8);
    }

    /// Leaves the shop and starts the next round.
    fn advance(run: &mut Run) {
        run.leave_shop();
        run.begin_round().unwrap();
    }

    #[test]
    fn winning_a_round_pays_out_and_opens_the_shop() {
        let mut run = run(false);

        win_round(&mut run);

        let shop = run.shop().expect("shop opens after a cleared round");
        let cash_out = shop.cash_out();
        assert_eq!(cash_out.blind_reward, 3);
        assert_eq!(cash_out.hands_bonus, 3, "all hands were left unplayed");
        assert_eq!(cash_out.interest, 2, "$10 held earns $2 interest");
        assert_eq!(run.money(), 10 + cash_out.total());
        assert_eq!(deck_size(&run), 52, "cards return to the deck after a round");
    }

    #[test]
    fn leaving_the_shop_walks_through_blinds_and_antes() {
        let mut run = run(false);

        win_round(&mut run);
        assert_eq!(run.shop().unwrap().next().blind, Blind::Big);
        run.leave_shop();
        let selection = *run.round_selection().unwrap();
        assert_eq!(selection.properties.ante.get(), 1);
        assert_eq!(selection.properties.round_number.get(), 2);

        run.begin_round().unwrap();
        win_round(&mut run);
        assert!(matches!(
            run.shop().unwrap().next().blind,
            Blind::Boss(_)
        ));
        advance(&mut run);

        win_round(&mut run);
        let next = run.shop().unwrap().next();
        assert_eq!(next.blind, Blind::Small);
        assert_eq!(next.properties.ante.get(), 2);
        assert_eq!(next.properties.round_number.get(), 4);
        assert_eq!(run.run_state(), RunState::Running);
    }

    #[test]
    fn beating_final_ante_wins_a_standard_run() {
        let mut run = run(false);

        for _ in 0..(FINAL_ANTE * 3) {
            if run.run_state() != RunState::Running {
                break;
            }
            win_round(&mut run);
            advance(&mut run);
        }

        assert_eq!(run.run_state(), RunState::Finished(true));
    }

    #[test]
    fn endless_run_continues_past_final_ante() {
        let mut run = run(true);

        for _ in 0..(FINAL_ANTE * 3 + 3) {
            win_round(&mut run);
            advance(&mut run);
        }

        assert_eq!(run.run_state(), RunState::Running);
        assert!(run.round().unwrap().properties().ante.get() > FINAL_ANTE);
    }

    #[test]
    fn running_out_of_hands_loses_the_run() {
        let mut run = run(false);
        let RunStage::Round(round) = &mut run.stage else {
            panic!("Expected the run to be in a round");
        };
        round.set_hands_count(0);

        run.update().unwrap();

        assert_eq!(run.run_state(), RunState::Finished(false));
    }

    #[test]
    fn playing_and_discarding_replenish_the_hand() {
        let mut run = run(false);
        let hand = run.round().unwrap().hand().clone();

        let mut played = hand.try_write().unwrap().drain(..3).collect::<Vec<_>>();
        run.play_hand(&mut played).unwrap();
        assert_eq!(hand.try_read().unwrap().len(), 8);
        assert_eq!(run.round().unwrap().hands_count(), 2);

        let mut discarded = hand.try_write().unwrap().drain(..2).collect::<Vec<_>>();
        run.discard_hand(&mut discarded).unwrap();
        assert_eq!(hand.try_read().unwrap().len(), 8);
        assert_eq!(run.round().unwrap().discards_count(), 2);
    }

    #[test]
    fn same_seed_deals_the_same_hand() {
        let first = run(false);
        let second = run(false);

        assert_eq!(
            *first.round().unwrap().hand().try_read().unwrap(),
            *second.round().unwrap().hand().try_read().unwrap()
        );
    }

    /// Gives the run money and a known shop to test purchases with.
    fn shop_with(run: &mut Run, items: [Option<ShopItem>; 2], money: usize) {
        win_round(run);
        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.set_items(items.to_vec());
        run.money = money;
    }

    #[test]
    fn buying_a_joker_spends_money_and_fills_a_slot() {
        let mut run = run(false);
        shop_with(&mut run, [Some(ShopItem::Joker(Joker::Zany)), None], 10);

        run.buy(0).unwrap();

        assert_eq!(run.money(), 6);
        assert_eq!(run.jokers(), &[Joker::Zany]);
        assert_eq!(run.shop().unwrap().items()[0], None);
        assert!(matches!(
            run.buy(0),
            Err(CoreError::ShopError(ShopError::NothingThere))
        ));
    }

    #[test]
    fn buying_without_enough_money_changes_nothing() {
        let mut run = run(false);
        let item = ShopItem::Joker(Joker::Zany);
        shop_with(&mut run, [Some(item), None], 3);

        let error = run.buy(0).unwrap_err();

        assert!(matches!(
            error,
            CoreError::ShopError(ShopError::NotEnoughMoney { needed: 4, have: 3 })
        ));
        assert_eq!(run.money(), 3);
        assert!(run.jokers().is_empty());
        assert_eq!(run.shop().unwrap().items()[0], Some(item));
    }

    #[test]
    fn slots_limit_what_can_be_bought() {
        let mut run = run(false);
        let joker = ShopItem::Joker(Joker::Basic);
        let planet = ShopItem::Consumable(Consumable::Planet(Planet::Mercury));
        shop_with(&mut run, [Some(joker), Some(planet)], 100);
        run.jokers = vec![Joker::Basic; MAX_JOKERS];
        run.consumables = vec![Consumable::Planet(Planet::Pluto); MAX_CONSUMABLES];

        assert!(matches!(
            run.buy(0),
            Err(CoreError::ShopError(ShopError::JokerSlotsFull))
        ));
        assert!(matches!(
            run.buy(1),
            Err(CoreError::ShopError(ShopError::ConsumableSlotsFull))
        ));
        assert_eq!(run.money(), 100);
        assert!(run.shop().unwrap().items().iter().all(Option::is_some));
    }

    #[test]
    fn rerolling_gets_more_expensive_and_restocks() {
        let mut run = run(false);
        shop_with(&mut run, [None, None], 20);

        run.reroll().unwrap();
        assert_eq!(run.money(), 15);
        assert_eq!(run.shop().unwrap().reroll_cost(), 6);
        assert!(run.shop().unwrap().items().iter().all(Option::is_some));

        run.reroll().unwrap();
        assert_eq!(run.money(), 9);
        run.money = 5;
        assert!(matches!(
            run.reroll(),
            Err(CoreError::ShopError(ShopError::NotEnoughMoney { .. }))
        ));
    }

    #[test]
    fn selling_a_joker_refunds_half_its_price() {
        let mut run = run(false);
        shop_with(&mut run, [None, None], 0);
        run.jokers = vec![Joker::Zany, Joker::Basic];

        run.sell_joker(0).unwrap();

        assert_eq!(run.money(), 2);
        assert_eq!(run.jokers(), &[Joker::Basic]);
        assert!(run.sell_joker(5).is_err());
    }

    #[test]
    fn shopping_is_only_possible_in_the_shop() {
        let mut run = run(false);

        assert!(matches!(
            run.buy(0),
            Err(CoreError::ShopError(ShopError::NotInShop))
        ));
        assert!(matches!(
            run.reroll(),
            Err(CoreError::ShopError(ShopError::NotInShop))
        ));
        assert!(matches!(
            run.sell_joker(0),
            Err(CoreError::ShopError(ShopError::NotInShop))
        ));
    }

    #[test]
    fn planets_level_up_their_hand() {
        let mut run = run(false);
        run.consumables = vec![Consumable::Planet(Planet::Mercury)];

        run.use_consumable(0, &[]).unwrap();

        assert_eq!(run.hand_levels().get(ScoringHand::Pair).get(), 2);
        assert!(run.consumables().is_empty());
    }

    #[test]
    fn the_devil_makes_a_selected_card_gold() {
        let mut run = run(false);
        run.consumables = vec![Consumable::Tarot(Tarot::Devil)];

        assert!(run.use_consumable(0, &[]).is_err(), "needs a target");
        assert!(run.use_consumable(0, &[0, 1]).is_err(), "needs exactly one");
        assert_eq!(run.consumables().len(), 1, "failed use keeps the card");

        run.use_consumable(0, &[2]).unwrap();

        let hand = run.round().unwrap().hand().try_read().unwrap();
        assert_eq!(hand[2].enhancement, Some(Enhancement::Gold));
        assert_eq!(hand.iter().filter(|card| card.enhancement.is_some()).count(), 1);
    }

    #[test]
    fn the_devil_cannot_be_used_in_the_shop() {
        let mut run = run(false);
        shop_with(&mut run, [None, None], 0);
        run.consumables = vec![Consumable::Tarot(Tarot::Devil)];

        assert!(run.use_consumable(0, &[0]).is_err());
    }

    #[test]
    fn hermit_and_temperance_pay_out_with_limits() {
        let mut run = run(false);
        run.consumables = vec![
            Consumable::Tarot(Tarot::Hermit),
            Consumable::Tarot(Tarot::Temperance),
        ];
        run.money = 12;
        run.use_consumable(0, &[]).unwrap();
        assert_eq!(run.money(), 24);

        run.money = 100;
        run.use_consumable(0, &[]).unwrap();
        assert_eq!(run.money(), 100, "no jokers, nothing to gain");

        run.consumables = vec![Consumable::Tarot(Tarot::Hermit)];
        run.use_consumable(0, &[]).unwrap();
        assert_eq!(run.money(), 120, "capped at +$20");
    }

    #[test]
    fn held_gold_cards_pay_at_the_end_of_the_round() {
        let mut run = run(false);
        let hand = run.round().unwrap().hand().clone();
        hand.try_write().unwrap()[0].enhancement = Some(Enhancement::Gold);
        hand.try_write().unwrap()[1].enhancement = Some(Enhancement::Gold);

        win_round(&mut run);

        assert_eq!(run.shop().unwrap().cash_out().gold_cards, 6);
        assert!(
            run.deck.try_read().unwrap().iter().filter(|card| card.enhancement.is_some()).count() == 2,
            "enhancements survive being returned to the deck"
        );
    }

    /// Opens a pack with known cards in a shop with plenty of money.
    fn open_pack_with(run: &mut Run, kind: PackKind, size: PackSize, choices: Vec<PackItem>) {
        shop_with(run, [None, None], 100);
        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.set_packs(vec![Some(Pack { kind, size })]);
        run.buy_pack(0).unwrap();
        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.open_pack_mut()
            .unwrap()
            .set_choices(choices.into_iter().map(Some).collect());
    }

    #[test]
    fn buying_a_pack_opens_it() {
        let mut run = run(false);
        shop_with(&mut run, [None, None], 10);
        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.set_packs(vec![Some(Pack { kind: PackKind::Arcana, size: PackSize::Normal })]);

        run.buy_pack(0).unwrap();

        assert_eq!(run.money(), 6);
        let open = run.shop().unwrap().open_pack().unwrap();
        assert_eq!(open.choices().len(), 3);
        assert_eq!(run.shop().unwrap().packs()[0], None);
    }

    #[test]
    fn packs_cost_money_and_block_other_shop_actions_while_open() {
        let mut run = run(false);
        shop_with(&mut run, [Some(ShopItem::Joker(Joker::Basic)), None], 5);
        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.set_packs(vec![
            Some(Pack { kind: PackKind::Celestial, size: PackSize::Mega }),
            Some(Pack { kind: PackKind::Celestial, size: PackSize::Normal }),
        ]);

        assert!(matches!(
            run.buy_pack(0),
            Err(CoreError::ShopError(ShopError::NotEnoughMoney { needed: 8, have: 5 }))
        ));
        assert!(run.shop().unwrap().packs()[0].is_some(), "pack stays on offer");

        run.buy_pack(1).unwrap();
        assert!(matches!(run.buy(0), Err(CoreError::ShopError(ShopError::PackOpen))));
        assert!(matches!(run.reroll(), Err(CoreError::ShopError(ShopError::PackOpen))));
        assert!(matches!(run.buy_pack(0), Err(CoreError::ShopError(ShopError::PackOpen))));
        run.leave_shop();
        assert!(run.shop().is_some(), "cannot leave with a pack open");

        run.skip_pack().unwrap();
        run.leave_shop();
        assert!(run.round_selection().is_some());
    }

    #[test]
    fn picking_a_planet_levels_up_right_away_and_closes_the_pack() {
        let mut run = run(false);
        open_pack_with(
            &mut run,
            PackKind::Celestial,
            PackSize::Normal,
            vec![
                PackItem::Consumable(Consumable::Planet(Planet::Mercury)),
                PackItem::Consumable(Consumable::Planet(Planet::Pluto)),
            ],
        );

        run.pick_pack_item(0).unwrap();

        assert_eq!(run.hand_levels().get(ScoringHand::Pair).get(), 2);
        assert!(run.consumables().is_empty(), "used, not stored");
        assert!(run.shop().unwrap().open_pack().is_none(), "one pick, so the pack closes");
    }

    #[test]
    fn mega_packs_allow_two_picks() {
        let mut run = run(false);
        open_pack_with(
            &mut run,
            PackKind::Buffoon,
            PackSize::Mega,
            vec![
                PackItem::Joker(Joker::Basic),
                PackItem::Joker(Joker::Jolly),
                PackItem::Joker(Joker::Zany),
            ],
        );

        run.pick_pack_item(0).unwrap();
        assert!(run.shop().unwrap().open_pack().is_some());
        assert_eq!(run.shop().unwrap().open_pack().unwrap().picks_left(), 1);
        assert!(matches!(
            run.pick_pack_item(0),
            Err(CoreError::ShopError(ShopError::NothingThere))
        ));
        assert_eq!(run.shop().unwrap().open_pack().unwrap().picks_left(), 1);

        run.pick_pack_item(2).unwrap();

        assert_eq!(run.jokers(), &[Joker::Basic, Joker::Zany]);
        assert!(run.shop().unwrap().open_pack().is_none());
    }

    #[test]
    fn a_failed_pick_keeps_the_card_and_the_pick() {
        let mut run = run(false);
        open_pack_with(
            &mut run,
            PackKind::Buffoon,
            PackSize::Normal,
            vec![PackItem::Joker(Joker::Basic)],
        );
        run.jokers = vec![Joker::Basic; MAX_JOKERS];

        assert!(matches!(
            run.pick_pack_item(0),
            Err(CoreError::ShopError(ShopError::JokerSlotsFull))
        ));

        let open = run.shop().unwrap().open_pack().unwrap();
        assert_eq!(open.picks_left(), 1);
        assert_eq!(open.choices()[0], Some(PackItem::Joker(Joker::Basic)));
    }

    #[test]
    fn standard_pack_cards_join_the_deck() {
        let mut run = run(false);
        let mut card = Card::new(Rank::Ace, Suit::Spade);
        card.enhancement = Some(Enhancement::Gold);
        open_pack_with(&mut run, PackKind::Standard, PackSize::Normal, vec![PackItem::Card(card)]);
        let size = deck_size(&run);

        run.pick_pack_item(0).unwrap();

        assert_eq!(deck_size(&run), size + 1);
        assert!(run.deck.try_read().unwrap().contains(&card));
    }

    #[test]
    fn instant_tarots_apply_but_the_devil_is_stored() {
        let mut run = run(false);
        open_pack_with(
            &mut run,
            PackKind::Arcana,
            PackSize::Mega,
            vec![
                PackItem::Consumable(Consumable::Tarot(Tarot::Hermit)),
                PackItem::Consumable(Consumable::Tarot(Tarot::Devil)),
            ],
        );
        let money = run.money();

        run.pick_pack_item(0).unwrap();
        assert_eq!(run.money(), money + money.min(20));
        assert!(run.consumables().is_empty());

        run.pick_pack_item(1).unwrap();
        assert_eq!(run.consumables(), &[Consumable::Tarot(Tarot::Devil)]);
    }

    #[test]
    fn the_devil_needs_a_free_consumable_slot() {
        let mut run = run(false);
        open_pack_with(
            &mut run,
            PackKind::Arcana,
            PackSize::Normal,
            vec![PackItem::Consumable(Consumable::Tarot(Tarot::Devil))],
        );
        run.consumables = vec![Consumable::Planet(Planet::Pluto); MAX_CONSUMABLES];

        assert!(matches!(
            run.pick_pack_item(0),
            Err(CoreError::ShopError(ShopError::ConsumableSlotsFull))
        ));
        assert!(run.shop().unwrap().open_pack().is_some());
    }

    #[test]
    fn pack_actions_need_a_shop_and_an_open_pack() {
        let mut run = run(false);
        assert!(matches!(run.buy_pack(0), Err(CoreError::ShopError(ShopError::NotInShop))));
        assert!(matches!(run.pick_pack_item(0), Err(CoreError::ShopError(ShopError::NotInShop))));
        assert!(matches!(run.skip_pack(), Err(CoreError::ShopError(ShopError::NotInShop))));

        shop_with(&mut run, [None, None], 0);
        assert!(matches!(run.pick_pack_item(0), Err(CoreError::ShopError(ShopError::NoPackOpen))));
        assert!(matches!(run.skip_pack(), Err(CoreError::ShopError(ShopError::NoPackOpen))));
    }

    // ----- Helpers for boss, consumable and voucher tests -----

    use crate::card::{Rank, Suit};

    fn c(rank: Rank, suit: Suit) -> Card {
        Card::new(rank, suit)
    }

    /// Replaces the current round by one against `blind` and sets the hand.
    fn round_against(run: &mut Run, blind: Blind, hand: Vec<Card>) {
        let properties = run.round().map_or_else(
            || RoundProperties {
                ante: NonZeroUsize::MIN,
                hand_size: 8,
                round_number: NonZeroUsize::MIN,
            },
            Round::properties,
        );
        if let RunStage::Round(round) = &mut run.stage {
            round.finish(&run.deck).unwrap();
        }
        let mut round = Round::new(properties, blind, 3, 4);
        round.start(&run.deck, &mut run.shuffle_source).unwrap();
        if !hand.is_empty() {
            let mut deck = run.deck.try_write().unwrap();
            let mut current = round.hand().try_write().unwrap();
            deck.append(&mut *current);
            // Take the wanted cards out of the deck so none exist twice.
            deck.retain(|card| !hand.iter().any(|wanted| wanted.rank == card.rank && wanted.suit == card.suit));
            *current = hand;
        }
        run.stage = RunStage::Round(round);
    }

    fn hand_of(run: &Run) -> Vec<Card> {
        run.round().unwrap().hand().try_read().unwrap().clone()
    }

    fn boss(run: &mut Run, boss: Bosses, hand: Vec<Card>) {
        round_against(run, Blind::Boss(boss), hand);
    }

    fn play(run: &mut Run, indices: &[usize]) -> Result<(), CoreError> {
        // Mimic the game, which takes the played cards out of the hand first.
        let hand = run.round().unwrap().hand().clone();
        let mut cards = {
            let mut hand = hand.try_write().unwrap();
            let mut sorted = indices.to_vec();
            sorted.sort_unstable_by(|a, b| b.cmp(a));
            let mut taken = sorted.into_iter().map(|index| hand.remove(index)).collect::<Vec<_>>();
            taken.reverse();
            taken
        };
        run.play_hand(&mut cards)
    }

    // ----- Bosses -----

    #[test]
    fn needle_water_and_manacle_change_the_rules_of_the_round() {
        let mut run = run(false);

        boss(&mut run, Bosses::Needle, vec![]);
        assert_eq!(run.round().unwrap().hands_count(), 1);
        boss(&mut run, Bosses::Water, vec![]);
        assert_eq!(run.round().unwrap().discards_count(), 0);
        boss(&mut run, Bosses::Manacle, vec![]);
        assert_eq!(run.round().unwrap().properties().hand_size, 7);
        assert_eq!(hand_of(&run).len(), 7);
    }

    #[test]
    fn the_psychic_needs_five_cards() {
        let mut run = run(false);
        boss(&mut run, Bosses::Psychic, vec![]);
        let cards = hand_of(&run);

        assert!(run.preview_play(&cards[..5]).unwrap().total > 0);
        assert_eq!(run.preview_play(&cards[..2]).unwrap().total, 0);

        play(&mut run, &[0, 1]).unwrap();
        assert_eq!(run.round().unwrap().score(), 0);
        assert_eq!(run.round().unwrap().hands_count(), 3, "the hand is used up");
    }

    #[test]
    fn the_eye_and_the_mouth_limit_hand_types() {
        let hand = vec![
            c(Rank::Two, Suit::Club),
            c(Rank::Two, Suit::Heart),
            c(Rank::Five, Suit::Spade),
            c(Rank::Five, Suit::Diamond),
            c(Rank::Nine, Suit::Club),
            c(Rank::King, Suit::Heart),
        ];
        let mut run = run(false);

        // Eye: no hand type twice.
        boss(&mut run, Bosses::Eye, hand.clone());
        play(&mut run, &[0, 1]).unwrap();
        let hand_now = hand_of(&run);
        let again = hand_now.iter().copied().filter(|card| card.rank == Rank::Five).collect::<Vec<_>>();
        assert_eq!(run.preview_play(&again).unwrap().total, 0, "pair twice");
        assert!(run.preview_play(&hand_now[..1]).unwrap().total > 0, "a high card is new");

        // Mouth: only the first hand type.
        boss(&mut run, Bosses::Mouth, hand);
        play(&mut run, &[0, 1]).unwrap();
        let hand_now = hand_of(&run);
        assert_eq!(
            run.preview_play(&hand_now[..1]).unwrap().total,
            0,
            "high card is another type"
        );
        let fives = hand_now.iter().copied().filter(|card| card.rank == Rank::Five).collect::<Vec<_>>();
        assert!(run.preview_play(&fives).unwrap().total > 0, "another pair is fine");

        // Playing another type uses up a hand, and does not change which type
        // is allowed.
        let score = run.round().unwrap().score();
        let hands = run.round().unwrap().hands_count();
        let king = hand_now.iter().position(|card| card.rank == Rank::King).unwrap();
        play(&mut run, &[king]).unwrap();
        assert_eq!(run.round().unwrap().score(), score);
        assert_eq!(run.round().unwrap().hands_count(), hands - 1);
        assert!(run.preview_play(&fives).unwrap().total > 0, "still pairs only");
    }

    #[test]
    fn the_arm_lowers_the_level_of_the_hand_played() {
        let mut run = run(false);
        run.hand_levels.level_up(ScoringHand::Pair).unwrap();
        run.hand_levels.level_up(ScoringHand::Pair).unwrap();
        boss(
            &mut run,
            Bosses::Arm,
            vec![c(Rank::Two, Suit::Club), c(Rank::Two, Suit::Heart), c(Rank::Nine, Suit::Club)],
        );

        let preview = run.preview_play(&hand_of(&run)[..2]).unwrap();
        assert_eq!(preview.level.get(), 2, "preview already uses the lowered level");
        assert_eq!(run.hand_levels().get(ScoringHand::Pair).get(), 3, "but changes nothing");

        play(&mut run, &[0, 1]).unwrap();

        assert_eq!(run.hand_levels().get(ScoringHand::Pair).get(), 2);
    }

    #[test]
    fn the_tooth_takes_a_dollar_per_card() {
        let mut run = run(false);
        run.money = 10;
        boss(&mut run, Bosses::Tooth, vec![]);

        play(&mut run, &[0, 1, 2]).unwrap();

        assert_eq!(run.money(), 7);
    }

    #[test]
    fn the_ox_empties_your_pockets_when_you_play_your_favourite_hand() {
        let mut run = run(false);
        run.money = 10;
        boss(&mut run, Bosses::Ox, vec![]);
        // A hand that was never played, followed by one that was.
        _ = run.hand_play_counts.insert(ScoringHand::HighCard, 3);

        play(&mut run, &[0]).unwrap();

        assert_eq!(run.money(), 0);
    }

    #[test]
    fn the_ox_is_harmless_for_other_hands() {
        let mut run = run(false);
        run.money = 10;
        boss(
            &mut run,
            Bosses::Ox,
            vec![c(Rank::Two, Suit::Club), c(Rank::Two, Suit::Heart), c(Rank::Nine, Suit::Club)],
        );
        _ = run.hand_play_counts.insert(ScoringHand::HighCard, 3);

        play(&mut run, &[0, 1]).unwrap();

        assert_eq!(run.money(), 10);
    }

    #[test]
    fn destroying_every_card_does_not_get_the_round_stuck() {
        let mut run = run(false);
        for _ in 0..2 {
            use_card(&mut run, Consumable::Spectral(Spectral::Immolate), &[]).unwrap();
            run.update().unwrap();
        }
        assert_eq!(hand_of(&run).len(), 8);
        assert_eq!(run.run_state(), RunState::Running);

        // Without a deck to draw from, the run is over instead.
        run.deck.try_write().unwrap().clear();
        for _ in 0..2 {
            use_card(&mut run, Consumable::Spectral(Spectral::Immolate), &[]).unwrap();
        }
        run.update().unwrap();
        assert_eq!(run.run_state(), RunState::Finished(false));
    }

    #[test]
    fn the_hook_discards_two_cards_after_every_hand() {
        let mut run = run(false);
        boss(&mut run, Bosses::Hook, vec![]);

        play(&mut run, &[0]).unwrap();
        // 1 played and 2 taken by the hook, and all of them are replaced.
        assert_eq!(hand_of(&run).len(), 8);
        assert_eq!(deck_size(&run), 52 - 8 - 3);
    }

    #[test]
    fn the_serpent_always_draws_three() {
        let mut run = run(false);
        boss(&mut run, Bosses::Serpent, vec![]);
        let round = match &mut run.stage {
            RunStage::Round(round) => round,
            _ => unreachable!(),
        };
        let mut played = round.hand().try_write().unwrap().drain(..2).collect::<Vec<_>>();
        let hand_before = round.hand().try_read().unwrap().len();
        let _breakdown = round
            .play_hand(&mut played, &run.deck, &run.hand_levels, &[], &mut run.shuffle_source)
            .unwrap();

        assert_eq!(round.hand().try_read().unwrap().len(), hand_before + 3);
    }

    #[test]
    fn house_and_mark_draw_cards_face_down_and_play_turns_them_up() {
        let mut run = run(false);
        boss(&mut run, Bosses::House, vec![]);
        assert!(hand_of(&run).iter().all(|card| card.face_down));

        let round = match &mut run.stage {
            RunStage::Round(round) => round,
            _ => unreachable!(),
        };
        let mut discarded = round.hand().try_write().unwrap().drain(..1).collect::<Vec<_>>();
        round
            .discard_hand(&mut discarded, &run.deck, &mut run.shuffle_source)
            .unwrap();
        assert!(hand_of(&run).iter().all(|card| !card.face_down), "first action flips the hand");

        boss(&mut run, Bosses::Mark, vec![]);
        assert!(
            hand_of(&run).iter().all(|card| card.face_down == card.is_face()),
            "only face cards are face down"
        );
    }

    #[test]
    fn cards_come_back_face_up_after_the_round() {
        let mut run = run(false);
        boss(&mut run, Bosses::House, vec![]);

        run.force_round_win_for_test();

        assert!(run.deck.try_read().unwrap().iter().all(|card| !card.face_down));
    }

    #[test]
    fn the_pillar_debuffs_cards_played_earlier_in_the_ante() {
        let mut run = run(false);
        run.begin_round_as(Blind::Small);
        let played = hand_of(&run)[0];
        play(&mut run, &[0]).unwrap();
        // Another card that looks the same was not played.
        run.deck.try_write().unwrap().push(played);

        boss(&mut run, Bosses::Pillar, vec![]);
        let rules = run.round().unwrap().score_rules();
        let mut cards = hand_of(&run);
        cards.extend(run.deck.try_read().unwrap().iter().copied());
        let mut debuffed = cards.iter().filter(|card| rules.is_debuffed(card));
        let mut card = *debuffed.next().unwrap();
        assert!(debuffed.next().is_none(), "only the card that was played");
        assert_eq!((card.rank, card.suit), (played.rank, played.suit));

        // Changing its suit does not help.
        card.suit = if card.suit == Suit::Club { Suit::Heart } else { Suit::Club };
        assert!(rules.is_debuffed(&card));

        // The next ante starts afresh.
        run.begin_round_as(Blind::Small);
        assert!(hand_of(&run).iter().all(|card| !card.played_this_ante));
        assert!(run.deck.try_read().unwrap().iter().all(|card| !card.played_this_ante));
    }

    #[test]
    fn the_base_preview_matches_what_is_scored() {
        let mut run = run(false);
        run.hand_levels.level_up(ScoringHand::HighCard).unwrap();

        for against in [Bosses::Arm, Bosses::Flint, Bosses::Hook] {
            boss(&mut run, against, vec![]);
            let breakdown = run.preview_play(&hand_of(&run)[..1]).unwrap();
            assert_eq!(
                run.preview_base(ScoringHand::HighCard).unwrap(),
                (breakdown.level, breakdown.base_chips, breakdown.multiplier),
                "{against:?}"
            );
        }
    }

    // ----- Tarots and spectrals -----

    fn with_hand(run: &mut Run) {
        boss(
            run,
            Bosses::Hook,
            vec![
                c(Rank::Two, Suit::Club),
                c(Rank::Five, Suit::Heart),
                c(Rank::Nine, Suit::Spade),
                c(Rank::King, Suit::Diamond),
            ],
        );
        // The Hook has no effect until a hand is played.
    }

    fn use_card(run: &mut Run, consumable: Consumable, targets: &[usize]) -> Result<(), CoreError> {
        run.consumables = vec![consumable];
        run.use_consumable(0, targets)
    }

    #[test]
    fn strength_raises_ranks_and_hierophant_and_empress_enhance() {
        let mut run = run(false);
        with_hand(&mut run);

        use_card(&mut run, Consumable::Tarot(Tarot::Strength), &[0, 3]).unwrap();
        let hand = hand_of(&run);
        assert!(hand.contains(&c(Rank::Three, Suit::Club)));
        assert!(hand.contains(&c(Rank::Ace, Suit::Diamond)), "king wraps to ace");

        use_card(&mut run, Consumable::Tarot(Tarot::Hierophant), &[0]).unwrap();
        use_card(&mut run, Consumable::Tarot(Tarot::Empress), &[1]).unwrap();
        let hand = hand_of(&run);
        assert_eq!(hand.iter().filter(|card| card.enhancement == Some(Enhancement::Bonus)).count(), 1);
        assert_eq!(hand.iter().filter(|card| card.enhancement == Some(Enhancement::Mult)).count(), 1);
        assert!(run.consumables().is_empty());
    }

    #[test]
    fn suit_tarots_convert_cards() {
        let mut run = run(false);
        with_hand(&mut run);

        use_card(&mut run, Consumable::Tarot(Tarot::Sun), &[0, 1, 2]).unwrap();

        assert_eq!(hand_of(&run).iter().filter(|card| card.suit == Suit::Heart).count(), 3);
    }

    #[test]
    fn the_hanged_man_destroys_and_death_copies() {
        let mut run = run(false);
        with_hand(&mut run);

        use_card(&mut run, Consumable::Tarot(Tarot::HangedMan), &[0, 1]).unwrap();
        assert_eq!(hand_of(&run).len(), 2);

        with_hand(&mut run);
        // Sorted by rank: 2, 5, 9, K. The left card becomes a copy of the right.
        use_card(&mut run, Consumable::Tarot(Tarot::Death), &[0, 3]).unwrap();
        let hand = hand_of(&run);
        assert_eq!(hand.iter().filter(|card| card.rank == Rank::King).count(), 2);
        assert!(!hand.iter().any(|card| card.rank == Rank::Two));
    }

    #[test]
    fn card_tarots_check_how_many_cards_are_selected() {
        let mut run = run(false);
        with_hand(&mut run);

        let none = use_card(&mut run, Consumable::Tarot(Tarot::Devil), &[]);
        let many = use_card(&mut run, Consumable::Tarot(Tarot::Devil), &[0, 1]);
        let one_death = use_card(&mut run, Consumable::Tarot(Tarot::Death), &[0]);

        for result in [none, many, one_death] {
            assert!(matches!(result, Err(CoreError::ShopError(ShopError::CannotUse(_)))));
        }
        assert_eq!(run.consumables().len(), 1, "a failed use keeps the card");
    }

    #[test]
    fn spectral_cards_have_their_prices() {
        let mut run = run(false);
        with_hand(&mut run);
        run.money = 5;

        use_card(&mut run, Consumable::Spectral(Spectral::Immolate), &[]).unwrap();
        assert_eq!(run.money(), 25);
        assert_eq!(hand_of(&run).len(), 8, "an empty hand is drawn again");

        use_card(&mut run, Consumable::Spectral(Spectral::Wraith), &[]).unwrap();
        assert_eq!(run.money(), 0);
        assert_eq!(run.jokers().len(), 1);

        run.jokers = vec![Joker::Basic, Joker::Jolly, Joker::Sly];
        use_card(&mut run, Consumable::Spectral(Spectral::Ankh), &[]).unwrap();
        assert_eq!(run.jokers().len(), 2);
        assert_eq!(run.jokers()[0], run.jokers()[1]);

        use_card(&mut run, Consumable::Spectral(Spectral::BlackHole), &[]).unwrap();
        assert!(
            ScoringHand::iter()
                .all(|hand| run.hand_levels().get(hand).get() == 2),
            "every hand went up once"
        );
    }

    #[test]
    fn jokers_from_cards_need_a_free_slot_and_ankh_needs_a_joker() {
        let mut run = run(false);
        run.jokers = vec![Joker::Basic; MAX_JOKERS];

        let judgement = use_card(&mut run, Consumable::Tarot(Tarot::Judgement), &[]);
        assert!(matches!(judgement, Err(CoreError::ShopError(ShopError::JokerSlotsFull))));

        run.jokers.clear();
        let ankh = use_card(&mut run, Consumable::Spectral(Spectral::Ankh), &[]);
        assert!(matches!(ankh, Err(CoreError::ShopError(ShopError::CannotUse(_)))));
        use_card(&mut run, Consumable::Tarot(Tarot::Judgement), &[]).unwrap();
        assert_eq!(run.jokers().len(), 1);
    }

    #[test]
    fn the_emperor_and_the_high_priestess_create_and_level() {
        let mut run = run(false);

        use_card(&mut run, Consumable::Tarot(Tarot::Emperor), &[]).unwrap();
        // The Emperor frees its own slot, so both new cards fit.
        assert_eq!(run.consumables().len(), 2);

        run.consumables = vec![Consumable::Tarot(Tarot::HighPriestess)];
        run.use_consumable(0, &[]).unwrap();
        let levelled = ScoringHand::iter()
            .map(|hand| run.hand_levels().get(hand).get() - 1)
            .sum::<usize>();
        assert_eq!(levelled, 2);
    }

    #[test]
    fn immolate_needs_a_round_and_stays_in_the_slot_in_the_shop() {
        let mut run = run(false);
        shop_with(&mut run, [None, None], 0);

        let result = use_card(&mut run, Consumable::Spectral(Spectral::Immolate), &[]);

        assert!(matches!(result, Err(CoreError::ShopError(ShopError::CannotUse(_)))));
        assert_eq!(run.consumables().len(), 1);
    }

    #[test]
    fn spectral_packs_apply_instant_cards_and_store_the_rest() {
        let mut run = run(false);
        open_pack_with(
            &mut run,
            PackKind::Spectral,
            PackSize::Mega,
            vec![
                PackItem::Consumable(Consumable::Spectral(Spectral::BlackHole)),
                PackItem::Consumable(Consumable::Spectral(Spectral::Immolate)),
            ],
        );

        run.pick_pack_item(0).unwrap();
        run.pick_pack_item(1).unwrap();

        assert_eq!(run.hand_levels().get(ScoringHand::Pair).get(), 2);
        assert_eq!(run.consumables(), &[Consumable::Spectral(Spectral::Immolate)]);
    }

    // ----- Vouchers -----

    fn offer(run: &mut Run, voucher: Voucher, money: usize) {
        shop_with(run, [None, None], money);
        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.set_voucher(Some(voucher));
    }

    #[test]
    fn every_shop_offers_a_voucher_that_was_not_bought_yet() {
        let mut run = run(false);
        win_round(&mut run);
        let offered = run.shop().unwrap().voucher().unwrap();
        assert!(!run.has_voucher(offered));

        run.vouchers = Voucher::VARIANTS
            .iter()
            .copied()
            .filter(|voucher| *voucher != Voucher::Grabber)
            .collect();
        let config = run.shop_config();

        assert_eq!(config.voucher, Some(Voucher::Grabber));
        run.vouchers.push(Voucher::Grabber);
        assert_eq!(run.shop_config().voucher, None);
    }

    #[test]
    fn buying_a_voucher_costs_ten_and_is_atomic() {
        let mut run = run(false);
        offer(&mut run, Voucher::Grabber, 9);

        assert!(matches!(
            run.buy_voucher(),
            Err(CoreError::ShopError(ShopError::NotEnoughMoney { needed: 10, have: 9 }))
        ));
        assert_eq!(run.shop().unwrap().voucher(), Some(Voucher::Grabber));

        run.money = 12;
        run.buy_voucher().unwrap();

        assert_eq!(run.money(), 2);
        assert!(run.has_voucher(Voucher::Grabber));
        assert_eq!(run.shop().unwrap().voucher(), None);
        assert!(matches!(run.buy_voucher(), Err(CoreError::ShopError(ShopError::NothingThere))));
    }

    #[test]
    fn overstock_adds_a_slot_and_surplus_makes_rerolls_cheaper() {
        let mut run = run(false);
        offer(&mut run, Voucher::Overstock, 100);
        run.buy_voucher().unwrap();
        assert_eq!(run.shop().unwrap().items().len(), 3);
        assert!(run.shop().unwrap().items()[2].is_some(), "the new slot is stocked");
        run.reroll().unwrap();
        assert_eq!(run.shop().unwrap().items().len(), 3, "rerolls keep the slot");
        assert!(run.shop().unwrap().items().iter().all(Option::is_some));

        let RunStage::Shop(shop) = &mut run.stage else {
            panic!("Expected the run to be in the shop");
        };
        shop.set_voucher(Some(Voucher::RerollSurplus));
        let cost = run.shop().unwrap().reroll_cost();
        run.buy_voucher().unwrap();
        assert_eq!(run.shop().unwrap().reroll_cost(), cost - 2);
    }

    #[test]
    fn clearance_sale_discounts_everything() {
        let mut run = run(false);
        assert_eq!(run.price(8), 8);
        run.vouchers.push(Voucher::ClearanceSale);

        assert_eq!(run.price(8), 6);
        assert_eq!(run.price(4), 3);
        assert_eq!(run.price(2), 2);
        assert_eq!(run.price(1), 1, "never free");
    }

    #[test]
    fn bought_discounts_apply_to_items_and_packs() {
        let mut run = run(false);
        shop_with(&mut run, [Some(ShopItem::Joker(Joker::Duo)), None], 20);
        run.vouchers.push(Voucher::ClearanceSale);

        run.buy(0).unwrap();

        assert_eq!(run.money(), 14, "$8 joker for $6");
    }

    #[test]
    fn round_vouchers_change_hands_discards_hand_size_and_slots() {
        let mut run = run(false);
        run.vouchers = vec![Voucher::Grabber, Voucher::Wasteful, Voucher::PaintBrush, Voucher::CrystalBall];
        win_round(&mut run);
        run.leave_shop();
        run.begin_round().unwrap();

        let round = run.round().unwrap();
        assert_eq!(round.hands_count(), run.properties().max_hands + 1);
        assert_eq!(round.discards_count(), run.properties().max_discards + 1);
        assert_eq!(round.properties().hand_size, run.properties().hand_size + 1);
        assert_eq!(hand_of(&run).len(), run.properties().hand_size + 1);
        assert_eq!(run.consumable_slots(), MAX_CONSUMABLES + 1);
    }

    #[test]
    fn crystal_ball_allows_a_third_consumable() {
        let mut run = run(false);
        run.vouchers.push(Voucher::CrystalBall);
        shop_with(
            &mut run,
            [Some(ShopItem::Consumable(Consumable::Planet(Planet::Pluto))), None],
            100,
        );
        run.consumables = vec![Consumable::Planet(Planet::Pluto); MAX_CONSUMABLES];

        run.buy(0).unwrap();

        assert_eq!(run.consumables().len(), MAX_CONSUMABLES + 1);
    }

    #[test]
    fn seed_money_raises_the_interest_cap() {
        let mut run = run(false);
        run.money = 100;
        run.vouchers.push(Voucher::SeedMoney);

        win_round(&mut run);

        assert_eq!(run.shop().unwrap().cash_out().interest, 10);
    }

    // ----- Fuzzing -----

    /// Plays thousands of random actions, as a stand-in for a player who
    /// presses everything, and checks that nothing panics and limits hold.
    #[test]
    fn random_play_never_panics_or_breaks_limits() {
        use rand::{Rng, SeedableRng, rngs::StdRng};

        let mut bosses_seen = std::collections::HashSet::new();
        let mut shops = 0_usize;
        let mut packs = 0_usize;
        for seed in 0..60_u64 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut run = Run::new(
                RunProperties {
                    endless: true,
                    hand_size: 8,
                    max_discards: 3,
                    max_hands: 4,
                    seed: seed.to_string(),
                    starting_money: 4,
                },
                Deck::standard(),
                ShuffleSource::from_seed(&seed.to_string()),
            )
            .unwrap();
            run.start().unwrap();

            for _ in 0..600 {
                if run.run_state() != RunState::Running {
                    break;
                }
                match run.stage() {
                    RunStage::Round(round) => {
                        if let Blind::Boss(boss) = round.blind() {
                            _ = bosses_seen.insert(boss);
                        }
                        fuzz_round(&mut run, &mut rng);
                    }
                    RunStage::Shop(shop) => {
                        shops += 1;
                        packs += usize::from(shop.open_pack().is_some());
                        fuzz_shop(&mut run, &mut rng);
                    }
                    RunStage::RoundSelection(_) => run.begin_round().unwrap(),
                }
                run.update().unwrap();

                assert!(run.jokers().len() <= MAX_JOKERS, "seed {seed}");
                assert!(run.consumables().len() <= run.consumable_slots(), "seed {seed}");
                let deck = deck_size(&run);
                let in_hand = run.round().map_or(0, |round| round.hand().try_read().unwrap().len());
                assert!(deck + in_hand <= 52 + 40, "seed {seed}: cards appear from nowhere");
                if rng.gen_range(0..4) == 0 {
                    run.money += rng.gen_range(0..30);
                }
            }
        }

        assert!(shops > 500, "only {shops} shop steps");
        assert!(packs > 50, "only {packs} open pack steps");
        assert!(
            bosses_seen.len() >= Bosses::VARIANTS.len() - 2,
            "only met {} bosses",
            bosses_seen.len()
        );
    }

    fn fuzz_round(run: &mut Run, rng: &mut impl rand::Rng) {
        // Often win outright so that every blind and boss gets visited, and
        // never lose, so that runs go on.
        let out_of_hands = run.round().unwrap().hands_count() == 0;
        if out_of_hands || rng.gen_range(0..6) == 0 {
            let target = run.round().unwrap().target_score().unwrap();
            if let RunStage::Round(round) = &mut run.stage {
                round.set_score(target);
            }
            return;
        }

        let hand_len = hand_of(run).len();
        let count = rng.gen_range(1..=5.min(hand_len.max(1)));
        let mut indices = (0..hand_len).collect::<Vec<_>>();
        indices.shuffle(rng);
        indices.truncate(count);

        match rng.gen_range(0..10) {
            0..=4 => {
                let cards = indices.iter().map(|i| hand_of(run)[*i]).collect::<Vec<_>>();
                if !cards.is_empty() && run.preview_play(&cards).is_ok() {
                    let mut taken = take_from_hand(run, &indices);
                    run.play_hand(&mut taken).unwrap();
                }
            }
            5..=6 => {
                if run.round().unwrap().discards_count() > 0 && !indices.is_empty() {
                    let mut taken = take_from_hand(run, &indices);
                    if let RunStage::Round(round) = &mut run.stage {
                        round
                            .discard_hand(&mut taken, &run.deck, &mut run.shuffle_source)
                            .unwrap();
                    }
                }
            }
            _ => {
                if !run.consumables().is_empty() {
                    let slot = rng.gen_range(0..run.consumables().len());
                    // Wrong target counts are expected to be refused.
                    drop(run.use_consumable(slot, &indices));
                }
            }
        }
    }

    fn take_from_hand(run: &Run, indices: &[usize]) -> Vec<Card> {
        let hand = run.round().unwrap().hand().clone();
        let mut hand = hand.try_write().unwrap();
        let mut sorted = indices.to_vec();
        sorted.sort_unstable_by(|a, b| b.cmp(a));
        sorted.dedup();
        let mut taken = sorted.into_iter().map(|index| hand.remove(index)).collect::<Vec<_>>();
        taken.reverse();
        taken
    }

    fn fuzz_shop(run: &mut Run, rng: &mut impl rand::Rng) {
        if run.shop().unwrap().open_pack().is_some() {
            let choices = run.shop().unwrap().open_pack().unwrap().choices().len();
            if rng.gen_range(0..5) == 0 {
                run.skip_pack().unwrap();
            } else {
                drop(run.pick_pack_item(rng.gen_range(0..choices)));
            }
            return;
        }

        match rng.gen_range(0..9) {
            0 => drop(run.buy(rng.gen_range(0..3))),
            1 | 2 => drop(run.buy_pack(rng.gen_range(0..2))),
            3 => drop(run.buy_voucher()),
            4 => drop(run.reroll()),
            5 => drop(run.sell_joker(rng.gen_range(0..5))),
            6 => {
                if !run.consumables().is_empty() {
                    drop(run.use_consumable(0, &[]));
                }
            }
            _ => run.leave_shop(),
        }
    }
}
