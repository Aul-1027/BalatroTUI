use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, StatefulWidget, Widget},
};

use super::{
    text_box::TextBoxWidget,
    theme::MULT_COLOR,
    utility::{render_big_text, unit_widget},
};

/// Content height for [`RoundScoreWidget`]
pub const ROUND_SCORE_CONTENT_HEIGHT: u16 = 6;

unit_widget! {
/// [`Widget`] to show current score in the running round.
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget};
/// # use balatro_tui_widgets::RoundScoreWidget;
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut score = 2000;
///
/// RoundScoreWidget::new().render(area, &mut buffer, &mut score);
/// ```
    RoundScoreWidget
}

impl StatefulWidget for RoundScoreWidget {
    type State = usize;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Prepare widgets
        let round_score_content = [
            Line::from("Round").bold().centered(),
            Line::from("Score").bold().centered(),
        ];

        // Prepare areas
        let [inner_area] = Layout::vertical([Constraint::Length(ROUND_SCORE_CONTENT_HEIGHT)])
            .flex(Flex::Center)
            .areas(area);
        let [mut round_score_text_area, round_score_value_area] =
            Layout::horizontal([Constraint::Fill(2), Constraint::Fill(5)]).areas(inner_area);
        round_score_text_area = Layout::vertical([Constraint::Length(2)])
            .flex(Flex::SpaceAround)
            .areas::<1>(round_score_text_area)[0];

        // Render widgets
        TextBoxWidget::new(round_score_content).render(round_score_text_area, buf);
        let value_block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(MULT_COLOR));
        let value_area = value_block.inner(round_score_value_area);
        value_block.render(round_score_value_area, buf);
        render_big_text(&state.to_string(), MULT_COLOR, value_area, buf);
    }
}
