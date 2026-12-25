use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Margin, Rect},
    style::Stylize,
    text::Line,
    widgets::{Paragraph, StatefulWidget, Widget, Wrap},
};

use super::{
    blind_badge::{BlindBadgeWidget, BlindBadgeWidgetState},
    text_box::TextBoxWidget,
    theme::{MONEY_COLOR, MULT_COLOR},
    utility::get_line_with_chips,
};

/// Content height for the blind badge and details of [`RoundInfoWidget`].
pub const ROUND_INFO_CONTENT_HEIGHT: u16 = 7;
/// Height reserved below the content for the blind power description.
pub const ROUND_INFO_DESCRIPTION_HEIGHT: u16 = 2;
/// Total height for [`RoundInfoWidget`].
pub const ROUND_INFO_WIDGET_HEIGHT: u16 = ROUND_INFO_CONTENT_HEIGHT + ROUND_INFO_DESCRIPTION_HEIGHT;
/// Empty columns around the blind badge.
const BADGE_MARGIN: u16 = 2;
/// Kerning multiplier for horizontal and vertical print-space equality.
const KERNING_MULTIPLIER: u16 = 2;

/// [`Widget`] to show information about the running round.
///
/// Following details are shown:
/// - Blind chip
/// - Target score
/// - Reward for defeating blind
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget, style::Color};
/// # use balatro_tui_widgets::{BlindBadgeWidgetState, RoundInfoWidget};
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
/// let mut badge = BlindBadgeWidgetState::new(Color::Red);
///
/// RoundInfoWidget::new()
///     .blind_text("Small Blind")
///     .description(Some("Discards 2 random cards"))
///     .reward(5)
///     .target_score(500)
///     .render(area, &mut buffer, &mut badge);
/// ```
#[derive(Clone, Debug, Default)]
pub struct RoundInfoWidget<'text> {
    /// Text to show on blind bade
    blind_text: &'text str,
    /// Description of the blind power, if it has one
    description: Option<&'text str>,
    /// Reward for clearing the blind
    reward: usize,
    /// Target score required to clear the blind
    target_score: usize,
}

impl<'text> RoundInfoWidget<'text> {
    /// Create new instance of [`RoundInfoWidget`]
    #[must_use = "Created round info widget instance must be used."]
    #[inline]
    pub const fn new() -> Self {
        Self {
            blind_text: "",
            description: None,
            reward: 0,
            target_score: 0,
        }
    }

    /// Update the text to be used for blind and return the [`RoundInfoWidget`]
    /// instance.
    #[must_use = "Round info widget builder returned instance must be used."]
    #[inline]
    pub const fn blind_text(mut self, text: &'text str) -> Self {
        self.blind_text = text;
        self
    }

    /// Update the description of the blind power and return the
    /// [`RoundInfoWidget`] instance.
    #[must_use = "Round info widget builder returned instance must be used."]
    #[inline]
    pub const fn description(mut self, description: Option<&'text str>) -> Self {
        self.description = description;
        self
    }

    /// Update the target score and return the [`RoundInfoWidget`] instance.
    #[must_use = "Round info widget builder returned instance must be used."]
    #[inline]
    pub const fn target_score(mut self, target_score: usize) -> Self {
        self.target_score = target_score;
        self
    }

    /// Update the reward text and return the [`RoundInfoWidget`] instance.
    #[must_use = "Round info widget builder returned instance must be used."]
    #[inline]
    pub const fn reward(mut self, reward: usize) -> Self {
        self.reward = reward;
        self
    }
}

impl StatefulWidget for RoundInfoWidget<'_> {
    type State = BlindBadgeWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Prepare variables
        let round_info_content = [
            Line::from("Score at least").centered(),
            get_line_with_chips(self.target_score.to_string().bold(), MULT_COLOR).centered(),
            Line::from(vec![
                "Reward: ".into(),
                "$".repeat(self.reward).fg(MONEY_COLOR).bold(),
            ])
            .centered(),
        ];

        // Prepare areas
        let [content_area, description_area] = Layout::vertical([
            Constraint::Length(ROUND_INFO_CONTENT_HEIGHT),
            // Blinds without a power use the space to center the content.
            Constraint::Length(if self.description.is_some() {
                ROUND_INFO_DESCRIPTION_HEIGHT
            } else {
                0
            }),
        ])
        .flex(Flex::Center)
        .areas(area);
        // The badge has a margin on its left, so leave the same gap on the right.
        let inner_area = Rect {
            width: content_area.width.saturating_sub(BADGE_MARGIN),
            ..content_area
        };
        let [blind_badge_area, round_info_area] = Layout::horizontal([
            Constraint::Length(ROUND_INFO_CONTENT_HEIGHT * KERNING_MULTIPLIER),
            Constraint::Fill(1),
        ])
        .areas(inner_area);

        // Render widgets
        BlindBadgeWidget::new().content(self.blind_text).render(
            blind_badge_area.inner(Margin::new(BADGE_MARGIN, 1)),
            buf,
            state,
        );
        TextBoxWidget::bordered(round_info_content)
            .flex(Flex::SpaceAround)
            .render(round_info_area, buf);
        if let Some(description) = self.description {
            Paragraph::new(description)
                .italic()
                .centered()
                .wrap(Wrap { trim: true })
                .render(description_area, buf);
        }
    }
}
