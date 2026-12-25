use std::default::Default;

use balatro_tui_core::card::{Card, Enhancement, Seal, Suit};
use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Position, Rect},
    symbols::border::{self, Set},
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Paragraph, StatefulWidget, Widget},
};

use super::text_box::TextBoxWidget;

/// Content width for [`CardWidget`].
pub const CARD_CONTENT_WIDTH: u16 = 12;
/// Content height for [`CardWidget`].
pub const CARD_CONTENT_HEIGHT: u16 = 9;

/// [`Widget`] to display a [`Card`].
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget, symbols::border};
/// # use balatro_tui_core::card::{Card, Rank, Suit};
/// # use balatro_tui_widgets::CardWidget;
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut card = Card::new(Rank::Ace, Suit::Club);
///
/// CardWidget::bordered(border::THICK).render(area, &mut buffer, &mut card);
/// ```
///
/// A hovered card is represented with border as [`border::THICK`], otherwise
/// border is set to [`border::ROUNDED`].
#[derive(Clone, Copy, Debug, Default)]
pub struct CardWidget {
    /// Type of border to display on card
    border_set: Set,
    /// Whether the card is debuffed by the blind and drawn dimmed.
    debuffed: bool,
    /// Color of the border, if it should stand out.
    highlight: Option<Color>,
}

impl CardWidget {
    /// Create new instance of [`CardWidget`].
    #[must_use = "Created card widget state instance must be used."]
    #[inline]
    pub const fn new() -> Self {
        Self {
            border_set: border::ROUNDED,
            debuffed: false,
            highlight: None,
        }
    }

    /// Create new instance of [`CardWidget`] with specified border set.
    #[must_use = "Card widget builder returned instance must be used."]
    #[inline]
    pub const fn bordered(border_set: Set) -> Self {
        Self {
            border_set,
            debuffed: false,
            highlight: None,
        }
    }

    /// Draw the card as debuffed (dimmed, with a cross) and return the
    /// [`CardWidget`] instance.
    #[must_use = "Card widget builder returned instance must be used."]
    #[inline]
    pub const fn debuffed(mut self, debuffed: bool) -> Self {
        self.debuffed = debuffed;
        self
    }

    /// Draw the border in the given color, for example for the card under the
    /// cursor, and return the [`CardWidget`] instance.
    #[must_use = "Card widget builder returned instance must be used."]
    #[inline]
    pub const fn highlight(mut self, highlight: Option<Color>) -> Self {
        self.highlight = highlight;
        self
    }

    /// Update the border set of the card and return the [`CardWidget`]
    /// instance.
    #[must_use = "Card widget builder returned instance must be used."]
    #[inline]
    pub const fn border(mut self, border_set: Set) -> Self {
        self.border_set = border_set;
        self
    }
}

/// Color of the face of a card.
pub const CARD_FACE: Color = Color::Rgb(238, 234, 222);
/// Color of the face of a debuffed card.
pub const DEBUFFED_FACE: Color = Color::Rgb(185, 185, 185);

/// Color of the face of a card with the given enhancement.
#[must_use = "Color must be used."]
pub const fn face_color(enhancement: Option<Enhancement>) -> Color {
    match enhancement {
        None => CARD_FACE,
        Some(Enhancement::Gold) => Color::Rgb(250, 232, 150),
        Some(Enhancement::Bonus) => Color::Rgb(200, 226, 248),
        Some(Enhancement::Mult) => Color::Rgb(248, 208, 232),
    }
}

/// Color of the seal stamp on a card.
#[must_use = "Color must be used."]
pub const fn seal_color(seal: Seal) -> Color {
    match seal {
        Seal::Gold => Color::Rgb(230, 180, 0),
        Seal::Red => Color::Rgb(220, 30, 30),
        Seal::Blue => Color::Rgb(30, 100, 230),
        Seal::Purple => Color::Rgb(150, 50, 210),
    }
}

/// Color of the border of a card without enhancement.
pub const CARD_BORDER: Color = Color::Rgb(110, 110, 110);

/// Color a suit is drawn in.
#[must_use = "Color must be used."]
pub const fn suit_color(suit: Suit) -> Color {
    match suit {
        Suit::Heart => Color::Rgb(200, 30, 30),
        Suit::Diamond => Color::Rgb(235, 120, 0),
        Suit::Club => Color::Rgb(0, 130, 40),
        Suit::Spade => Color::Rgb(20, 20, 20),
    }
}

/// Color of the border of an enhanced card.
#[must_use = "Color must be used."]
pub const fn enhancement_color(enhancement: Enhancement) -> Color {
    match enhancement {
        Enhancement::Gold => Color::Rgb(230, 180, 0),
        Enhancement::Bonus => Color::Rgb(0, 140, 220),
        Enhancement::Mult => Color::Rgb(200, 50, 170),
    }
}

/// Number of rows available for pips between the top and bottom corner index.
const PIP_ROWS: u16 = CARD_CONTENT_HEIGHT - 4;

/// Pip positions `(column, row)` for a number card, on a `3 x 5` grid where the
/// columns are left (`0`), center (`1`) and right (`2`) and rows go from the top
/// of the body to the bottom.
///
/// Mimics the layout of a real playing card.
fn pip_layout(pips: usize) -> &'static [(u16, u16)] {
    match pips {
        1 => &[(1, 2)],
        2 => &[(1, 0), (1, 4)],
        3 => &[(1, 0), (1, 2), (1, 4)],
        4 => &[(0, 0), (2, 0), (0, 4), (2, 4)],
        5 => &[(0, 0), (2, 0), (1, 2), (0, 4), (2, 4)],
        6 => &[(0, 0), (2, 0), (0, 2), (2, 2), (0, 4), (2, 4)],
        7 => &[(0, 0), (2, 0), (1, 1), (0, 2), (2, 2), (0, 4), (2, 4)],
        8 => &[(0, 0), (2, 0), (1, 1), (0, 2), (2, 2), (1, 3), (0, 4), (2, 4)],
        9 => &[(0, 0), (2, 0), (0, 1), (2, 1), (1, 2), (0, 3), (2, 3), (0, 4), (2, 4)],
        _ => &[
            (0, 0),
            (1, 0),
            (2, 0),
            (0, 1),
            (2, 1),
            (0, 3),
            (2, 3),
            (0, 4),
            (1, 4),
            (2, 4),
        ],
    }
}

impl StatefulWidget for CardWidget {
    type State = Card;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Prepare areas
        let mut inner_area =
            Layout::vertical([Constraint::Length(CARD_CONTENT_HEIGHT)]).areas::<1>(area)[0];
        inner_area =
            Layout::horizontal([Constraint::Length(CARD_CONTENT_WIDTH)]).areas::<1>(inner_area)[0];
        let content_area = inner_area.inner(Margin::new(1, 1));
        // Corner indices get their own rows so they never collide with pips.
        let [top_area, body_area, bottom_area] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(PIP_ROWS),
            Constraint::Length(1),
        ])
        .areas(content_area);
        let body_area = body_area.inner(Margin::new(1, 0));

        // Face down cards only show their back.
        if state.face_down {
            let back = Style::new().fg(Color::Blue);
            Block::bordered()
                .border_set(self.border_set)
                .border_style(self.highlight.map_or(back, |color| back.fg(color)))
                .render(inner_area, buf);
            for row in 0..content_area.height {
                let y = content_area.y.saturating_add(row);
                let pattern = if row % 2 == 0 { "\u{2592}\u{2591}" } else { "\u{2591}\u{2592}" };
                buf.set_string(
                    content_area.x,
                    y,
                    pattern.repeat(usize::from(content_area.width) / 2 + 1)
                        .chars()
                        .take(usize::from(content_area.width))
                        .collect::<String>(),
                    back,
                );
            }
            return;
        }

        // Every suit has its color and the face of the card is light, so that
        // even black is readable. Enhanced cards get a tinted face and a colored
        // border, and debuffed cards are gray.
        let (face, style, border_style) = if self.debuffed {
            let face = Style::new().bg(DEBUFFED_FACE);
            let dimmed = face.fg(Color::DarkGray);
            (face, dimmed, dimmed)
        } else {
            let face = Style::new().bg(face_color(state.enhancement));
            (
                face,
                face.fg(suit_color(state.suit)),
                face.fg(state.enhancement.map_or(CARD_BORDER, enhancement_color)),
            )
        };
        let border_style = self
            .highlight
            .map_or(border_style, |color| border_style.fg(color));

        // Render containers
        buf.set_style(inner_area, face);
        Block::bordered()
            .border_set(self.border_set)
            .border_style(border_style)
            .render(inner_area, buf);

        // The seal is a colored stamp in the middle of the bottom border.
        if let Some(seal) = state.seal {
            if !self.debuffed && inner_area.width >= 5 && inner_area.height >= 2 {
                let x = inner_area.x + inner_area.width / 2;
                let y = inner_area.bottom() - 1;
                buf.set_string(x, y, "\u{25cf}", face.fg(seal_color(seal)).add_modifier(Modifier::BOLD));
            }
        }

        // Render widgets
        let rank = state.rank.get_display();
        let suit = state.suit.get_display();

        Paragraph::new(format!("{rank}{suit}"))
            .style(style)
            .left_aligned()
            .render(top_area, buf);
        Paragraph::new(format!("{suit}{rank}"))
            .style(style)
            .right_aligned()
            .render(bottom_area, buf);

        // Number cards show their pips; face cards show the letter above a
        // single suit.
        let rank_index = state.rank as usize;
        let pip_count = if rank_index == 0 {
            1
        } else {
            rank_index.saturating_add(1)
        };

        if (0..=9).contains(&rank_index) {
            // Pips sit in three columns. An odd width keeps the middle column
            // exactly between the outer ones, however narrow the card is.
            let pip_width = if body_area.width % 2 == 0 {
                body_area.width.saturating_sub(1)
            } else {
                body_area.width
            }
            .max(1);
            let last_column = pip_width.saturating_sub(1);
            for &(column, row) in pip_layout(pip_count) {
                let x = body_area
                    .x
                    .saturating_add(column.saturating_mul(last_column) / 2);
                let y = body_area.y.saturating_add(row);
                if x < body_area.right() && y < body_area.bottom() {
                    buf.set_string(x, y, &suit, style);
                }
            }
        } else {
            TextBoxWidget::new([
                Line::from(rank.clone()).centered().style(style),
                Line::from(suit.clone()).centered().style(style),
            ])
            .constraints([Constraint::Length(1), Constraint::Length(1)])
            .flex(ratatui::layout::Flex::Center)
            .render(body_area, buf);
        }

        if self.debuffed {
            let x = body_area.x.saturating_add(body_area.width / 2);
            let y = body_area.y.saturating_add(body_area.height / 2);
            buf.set_string(x, y, "\u{2717}", Style::new().fg(Color::Red));
        }
    }
}

/// Renders a card with its top left corner at `position` (column and row).
///
/// Unlike rendering into an area, the position may lie outside of the screen:
/// the card is always drawn at its full size and everything outside of `clip`
/// is cut off. Use this to move cards in and out of view.
pub fn render_card_at(
    widget: CardWidget,
    card: &mut Card,
    position: (i32, i32),
    clip: Rect,
    buf: &mut Buffer,
) {
    let card_area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
    let visible = clip.intersection(buf.area);
    let mut card_buffer = Buffer::empty(card_area);
    widget.render(card_area, &mut card_buffer, card);

    for source in card_area.positions() {
        let (Ok(x), Ok(y)) = (
            u16::try_from(position.0.saturating_add(i32::from(source.x))),
            u16::try_from(position.1.saturating_add(i32::from(source.y))),
        ) else {
            continue;
        };
        if visible.contains(Position::new(x, y)) {
            buf[(x, y)] = card_buffer[source].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use balatro_tui_core::card::Rank;

    use super::*;

    fn render(rank: Rank) -> String {
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);
        CardWidget::new().render(area, &mut buffer, &mut Card::new(rank, Suit::Spade));

        buffer
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn number_cards_show_one_pip_per_rank() {
        for (rank, pips) in [
            (Rank::Two, 2),
            (Rank::Five, 5),
            (Rank::Seven, 7),
            (Rank::Nine, 9),
            (Rank::Ten, 10),
        ] {
            // Two more suit symbols come from the corner indices.
            assert_eq!(render(rank).matches('\u{2660}').count(), pips + 2, "{rank:?}");
        }
    }

    #[test]
    fn aces_show_a_single_pip() {
        assert_eq!(render(Rank::Ace).matches('\u{2660}').count(), 3);
    }

    #[test]
    fn face_cards_show_their_letter_and_suit() {
        let king = render(Rank::King);

        assert_eq!(king.matches('K').count(), 3);
        assert_eq!(king.matches('\u{2660}').count(), 3);
    }

    #[test]
    fn gold_cards_are_drawn_in_gold() {
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);
        let mut card = Card::new(Rank::Ace, Suit::Heart);
        card.enhancement = Some(Enhancement::Gold);

        CardWidget::new().render(area, &mut buffer, &mut card);

        // The border is gold, while the ace itself keeps the color of its suit.
        assert_eq!(buffer[(0, 0)].fg, enhancement_color(Enhancement::Gold));
        assert_eq!(buffer[(1, 1)].fg, suit_color(Suit::Heart));
    }

    #[test]
    fn face_down_cards_hide_their_value() {
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);
        let mut card = Card::new(Rank::Ace, Suit::Spade);
        card.face_down = true;

        CardWidget::new().render(area, &mut buffer, &mut card);
        let drawn = buffer
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect::<String>();

        assert!(!drawn.contains('A'));
        assert!(!drawn.contains('\u{2660}'));
        assert!(drawn.contains('\u{2592}'));
    }

    #[test]
    fn debuffed_cards_are_dimmed_and_crossed() {
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);

        CardWidget::new()
            .debuffed(true)
            .render(area, &mut buffer, &mut Card::new(Rank::Five, Suit::Heart));

        assert!(buffer.content().iter().any(|cell| cell.symbol() == "\u{2717}"));
        assert_eq!(buffer[(0, 0)].fg, Color::DarkGray);
    }

    #[test]
    fn enhancements_have_their_colors() {
        let colors = [
            (Enhancement::Gold, Color::Rgb(230, 180, 0)),
            (Enhancement::Bonus, Color::Rgb(0, 140, 220)),
            (Enhancement::Mult, Color::Rgb(200, 50, 170)),
        ];

        for (enhancement, color) in colors {
            let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
            let mut buffer = Buffer::empty(area);
            let mut card = Card::new(Rank::Five, Suit::Heart);
            card.enhancement = Some(enhancement);

            CardWidget::new().render(area, &mut buffer, &mut card);

            assert_eq!(buffer[(0, 0)].fg, color, "{enhancement:?}");
        }
    }

    /// Columns (relative to the card) of the suit symbols in each body row.
    fn pip_columns(rank: Rank, width: u16) -> Vec<Vec<u16>> {
        let area = Rect::new(0, 0, width, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);
        CardWidget::new().render(area, &mut buffer, &mut Card::new(rank, Suit::Heart));

        // Body rows only: skip the border and corner index rows.
        (2..CARD_CONTENT_HEIGHT.saturating_sub(2))
            .map(|y| {
                (1..width.saturating_sub(1))
                    .filter(|x| buffer[(*x, y)].symbol() == "\u{2665}")
                    .collect()
            })
            .collect()
    }

    #[test]
    fn pips_are_mirrored_at_every_card_width() {
        let ranks = [
            Rank::Two, Rank::Three, Rank::Four, Rank::Five, Rank::Six,
            Rank::Seven, Rank::Eight, Rank::Nine, Rank::Ten,
        ];

        for width in 9..=CARD_CONTENT_WIDTH {
            for rank in ranks {
                let rows = pip_columns(rank, width);
                let all = rows.iter().flatten().copied().collect::<Vec<_>>();
                let (Some(first), Some(last)) = (all.iter().min(), all.iter().max()) else {
                    panic!("{rank:?} has no pips at width {width}");
                };

                // Outer columns are used by every card with 4 pips or more.
                if all.len() >= 4 {
                    let sum = first + last;
                    for row in &rows {
                        for x in row {
                            assert!(
                                row.contains(&(sum - x)),
                                "{rank:?} at width {width}: pip at {x} has no mirror in {row:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn middle_pips_are_centered_between_the_outer_ones() {
        for width in 9..=CARD_CONTENT_WIDTH {
            // The eight has pips in all three columns.
            let rows = pip_columns(Rank::Eight, width);
            let outer = &rows[0];
            let middle = rows
                .iter()
                .find(|row| row.len() == 1)
                .unwrap_or_else(|| panic!("no middle pip at width {width}: {rows:?}"));

            assert_eq!(outer.len(), 2);
            assert_eq!(middle[0] * 2, outer[0] + outer[1], "width {width}: {rows:?}");
        }
    }

    #[test]
    fn every_suit_has_its_color_for_index_and_pips() {
        let colors = [
            (Suit::Heart, Color::Rgb(200, 30, 30)),
            (Suit::Diamond, Color::Rgb(235, 120, 0)),
            (Suit::Club, Color::Rgb(0, 130, 40)),
            (Suit::Spade, Color::Rgb(20, 20, 20)),
        ];

        for (suit, color) in colors {
            let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
            let mut buffer = Buffer::empty(area);

            CardWidget::new().render(area, &mut buffer, &mut Card::new(Rank::Seven, suit));

            let drawn = buffer
                .content()
                .iter()
                .filter(|cell| !cell.symbol().trim().is_empty() && cell.symbol() != "\u{2500}")
                .filter(|cell| !"\u{2502}\u{256d}\u{256e}\u{2570}\u{256f}".contains(cell.symbol()))
                .collect::<Vec<_>>();
            assert!(!drawn.is_empty());
            assert!(drawn.iter().all(|cell| cell.fg == color), "{suit:?}");
            assert_eq!(color, suit_color(suit));
        }
    }

    #[test]
    fn the_face_of_a_card_is_light_so_black_is_readable() {
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);

        CardWidget::new().render(area, &mut buffer, &mut Card::new(Rank::Two, Suit::Spade));

        assert!(buffer.content().iter().all(|cell| cell.bg == CARD_FACE));
    }

    #[test]
    fn enhancements_tint_the_face_of_the_card() {
        let faces = [None, Some(Enhancement::Gold), Some(Enhancement::Bonus), Some(Enhancement::Mult)]
            .map(face_color);

        for (index, face) in faces.iter().enumerate() {
            assert!(!faces[..index].contains(face), "faces must differ");
        }
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);
        let mut card = Card::new(Rank::Five, Suit::Club);
        card.enhancement = Some(Enhancement::Gold);

        CardWidget::new().render(area, &mut buffer, &mut card);

        assert!(buffer.content().iter().all(|cell| cell.bg == face_color(Some(Enhancement::Gold))));
    }

    #[test]
    fn debuffed_cards_have_a_gray_face() {
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);
        let mut buffer = Buffer::empty(area);

        CardWidget::new()
            .debuffed(true)
            .render(area, &mut buffer, &mut Card::new(Rank::Five, Suit::Club));

        assert!(buffer.content().iter().all(|cell| cell.bg == DEBUFFED_FACE));
    }

    #[test]
    fn seals_are_stamped_on_the_bottom_border_in_their_color() {
        let seals = [Seal::Gold, Seal::Red, Seal::Blue, Seal::Purple];
        let area = Rect::new(0, 0, CARD_CONTENT_WIDTH, CARD_CONTENT_HEIGHT);

        for seal in seals {
            let mut buffer = Buffer::empty(area);
            let mut card = Card::new(Rank::Five, Suit::Club);
            card.seal = Some(seal);

            CardWidget::new().render(area, &mut buffer, &mut card);

            let stamp = &buffer[(CARD_CONTENT_WIDTH / 2, CARD_CONTENT_HEIGHT - 1)];
            assert_eq!(stamp.symbol(), "\u{25cf}", "{seal:?}");
            assert_eq!(stamp.fg, seal_color(seal));
        }
        assert_eq!(seals.map(seal_color).iter().collect::<std::collections::HashSet<_>>().len(), 4);
    }
}
