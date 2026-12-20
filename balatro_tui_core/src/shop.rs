//! The shop is visited after every cleared round, where money earned can be
//! turned into jokers and consumables.
//!
//! Before entering the shop, the player is paid out (see [`CashOut`]): the
//! blind's reward, a bonus for every hand left unplayed, interest on saved
//! money, and $3 for every gold card still held in hand.

use rand::{Rng, seq::SliceRandom};
use strum::VariantArray;
use thiserror::Error;

use crate::{
    consumable::{Consumable, Planet, Tarot},
    error::StrumError,
    joker::Joker,
    pack::{OpenPack, Pack},
    run::RoundSelection,
    voucher::Voucher,
};

/// Number of card slots in the shop.
pub const CARD_SLOTS: usize = 2;
/// Number of booster pack slots in the shop.
pub const PACK_SLOTS: usize = 2;
/// Price of the first reroll in a shop visit.
pub const BASE_REROLL_COST: usize = 5;
/// Money that is paid as interest for every `INTEREST_STEP` held.
pub const INTEREST_STEP: usize = 5;
/// Most interest that can be earned in a single payout.
pub const INTEREST_CAP: usize = 5;
/// Most interest that can be earned with the Seed Money voucher.
pub const SEED_MONEY_INTEREST_CAP: usize = 10;
/// Relative odds of a shop slot holding a [`Joker`].
const JOKER_WEIGHT: u32 = 20;
/// Relative odds of a shop slot holding a [`Tarot`].
const TAROT_WEIGHT: u32 = 4;
/// Relative odds of a shop slot holding a [`Planet`].
const PLANET_WEIGHT: u32 = 4;

/// Errors for actions that are not allowed in the current shop state. These are
/// expected during play and should be shown to the player, not treated as
/// failures.
#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ShopError {
    /// The action requires being in the shop.
    #[error("Not in the shop")]
    NotInShop,
    /// The shop slot, joker slot or consumable slot does not exist or is empty.
    #[error("Nothing there")]
    NothingThere,
    /// Not enough money to pay for the action.
    #[error("Not enough money: need ${needed}, have ${have}")]
    NotEnoughMoney {
        /// Money needed.
        needed: usize,
        /// Money available.
        have: usize,
    },
    /// All joker slots are taken.
    #[error("Joker slots are full")]
    JokerSlotsFull,
    /// All consumable slots are taken.
    #[error("Consumable slots are full")]
    ConsumableSlotsFull,
    /// The consumable cannot be used right now.
    #[error("{0}")]
    CannotUse(&'static str),
    /// A booster pack is open; pick a card or skip it first.
    #[error("Pick a card or skip the pack first")]
    PackOpen,
    /// The action requires an open booster pack.
    #[error("No pack is open")]
    NoPackOpen,
}

/// Breakdown of what was paid out after clearing a round.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct CashOut {
    /// Reward of the blind that was cleared.
    pub blind_reward: usize,
    /// $1 for each hand that was not needed.
    pub hands_bonus: usize,
    /// $1 for every $5 held, up to [`INTEREST_CAP`] (or
    /// [`SEED_MONEY_INTEREST_CAP`]).
    pub interest: usize,
    /// $3 for each gold card held in hand.
    pub gold_cards: usize,
}

impl CashOut {
    /// Computes the payout. `money` is the money held before being paid and
    /// `interest_cap` the most interest that is paid.
    #[must_use = "Cash out must be used."]
    pub fn new(
        blind_reward: usize,
        hands_left: usize,
        gold_cards_held: usize,
        money: usize,
        interest_cap: usize,
    ) -> Self {
        Self {
            blind_reward,
            hands_bonus: hands_left,
            interest: (money / INTEREST_STEP).min(interest_cap),
            gold_cards: gold_cards_held.saturating_mul(crate::card::Enhancement::GOLD_PAYOUT),
        }
    }

    /// Total money paid out.
    #[must_use = "Total must be used."]
    pub const fn total(&self) -> usize {
        self.blind_reward
            .saturating_add(self.hands_bonus)
            .saturating_add(self.interest)
            .saturating_add(self.gold_cards)
    }
}

/// Something that can be bought in the shop.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ShopItem {
    /// A [`Joker`].
    Joker(Joker),
    /// A [`Consumable`].
    Consumable(Consumable),
}

impl ShopItem {
    /// Display name of the item.
    #[must_use = "Name must be used."]
    pub fn name(&self) -> String {
        match self {
            Self::Joker(joker) => joker.to_string(),
            Self::Consumable(consumable) => consumable.name(),
        }
    }

    /// Short description of the item's effect.
    #[must_use = "Description must be used."]
    pub fn description(&self) -> String {
        match self {
            Self::Joker(joker) => joker.description().to_owned(),
            Self::Consumable(consumable) => consumable.description(),
        }
    }

    /// Price of the item.
    pub fn cost(&self) -> Result<usize, StrumError> {
        match self {
            Self::Joker(joker) => joker.cost(),
            Self::Consumable(consumable) => Ok(consumable.cost()),
        }
    }

    /// Picks a random item. Jokers are far more common than tarots and
    /// planets.
    fn random<R: Rng + ?Sized>(rng: &mut R) -> Self {
        let roll = rng.gen_range(0..JOKER_WEIGHT + TAROT_WEIGHT + PLANET_WEIGHT);

        if roll < JOKER_WEIGHT {
            Self::Joker(*Joker::VARIANTS.choose(rng).unwrap_or(&Joker::Basic))
        } else if roll < JOKER_WEIGHT + TAROT_WEIGHT {
            Self::Consumable(Consumable::Tarot(
                *Tarot::VARIANTS.choose(rng).unwrap_or(&Tarot::Devil),
            ))
        } else {
            Self::Consumable(Consumable::Planet(
                *Planet::VARIANTS.choose(rng).unwrap_or(&Planet::Pluto),
            ))
        }
    }
}

/// How a shop is set up, which depends on the vouchers that were bought.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ShopConfig {
    /// Number of item card slots.
    pub card_slots: usize,
    /// Price of the first reroll.
    pub reroll_cost: usize,
    /// The voucher on offer, if there is one left to buy.
    pub voucher: Option<Voucher>,
}

impl Default for ShopConfig {
    #[inline]
    fn default() -> Self {
        Self {
            card_slots: CARD_SLOTS,
            reroll_cost: BASE_REROLL_COST,
            voucher: None,
        }
    }
}

/// State of a shop visit.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shop {
    /// Items on offer. Bought items leave an empty slot.
    items: Vec<Option<ShopItem>>,
    /// Number of item card slots.
    card_slots: usize,
    /// Booster packs on offer. Bought packs leave an empty slot.
    packs: Vec<Option<Pack>>,
    /// The voucher on offer, [`None`] if there is none or it was bought.
    voucher: Option<Voucher>,
    /// The pack being opened, if any.
    open_pack: Option<OpenPack>,
    /// Price of the next reroll.
    reroll_cost: usize,
    /// What was paid out when entering the shop.
    cash_out: CashOut,
    /// The round to play when leaving the shop.
    next: RoundSelection,
}

impl Shop {
    /// Stocks a new shop.
    #[must_use = "Created shop must be used."]
    pub fn new<R: Rng + ?Sized>(
        cash_out: CashOut,
        next: RoundSelection,
        config: ShopConfig,
        rng: &mut R,
    ) -> Self {
        Self {
            items: Self::stock(config.card_slots, rng),
            card_slots: config.card_slots,
            packs: (0..PACK_SLOTS).map(|_| Some(Pack::random(rng))).collect(),
            voucher: config.voucher,
            open_pack: None,
            reroll_cost: config.reroll_cost,
            cash_out,
            next,
        }
    }

    /// Rolls the card slots.
    fn stock<R: Rng + ?Sized>(slots: usize, rng: &mut R) -> Vec<Option<ShopItem>> {
        (0..slots).map(|_| Some(ShopItem::random(rng))).collect()
    }

    /// The voucher on offer; [`None`] if there is none or it was bought.
    #[must_use = "Voucher must be used."]
    #[inline]
    pub const fn voucher(&self) -> Option<Voucher> {
        self.voucher
    }

    /// Replaces the voucher on offer. Only for tests.
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_voucher(&mut self, voucher: Option<Voucher>) {
        self.voucher = voucher;
    }

    /// Takes the voucher.
    pub(crate) fn take_voucher(&mut self) -> Result<Voucher, ShopError> {
        self.voucher.take().ok_or(ShopError::NothingThere)
    }

    /// Puts the voucher back, after a purchase that could not be completed.
    pub(crate) const fn put_back_voucher(&mut self, voucher: Voucher) {
        self.voucher = Some(voucher);
    }

    /// Adds an item card slot, stocked right away.
    pub(crate) fn add_card_slot<R: Rng + ?Sized>(&mut self, rng: &mut R) {
        self.card_slots = self.card_slots.saturating_add(1);
        self.items.push(Some(ShopItem::random(rng)));
    }

    /// Items on offer; [`None`] for slots that were already bought.
    #[must_use = "Items must be used."]
    #[inline]
    pub fn items(&self) -> &[Option<ShopItem>] {
        &self.items
    }

    /// Booster packs on offer; [`None`] for slots that were already bought.
    #[must_use = "Packs must be used."]
    #[inline]
    pub fn packs(&self) -> &[Option<Pack>] {
        &self.packs
    }

    /// The pack that is currently open, if any.
    #[must_use = "Open pack must be used."]
    #[inline]
    pub const fn open_pack(&self) -> Option<&OpenPack> {
        self.open_pack.as_ref()
    }

    /// Price of the next reroll.
    #[must_use = "Cost must be used."]
    #[inline]
    pub const fn reroll_cost(&self) -> usize {
        self.reroll_cost
    }

    /// What was paid out when entering the shop.
    #[must_use = "Cash out must be used."]
    #[inline]
    pub const fn cash_out(&self) -> CashOut {
        self.cash_out
    }

    /// The round to play after leaving the shop.
    #[must_use = "Next round must be used."]
    #[inline]
    pub const fn next(&self) -> RoundSelection {
        self.next
    }

    /// Replaces the items on offer. Only for tests.
    #[cfg(test)]
    pub(crate) fn set_items(&mut self, items: Vec<Option<ShopItem>>) {
        self.items = items;
    }

    /// Replaces the packs on offer. Only for tests.
    #[cfg(any(test, feature = "test-util"))]
    pub fn set_packs(&mut self, packs: Vec<Option<Pack>>) {
        self.packs = packs;
    }

    /// Mutable access to the open pack.
    pub(crate) const fn open_pack_mut(&mut self) -> Option<&mut OpenPack> {
        self.open_pack.as_mut()
    }

    /// Takes the pack out of a slot.
    pub(crate) fn take_pack(&mut self, slot: usize) -> Result<Pack, ShopError> {
        self.packs
            .get_mut(slot)
            .and_then(Option::take)
            .ok_or(ShopError::NothingThere)
    }

    /// Puts a pack back, after a purchase that could not be completed.
    pub(crate) fn put_back_pack(&mut self, slot: usize, pack: Pack) {
        if let Some(entry) = self.packs.get_mut(slot) {
            *entry = Some(pack);
        }
    }

    /// Opens a pack, or closes the open one with [`None`].
    pub(crate) fn set_open_pack(&mut self, open_pack: Option<OpenPack>) {
        self.open_pack = open_pack;
    }

    /// Takes the item out of a slot.
    pub(crate) fn take(&mut self, slot: usize) -> Result<ShopItem, ShopError> {
        self.items
            .get_mut(slot)
            .and_then(Option::take)
            .ok_or(ShopError::NothingThere)
    }

    /// Puts an item back, after a purchase that could not be completed.
    pub(crate) fn put_back(&mut self, slot: usize, item: ShopItem) {
        if let Some(entry) = self.items.get_mut(slot) {
            *entry = Some(item);
        }
    }

    /// Makes rerolls cheaper.
    pub(crate) const fn reduce_reroll_cost(&mut self, amount: usize) {
        self.reroll_cost = self.reroll_cost.saturating_sub(amount);
    }

    /// Replaces the offer and makes the next reroll more expensive.
    pub(crate) fn reroll<R: Rng + ?Sized>(&mut self, rng: &mut R) {
        self.items = Self::stock(self.card_slots, rng);
        self.reroll_cost = self.reroll_cost.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cash_out_adds_every_source() {
        let cash_out = CashOut::new(4, 2, 1, 13, INTEREST_CAP);

        assert_eq!(cash_out.hands_bonus, 2);
        assert_eq!(cash_out.interest, 2);
        assert_eq!(cash_out.gold_cards, 3);
        assert_eq!(cash_out.total(), 4 + 2 + 2 + 3);
    }

    #[test]
    fn interest_is_capped() {
        let interest = |money| CashOut::new(0, 0, 0, money, INTEREST_CAP).interest;

        assert_eq!(interest(24), 4);
        assert_eq!(interest(25), 5);
        assert_eq!(interest(500), INTEREST_CAP);
        assert_eq!(interest(4), 0);
        assert_eq!(
            CashOut::new(0, 0, 0, 500, SEED_MONEY_INTEREST_CAP).interest,
            SEED_MONEY_INTEREST_CAP
        );
    }
}
