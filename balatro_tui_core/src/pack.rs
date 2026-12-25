//! Booster packs are sold in the shop. Opening one offers a few cards of which
//! one (or two) can be picked.
//!
//! Packs come in five kinds ([`PackKind`]) and three sizes ([`PackSize`]).

use rand::{Rng, seq::SliceRandom};
use strum::{IntoEnumIterator, VariantArray};

use crate::{
    card::{Card, Enhancement, Rank, Suit},
    consumable::{Consumable, Planet, Spectral, Tarot},
    joker::Joker,
};

/// Odds that a card from a standard pack comes enhanced, as `1 in N`.
const ENHANCED_CARD_ODDS: u32 = 5;
/// Enhancements that cards from a standard pack can have.
const ENHANCEMENTS: [Enhancement; 3] = [Enhancement::Bonus, Enhancement::Mult, Enhancement::Gold];

/// What a pack contains.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PackKind {
    /// Tarot cards.
    Arcana,
    /// Planet cards.
    Celestial,
    /// Jokers.
    Buffoon,
    /// Playing cards that are added to the deck.
    Standard,
    /// Spectral cards.
    Spectral,
}

impl PackKind {
    /// All kinds, for random picks.
    pub const ALL: [Self; 5] = [
        Self::Arcana,
        Self::Celestial,
        Self::Buffoon,
        Self::Standard,
        Self::Spectral,
    ];

    /// Name of the kind.
    #[must_use = "Name must be used."]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Arcana => "Arcana",
            Self::Celestial => "Celestial",
            Self::Buffoon => "Buffoon",
            Self::Standard => "Standard",
            Self::Spectral => "Spectral",
        }
    }

    /// What the pack offers, for descriptions.
    const fn contents(&self) -> &'static str {
        match self {
            Self::Arcana => "Tarot cards",
            Self::Celestial => "Planet cards",
            Self::Buffoon => "Jokers",
            Self::Standard => "playing cards",
            Self::Spectral => "Spectral cards",
        }
    }
}

/// How big a pack is.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PackSize {
    /// The usual pack: few cards, pick one.
    Normal,
    /// More cards to choose from, pick one.
    Jumbo,
    /// More cards to choose from, pick two.
    Mega,
}

impl PackSize {
    /// Relative odds of each size in the shop.
    const WEIGHTS: [(Self, u32); 3] = [(Self::Normal, 8), (Self::Jumbo, 4), (Self::Mega, 1)];
}

/// A booster pack.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Pack {
    /// What the pack contains.
    pub kind: PackKind,
    /// How big the pack is.
    pub size: PackSize,
}

impl Pack {
    /// Picks a random pack for the shop.
    #[must_use = "Created pack must be used."]
    pub fn random<R: Rng + ?Sized>(rng: &mut R) -> Self {
        let total = PackSize::WEIGHTS.iter().map(|(_, weight)| weight).sum::<u32>();
        let mut roll = rng.gen_range(0..total);
        let size = PackSize::WEIGHTS
            .iter()
            .find_map(|&(size, weight)| {
                if roll < weight {
                    Some(size)
                } else {
                    roll -= weight;
                    None
                }
            })
            .unwrap_or(PackSize::Normal);

        Self {
            kind: *PackKind::ALL.choose(rng).unwrap_or(&PackKind::Arcana),
            size,
        }
    }

    /// Price of the pack.
    #[must_use = "Cost must be used."]
    pub const fn cost(&self) -> usize {
        match self.size {
            PackSize::Normal => 4,
            PackSize::Jumbo => 6,
            PackSize::Mega => 8,
        }
    }

    /// Number of cards on offer when opened.
    #[must_use = "Count must be used."]
    pub const fn choices(&self) -> usize {
        match (self.kind, self.size) {
            (PackKind::Buffoon | PackKind::Spectral, PackSize::Normal) => 2,
            (PackKind::Buffoon | PackKind::Spectral, PackSize::Jumbo | PackSize::Mega) => 4,
            (_, PackSize::Normal) => 3,
            (_, PackSize::Jumbo | PackSize::Mega) => 5,
        }
    }

    /// Number of cards that can be picked.
    #[must_use = "Count must be used."]
    pub const fn picks(&self) -> usize {
        match self.size {
            PackSize::Normal | PackSize::Jumbo => 1,
            PackSize::Mega => 2,
        }
    }

    /// Display name of the pack.
    #[must_use = "Name must be used."]
    pub fn name(&self) -> String {
        match self.size {
            PackSize::Normal => format!("{} Pack", self.kind.name()),
            PackSize::Jumbo => format!("Jumbo {} Pack", self.kind.name()),
            PackSize::Mega => format!("Mega {} Pack", self.kind.name()),
        }
    }

    /// Short description of the pack.
    #[must_use = "Description must be used."]
    pub fn description(&self) -> String {
        format!(
            "Choose {} of up to {} {}",
            self.picks(),
            self.choices(),
            self.kind.contents()
        )
    }

    /// Rolls the cards offered when the pack is opened.
    pub(crate) fn roll<R: Rng + ?Sized>(&self, rng: &mut R) -> Vec<Option<PackItem>> {
        let count = self.choices();

        match self.kind {
            PackKind::Arcana => sample(Tarot::VARIANTS, count, rng)
                .into_iter()
                .map(|tarot| Some(PackItem::Consumable(Consumable::Tarot(tarot))))
                .collect(),
            PackKind::Celestial => sample(Planet::VARIANTS, count, rng)
                .into_iter()
                .map(|planet| Some(PackItem::Consumable(Consumable::Planet(planet))))
                .collect(),
            PackKind::Spectral => sample(Spectral::VARIANTS, count, rng)
                .into_iter()
                .map(|spectral| Some(PackItem::Consumable(Consumable::Spectral(spectral))))
                .collect(),
            PackKind::Buffoon => sample(Joker::VARIANTS, count, rng)
                .into_iter()
                .map(|joker| Some(PackItem::Joker(joker)))
                .collect(),
            PackKind::Standard => (0..count)
                .map(|_| {
                    let ranks = Rank::iter().collect::<Vec<_>>();
                    let suits = Suit::iter().collect::<Vec<_>>();
                    let mut card = Card::new(
                        *ranks.choose(rng).unwrap_or(&Rank::Ace),
                        *suits.choose(rng).unwrap_or(&Suit::Spade),
                    );
                    if rng.gen_range(0..ENHANCED_CARD_ODDS) == 0 {
                        card.enhancement = ENHANCEMENTS.choose(rng).copied();
                    }
                    Some(PackItem::Card(card))
                })
                .collect(),
        }
    }
}

/// Picks `count` items, without repeats for as long as there are enough
/// distinct ones.
fn sample<T: Copy, R: Rng + ?Sized>(variants: &[T], count: usize, rng: &mut R) -> Vec<T> {
    let mut picked = variants
        .choose_multiple(rng, count)
        .copied()
        .collect::<Vec<_>>();

    while picked.len() < count {
        match variants.choose(rng) {
            Some(extra) => picked.push(*extra),
            None => break,
        }
    }

    picked
}

/// A card offered by an opened pack.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum PackItem {
    /// A joker, added to the held jokers.
    Joker(Joker),
    /// A consumable: planets and most tarots take effect right away.
    Consumable(Consumable),
    /// A playing card, added to the deck.
    Card(Card),
}

impl PackItem {
    /// Display name of the card.
    #[must_use = "Name must be used."]
    pub fn name(&self) -> String {
        match self {
            Self::Joker(joker) => joker.to_string(),
            Self::Consumable(consumable) => consumable.name(),
            Self::Card(card) => format!("{}{}", card.rank.get_display(), card.suit.get_display()),
        }
    }

    /// Short description of what picking the card does.
    #[must_use = "Description must be used."]
    pub fn description(&self) -> String {
        match self {
            Self::Joker(joker) => joker.description().to_owned(),
            Self::Consumable(consumable) => consumable.description(),
            Self::Card(card) => card.enhancement.map_or_else(
                || "Added to your deck".to_owned(),
                |enhancement| format!("{}. Added to your deck", enhancement.name()),
            ),
        }
    }
}

/// A pack that has been opened and is waiting for the player to choose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OpenPack {
    /// The pack that was opened.
    pack: Pack,
    /// Cards on offer. Picked cards leave an empty slot.
    choices: Vec<Option<PackItem>>,
    /// Cards that can still be picked.
    picks_left: usize,
}

impl OpenPack {
    /// Opens a pack.
    #[must_use = "Opened pack must be used."]
    pub fn new<R: Rng + ?Sized>(pack: Pack, rng: &mut R) -> Self {
        Self {
            pack,
            choices: pack.roll(rng),
            picks_left: pack.picks(),
        }
    }

    /// The pack that was opened.
    #[must_use = "Pack must be used."]
    #[inline]
    pub const fn pack(&self) -> Pack {
        self.pack
    }

    /// Cards on offer; [`None`] for the ones already picked.
    #[must_use = "Choices must be used."]
    #[inline]
    pub fn choices(&self) -> &[Option<PackItem>] {
        &self.choices
    }

    /// Cards that can still be picked.
    #[must_use = "Count must be used."]
    #[inline]
    pub const fn picks_left(&self) -> usize {
        self.picks_left
    }

    /// Replaces the choices. Only for tests.
    #[cfg(test)]
    pub(crate) fn set_choices(&mut self, choices: Vec<Option<PackItem>>) {
        self.choices = choices;
    }

    /// Takes the card at `index` and uses up a pick.
    pub(crate) fn take(&mut self, index: usize) -> Option<PackItem> {
        let item = self.choices.get_mut(index).and_then(Option::take)?;
        self.picks_left = self.picks_left.saturating_sub(1);
        Some(item)
    }

    /// Puts a card back after a pick that could not be completed.
    pub(crate) fn put_back(&mut self, index: usize, item: PackItem) {
        if let Some(entry) = self.choices.get_mut(index) {
            *entry = Some(item);
            self.picks_left = self.picks_left.saturating_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_packs_hold_every_enhancement() {
        let mut rng = ShuffleSource::from_seed("enhancements");
        let pack = Pack {
            kind: PackKind::Standard,
            size: PackSize::Mega,
        };
        let found = (0..500)
            .flat_map(|_| pack.roll(&mut rng))
            .filter_map(|item| match item {
                Some(PackItem::Card(card)) => card.enhancement,
                _ => None,
            })
            .collect::<std::collections::HashSet<_>>();

        assert_eq!(found.len(), ENHANCEMENTS.len());
    }
    use crate::round::ShuffleSource;

    #[test]
    fn sizes_change_cost_choices_and_picks() {
        let normal = Pack { kind: PackKind::Arcana, size: PackSize::Normal };
        let jumbo = Pack { kind: PackKind::Arcana, size: PackSize::Jumbo };
        let mega = Pack { kind: PackKind::Buffoon, size: PackSize::Mega };

        assert_eq!((normal.cost(), normal.choices(), normal.picks()), (4, 3, 1));
        assert_eq!((jumbo.cost(), jumbo.choices(), jumbo.picks()), (6, 5, 1));
        assert_eq!((mega.cost(), mega.choices(), mega.picks()), (8, 4, 2));
    }

    #[test]
    fn every_pack_rolls_the_right_kind_and_amount_of_cards() {
        let mut rng = ShuffleSource::from_seed("packs");

        for kind in PackKind::ALL {
            for size in [PackSize::Normal, PackSize::Jumbo, PackSize::Mega] {
                let pack = Pack { kind, size };
                let choices = pack.roll(&mut rng);

                assert_eq!(choices.len(), pack.choices(), "{}", pack.name());
                assert!(choices.iter().all(|choice| match (kind, choice) {
                    (PackKind::Arcana, Some(PackItem::Consumable(Consumable::Tarot(_))))
                    | (PackKind::Celestial, Some(PackItem::Consumable(Consumable::Planet(_))))
                    | (PackKind::Spectral, Some(PackItem::Consumable(Consumable::Spectral(_))))
                    | (PackKind::Buffoon, Some(PackItem::Joker(_)))
                    | (PackKind::Standard, Some(PackItem::Card(_))) => true,
                    _ => false,
                }));
            }
        }
    }

    #[test]
    fn planets_in_a_pack_do_not_repeat() {
        let mut rng = ShuffleSource::from_seed("unique");
        let pack = Pack { kind: PackKind::Celestial, size: PackSize::Jumbo };

        let names = pack
            .roll(&mut rng)
            .into_iter()
            .flatten()
            .map(|item| item.name())
            .collect::<std::collections::HashSet<_>>();

        assert_eq!(names.len(), 5);
    }

    #[test]
    fn picking_uses_up_picks_and_leaves_an_empty_slot() {
        let mut rng = ShuffleSource::from_seed("pick");
        let mut open = OpenPack::new(Pack { kind: PackKind::Buffoon, size: PackSize::Mega }, &mut rng);
        assert_eq!(open.picks_left(), 2);

        let item = open.take(1).unwrap();
        assert_eq!(open.picks_left(), 1);
        assert_eq!(open.choices()[1], None);
        assert!(open.take(1).is_none(), "already taken");

        open.put_back(1, item);
        assert_eq!(open.picks_left(), 2);
        assert_eq!(open.choices()[1], Some(item));
    }

    #[test]
    fn random_packs_have_all_sizes_over_time() {
        let mut rng = ShuffleSource::from_seed("sizes");
        let sizes = (0..500)
            .map(|_| Pack::random(&mut rng).size)
            .collect::<std::collections::HashSet<_>>();

        assert_eq!(sizes.len(), 3);
    }

    #[test]
    fn playing_cards_are_named_by_rank_letter_and_suit() {
        let card = Card::new(Rank::Jack, Suit::Heart);

        assert_eq!(PackItem::Card(card).name(), "J\u{2665}");
    }
}
