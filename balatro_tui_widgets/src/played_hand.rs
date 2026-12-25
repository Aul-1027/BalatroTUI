use balatro_tui_core::card::Card;
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    symbols::border,
    text::Line,
    widgets::Widget,
};

use super::{
    CARD_CONTENT_HEIGHT, CARD_CONTENT_WIDTH, CardWidget, render_card_at,
    theme::CURSOR_COLOR,
};

/// Height of [`PlayedHandWidget`]: a row for labels, a row for the active card
/// to move up into, and the cards.
pub const PLAYED_HAND_HEIGHT: u16 = CARD_CONTENT_HEIGHT + 2;
/// Empty columns between two played cards.
const PLAYED_CARD_GAP: u16 = 1;

/// A card on the table, see [`PlayedHandWidget`].
#[derive(Clone, Debug)]
pub struct PlayedCard {
    /// The card.
    pub card: Card,
    /// What the card scored so far, shown above it. As wide as the card at most.
    pub label: Option<Line<'static>>,
    /// Whether the card is debuffed by the blind.
    pub debuffed: bool,
}

/// [`Widget`] that shows cards on the table, after they left the hand.
///
/// The card that is being scored is raised and drawn with a thick border. The
/// whole row can be moved by an offset to slide it in or out; whatever leaves
/// the area is cut off.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::Widget};
/// # use balatro_tui_core::card::{Card, Rank, Suit};
/// # use balatro_tui_widgets::{PLAYED_HAND_HEIGHT, PlayedCard, PlayedHandWidget};
/// let area = Rect::new(0, 0, 80, PLAYED_HAND_HEIGHT);
/// let mut buffer = Buffer::empty(area);
///
/// PlayedHandWidget::new(vec![PlayedCard {
///     card: Card::new(Rank::Ace, Suit::Club),
///     label: Some("+10".into()),
///     debuffed: false,
/// }])
/// .active(Some(0))
/// .render(area, &mut buffer);
/// ```
#[derive(Clone, Debug, Default)]
pub struct PlayedHandWidget {
    /// Cards, from left to right.
    cards: Vec<PlayedCard>,
    /// Index of the card that is being scored.
    active: Option<usize>,
    /// Columns and rows the cards are moved by.
    offset: (i32, i32),
}

impl PlayedHandWidget {
    /// Create new instance of [`PlayedHandWidget`].
    #[must_use = "Created played hand widget instance must be used."]
    #[inline]
    pub const fn new(cards: Vec<PlayedCard>) -> Self {
        Self {
            cards,
            active: None,
            offset: (0, 0),
        }
    }

    /// Update the card that is being scored and return the
    /// [`PlayedHandWidget`] instance.
    #[must_use = "Played hand widget builder returned instance must be used."]
    #[inline]
    pub const fn active(mut self, active: Option<usize>) -> Self {
        self.active = active;
        self
    }

    /// Move the cards by columns and rows and return the [`PlayedHandWidget`]
    /// instance.
    #[must_use = "Played hand widget builder returned instance must be used."]
    #[inline]
    pub const fn offset(mut self, columns: i32, rows: i32) -> Self {
        self.offset = (columns, rows);
        self
    }
}

impl Widget for PlayedHandWidget {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let count = u16::try_from(self.cards.len()).unwrap_or(u16::MAX);
        let step = CARD_CONTENT_WIDTH.saturating_add(PLAYED_CARD_GAP);
        let width = count.saturating_mul(step).saturating_sub(PLAYED_CARD_GAP);
        let left = area.x.saturating_add(area.width.saturating_sub(width) / 2);
        let (columns, rows) = self.offset;

        for (index, mut played) in self.cards.into_iter().enumerate() {
            let slot = u16::try_from(index).unwrap_or(u16::MAX).saturating_mul(step);
            let active = self.active == Some(index);
            let x = i32::from(left.saturating_add(slot)).saturating_add(columns);
            let y = i32::from(area.y)
                .saturating_add(if active { 1 } else { 2 })
                .saturating_add(rows);
            let widget = if active {
                CardWidget::bordered(border::THICK).highlight(Some(CURSOR_COLOR))
            } else {
                CardWidget::new()
            }
            .debuffed(played.debuffed);
            render_card_at(widget, &mut played.card, (x, y), area, buf);

            // Labels only make sense above cards that lie still.
            let label_area = Rect::new(
                left.saturating_add(slot),
                area.y.saturating_add(u16::from(!active)),
                CARD_CONTENT_WIDTH,
                1,
            );
            if let Some(label) = played.label.filter(|_| self.offset == (0, 0)) {
                label
                    .centered()
                    .render(label_area.intersection(area), buf);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use balatro_tui_core::card::{Rank, Suit};

    use super::*;

    fn render(active: Option<usize>, offset: (i32, i32)) -> Buffer {
        let area = Rect::new(0, 0, 60, PLAYED_HAND_HEIGHT);
        let mut buffer = Buffer::empty(area);
        let card = |rank, label: &str| PlayedCard {
            card: Card::new(rank, Suit::Spade),
            label: Some(label.to_owned().into()),
            debuffed: false,
        };
        PlayedHandWidget::new(vec![card(Rank::King, "+10"), card(Rank::Two, "+2")])
            .active(active)
            .offset(offset.0, offset.1)
            .render(area, &mut buffer);
        buffer
    }

    fn text(buffer: &Buffer) -> String {
        buffer.content().iter().map(ratatui::buffer::Cell::symbol).collect()
    }

    #[test]
    fn shows_cards_with_what_they_scored() {
        let screen = text(&render(None, (0, 0)));

        assert!(screen.contains("+10"));
        assert!(screen.contains("+2"));
        assert!(screen.contains('K'));
    }

    #[test]
    fn the_active_card_is_raised() {
        let buffer = render(Some(0), (0, 0));

        // Two cards of 12 columns and a gap of 1 are centered in 60 columns.
        assert_eq!(buffer[(17, 1)].symbol(), "\u{250f}");
        assert_eq!(buffer[(30, 2)].symbol(), "\u{256d}");
    }

    #[test]
    fn cards_that_slid_out_are_cut_off() {
        assert!(text(&render(None, (60, 0))).trim().is_empty());
        assert!(text(&render(None, (-60, 0))).trim().is_empty());
        assert!(text(&render(None, (0, 40))).trim().is_empty());
    }
}
