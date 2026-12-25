use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    symbols::border,
    text::Line,
    widgets::{Block, Widget},
};

use super::{text_box::TextBoxWidget, theme::CURSOR_COLOR};

/// Width of [`RunInfoButtonWidget`].
pub const RUN_INFO_BUTTON_WIDTH: u16 = 16;
/// Height of [`RunInfoButtonWidget`].
pub const RUN_INFO_BUTTON_HEIGHT: u16 = 3;

/// [`Widget`] button that opens the run info (seed, hand levels, ...).
///
/// A highlighted button (for example when hovered with the mouse) is drawn
/// with a thick border.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::Widget};
/// # use balatro_tui_widgets::RunInfoButtonWidget;
/// let area = Rect::new(0, 0, 20, 3);
/// let mut buffer = Buffer::empty(area);
///
/// RunInfoButtonWidget::new()
///     .highlighted(true)
///     .render(area, &mut buffer);
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct RunInfoButtonWidget {
    /// Whether the button is drawn highlighted.
    highlighted: bool,
}

impl RunInfoButtonWidget {
    /// Create new instance of [`RunInfoButtonWidget`].
    #[must_use = "Created run info button widget instance must be used."]
    #[inline]
    pub const fn new() -> Self {
        Self { highlighted: false }
    }

    /// Update whether the button is highlighted and return the
    /// [`RunInfoButtonWidget`] instance.
    #[must_use = "Run info button widget builder returned instance must be used."]
    #[inline]
    pub const fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }
}

impl Widget for RunInfoButtonWidget {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let (border_set, style) = if self.highlighted {
            (
                border::THICK,
                Style::new()
                    .fg(CURSOR_COLOR)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            (border::ROUNDED, Style::new())
        };

        TextBoxWidget::bordered([Line::from("Run Info (i)").centered().style(style)])
            .border_block(Block::bordered().border_set(border_set).border_style(style))
            .render(area, buf);
    }
}
