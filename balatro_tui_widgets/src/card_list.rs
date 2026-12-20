use balatro_tui_core::{card::Card, scorer::ScoreRules, shared::Shared};
use bit_set::BitSet;
use itertools::Itertools;
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Offset, Rect},
    symbols::border,
    widgets::{Clear, StatefulWidget, Widget},
};

use super::{CARD_CONTENT_HEIGHT, CARD_CONTENT_WIDTH, CardWidget, utility::unit_widget};
use crate::error::{ArithmeticError, WidgetError};

/// Provide bidirectional circular cursor for iterators with ability to select
/// items.
///
/// By default the list is unfocussed. To move the cursor to the first element,
/// call [`SelectableList::move_next()`].
pub trait SelectableList {
    /// Move the cursor to next item. If next item doesn't exist, cycle back to
    /// the first item.
    fn move_next(&mut self) -> Result<(), WidgetError>;
    /// Move the cursor to previous item. If previous item doesn't exist, cycle
    /// to the last item.
    fn move_prev(&mut self) -> Result<(), WidgetError>;
    /// Add item at current cursor position to the selection list. No-op if the
    /// index is already selected.
    fn select(&mut self) -> Result<bool, WidgetError>;
    /// Remove item at current cursor position from the selection list. No-op if
    /// the index is already deselected.
    fn deselect(&mut self) -> Result<bool, WidgetError>;
    /// Unfocus (blur) the list. This method removes the cursor from the list.
    fn blur(&mut self);
}

/// Render state for [`CardListWidget`].
///
/// Holds a atomic mutable reference to a [`Vec<Card>`]. Tracks the current
/// cursor position and selected [`Card`] set.
///
/// [`CardListWidget`] can be created out of a [`Vec<Card>`] reference using the
/// [`Self::from()`] implementation.
///
/// ```
/// # use balatro_tui_core::{card::{Card, Rank, Suit}, shared::Shared};
/// # use balatro_tui_widgets::CardListWidgetState;
/// let cards = vec![
///     Card::new(Rank::Ace, Suit::Diamond),
///     Card::new(Rank::Ten, Suit::Heart),
/// ];
///
/// let list_state = CardListWidgetState::from(Shared::new(cards));
/// ```
#[derive(Clone, Debug)]
pub struct CardListWidgetState {
    /// Holds a atomic mutable reference to a [`Vec<Card>`].
    cards: Shared<Vec<Card>>,
    /// Cursor position over the [`Self::cards`].
    pos: Option<usize>,
    /// A cache of selected card indices.
    selected: BitSet,
    /// Optional limit defines the maximum cards that can be selected.
    selection_limit: Option<usize>,
    /// Areas the cards were last rendered at, used for mouse hit testing.
    hit_areas: Vec<Rect>,
    /// Rules of the blind, which decide which cards are drawn as debuffed.
    rules: ScoreRules,
}

impl CardListWidgetState {
    /// Area the card at `index` was last rendered at, including the raised
    /// position of a selected card.
    #[must_use = "Area must be used."]
    pub fn hit_area(&self, index: usize) -> Option<Rect> {
        self.hit_areas.get(index).copied()
    }

    /// Sets the rules of the blind. Cards that are debuffed by them are drawn
    /// dimmed.
    #[inline]
    pub fn set_rules(&mut self, rules: ScoreRules) {
        self.rules = rules;
    }

    /// Cursor position over the cards, if the list is focussed.
    #[must_use = "Position must be used."]
    #[inline]
    pub const fn pos(&self) -> Option<usize> {
        self.pos
    }

    /// Indices of the selected cards.
    #[must_use = "Selection must be used."]
    #[inline]
    pub const fn selected(&self) -> &BitSet {
        &self.selected
    }

    /// Update the [`Self::selection_limit`] and return the
    /// [`CardListWidgetState`] instance.
    #[must_use = "Card list widget state builder returned instance must be used."]
    #[inline]
    pub fn selection_limit(mut self, selection_limit: Option<usize>) -> Result<Self, WidgetError> {
        if let Some(limit) = selection_limit {
            if limit < self.selected.len() {
                return Err(WidgetError::SelectionLimitOverflow {
                    attempted_selection_limit: limit,
                    max_allowed: self.selected.len(),
                });
            }
        }

        self.selection_limit = selection_limit;
        Ok(self)
    }

    /// Returns the index of the card rendered at the given terminal position,
    /// if any. Positions are only known after the first render.
    #[must_use = "Index must be used."]
    #[inline]
    pub fn card_at(&self, column: u16, row: u16) -> Option<usize> {
        let position = ratatui::layout::Position::new(column, row);
        // Where cards overlap, pick the one on top, which is drawn last.
        self.hit_areas
            .iter()
            .rposition(|area| area.contains(position))
    }

    /// Moves the cursor onto the card at the given terminal position. Blurs
    /// the list if there is no card at the position.
    #[inline]
    pub fn hover_at(&mut self, column: u16, row: u16) {
        self.pos = self.card_at(column, row);
    }

    /// Toggles selection of the card at the given terminal position. Returns
    /// whether a card was found at the position.
    #[inline]
    pub fn toggle_at(&mut self, column: u16, row: u16) -> bool {
        let Some(index) = self.card_at(column, row) else {
            return false;
        };

        self.pos = Some(index);
        if !self.selected.remove(index)
            && self
                .selection_limit
                .is_none_or(|limit| limit > self.selected.len())
        {
            _ = self.selected.insert(index);
        }

        true
    }

    /// Updates the [`Self::cards`] and reset selected and focussed positions.
    #[inline]
    pub fn set_cards(&mut self, cards: Shared<Vec<Card>>) {
        self.cards = cards;
        self.pos = None;
        self.selected.clear();
    }
}

impl From<Shared<Vec<Card>>> for CardListWidgetState {
    fn from(value: Shared<Vec<Card>>) -> Self {
        Self {
            cards: value,
            pos: None,
            selected: BitSet::new(),
            selection_limit: None,
            hit_areas: vec![],
            rules: ScoreRules::default(),
        }
    }
}

impl SelectableList for CardListWidgetState {
    fn move_next(&mut self) -> Result<(), WidgetError> {
        if let Some(pos) = self.pos {
            let last_index = self
                .cards
                .try_read()?
                .len()
                .checked_sub(1)
                .ok_or(ArithmeticError::Overflow("subtraction"))?;
            self.pos = Some(
                if pos == last_index {
                    0
                } else {
                    pos.checked_add(1)
                        .ok_or(ArithmeticError::Overflow("addition"))?
                },
            );
        } else {
            self.pos = Some(0);
        }

        Ok(())
    }

    fn move_prev(&mut self) -> Result<(), WidgetError> {
        if let Some(pos) = self.pos {
            self.pos = Some(
                (if pos == 0 {
                    self.cards.try_read()?.len()
                } else {
                    pos
                })
                .checked_sub(1)
                .ok_or(ArithmeticError::Overflow("subtraction"))?,
            );
        } else {
            self.pos = Some(0);
        }

        Ok(())
    }

    #[inline]
    fn select(&mut self) -> Result<bool, WidgetError> {
        if self
            .selection_limit
            .is_some_and(|limit| limit <= self.selected.len())
        {
            return Ok(false);
        }

        if let Some(pos) = self.pos {
            return Ok(self.selected.insert(pos));
        }

        Ok(false)
    }

    #[inline]
    fn deselect(&mut self) -> Result<bool, WidgetError> {
        if let Some(pos) = self.pos {
            return Ok(self.selected.remove(pos));
        }

        Ok(false)
    }

    #[inline]
    fn blur(&mut self) {
        self.pos = None;
    }
}

unit_widget! {
/// [`StatefulWidget`] to display a list of [`Card`].
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget};
/// # use balatro_tui_core::{card::{Card, Rank, Suit}, shared::Shared};
/// # use balatro_tui_widgets::{CardListWidget, CardListWidgetState};
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut card_list = CardListWidgetState::from(Shared::new(vec![
///     Card::new(Rank::Ace, Suit::Club),
///     Card::new(Rank::Two, Suit::Heart),
///     Card::new(Rank::Ten, Suit::Diamond),
/// ]));
///
/// CardListWidget::new().render(area, &mut buffer, &mut card_list);
/// ```
    CardListWidget
}

impl StatefulWidget for CardListWidget {
    type State = CardListWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Cards
        #[expect(
            clippy::unwrap_used,
            reason = "Intended: Read lock acquisition failure at this point should panic."
        )]
        let cards = state.cards.try_read().unwrap();

        // Prepare areas. Cards share the width equally, and overlap a little
        // when there are too many to show them in full.
        let deck_areas = card_slots(area, cards.len());

        // Render widgets, left to right: a card covers the right edge of the
        // one before it.
        state.hit_areas.clear();
        let mut placed = vec![];
        for (idx, (card, card_slot)) in cards.iter().copied().zip_eq(deck_areas).enumerate() {
            // A selected card stays clickable at both its raised and lowered position.
            let card_width = card_slot.width.min(CARD_CONTENT_WIDTH);
            let card_height = card_slot.height.min(CARD_CONTENT_HEIGHT);
            let lowered = Rect::new(card_slot.x, card_slot.y, card_width, card_height);
            let selected = state.selected.contains(idx);
            state.hit_areas.push(if selected {
                lowered.union(Rect::new(
                    card_slot.x,
                    card_slot.y.saturating_sub(5),
                    card_width,
                    card_height,
                ))
            } else {
                lowered
            });
            placed.push((idx, card, if selected {
                card_slot.offset(Offset { x: 0, y: -5 })
            } else {
                card_slot
            }));
        }

        for (idx, mut card, card_area) in placed {
            // Blank cells of a card must hide what lies beneath when cards
            // overlap.
            Clear.render(
                Rect::new(
                    card_area.x,
                    card_area.y,
                    card_area.width.min(CARD_CONTENT_WIDTH),
                    card_area.height.min(CARD_CONTENT_HEIGHT),
                ),
                buf,
            );
            CardWidget::bordered(if state.pos == Some(idx) {
                border::THICK
            } else {
                border::ROUNDED
            })
            .debuffed(state.rules.is_debuffed(&card))
            .render(card_area, buf, &mut card);
        }
    }
}

/// Columns that neighbouring cards overlap by at most. Only the border and the
/// margin inside it are covered, so pips stay visible.
pub const CARD_OVERLAP: u16 = 2;

/// Areas for `count` cards side by side in `area`.
///
/// Cards that fit get an equal share of the width. If they do not, they are
/// moved closer together so that they overlap by up to [`CARD_OVERLAP`]
/// columns, and by more only if that is not enough.
fn card_slots(area: Rect, count: usize) -> Vec<Rect> {
    if count == 0 {
        return vec![];
    }

    let width = u16::try_from(count)
        .ok()
        .and_then(|count| area.width.checked_div(count))
        .unwrap_or(0);
    if width >= CARD_CONTENT_WIDTH || count == 1 {
        return Layout::horizontal(vec![Constraint::Fill(1); count])
            .split(area)
            .to_vec();
    }

    // Spread the cards from the left to the right edge of the area.
    let gaps = u16::try_from(count.saturating_sub(1)).unwrap_or(u16::MAX).max(1);
    let step = (area.width.saturating_sub(CARD_CONTENT_WIDTH) / gaps)
        .clamp(1, CARD_CONTENT_WIDTH.saturating_sub(CARD_OVERLAP).max(1));
    // Spare columns, when the cards do not need to overlap as much, are used to
    // center them.
    let used = step
        .saturating_mul(gaps)
        .saturating_add(CARD_CONTENT_WIDTH);
    let start = area.x.saturating_add(area.width.saturating_sub(used) / 2);

    (0..count)
        .map(|index| {
            let x = start.saturating_add(
                step.saturating_mul(u16::try_from(index).unwrap_or(u16::MAX)),
            );
            Rect::new(x, area.y, CARD_CONTENT_WIDTH, area.height)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use balatro_tui_core::card::{Rank, Suit};
    use ratatui::buffer::Buffer;

    use super::*;

    fn cards(count: usize) -> Shared<Vec<Card>> {
        Shared::new(
            (0..count)
                .map(|_| Card::new(Rank::Five, Suit::Heart))
                .collect(),
        )
    }

    #[test]
    fn cursor_wraps_around_both_ends() {
        let mut state = CardListWidgetState::from(cards(3));

        state.move_prev().unwrap();
        assert_eq!(state.pos(), Some(0));

        state.move_next().unwrap();
        state.move_next().unwrap();
        assert_eq!(state.pos(), Some(2));

        state.move_next().unwrap();
        assert_eq!(state.pos(), Some(0));

        state.move_prev().unwrap();
        assert_eq!(state.pos(), Some(2));
    }

    #[test]
    fn selection_respects_the_limit() {
        let mut state = CardListWidgetState::from(cards(4))
            .selection_limit(Some(2))
            .unwrap();

        for _ in 0..4 {
            state.move_next().unwrap();
            let _ = state.select().unwrap();
        }

        assert_eq!(state.selected().len(), 2);
    }

    #[test]
    fn selecting_requires_a_cursor_and_deselecting_removes() {
        let mut state = CardListWidgetState::from(cards(2));
        assert!(!state.select().unwrap());

        state.move_next().unwrap();
        assert!(state.select().unwrap());
        assert!(!state.select().unwrap(), "already selected");
        assert!(state.deselect().unwrap());
        assert!(!state.deselect().unwrap(), "already deselected");

        state.blur();
        assert_eq!(state.pos(), None);
    }

    #[test]
    fn setting_cards_resets_cursor_and_selection() {
        let mut state = CardListWidgetState::from(cards(2));
        state.move_next().unwrap();
        let _ = state.select().unwrap();

        state.set_cards(cards(3));

        assert_eq!(state.pos(), None);
        assert!(state.selected().is_empty());
    }

    #[test]
    fn mouse_positions_map_to_rendered_cards() {
        let area = Rect::new(0, 0, 60, 12);
        let mut buffer = Buffer::empty(area);
        let mut state = CardListWidgetState::from(cards(5));
        CardListWidget::new().render(area, &mut buffer, &mut state);

        // Five cards share 60 columns, 12 columns each.
        assert_eq!(state.card_at(1, 1), Some(0));
        assert_eq!(state.card_at(13, 1), Some(1));
        assert_eq!(state.card_at(59, 1), Some(4));
        assert_eq!(state.card_at(1, 11), None, "below the 9 row tall card");

        state.hover_at(25, 3);
        assert_eq!(state.pos(), Some(2));
        state.hover_at(25, 11);
        assert_eq!(state.pos(), None);
    }

    #[test]
    fn clicking_toggles_selection_up_to_the_limit() {
        let area = Rect::new(0, 0, 60, 12);
        let mut buffer = Buffer::empty(area);
        let mut state = CardListWidgetState::from(cards(5))
            .selection_limit(Some(1))
            .unwrap();
        CardListWidget::new().render(area, &mut buffer, &mut state);

        assert!(state.toggle_at(1, 1));
        assert!(state.selected().contains(0));
        assert!(state.toggle_at(13, 1));
        assert!(!state.selected().contains(1), "limit reached");
        assert!(state.toggle_at(1, 1));
        assert!(state.selected().is_empty());
        assert!(!state.toggle_at(1, 11), "no card there");
    }

    #[test]
    fn selected_cards_stay_clickable_when_raised() {
        let area = Rect::new(0, 8, 60, 12);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 60, 24));
        let mut state = CardListWidgetState::from(cards(5));
        state.move_next().unwrap();
        let _ = state.select().unwrap();
        CardListWidget::new().render(area, &mut buffer, &mut state);

        // Raised position, 5 rows above the list.
        assert_eq!(state.card_at(1, 4), Some(0));
        // Original position.
        assert_eq!(state.card_at(1, 10), Some(0));
        // Other cards are not raised.
        assert_eq!(state.card_at(13, 4), None);
    }

    #[test]
    fn cards_that_fit_do_not_overlap() {
        let slots = card_slots(Rect::new(0, 0, 130, 10), 10);

        assert!(slots.windows(2).all(|pair| pair[0].right() <= pair[1].x));
    }

    #[test]
    fn too_many_cards_overlap_by_two_columns_and_stay_full_size() {
        // Ten cards need 120 columns, only 103 are there.
        let area = Rect::new(0, 0, 103, 10);

        let slots = card_slots(area, 10);

        assert!(slots.iter().all(|slot| slot.width == CARD_CONTENT_WIDTH));
        assert!(slots.windows(2).all(|pair| pair[1].x > pair[0].x));
        assert!(slots.iter().all(|slot| slot.right() <= area.right()));
        let overlap = slots[0].right() - slots[1].x;
        assert_eq!(overlap, 2, "{slots:?}");
    }

    #[test]
    fn overlapping_cards_are_clicked_on_top() {
        let mut state = CardListWidgetState::from(cards(10));
        let area = Rect::new(0, 0, 103, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);
        CardListWidget::new().render(area, &mut buffer, &mut state);
        let slots = card_slots(area, 10);

        // The left border of card 1 covers the right side of card 0.
        assert_eq!(state.card_at(slots[1].x, 3), Some(1));
        assert_eq!(state.card_at(slots[0].x + 2, 3), Some(0));
    }

    #[test]
    fn the_cursor_does_not_change_how_cards_overlap() {
        let area = Rect::new(0, 0, 103, CARD_CONTENT_HEIGHT);
        let render = |cursor: bool| {
            let mut state = CardListWidgetState::from(cards(10));
            if cursor {
                state.move_next().unwrap();
            }
            let mut buffer = Buffer::empty(area);
            CardListWidget::new().render(area, &mut buffer, &mut state);
            buffer
        };
        let (plain, with_cursor) = (render(false), render(true));
        let slots = card_slots(area, 10);

        // Card 1 keeps its whole left edge and corner index in view.
        for x in slots[1].x..slots[1].x + 4 {
            assert_eq!(plain[(x, 1)].symbol(), with_cursor[(x, 1)].symbol(), "column {x}");
        }
    }
}
