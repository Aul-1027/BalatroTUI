//! Consumables are single-use cards, kept in consumable slots until used.
//!
//! [`Planet`] cards level up a poker hand, [`Tarot`] cards have a variety of
//! effects such as turning a card into a gold card and [`Spectral`] cards have
//! powerful effects that come at a price.

use std::ops::RangeInclusive;

use strum::{Display, EnumCount, EnumIter, VariantArray};

use crate::scorer::ScoringHand;

/// Maximum number of consumables that can be held at once.
pub const MAX_CONSUMABLES: usize = 2;

/// Planet cards level up the poker hand they are named for.
#[derive(
    Clone, Copy, Debug, Display, EnumCount, EnumIter, Eq, Hash, PartialEq, VariantArray,
)]
pub enum Planet {
    /// Levels up [`ScoringHand::HighCard`].
    Pluto,
    /// Levels up [`ScoringHand::Pair`].
    Mercury,
    /// Levels up [`ScoringHand::TwoPair`].
    Uranus,
    /// Levels up [`ScoringHand::ThreeOfAKind`].
    Venus,
    /// Levels up [`ScoringHand::Straight`].
    Saturn,
    /// Levels up [`ScoringHand::Flush`].
    Jupiter,
    /// Levels up [`ScoringHand::FullHouse`].
    Earth,
    /// Levels up [`ScoringHand::FourOfAKind`].
    Mars,
    /// Levels up [`ScoringHand::StraightFlush`] (and so royal flushes).
    Neptune,
}

impl Planet {
    /// The planet that levels up the given hand. The secret hands have none.
    #[must_use = "Planet must be used."]
    pub const fn for_hand(hand: ScoringHand) -> Option<Self> {
        match hand {
            ScoringHand::HighCard => Some(Self::Pluto),
            ScoringHand::Pair => Some(Self::Mercury),
            ScoringHand::TwoPair => Some(Self::Uranus),
            ScoringHand::ThreeOfAKind => Some(Self::Venus),
            ScoringHand::Straight => Some(Self::Saturn),
            ScoringHand::Flush => Some(Self::Jupiter),
            ScoringHand::FullHouse => Some(Self::Earth),
            ScoringHand::FourOfAKind => Some(Self::Mars),
            ScoringHand::StraightFlush | ScoringHand::RoyalFlush => Some(Self::Neptune),
            ScoringHand::FiveOfAKind | ScoringHand::FlushHouse | ScoringHand::FlushFive => None,
        }
    }

    /// Price of a planet card in the shop.
    pub const COST: usize = 3;

    /// The poker hand that this planet levels up.
    #[must_use = "Scoring hand must be used."]
    pub const fn scoring_hand(&self) -> ScoringHand {
        match self {
            Self::Pluto => ScoringHand::HighCard,
            Self::Mercury => ScoringHand::Pair,
            Self::Uranus => ScoringHand::TwoPair,
            Self::Venus => ScoringHand::ThreeOfAKind,
            Self::Saturn => ScoringHand::Straight,
            Self::Jupiter => ScoringHand::Flush,
            Self::Earth => ScoringHand::FullHouse,
            Self::Mars => ScoringHand::FourOfAKind,
            Self::Neptune => ScoringHand::StraightFlush,
        }
    }
}

/// Tarot cards, each with a unique one-off effect.
#[derive(
    Clone, Copy, Debug, Display, EnumCount, EnumIter, Eq, Hash, PartialEq, VariantArray,
)]
pub enum Tarot {
    /// Turns one selected card in hand into a gold card.
    #[strum(serialize = "The Devil")]
    Devil,
    /// Doubles money, up to an extra $20.
    #[strum(serialize = "The Hermit")]
    Hermit,
    /// Gives the total sell value of all held jokers, up to $50.
    Temperance,
    /// Raises the rank of up to 2 selected cards by 1.
    Strength,
    /// Destroys up to 2 selected cards.
    #[strum(serialize = "The Hanged Man")]
    HangedMan,
    /// Turns up to 3 selected cards into diamonds.
    #[strum(serialize = "The Star")]
    Star,
    /// Turns up to 3 selected cards into clubs.
    #[strum(serialize = "The Moon")]
    Moon,
    /// Turns up to 3 selected cards into hearts.
    #[strum(serialize = "The Sun")]
    Sun,
    /// Turns up to 3 selected cards into spades.
    #[strum(serialize = "The World")]
    World,
    /// Turns up to 2 selected cards into bonus cards.
    #[strum(serialize = "The Hierophant")]
    Hierophant,
    /// Turns up to 2 selected cards into mult cards.
    #[strum(serialize = "The Empress")]
    Empress,
    /// Levels up 2 random poker hands.
    #[strum(serialize = "The High Priestess")]
    HighPriestess,
    /// Creates up to 2 random tarot cards.
    #[strum(serialize = "The Emperor")]
    Emperor,
    /// Creates a random joker.
    Judgement,
    /// Turns the left one of 2 selected cards into a copy of the right one.
    Death,
}

impl Tarot {
    /// Price of a tarot card in the shop.
    pub const COST: usize = 3;
    /// Most money that [`Tarot::Hermit`] adds.
    pub const HERMIT_LIMIT: usize = 20;
    /// Most money that [`Tarot::Temperance`] adds.
    pub const TEMPERANCE_LIMIT: usize = 50;
}

/// Spectral cards: powerful effects that come with a price.
#[derive(
    Clone, Copy, Debug, Display, EnumCount, EnumIter, Eq, Hash, PartialEq, VariantArray,
)]
pub enum Spectral {
    /// Levels up every poker hand.
    #[strum(serialize = "Black Hole")]
    BlackHole,
    /// Destroys up to 5 random cards in hand and gives $20.
    Immolate,
    /// Copies a random joker and destroys all the others.
    Ankh,
    /// Creates a random joker, but sets money to $0.
    Wraith,
    /// Adds a gold seal to 1 selected card.
    Talisman,
    /// Adds a red seal to 1 selected card.
    #[strum(serialize = "Deja Vu")]
    DejaVu,
    /// Adds a blue seal to 1 selected card.
    Trance,
    /// Adds a purple seal to 1 selected card.
    Medium,
}

impl Spectral {
    /// Price of a spectral card.
    pub const COST: usize = 4;
    /// Most cards that [`Spectral::Immolate`] destroys.
    pub const IMMOLATE_CARDS: usize = 5;
    /// Money that [`Spectral::Immolate`] gives.
    pub const IMMOLATE_PAYOUT: usize = 20;
}

/// Any consumable card.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Consumable {
    /// A [`Planet`] card.
    Planet(Planet),
    /// A [`Tarot`] card.
    Tarot(Tarot),
    /// A [`Spectral`] card.
    Spectral(Spectral),
}

impl Consumable {
    /// Display name of the card.
    #[must_use = "Name must be used."]
    pub fn name(&self) -> String {
        match self {
            Self::Planet(planet) => planet.to_string(),
            Self::Tarot(tarot) => tarot.to_string(),
            Self::Spectral(spectral) => spectral.to_string(),
        }
    }

    /// Short description of the card's effect.
    #[must_use = "Description must be used."]
    #[expect(
        clippy::too_many_lines,
        reason = "One short description per card."
    )]
    pub fn description(&self) -> String {
        match self {
            Self::Planet(planet) => format!("Level up {}", planet.scoring_hand()),
            Self::Tarot(Tarot::Devil) => "Turn 1 selected card into a Gold Card".to_owned(),
            Self::Tarot(Tarot::Hermit) => {
                format!("Double your money (max +${})", Tarot::HERMIT_LIMIT)
            }
            Self::Tarot(Tarot::Temperance) => format!(
                "Gain the sell value of all Jokers (max ${})",
                Tarot::TEMPERANCE_LIMIT
            ),
            Self::Tarot(Tarot::Strength) => "Raise the rank of up to 2 selected cards by 1".to_owned(),
            Self::Tarot(Tarot::HangedMan) => "Destroy up to 2 selected cards".to_owned(),
            Self::Tarot(Tarot::Star) => "Turn up to 3 selected cards into Diamonds".to_owned(),
            Self::Tarot(Tarot::Moon) => "Turn up to 3 selected cards into Clubs".to_owned(),
            Self::Tarot(Tarot::Sun) => "Turn up to 3 selected cards into Hearts".to_owned(),
            Self::Tarot(Tarot::World) => "Turn up to 3 selected cards into Spades".to_owned(),
            Self::Tarot(Tarot::Hierophant) => {
                "Turn up to 2 selected cards into Bonus Cards (+30 Chips)".to_owned()
            }
            Self::Tarot(Tarot::Empress) => {
                "Turn up to 2 selected cards into Mult Cards (+4 Mult)".to_owned()
            }
            Self::Tarot(Tarot::HighPriestess) => "Level up 2 random poker hands".to_owned(),
            Self::Tarot(Tarot::Emperor) => "Create up to 2 random Tarot cards".to_owned(),
            Self::Tarot(Tarot::Judgement) => "Create a random Joker".to_owned(),
            Self::Tarot(Tarot::Death) => {
                "Select 2 cards: the left one becomes a copy of the right one".to_owned()
            }
            Self::Spectral(Spectral::BlackHole) => "Level up every poker hand".to_owned(),
            Self::Spectral(Spectral::Immolate) => format!(
                "Destroy up to {} random cards in hand, gain ${}",
                Spectral::IMMOLATE_CARDS,
                Spectral::IMMOLATE_PAYOUT
            ),
            Self::Spectral(Spectral::Ankh) => {
                "Copy a random Joker, destroy all other Jokers".to_owned()
            }
            Self::Spectral(Spectral::Wraith) => {
                "Create a random Joker, set money to $0".to_owned()
            }
            Self::Spectral(Spectral::Talisman) => "Add a Gold Seal to 1 selected card".to_owned(),
            Self::Spectral(Spectral::DejaVu) => "Add a Red Seal to 1 selected card".to_owned(),
            Self::Spectral(Spectral::Trance) => "Add a Blue Seal to 1 selected card".to_owned(),
            Self::Spectral(Spectral::Medium) => "Add a Purple Seal to 1 selected card".to_owned(),
        }
    }

    /// How many cards in hand the consumable needs to be used on, if it acts
    /// on cards. Such consumables can only be used during a round.
    #[must_use = "Range must be used."]
    pub const fn targets(&self) -> Option<RangeInclusive<usize>> {
        match self {
            Self::Tarot(Tarot::Devil)
            | Self::Spectral(
                Spectral::Talisman | Spectral::DejaVu | Spectral::Trance | Spectral::Medium,
            ) => Some(1..=1),
            Self::Tarot(Tarot::Strength | Tarot::Hierophant | Tarot::Empress | Tarot::HangedMan) => {
                Some(1..=2)
            }
            Self::Tarot(Tarot::Star | Tarot::Moon | Tarot::Sun | Tarot::World) => Some(1..=3),
            Self::Tarot(Tarot::Death) => Some(2..=2),
            Self::Spectral(Spectral::Immolate)
            | Self::Planet(_)
            | Self::Tarot(
                Tarot::Hermit
                | Tarot::Temperance
                | Tarot::HighPriestess
                | Tarot::Emperor
                | Tarot::Judgement,
            )
            | Self::Spectral(Spectral::BlackHole | Spectral::Ankh | Spectral::Wraith) => None,
        }
    }

    /// Whether the card can only be used during a round: it needs cards in
    /// hand, either picked by the player or at random.
    #[must_use = "Result must be used."]
    pub const fn needs_round(&self) -> bool {
        self.targets().is_some() || matches!(self, Self::Spectral(Spectral::Immolate))
    }

    /// Price of the card in the shop.
    #[must_use = "Cost must be used."]
    pub const fn cost(&self) -> usize {
        match self {
            Self::Planet(_) => Planet::COST,
            Self::Tarot(_) => Tarot::COST,
            Self::Spectral(_) => Spectral::COST,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn planets_level_distinct_hands() {
        let hands = Planet::VARIANTS
            .iter()
            .map(Planet::scoring_hand)
            .collect::<HashSet<_>>();

        assert_eq!(hands.len(), Planet::VARIANTS.len());
    }

    #[test]
    fn descriptions_mention_their_effect() {
        assert_eq!(
            Consumable::Planet(Planet::Mercury).description(),
            "Level up Pair"
        );
        assert!(Consumable::Tarot(Tarot::Devil).description().contains("Gold"));
    }

    #[test]
    fn every_consumable_has_a_description_and_cost() {
        let all = Planet::VARIANTS
            .iter()
            .map(|planet| Consumable::Planet(*planet))
            .chain(Tarot::VARIANTS.iter().map(|tarot| Consumable::Tarot(*tarot)))
            .chain(
                Spectral::VARIANTS
                    .iter()
                    .map(|spectral| Consumable::Spectral(*spectral)),
            );

        for consumable in all {
            assert!(!consumable.description().is_empty(), "{}", consumable.name());
            assert!(consumable.cost() > 0);
        }
    }

    #[test]
    fn only_some_consumables_need_cards_in_hand() {
        let devil = Consumable::Tarot(Tarot::Devil);
        let death = Consumable::Tarot(Tarot::Death);

        assert_eq!(devil.targets(), Some(1..=1));
        assert_eq!(death.targets(), Some(2..=2));
        assert!(devil.needs_round());
        assert!(Consumable::Spectral(Spectral::Immolate).needs_round());
        assert!(!Consumable::Spectral(Spectral::Immolate).targets().is_some());
        assert!(!Consumable::Planet(Planet::Pluto).needs_round());
        assert!(!Consumable::Tarot(Tarot::Hermit).needs_round());
    }

    #[test]
    fn every_planet_is_found_from_its_hand() {
        for planet in Planet::VARIANTS {
            assert_eq!(Planet::for_hand(planet.scoring_hand()), Some(*planet));
        }
        assert_eq!(Planet::for_hand(ScoringHand::RoyalFlush), Some(Planet::Neptune));
        assert_eq!(Planet::for_hand(ScoringHand::FlushFive), None);
    }
}
