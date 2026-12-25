use std::num::NonZeroUsize;

use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, StatefulWidget, Widget},
};

use super::{
    text_box::TextBoxWidget,
    theme::{CHIPS_COLOR, MULT_COLOR},
    utility::render_big_text,
};

/// Content height for [`ScorerPreviewWidget`].
pub const SCORER_PREVIEW_CONTENT_HEIGHT: u16 = 7;

/// Render state for [`ScorerPreviewWidget`].
#[derive(Clone, Copy, Debug)]
pub struct ScorerPreviewWidgetState {
    /// Number of chips counted for the scoring hand.
    pub chips: usize,
    /// Level of the scored hand.
    pub level: NonZeroUsize,
    /// Multiplier for the scoring hand.
    pub multiplier: usize,
}

/// [`Widget`] to show live scorer preview.
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use std::num::NonZeroUsize;
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget};
/// # use balatro_tui_widgets::{ScorerPreviewWidget, ScorerPreviewWidgetState};
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut cards = ScorerPreviewWidgetState {
///     chips: 10,
///     level: NonZeroUsize::new(2).unwrap(),
///     multiplier: 5,
/// };
///
/// ScorerPreviewWidget::new()
///     .scoring_hand_text(Some("Four of a Kind"))
///     .render(area, &mut buffer, &mut cards)
/// ```
///
/// ```
/// # use std::num::NonZeroUsize;
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget};
/// # use balatro_tui_widgets::{ScorerPreviewWidget, ScorerPreviewWidgetState};
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut cards = ScorerPreviewWidgetState {
///     chips: 10,
///     level: NonZeroUsize::new(2).unwrap(),
///     multiplier: 5,
/// };
///
/// ScorerPreviewWidget::new().render(area, &mut buffer, &mut cards)
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct ScorerPreviewWidget<'text> {
    /// Text content representing the scoring hand. If [`None`], the scoring
    /// hand text is not displayed.
    scoring_hand_text: Option<&'text str>,
    /// Whether the chips just changed and light up.
    chips_lit: bool,
    /// Whether the multiplier just changed and lights up.
    multiplier_lit: bool,
}

impl<'text> ScorerPreviewWidget<'text> {
    /// Create new instance of [`ScorerPreviewWidget`]
    #[must_use = "Created score preview widget instance must be used."]
    #[inline]
    pub const fn new() -> Self {
        Self {
            scoring_hand_text: None,
            chips_lit: false,
            multiplier_lit: false,
        }
    }

    /// Update the scoring hand text and return the [`ScorerPreviewWidget`]
    /// instance.
    #[must_use = "Score preview widget builder returned instance must be used."]
    #[inline]
    pub const fn scoring_hand_text(mut self, text: Option<&'text str>) -> Self {
        self.scoring_hand_text = text;
        self
    }

    /// Light up the chips or the multiplier, for example because they just
    /// changed, and return the [`ScorerPreviewWidget`] instance.
    #[must_use = "Score preview widget builder returned instance must be used."]
    #[inline]
    pub const fn lit(mut self, chips: bool, multiplier: bool) -> Self {
        self.chips_lit = chips;
        self.multiplier_lit = multiplier;
        self
    }
}

impl StatefulWidget for ScorerPreviewWidget<'_> {
    type State = ScorerPreviewWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Prepare areas
        let [inner_area] = Layout::vertical([Constraint::Length(SCORER_PREVIEW_CONTENT_HEIGHT)])
            .flex(Flex::Center)
            .areas(area);
        let [scoring_hand_text_area, scoring_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(6)])
                .flex(Flex::Center)
                .areas(inner_area);
        let [chips_area, multiply_sign_area, multiplier_area] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(3),
            Constraint::Fill(1),
        ])
        .areas(scoring_area);

        // Render widgets
        if let Some(hand) = self.scoring_hand_text {
            TextBoxWidget::new([Line::from(format!("{} [lvl. {}]", hand, state.level)).bold().centered()])
                .constraints([Constraint::Length(1)])
                .render(scoring_hand_text_area, buf);
        }
        for (value, color, lit, value_area) in [
            (state.chips, CHIPS_COLOR, self.chips_lit, chips_area),
            (
                state.multiplier,
                MULT_COLOR,
                self.multiplier_lit,
                multiplier_area,
            ),
        ] {
            let block = Block::bordered()
                .border_type(if lit {
                    BorderType::Thick
                } else {
                    BorderType::Rounded
                })
                .border_style(Style::new().fg(color));
            let color = if lit { Color::White } else { color };
            let inner = block.inner(value_area);
            block.render(value_area, buf);
            render_big_text(&value.to_string(), color, inner, buf);
        }
        render_big_text("x", MULT_COLOR, multiply_sign_area, buf);
    }
}
