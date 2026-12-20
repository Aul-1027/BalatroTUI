//! Jokers are permanent modifiers that are bought in the shop and add chips or
//! multiplier to every scored hand.
//!
//! A run can hold up to [`MAX_JOKERS`] jokers at a time. Jokers are applied
//! from left to right on top of the hand's own chips and multiplier: each one
//! adds chips, adds multiplier and then multiplies the multiplier (see
//! [`JokerBonus::apply()`]).

use strum::{Display, EnumCount, EnumIter, EnumProperty, VariantArray};

use crate::{enum_property_ext::EnumPropertyExt, error::StrumError};

/// Maximum number of jokers that can be held at once.
pub const MAX_JOKERS: usize = 5;

/// What a played hand contains, regardless of which hand was scored. For
/// example, a full house contains a pair and three of a kind.
///
/// Card counts only include scored cards that are not debuffed.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct HandContents {
    /// At least two cards of the same rank.
    pub pair: bool,
    /// At least two different pairs.
    pub two_pair: bool,
    /// At least three cards of the same rank.
    pub three_of_a_kind: bool,
    /// At least four cards of the same rank.
    pub four_of_a_kind: bool,
    /// Five cards of the same suit.
    pub flush: bool,
    /// Five cards in a row.
    pub straight: bool,
    /// Number of cards that were played (scoring or not).
    pub cards_played: usize,
    /// Number of jokers held.
    pub jokers_held: usize,
    /// Scored face cards.
    pub face_cards: usize,
    /// Scored diamonds.
    pub diamonds: usize,
    /// Scored hearts.
    pub hearts: usize,
    /// Scored spades.
    pub spades: usize,
    /// Scored clubs.
    pub clubs: usize,
}

/// What a joker adds to a hand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JokerBonus {
    /// Chips added.
    pub chips: usize,
    /// Multiplier added.
    pub mult: usize,
    /// Factor the multiplier is multiplied by afterwards. `1` for none.
    pub x_mult: usize,
}

impl JokerBonus {
    /// The bonus of a joker that does not apply.
    pub const NONE: Self = Self {
        chips: 0,
        mult: 0,
        x_mult: 1,
    };

    /// Whether the joker adds anything.
    #[must_use = "Result must be used."]
    pub const fn is_active(&self) -> bool {
        self.chips > 0 || self.mult > 0 || self.x_mult > 1
    }

    /// Applies the bonus to running totals of chips and multiplier.
    #[must_use = "Totals must be used."]
    pub const fn apply(&self, chips: usize, mult: usize) -> (usize, usize) {
        (
            chips.saturating_add(self.chips),
            mult.saturating_add(self.mult).saturating_mul(self.x_mult),
        )
    }

    const fn chips(chips: usize) -> Self {
        Self {
            chips,
            ..Self::NONE
        }
    }

    const fn mult(mult: usize) -> Self {
        Self {
            mult,
            ..Self::NONE
        }
    }

    const fn times(x_mult: usize) -> Self {
        Self {
            x_mult,
            ..Self::NONE
        }
    }
}

/// A joker and the bonus it gives.
#[derive(
    Clone, Copy, Debug, Display, EnumCount, EnumIter, EnumProperty, Eq, Hash, PartialEq, VariantArray,
)]
pub enum Joker {
    /// A basic joker that always gives bonus multiplier.
    #[strum(serialize = "Joker", props(cost = 2, description = "+4 Mult"))]
    Basic,
    /// Gives multiplier when the hand contains a pair.
    #[strum(
        serialize = "Jolly Joker",
        props(cost = 3, description = "+8 Mult if hand contains a Pair")
    )]
    Jolly,
    /// Gives multiplier when the hand contains three of a kind.
    #[strum(
        serialize = "Zany Joker",
        props(cost = 4, description = "+12 Mult if hand contains Three of a Kind")
    )]
    Zany,
    /// Gives multiplier when the hand contains two pair.
    #[strum(
        serialize = "Mad Joker",
        props(cost = 4, description = "+10 Mult if hand contains Two Pair")
    )]
    Mad,
    /// Gives multiplier when the hand contains a straight.
    #[strum(
        serialize = "Crazy Joker",
        props(cost = 4, description = "+12 Mult if hand contains a Straight")
    )]
    Crazy,
    /// Gives multiplier when the hand contains a flush.
    #[strum(
        serialize = "Droll Joker",
        props(cost = 4, description = "+10 Mult if hand contains a Flush")
    )]
    Droll,
    /// Gives chips when the hand contains a pair.
    #[strum(
        serialize = "Sly Joker",
        props(cost = 3, description = "+50 Chips if hand contains a Pair")
    )]
    Sly,
    /// Gives chips when the hand contains a flush.
    #[strum(
        serialize = "Crafty Joker",
        props(cost = 4, description = "+80 Chips if hand contains a Flush")
    )]
    Crafty,
    /// Gives chips when the hand contains a straight.
    #[strum(
        serialize = "Devious Joker",
        props(cost = 4, description = "+100 Chips if hand contains a Straight")
    )]
    Devious,
    /// Gives multiplier for each scored diamond.
    #[strum(
        serialize = "Greedy Joker",
        props(cost = 5, description = "Scored Diamond cards give +3 Mult")
    )]
    Greedy,
    /// Gives multiplier for each scored heart.
    #[strum(
        serialize = "Lusty Joker",
        props(cost = 5, description = "Scored Heart cards give +3 Mult")
    )]
    Lusty,
    /// Gives multiplier for each scored spade.
    #[strum(
        serialize = "Wrathful Joker",
        props(cost = 5, description = "Scored Spade cards give +3 Mult")
    )]
    Wrathful,
    /// Gives multiplier for each scored club.
    #[strum(
        serialize = "Gluttonous Joker",
        props(cost = 5, description = "Scored Club cards give +3 Mult")
    )]
    Gluttonous,
    /// Gives a lot of multiplier for small hands.
    #[strum(
        serialize = "Half Joker",
        props(cost = 5, description = "+20 Mult if played hand has 3 or fewer cards")
    )]
    Half,
    /// Gives multiplier for each joker held.
    #[strum(
        serialize = "Abstract Joker",
        props(cost = 4, description = "+3 Mult for each Joker owned")
    )]
    Abstract,
    /// Gives chips for each scored face card.
    #[strum(
        serialize = "Scary Face",
        props(cost = 4, description = "Scored face cards give +30 Chips")
    )]
    ScaryFace,
    /// Multiplies the multiplier when the hand contains a pair.
    #[strum(
        serialize = "The Duo",
        props(cost = 8, description = "X2 Mult if hand contains a Pair")
    )]
    Duo,
    /// Multiplies the multiplier when the hand contains three of a kind.
    #[strum(
        serialize = "The Trio",
        props(cost = 8, description = "X3 Mult if hand contains Three of a Kind")
    )]
    Trio,
    /// Multiplies the multiplier when the hand contains four of a kind.
    #[strum(
        serialize = "The Family",
        props(cost = 8, description = "X4 Mult if hand contains Four of a Kind")
    )]
    Family,
    /// Multiplies the multiplier when the hand contains a straight.
    #[strum(
        serialize = "The Order",
        props(cost = 8, description = "X3 Mult if hand contains a Straight")
    )]
    Order,
    /// Multiplies the multiplier when the hand contains a flush.
    #[strum(
        serialize = "The Tribe",
        props(cost = 8, description = "X2 Mult if hand contains a Flush")
    )]
    Tribe,
}

impl Joker {
    /// Price of the joker in the shop.
    pub fn cost(&self) -> Result<usize, StrumError> {
        self.get_int_property("cost")
    }

    /// Money received for selling the joker: half of its price (rounded down),
    /// but at least `1`.
    pub fn sell_value(&self) -> usize {
        self.cost().map_or(1, |cost| (cost / 2).max(1))
    }

    /// Short description of the joker's effect.
    pub fn description(&self) -> &'static str {
        self.get_str("description").unwrap_or_default()
    }

    /// What this joker adds to a hand.
    #[must_use = "Bonus must be used."]
    pub const fn bonus(&self, contents: &HandContents) -> JokerBonus {
        match self {
            Self::Basic => JokerBonus::mult(4),
            Self::Jolly if contents.pair => JokerBonus::mult(8),
            Self::Zany if contents.three_of_a_kind => JokerBonus::mult(12),
            Self::Mad if contents.two_pair => JokerBonus::mult(10),
            Self::Crazy if contents.straight => JokerBonus::mult(12),
            Self::Droll if contents.flush => JokerBonus::mult(10),
            Self::Sly if contents.pair => JokerBonus::chips(50),
            Self::Crafty if contents.flush => JokerBonus::chips(80),
            Self::Devious if contents.straight => JokerBonus::chips(100),
            Self::Greedy => JokerBonus::mult(contents.diamonds.saturating_mul(3)),
            Self::Lusty => JokerBonus::mult(contents.hearts.saturating_mul(3)),
            Self::Wrathful => JokerBonus::mult(contents.spades.saturating_mul(3)),
            Self::Gluttonous => JokerBonus::mult(contents.clubs.saturating_mul(3)),
            Self::Half if contents.cards_played <= 3 => JokerBonus::mult(20),
            Self::Abstract => JokerBonus::mult(contents.jokers_held.saturating_mul(3)),
            Self::ScaryFace => JokerBonus::chips(contents.face_cards.saturating_mul(30)),
            Self::Duo if contents.pair => JokerBonus::times(2),
            Self::Trio if contents.three_of_a_kind => JokerBonus::times(3),
            Self::Family if contents.four_of_a_kind => JokerBonus::times(4),
            Self::Order if contents.straight => JokerBonus::times(3),
            Self::Tribe if contents.flush => JokerBonus::times(2),
            Self::Jolly
            | Self::Zany
            | Self::Mad
            | Self::Crazy
            | Self::Droll
            | Self::Sly
            | Self::Crafty
            | Self::Devious
            | Self::Half
            | Self::Duo
            | Self::Trio
            | Self::Family
            | Self::Order
            | Self::Tribe => JokerBonus::NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_joker_has_cost_and_description() {
        for joker in Joker::VARIANTS {
            assert!(joker.cost().unwrap() > 0, "{joker}");
            assert!(!joker.description().is_empty(), "{joker}");
        }
    }

    #[test]
    fn sell_value_is_half_the_cost_but_at_least_one() {
        assert_eq!(Joker::Basic.sell_value(), 1);
        assert_eq!(Joker::Jolly.sell_value(), 1);
        assert_eq!(Joker::Zany.sell_value(), 2);
        assert_eq!(Joker::Duo.sell_value(), 4);
    }

    #[test]
    fn bonuses_depend_on_hand_contents() {
        let nothing = HandContents::default();
        let pair = HandContents {
            pair: true,
            ..HandContents::default()
        };

        assert_eq!(Joker::Basic.bonus(&nothing), JokerBonus::mult(4));
        assert_eq!(Joker::Jolly.bonus(&nothing), JokerBonus::NONE);
        assert_eq!(Joker::Jolly.bonus(&pair), JokerBonus::mult(8));
        assert_eq!(Joker::Sly.bonus(&pair), JokerBonus::chips(50));
        assert_eq!(Joker::Crafty.bonus(&pair), JokerBonus::NONE);
        assert_eq!(Joker::Duo.bonus(&pair), JokerBonus::times(2));
        assert_eq!(Joker::Duo.bonus(&nothing), JokerBonus::NONE);
    }

    #[test]
    fn counting_jokers_scale_with_what_was_scored() {
        let contents = HandContents {
            diamonds: 2,
            hearts: 0,
            face_cards: 3,
            jokers_held: 4,
            cards_played: 2,
            ..HandContents::default()
        };

        assert_eq!(Joker::Greedy.bonus(&contents), JokerBonus::mult(6));
        assert!(!Joker::Lusty.bonus(&contents).is_active());
        assert_eq!(Joker::ScaryFace.bonus(&contents), JokerBonus::chips(90));
        assert_eq!(Joker::Abstract.bonus(&contents), JokerBonus::mult(12));
        assert_eq!(Joker::Half.bonus(&contents), JokerBonus::mult(20));
        assert!(
            !Joker::Half
                .bonus(&HandContents {
                    cards_played: 4,
                    ..contents
                })
                .is_active()
        );
    }

    #[test]
    fn bonuses_apply_in_order_adding_before_multiplying() {
        let add = JokerBonus::mult(4);
        let times = JokerBonus::times(2);

        // (2 + 4) * 1, then 6 * 2.
        let (chips, mult) = add.apply(10, 2);
        assert_eq!((chips, mult), (10, 6));
        assert_eq!(times.apply(chips, mult), (10, 12));
        // Multiplying first and adding second gives a different result.
        let (chips, mult) = times.apply(10, 2);
        assert_eq!(add.apply(chips, mult), (10, 8));
        assert_eq!(JokerBonus::chips(30).apply(10, 2), (40, 2));
    }
}
