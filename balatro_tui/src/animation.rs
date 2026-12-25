//! Frame-based animations driven by the game tick.
//!
//! Animations are plain state machines: the game advances them once per
//! [`crate::event::Event::Tick`] and reads the values to display.

use std::num::NonZeroUsize;

use balatro_tui_core::scorer::{JokerTrigger, ScoreBreakdown};

/// Number of ticks each joker that fires is shown for.
const JOKER_FRAMES: usize = 5;
/// Number of ticks the fully revealed hand is held for before the round score
/// starts counting up.
const HOLD_FRAMES: usize = 3;
/// Number of ticks the round score takes to count up to its new value.
const COUNT_UP_FRAMES: usize = 6;

/// Animates how a played hand is scored.
///
/// The chips of the hand are first revealed one scored card at a time. Once the
/// hand itself is scored, the jokers fire one after another, left to right,
/// each adding its chips and multiplier. The final chips and multiplier are
/// then held for a moment, and finally the round score counts up to its new
/// value.
#[derive(Clone, Debug)]
pub struct ScorerAnimation {
    /// Name of the hand that was made.
    scoring_hand_text: String,
    /// Level of the hand that was made.
    level: NonZeroUsize,
    /// Base chips of the hand.
    base_chips: usize,
    /// Chips contributed by each scored card, in scoring order.
    card_chips: Vec<usize>,
    /// Position among the played cards for each entry of `card_chips`.
    card_indices: Vec<usize>,
    /// Multiplier added along with each entry of `card_chips`.
    card_multipliers: Vec<usize>,
    /// Multiplier of the hand, before cards and jokers.
    base_multiplier: usize,
    /// Jokers that fire after the hand is scored.
    triggers: Vec<JokerTrigger>,
    /// Round score before the hand was played.
    from_score: usize,
    /// Round score after the hand was played.
    to_score: usize,
    /// Number of ticks the animation has advanced by.
    frame: usize,
}

impl ScorerAnimation {
    /// Creates an animation for a scored hand played on top of `from_score`.
    #[must_use = "Created animation must be used."]
    pub fn new(breakdown: &ScoreBreakdown, from_score: usize) -> Self {
        Self {
            scoring_hand_text: breakdown.scoring_hand.to_string(),
            level: breakdown.level,
            base_chips: breakdown.base_chips,
            card_chips: breakdown.card_chips.clone(),
            card_indices: breakdown.card_indices.clone(),
            card_multipliers: breakdown.card_multipliers.clone(),
            base_multiplier: breakdown
                .card_multipliers
                .iter()
                .fold(breakdown.multiplier, |total, added| total.saturating_sub(*added)),
            triggers: breakdown.joker_triggers.clone(),
            from_score,
            to_score: from_score.saturating_add(breakdown.total),
            frame: 0,
        }
    }

    /// Number of frames spent scoring the hand itself, one per card (and one
    /// before the first card).
    fn card_frames(&self) -> usize {
        self.card_chips.len()
    }

    /// Number of frames spent on the jokers.
    fn joker_frames(&self) -> usize {
        self.triggers.len().saturating_mul(JOKER_FRAMES)
    }

    /// Number of frames spent revealing chips, before the hold.
    fn reveal_frames(&self) -> usize {
        self.card_frames()
            .saturating_add(self.joker_frames())
            .saturating_add(1)
    }

    /// Total number of frames of the animation.
    fn total_frames(&self) -> usize {
        self.reveal_frames()
            .saturating_add(HOLD_FRAMES)
            .saturating_add(COUNT_UP_FRAMES)
    }

    /// Frames spent on jokers so far.
    fn joker_progress(&self) -> usize {
        self.frame
            .saturating_sub(self.card_frames())
            .min(self.joker_frames())
    }

    /// Number of jokers that have fired so far.
    fn applied_triggers(&self) -> &[JokerTrigger] {
        let applied = self.joker_progress().div_ceil(JOKER_FRAMES);

        self.triggers.get(..applied).unwrap_or(&self.triggers)
    }

    /// Advances the animation by one tick. Returns `true` once it has finished.
    pub fn tick(&mut self) -> bool {
        self.frame = self.frame.saturating_add(1);
        self.is_finished()
    }

    /// Jumps to the end of the animation.
    pub fn skip(&mut self) {
        self.frame = self.total_frames();
    }

    /// Whether the animation has played to the end.
    #[must_use = "Finished state must be used."]
    pub fn is_finished(&self) -> bool {
        self.frame >= self.total_frames()
    }

    /// Name of the hand that was made.
    #[must_use = "Text must be used."]
    pub fn scoring_hand_text(&self) -> &str {
        &self.scoring_hand_text
    }

    /// Level of the hand that was made.
    #[must_use = "Level must be used."]
    pub const fn level(&self) -> NonZeroUsize {
        self.level
    }

    /// Chips revealed so far, including those added by jokers that fired.
    #[must_use = "Chips must be used."]
    pub fn chips(&self) -> usize {
        let from_cards = self
            .card_chips
            .iter()
            .take(self.frame)
            .fold(self.base_chips, |total, chips| total.saturating_add(*chips));

        self.applied_triggers()
            .iter()
            .fold(from_cards, |total, trigger| total.saturating_add(trigger.chips))
    }

    /// Multiplier so far, including that added by cards that scored and jokers
    /// that fired.
    #[must_use = "Multiplier must be used."]
    pub fn multiplier(&self) -> usize {
        let from_cards = self
            .card_multipliers
            .iter()
            .take(self.frame)
            .fold(self.base_multiplier, |total, added| total.saturating_add(*added));

        // Jokers apply left to right: add first, then multiply.
        self.applied_triggers()
            .iter()
            .fold(from_cards, |total, trigger| {
                total
                    .saturating_add(trigger.multiplier)
                    .saturating_mul(trigger.x_mult.max(1))
            })
    }

    /// Position among the played cards of the card that is being scored right
    /// now, if any.
    #[must_use = "Card must be used."]
    pub fn active_card(&self) -> Option<usize> {
        self.frame
            .checked_sub(1)
            .and_then(|index| self.card_indices.get(index))
            .copied()
    }

    /// Chips and multiplier that the played card at `position` added so far, or
    /// [`None`] if it did not score (yet).
    #[must_use = "Score must be used."]
    pub fn card_score(&self, position: usize) -> Option<(usize, usize)> {
        self.card_indices
            .iter()
            .zip(self.card_chips.iter().zip(&self.card_multipliers))
            .take(self.frame)
            .filter(|(index, _)| **index == position)
            .map(|(_, (chips, multiplier))| (*chips, *multiplier))
            .reduce(|(chips, multiplier), (more_chips, more_multiplier)| {
                (
                    chips.saturating_add(more_chips),
                    multiplier.saturating_add(more_multiplier),
                )
            })
    }

    /// The joker that is firing right now, if any.
    #[must_use = "Trigger must be used."]
    pub fn active_trigger(&self) -> Option<JokerTrigger> {
        let progress = self.joker_progress();
        if progress == 0 || self.frame > self.card_frames().saturating_add(self.joker_frames()) {
            return None;
        }

        self.triggers
            .get(progress.saturating_sub(1) / JOKER_FRAMES)
            .copied()
    }

    /// Round score to display at the current frame.
    #[must_use = "Score must be used."]
    pub fn round_score(&self) -> usize {
        let counting_started_at = self.reveal_frames().saturating_add(HOLD_FRAMES);
        let progress = self
            .frame
            .saturating_sub(counting_started_at)
            .min(COUNT_UP_FRAMES);
        if progress == COUNT_UP_FRAMES {
            return self.to_score;
        }
        let step = self.to_score.saturating_sub(self.from_score) / COUNT_UP_FRAMES;

        self.from_score.saturating_add(step.saturating_mul(progress))
    }
}

#[cfg(test)]
mod tests {
    use balatro_tui_core::scorer::ScoringHand;

    use super::*;

    fn breakdown(triggers: Vec<JokerTrigger>) -> ScoreBreakdown {
        let joker_chips = triggers.iter().map(|trigger| trigger.chips).sum::<usize>();
        let joker_multiplier = triggers
            .iter()
            .map(|trigger| trigger.multiplier)
            .sum::<usize>();

        ScoreBreakdown {
            money: 0,
            scoring_hand: ScoringHand::Pair,
            level: NonZeroUsize::MIN,
            base_chips: 10,
            card_chips: vec![5, 5],
            card_indices: vec![0, 2],
            card_multipliers: vec![0, 0],
            multiplier: 2,
            total: (20 + joker_chips) * (2 + joker_multiplier),
            joker_triggers: triggers,
            joker_chips,
            joker_multiplier,
        }
    }

    fn trigger(index: usize, chips: usize, multiplier: usize) -> JokerTrigger {
        JokerTrigger {
            index,
            chips,
            multiplier,
            x_mult: 1,
        }
    }

    #[test]
    fn reveals_chips_then_counts_up_score() {
        let mut animation = ScorerAnimation::new(&breakdown(vec![]), 100);

        assert_eq!(animation.chips(), 10);
        assert_eq!(animation.round_score(), 100);

        let _ = animation.tick();
        assert_eq!(animation.chips(), 15);
        let _ = animation.tick();
        assert_eq!(animation.chips(), 20);
        assert_eq!(animation.round_score(), 100);

        while !animation.tick() {}
        assert_eq!(animation.round_score(), 140);
        assert_eq!(animation.chips(), 20);
    }

    #[test]
    fn cards_light_up_in_the_order_they_score() {
        let mut animation = ScorerAnimation::new(&breakdown(vec![]), 0);
        assert_eq!(animation.active_card(), None);

        let _ = animation.tick();
        assert_eq!(animation.active_card(), Some(0));
        assert_eq!(animation.card_score(0), Some((5, 0)));
        assert_eq!(animation.card_score(2), None, "not yet");

        let _ = animation.tick();
        assert_eq!(animation.active_card(), Some(2));
        assert_eq!(animation.card_score(2), Some((5, 0)));

        let _ = animation.tick();
        assert_eq!(animation.active_card(), None);
        assert_eq!(animation.card_score(0), Some((5, 0)), "stays visible");
        assert_eq!(animation.card_score(1), None, "does not score");
    }

    #[test]
    fn mult_cards_add_their_multiplier_when_they_score() {
        // The second card is a mult card with a red seal, so it scores twice.
        let scored = ScoreBreakdown {
            card_chips: vec![5, 5, 5],
            card_indices: vec![0, 2, 2],
            card_multipliers: vec![0, 4, 4],
            multiplier: 2 + 4 + 4,
            ..breakdown(vec![trigger(0, 0, 4)])
        };
        let mut animation = ScorerAnimation::new(&scored, 0);

        let mut shown = vec![animation.multiplier()];
        for _ in 0..4 {
            let _ = animation.tick();
            shown.push(animation.multiplier());
            if shown.len() == 3 {
                assert_eq!(animation.card_score(2), Some((5, 4)));
            }
        }

        assert_eq!(shown, vec![2, 2, 6, 10, 14], "jokers come last");
        assert_eq!(animation.card_score(0), Some((5, 0)));
        assert_eq!(animation.card_score(2), Some((10, 8)));
    }

    #[test]
    fn jokers_fire_after_the_hand_is_scored() {
        let triggers = vec![trigger(0, 0, 4), trigger(2, 30, 0)];
        let mut animation = ScorerAnimation::new(&breakdown(triggers), 0);

        // Cards are revealed first; multiplier stays at the hand's own.
        let _ = animation.tick();
        let _ = animation.tick();
        assert_eq!(animation.chips(), 20);
        assert_eq!(animation.multiplier(), 2);
        assert_eq!(animation.active_trigger(), None);

        // The first joker fires.
        let _ = animation.tick();
        assert_eq!(animation.multiplier(), 6);
        assert_eq!(animation.chips(), 20);
        assert_eq!(animation.active_trigger(), Some(trigger(0, 0, 4)));
        for _ in 1..JOKER_FRAMES {
            let _ = animation.tick();
            assert_eq!(animation.active_trigger(), Some(trigger(0, 0, 4)));
        }

        // Then the second.
        let _ = animation.tick();
        assert_eq!(animation.chips(), 50);
        assert_eq!(animation.multiplier(), 6);
        assert_eq!(animation.active_trigger(), Some(trigger(2, 30, 0)));
        for _ in 1..JOKER_FRAMES {
            let _ = animation.tick();
        }

        // Afterwards nothing is highlighted, but the totals stay.
        let _ = animation.tick();
        assert_eq!(animation.active_trigger(), None);
        assert_eq!((animation.chips(), animation.multiplier()), (50, 6));
        assert_eq!(animation.round_score(), 0);

        while !animation.tick() {}
        assert_eq!(animation.round_score(), 50 * 6);
    }

    #[test]
    fn skip_finishes_animation() {
        let mut animation = ScorerAnimation::new(&breakdown(vec![trigger(0, 0, 4)]), 0);
        assert!(!animation.is_finished());

        animation.skip();

        assert!(animation.is_finished());
        assert_eq!(animation.round_score(), 20 * 6);
        assert_eq!(animation.active_trigger(), None);
    }

    #[test]
    fn multiplying_jokers_multiply_what_came_before() {
        let triggers = vec![
            trigger(0, 0, 4),
            JokerTrigger {
                index: 1,
                chips: 0,
                multiplier: 0,
                x_mult: 3,
            },
        ];
        let mut animation = ScorerAnimation::new(&breakdown(triggers), 0);

        // Skip the two cards and the first joker.
        for _ in 0..2 + JOKER_FRAMES {
            let _ = animation.tick();
        }
        assert_eq!(animation.multiplier(), 6);
        for _ in 0..JOKER_FRAMES {
            let _ = animation.tick();
        }
        assert_eq!(animation.multiplier(), 18, "(2 + 4) * 3");
    }
}
