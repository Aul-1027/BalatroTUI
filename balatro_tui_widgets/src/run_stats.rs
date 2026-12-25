use std::num::NonZeroUsize;

use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Margin, Rect},
    style::Stylize,
    text::Line,
    widgets::{StatefulWidget, Widget},
};

use super::{
    text_box::TextBoxWidget,
    theme::{CHIPS_COLOR, CURSOR_COLOR, MONEY_COLOR, MULT_COLOR},
    utility::unit_widget,
};

/// Content height for [`RunStatsWidget`].
pub const RUN_STATS_CONTENT_HEIGHT: u16 = 9;

/// Render state for [`RunStatsWidget`].
#[derive(Clone, Copy, Debug)]
pub struct RunStatsWidgetState {
    /// Number of remaining hands
    pub hands: usize,
    /// Number of remaining discards
    pub discards: usize,
    /// Money available in the run
    pub money: usize,
    /// Current run ante
    pub ante: NonZeroUsize,
    /// Current round number
    pub round: NonZeroUsize,
}

unit_widget! {
/// [`Widget`] to show stats for a run.
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use std::num::NonZeroUsize;
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget};
/// # use balatro_tui_widgets::{RunStatsWidgetState, RunStatsWidget};
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut state = RunStatsWidgetState {
///     hands: 3,
///     discards: 3,
///     money: 20,
///     ante: NonZeroUsize::new(2).unwrap(),
///     round: NonZeroUsize::new(5).unwrap(),
/// };
///
/// RunStatsWidget::new().render(area, &mut buffer, &mut state);
/// ```
    RunStatsWidget
}

impl StatefulWidget for RunStatsWidget {
    type State = RunStatsWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Prepare areas
        let [inner_area] = Layout::vertical([Constraint::Length(RUN_STATS_CONTENT_HEIGHT)])
            .flex(Flex::Center)
            .areas(area.inner(Margin::new(1, 1)));
        let [round_functional_info_area, money_area, round_meta_info_area] =
            Layout::vertical([Constraint::Fill(1); 3])
                .flex(Flex::Center)
                .areas(inner_area);
        let [hands_count_area, discards_count_area] =
            Layout::horizontal([Constraint::Fill(1); 2]).areas(round_functional_info_area);
        let [ante_area, round_number_area] =
            Layout::horizontal([Constraint::Fill(1); 2]).areas(round_meta_info_area);

        // Render widgets
        for (title, value, color, value_area) in [
            ("Hands", state.hands.to_string(), CHIPS_COLOR, hands_count_area),
            (
                "Discards",
                state.discards.to_string(),
                MULT_COLOR,
                discards_count_area,
            ),
            ("Money", format!("${}", state.money), MONEY_COLOR, money_area),
            ("Ante", state.ante.to_string(), CURSOR_COLOR, ante_area),
            (
                "Round",
                state.round.to_string(),
                CURSOR_COLOR,
                round_number_area,
            ),
        ] {
            TextBoxWidget::bordered([Line::from(value.fg(color).bold()).centered()])
                .title(title)
                .render(value_area, buf);
        }
    }
}
