use std::cmp::max;

use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Style, Stylize},
    symbols::border,
    text::Line,
    widgets::{Block, Clear, StatefulWidget, Widget},
};
use tui_big_text::{BigText, PixelSize};

use crate::{TextBoxWidget, theme::MONEY_COLOR};

const FULL_PIXEL_WIDTH: usize = 8;
const QUADRANT_PIXEL_WIDTH: usize = 4;
/// Spaces between a stat's name and its value.
const STAT_GAP: usize = 4;
/// Least width of the box with the stats.
const DETAILS_MIN_WIDTH: usize = 40;
/// Empty columns on each side of the stats.
const DETAILS_PADDING: u16 = 4;

/// [`Widget`] to display end splash screen.
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget};
/// # use balatro_tui_widgets::SplashScreenWidget;
/// let area = Rect::new(0, 0, 100, 100);
/// let mut buffer = Buffer::empty(area);
///
/// SplashScreenWidget::new()
///     .splash("Some title")
///     .message("This is some message.")
///     .render(area, &mut buffer, &mut vec![
///         ("stat-1", "4"),
///         ("stat-2", "7"),
///     ]);
/// ```
#[derive(Copy, Clone, Debug, Default)]
pub struct SplashScreenWidget<'widget> {
    /// Text to be displayed as title of the splash screen.
    splash: &'widget str,
    /// Supporting message text to be displayed on the splash screen.
    message: &'widget str,
    /// Color of the border and the title.
    accent: Option<Color>,
}

impl<'widget> SplashScreenWidget<'widget> {
    /// Create new instance of [`SplashScreenWidget`].
    #[must_use = "Created splash screen widget state instance must be used."]
    #[inline]
    pub const fn new() -> Self {
        Self {
            splash: "",
            message: "",
            accent: None,
        }
    }

    /// Update the splash text and return the [`SplashScreenWidget`] instance.
    #[must_use = "Splash screen widget builder returned instance must be used."]
    #[inline]
    pub const fn splash(mut self, splash: &'widget str) -> Self {
        self.splash = splash;
        self
    }

    /// Update the message text and return the [`SplashScreenWidget`] instance.
    #[must_use = "Splash screen widget builder returned instance must be used."]
    #[inline]
    pub const fn message(mut self, message: &'widget str) -> Self {
        self.message = message;
        self
    }

    /// Update the color of the border and the title and return the
    /// [`SplashScreenWidget`] instance.
    #[must_use = "Splash screen widget builder returned instance must be used."]
    #[inline]
    pub const fn accent(mut self, accent: Option<Color>) -> Self {
        self.accent = accent;
        self
    }
}

impl<'widget> StatefulWidget for SplashScreenWidget<'widget> {
    type State = Vec<(&'widget str, &'widget str)>;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        // Prepare variables
        let accent = self
            .accent
            .map_or_else(Style::new, |color| Style::new().fg(color));
        let splash_line = self.splash.bold().into_centered_line().style(accent);
        let message_line = self.message.italic().into_centered_line();
        // Tabs are not drawn by the terminal (it only moves the cursor), which
        // leaves stale cells behind. Align with spaces instead.
        let key_width = state
            .iter()
            .map(|&(key, _)| key.chars().count())
            .max()
            .unwrap_or(0);
        let stat_lines = state
            .iter()
            .map(|&(key, value)| {
                let padding = " ".repeat(
                    key_width
                        .saturating_sub(key.chars().count())
                        .saturating_add(STAT_GAP),
                );
                vec![key.bold(), padding.into(), value.fg(MONEY_COLOR)].into()
            })
            .collect::<Vec<Line<'_>>>();
        let details_width = stat_lines
            .iter()
            .map(Line::width)
            .max()
            .unwrap_or(0)
            .saturating_add(usize::from(DETAILS_PADDING).saturating_mul(2))
            .max(DETAILS_MIN_WIDTH);
        let render_big = (area.width as usize)
            > max(
                splash_line
                    .width()
                    .saturating_add(1)
                    .saturating_mul(FULL_PIXEL_WIDTH),
                message_line
                    .width()
                    .saturating_add(1)
                    .saturating_mul(QUADRANT_PIXEL_WIDTH),
            );

        // Prepare areas
        let [splash_area, message_area, mut details_area] = Layout::vertical([
            Constraint::Length(if render_big { 8 } else { 4 }),
            Constraint::Length(if render_big { 4 } else { 1 }),
            Constraint::Length(
                stat_lines
                    .len()
                    .saturating_mul(2)
                    .saturating_add(3)
                    .try_into()
                    .unwrap_or(u16::MAX),
            ),
        ])
        .flex(Flex::SpaceAround)
        .areas(area);
        details_area = Layout::horizontal([Constraint::Length(
            u16::try_from(details_width).unwrap_or(u16::MAX),
        )])
            .flex(Flex::SpaceAround)
            .areas::<1>(details_area)[0];

        // Render widgets
        Clear.render(area, buf);
        Block::bordered()
            .border_set(border::DOUBLE)
            .border_style(accent)
            .render(area, buf);
        BigText::builder()
            .lines([splash_line])
            .pixel_size(
                if render_big {
                    PixelSize::Full
                } else {
                    PixelSize::Quadrant
                },
            )
            .centered()
            .build()
            .render(splash_area, buf);

        if render_big {
            BigText::builder()
                .lines([message_line])
                .pixel_size(PixelSize::Quadrant)
                .centered()
                .build()
                .render(message_area, buf);
        } else {
            TextBoxWidget::new([message_line]).render(message_area, buf);
        }

        // TODO: Convert to table
        TextBoxWidget::bordered(stat_lines)
            .padding(DETAILS_PADDING)
            .render(details_area, buf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(stats: Vec<(&str, &str)>) -> String {
        let area = Rect::new(0, 0, 100, 30);
        let mut buffer = Buffer::empty(area);
        // Stale content that the splash must paint over.
        buffer.set_string(40, 22, "STALE-STALE-STALE", Style::new());

        SplashScreenWidget::new()
            .splash("Title")
            .message("Message")
            .render(area, &mut buffer, &mut stats.clone());

        buffer
            .content()
            .chunks(usize::from(area.width))
            .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn stats_are_aligned_with_spaces_not_tabs() {
        let screen = render(vec![("Next blind", "Big Blind"), ("Ante", "1")]);

        assert!(!screen.contains('\t'));
        assert!(screen.contains("Next blind    Big Blind"));
        assert!(screen.contains("Ante          1"));
    }

    #[test]
    fn splash_covers_what_was_drawn_before() {
        assert!(!render(vec![("Money", "9")]).contains("STALE"));
    }
}
