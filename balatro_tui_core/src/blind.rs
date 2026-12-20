//! This module contains the implementation of different blind types and their
//! variants.
//!
//! The [`Blind`] enum is the entrypoint, data carrier and defines property
//! access methods.

use std::num::NonZeroUsize;

use strum::{
    Display as EnumDisplay, EnumCount, EnumIter, EnumProperty, EnumString, IntoStaticStr,
    VariantArray,
};

use crate::{
    enum_property_ext::EnumPropertyExt,
    error::{ScorerError, StrumError},
};

/// Blind type can be either small blind, big blind or boss blind.
///
/// Within boss blind, the boss can be one of the valid [`Bosses`].
///
/// A blind type has associated `score_multiplier`, `color` and `reward`
/// properties that can be fetched using [`EnumProperty::get_str()`].
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    EnumDisplay,
    EnumCount,
    EnumProperty,
    Eq,
    Hash,
    IntoStaticStr,
    Ord,
    PartialEq,
    PartialOrd,
)]
#[repr(usize)]
pub enum Blind {
    /// The default blind, small blind is the first blind faced in the run. It
    /// is an optional blind and can be skipped.
    #[default]
    #[strum(
        serialize = "Small Blind",
        props(score_multiplier = 2, color = "blue", reward = 3)
    )]
    Small,
    /// The big blind is the second blind faced in the run. It is an optional
    /// blind and can be skipped.
    #[strum(
        serialize = "Big Blind",
        props(score_multiplier = 3, color = "green", reward = 4)
    )]
    Big,
    /// The boss blind is required to be played. Associated is one of the
    /// [`Bosses`] that has a special power.
    #[strum(
        serialize = "Boss Blind",
        props(score_multiplier = 4, color = "red", reward = 5)
    )]
    Boss(Bosses),
}

/// Bosses are different blinds that can be randomly show up during a run as
/// boss blind. Each boss has a unique associated power that plays out during
/// the boss blind round.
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
    VariantArray,
)]
#[strum(prefix = "The ")]
pub enum Bosses {
    /// Discards 2 random cards from your hand, after each hand played
    #[strum(props(description = "Discards 2 random cards from your hand, after each hand played"))]
    Hook,
    /// Playing your most played hand this run sets money to $0
    #[strum(props(description = "Playing your most played hand this run sets money to $0"))]
    Ox,
    /// First hand is drawn face down
    #[strum(props(description = "First hand is drawn face down"))]
    House,
    /// Extra large blind (2x base target)
    #[strum(props(description = "Extra large blind (2x base target)"))]
    Wall,
    /// 1 in 7 cards get drawn face-down throughout the round
    #[strum(props(description = "1 in 7 cards get drawn face-down throughout the round"))]
    Wheel,
    ///  Decreases the level of Hand you play by 1 (hand levels can go to Level
    /// 1, and are permanently reduced before scoring)
    #[strum(props(description = "Decreases the level of Hand you play by 1"))]
    Arm,
    /// All Club cards are debuffed
    #[strum(props(description = "All Club cards are debuffed"))]
    Club,
    /// Cards are drawn face down after each hand played
    #[strum(props(description = "Cards are drawn face down after each hand played"))]
    Fish,
    /// Must play 5 cards (they do not need to be scoring)
    #[strum(props(description = "Must play 5 cards (they do not need to be scoring)"))]
    Psychic,
    /// All Spade cards are debuffed
    #[strum(props(description = "All Spade cards are debuffed"))]
    Goad,
    /// Start with 0 discards
    #[strum(props(description = "Start with 0 discards"))]
    Water,
    /// All Diamond cards are debuffed
    #[strum(props(description = "All Diamond cards are debuffed"))]
    Window,
    /// -1 Hand Size
    #[strum(props(description = "-1 Hand Size"))]
    Manacle,
    /// Every hand played this round must be of a different type and not
    /// previously played this round
    #[strum(props(description = "Every hand played this round must be of a different type"))]
    Eye,
    /// Only one hand type can be played this round
    #[strum(props(description = "Only one hand type can be played this round"))]
    Mouth,
    /// All face cards are debuffed
    #[strum(props(description = "All face cards are debuffed"))]
    Plant,
    /// After playing a hand or discarding cards, you always draw 3 cards (hand
    /// size is ignored)
    #[strum(props(description = "After playing a hand or discarding cards, you always draw 3 cards"))]
    Serpent,
    /// Cards played previously this Ante (during Small and Big Blinds) are
    /// debuffed
    #[strum(props(description = "Cards played previously this Ante are debuffed"))]
    Pillar,
    /// Play only 1 hand (0.5x base target)
    #[strum(props(description = "Play only 1 hand (0.5x base target)"))]
    Needle,
    /// All Heart cards are debuffed
    #[strum(props(description = "All Heart cards are debuffed"))]
    Head,
    /// Lose $1 per card played
    #[strum(props(description = "Lose $1 per card played"))]
    Tooth,
    /// The base Chips and Multiplier for playing a poker hand are halved this
    /// round
    #[strum(props(description = "The base Chips and Multiplier for playing a poker hand are halved"))]
    Flint,
    /// All face cards are drawn face down
    #[strum(props(description = "All face cards are drawn face down"))]
    Mark,
}

/// Base amounts (in hundreds of chips) for antes `1` through `8`.
const BLIND_BASE_AMOUNTS: [usize; 8] = [3, 8, 20, 50, 110, 200, 350, 500];

/// Last ante that is part of a standard (non-endless) run.
pub const FINAL_ANTE: usize = BLIND_BASE_AMOUNTS.len();

/// Returns the base amount (in hundreds of chips) for an ante.
///
/// Antes up to [`FINAL_ANTE`] use a fixed table. Beyond that (endless mode) the
/// amount follows the same super-linear curve as the original game, rounded
/// to two significant digits. The curve outgrows [`usize`] within a few antes,
/// at which point the amount saturates at [`usize::MAX`].
fn base_amount(ante: NonZeroUsize) -> usize {
    if let Some(amount) = BLIND_BASE_AMOUNTS.get(ante.get().saturating_sub(1)) {
        return *amount;
    }

    let last = f64::from(u32::try_from(BLIND_BASE_AMOUNTS[FINAL_ANTE - 1]).unwrap_or(u32::MAX));
    let steps = f64::from(u32::try_from(ante.get().saturating_sub(FINAL_ANTE)).unwrap_or(u32::MAX));
    let exponent = 0.2_f64.mul_add(steps, 1.0);
    let amount = (last * (1.6 + (0.75 * steps).powf(exponent)).powf(steps)).floor();

    if !amount.is_finite() || amount >= 1e18 {
        return usize::MAX;
    }

    // Round down to two significant digits.
    let magnitude = 10_f64.powf((amount.log10().floor() - 1.0).max(0.0));
    let rounded = amount - amount % magnitude;

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Intended: value is finite, non-negative and bounded above."
    )]
    {
        rounded as usize
    }
}

impl Blind {
    /// Returns the target score required to cross the round with this blind.
    ///
    /// Antes beyond [`FINAL_ANTE`] are computed for endless mode. The target
    /// saturates at [`usize::MAX`] once it no longer fits.
    #[inline]
    pub fn get_target_score(&self, ante: NonZeroUsize) -> Result<usize, ScorerError> {
        let blind_multiple = self.get_int_property("score_multiplier")?;

        let chips_multiplier: usize = 25;

        let boss_blind_multiplier = if let &Self::Boss(boss) = self {
            if boss == Bosses::Wall {
                4
            } else if boss == Bosses::Needle {
                1
            } else {
                2
            }
        } else {
            2
        };

        Ok(chips_multiplier
            .saturating_mul(blind_multiple)
            .saturating_mul(boss_blind_multiplier)
            .saturating_mul(base_amount(ante)))
    }

    /// Returns the description of the blind's power, if it has one.
    #[inline]
    pub fn get_description(&self) -> Option<&'static str> {
        match self {
            Self::Boss(boss) => boss.get_str("description"),
            Self::Small | Self::Big => None,
        }
    }

    /// Returns color used to represent the blind.
    #[inline]
    pub fn get_color(&self) -> Result<&str, StrumError> {
        self.get_property("color")
    }

    /// Returns the reward obtained after defeating the blind.
    #[inline]
    pub fn get_reward(&self) -> Result<usize, StrumError> {
        self.get_int_property("reward")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ante(value: usize) -> NonZeroUsize {
        NonZeroUsize::new(value).unwrap()
    }

    #[test]
    fn standard_target_scores() {
        assert_eq!(Blind::Small.get_target_score(ante(1)).unwrap(), 300);
        assert_eq!(Blind::Big.get_target_score(ante(1)).unwrap(), 450);
        assert_eq!(
            Blind::Boss(Bosses::Hook).get_target_score(ante(1)).unwrap(),
            600
        );
        assert_eq!(Blind::Small.get_target_score(ante(8)).unwrap(), 50_000);
    }

    #[test]
    fn boss_multipliers() {
        let base = Blind::Boss(Bosses::Hook).get_target_score(ante(2)).unwrap();

        assert_eq!(
            Blind::Boss(Bosses::Wall).get_target_score(ante(2)).unwrap(),
            base * 2
        );
        assert_eq!(
            Blind::Boss(Bosses::Needle).get_target_score(ante(2)).unwrap(),
            base / 2
        );
    }

    #[test]
    fn endless_target_scores_keep_growing() {
        let mut previous = Blind::Small.get_target_score(ante(8)).unwrap();

        for value in 9..=30 {
            let current = Blind::Small.get_target_score(ante(value)).unwrap();
            assert!(
                current >= previous,
                "ante {value} must not be easier than ante {}",
                value - 1
            );
            previous = current;
        }
    }

    #[test]
    fn endless_ante_nine_matches_original_game() {
        // The original game requires 110,000 chips on ante 9 small blind.
        assert_eq!(Blind::Small.get_target_score(ante(9)).unwrap(), 110_000);
    }

    #[test]
    fn absurd_antes_saturate_instead_of_panicking() {
        assert_eq!(
            Blind::Small.get_target_score(ante(10_000)).unwrap(),
            usize::MAX
        );
    }

    #[test]
    fn only_bosses_have_descriptions() {
        assert!(Blind::Small.get_description().is_none());
        assert!(Blind::Big.get_description().is_none());
        for boss in Bosses::VARIANTS {
            assert!(Blind::Boss(*boss).get_description().is_some(), "{boss} lacks description");
        }
    }
}
