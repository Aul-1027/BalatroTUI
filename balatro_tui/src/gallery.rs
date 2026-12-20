//! A screen that shows every look a card can have, for checking colors and
//! layout without having to play until the card shows up. Start it with
//! `--gallery`.

use balatro_tui_core::card::{Card, Enhancement, Rank, Seal, Suit};
use balatro_tui_widgets::{CARD_CONTENT_HEIGHT, CARD_CONTENT_WIDTH, CardWidget};
use ratatui::{
    Frame,
    layout::Rect,
    style::{Style, Stylize},
    symbols::border,
    text::Line,
    widgets::{StatefulWidget, Widget},
};

/// Empty columns between two cards.
const GAP: u16 = 2;
/// Rows of a section: title, card and label.
const SECTION_HEIGHT: u16 = CARD_CONTENT_HEIGHT + 3;

/// One card of the gallery.
struct Sample {
    /// What the card shows.
    label: &'static str,
    /// The card itself.
    card: Card,
    /// Whether the card has the hovered (thick) border.
    hovered: bool,
    /// Whether the card is drawn as debuffed.
    debuffed: bool,
}

impl Sample {
    fn new(label: &'static str, rank: Rank, suit: Suit) -> Self {
        Self {
            label,
            card: Card::new(rank, suit),
            hovered: false,
            debuffed: false,
        }
    }

    fn enhanced(mut self, enhancement: Enhancement) -> Self {
        self.card.enhancement = Some(enhancement);
        self
    }

    const fn sealed(mut self, seal: Seal) -> Self {
        self.card.seal = Some(seal);
        self
    }

    const fn hovered(mut self) -> Self {
        self.hovered = true;
        self
    }

    const fn debuffed(mut self) -> Self {
        self.debuffed = true;
        self
    }

    const fn face_down(mut self) -> Self {
        self.card.face_down = true;
        self
    }
}

/// Sections of the gallery: a title and the cards in it.
fn sections() -> Vec<(&'static str, Vec<Sample>)> {
    let ten = |label, suit| Sample::new(label, Rank::Ten, suit);

    vec![
        ("Enhancements", vec![
            ten("none", Suit::Heart),
            ten("Gold", Suit::Heart).enhanced(Enhancement::Gold),
            ten("Bonus", Suit::Heart).enhanced(Enhancement::Bonus),
            ten("Mult", Suit::Heart).enhanced(Enhancement::Mult),
        ]),
        ("Seals", vec![
            ten("Gold Seal", Suit::Diamond).sealed(Seal::Gold),
            ten("Red Seal", Suit::Diamond).sealed(Seal::Red),
            ten("Blue Seal", Suit::Diamond).sealed(Seal::Blue),
            ten("Purple Seal", Suit::Diamond).sealed(Seal::Purple),
            ten("Gold+Mult", Suit::Diamond)
                .enhanced(Enhancement::Mult)
                .sealed(Seal::Gold),
        ]),
        ("States", vec![
            ten("normal", Suit::Spade),
            ten("cursor", Suit::Spade).hovered(),
            ten("debuffed", Suit::Spade).debuffed(),
            ten("face down", Suit::Spade).face_down(),
            ten("gold+debuff", Suit::Spade)
                .enhanced(Enhancement::Gold)
                .debuffed(),
        ]),
        ("Suits", vec![
            Sample::new("hearts", Rank::Queen, Suit::Heart),
            Sample::new("diamonds", Rank::Nine, Suit::Diamond),
            Sample::new("clubs", Rank::Ace, Suit::Club),
            Sample::new("spades", Rank::Seven, Suit::Spade),
        ]),
    ]
}

/// Draws the gallery. Sections that do not fit on the screen are left out.
pub fn render_gallery(frame: &mut Frame<'_>, area: Rect) {
    Line::from("Card gallery (debug)  -  q to quit".bold()).render(
        Rect::new(area.x, area.y, area.width, 1),
        frame.buffer_mut(),
    );

    let mut top = area.y.saturating_add(2);
    for (title, samples) in sections() {
        if top.saturating_add(SECTION_HEIGHT) > area.bottom() {
            break;
        }
        Line::from(title.underlined()).render(
            Rect::new(area.x, top, area.width, 1),
            frame.buffer_mut(),
        );

        let mut left = area.x;
        for mut sample in samples {
            if left.saturating_add(CARD_CONTENT_WIDTH) > area.right() {
                break;
            }
            let card_area = Rect::new(
                left,
                top.saturating_add(1),
                CARD_CONTENT_WIDTH,
                CARD_CONTENT_HEIGHT,
            );
            CardWidget::bordered(if sample.hovered {
                border::THICK
            } else {
                border::ROUNDED
            })
            .debuffed(sample.debuffed)
            .render(card_area, frame.buffer_mut(), &mut sample.card);
            Line::from(sample.label)
                .centered()
                .style(Style::new())
                .render(
                    Rect::new(
                        left,
                        top.saturating_add(1).saturating_add(CARD_CONTENT_HEIGHT),
                        CARD_CONTENT_WIDTH,
                        1,
                    ),
                    frame.buffer_mut(),
                );
            left = left.saturating_add(CARD_CONTENT_WIDTH).saturating_add(GAP);
        }

        top = top.saturating_add(SECTION_HEIGHT);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;

    fn draw(width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        _ = terminal
            .draw(|frame| render_gallery(frame, frame.area()))
            .unwrap();

        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    #[test]
    fn shows_every_enhancement_state_and_suit() {
        let screen = draw(150, 60);

        for label in [
            "Gold", "Bonus", "Mult", "Red Seal", "Blue Seal", "Purple Seal", "cursor", "debuffed", "face down", "hearts", "diamonds",
            "clubs", "spades",
        ] {
            assert!(screen.contains(label), "{label} missing\n{screen}");
        }
    }

    #[test]
    fn small_terminals_leave_out_what_does_not_fit_instead_of_panicking() {
        for (width, height) in [(20, 5), (80, 24), (150, 12), (1, 1)] {
            let _ = draw(width, height);
        }
    }
}
