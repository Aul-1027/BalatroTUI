use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Style, Styled},
    text::{Line, Span},
    widgets::Widget,
};
use tui_big_text::{BigText, PixelSize};

/// Returns line widget with chip icon prepended
pub(crate) fn get_line_with_chips<'widget, T: Into<Span<'widget>>>(
    content: T,
    color: Color,
) -> Line<'widget> {
    Line::from(vec![
        "\u{26c0}".set_style(Style::new().fg(color)),
        "  ".into(),
        content.into(),
    ])
}

/// Renders `text` as big text if it fits in `area`, falling back to plain
/// centered text otherwise. Big text uses [`PixelSize::Quadrant`], that is `4`
/// columns and `4` rows per character.
pub(crate) fn render_big_text(text: &str, color: Color, area: Rect, buf: &mut Buffer) {
    let glyph_width: usize = 4;
    let glyph_height: u16 = 4;
    let fits = area.height >= glyph_height
        && usize::from(area.width) >= text.chars().count().saturating_mul(glyph_width);

    if fits {
        let [big_area] = Layout::vertical([Constraint::Length(glyph_height)])
            .flex(Flex::Center)
            .areas(area);
        BigText::builder()
            .lines([Line::from(text.to_owned()).style(Style::new().fg(color))])
            .pixel_size(PixelSize::Quadrant)
            .centered()
            .build()
            .render(big_area, buf);
    } else {
        let [plain_area] = Layout::vertical([Constraint::Length(1)])
            .flex(Flex::Center)
            .areas(area);
        Line::from(text.to_owned())
            .style(Style::new().fg(color))
            .centered()
            .render(plain_area, buf);
    }
}

/// Declares a documented, field-less widget struct together with its
/// documented [`Default`] and `new()` constructor.
///
/// Attributes (including documentation) given before the name are applied to
/// the struct.
macro_rules! unit_widget {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default)]
        pub struct $name;

        impl $name {
            #[doc = concat!("Create new instance of [`", stringify!($name), "`].")]
            #[must_use = "Created widget instance must be used."]
            #[inline]
            pub const fn new() -> Self {
                Self
            }
        }
    };
}

pub(crate) use unit_widget;

#[cfg(test)]
mod tests {
    use super::*;

    fn rendered(text: &str, area: Rect) -> String {
        let mut buffer = Buffer::empty(area);
        render_big_text(text, Color::Red, area, &mut buffer);
        buffer.content().iter().map(ratatui::buffer::Cell::symbol).collect()
    }

    #[test]
    fn big_text_is_used_when_it_fits() {
        let output = rendered("12", Rect::new(0, 0, 12, 4));

        assert!(!output.contains('1'), "digits are drawn with block characters");
        assert!(output.chars().any(|character| "\u{2580}\u{2584}\u{2588}\u{259f}\u{259b}\u{259c}\u{2597}\u{2596}\u{259d}\u{2598}".contains(character)));
    }

    #[test]
    fn plain_text_is_used_when_big_text_does_not_fit() {
        let output = rendered("12345", Rect::new(0, 0, 10, 4));

        assert!(output.contains("12345"));
    }

    #[test]
    fn plain_text_is_used_when_too_short_for_big_text() {
        let output = rendered("7", Rect::new(0, 0, 10, 2));

        assert!(output.contains('7'));
    }
}
