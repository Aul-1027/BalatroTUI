use std::fmt::{Debug, Formatter};

use image::{DynamicImage, Rgba, RgbaImage};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Style, Stylize},
    widgets::{StatefulWidget, Widget},
};
use ratatui_image::{Resize, StatefulImage, picker::Picker, protocol::StatefulProtocol};

/// Side length of the generated badge image in pixels.
const BADGE_IMAGE_SIZE: u32 = 128;
/// Font size (in pixels) used to size the half-block image. Half blocks are
/// twice as tall as they are wide.
const BADGE_FONT_SIZE: (u16, u16) = (1, 2);

/// Converts a terminal [`Color`] to an RGB triple for drawing the badge image.
const fn color_to_rgb(color: Color) -> [u8; 3] {
    match color {
        Color::Rgb(red, green, blue) => [red, green, blue],
        Color::Red | Color::LightRed => [220, 50, 47],
        Color::Green | Color::LightGreen => [60, 170, 90],
        Color::Blue | Color::LightBlue => [38, 110, 220],
        Color::Yellow | Color::LightYellow => [230, 190, 40],
        Color::Magenta | Color::LightMagenta => [190, 70, 190],
        Color::Cyan | Color::LightCyan => [40, 180, 190],
        Color::Black => [20, 20, 20],
        Color::Gray | Color::DarkGray => [128, 128, 128],
        Color::Reset | Color::White | Color::Indexed(_) => [240, 240, 240],
    }
}

/// Draws a filled, softly shaded circle of the given color.
fn badge_image(color: Color) -> DynamicImage {
    let [red, green, blue] = color_to_rgb(color);
    let center = f64::from(BADGE_IMAGE_SIZE) / 2.0;
    let mut image = RgbaImage::new(BADGE_IMAGE_SIZE, BADGE_IMAGE_SIZE);

    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let dx = f64::from(x) + 0.5 - center;
        let dy = f64::from(y) + 0.5 - center;
        let distance = dx.hypot(dy) / center;

        if distance <= 1.0 {
            // Darken towards the rim for a bit of depth.
            let shade = 1.0 - 0.35 * distance.powi(3);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "Intended: channel values are clamped within 0..=255."
            )]
            let scale = |channel: u8| (f64::from(channel) * shade).clamp(0.0, 255.0) as u8;
            *pixel = Rgba([scale(red), scale(green), scale(blue), 255]);
        }
    }

    DynamicImage::ImageRgba8(image)
}

/// Render state for [`BlindBadgeWidget`].
///
/// Holds the pre-rendered badge image for a particular color. Create a new
/// state when the color changes.
pub struct BlindBadgeWidgetState {
    /// Color the badge image was drawn with.
    color: Color,
    /// Resizable image protocol (unicode half blocks).
    protocol: Box<dyn StatefulProtocol>,
}

impl BlindBadgeWidgetState {
    /// Create a new state with a badge of the given color.
    #[must_use = "Created blind badge widget state must be used."]
    #[inline]
    pub fn new(color: Color) -> Self {
        let mut picker = Picker::new(BADGE_FONT_SIZE);
        Self {
            color,
            protocol: picker.new_resize_protocol(badge_image(color)),
        }
    }

    /// Color the badge was drawn with.
    #[must_use = "Color must be used."]
    #[inline]
    pub const fn color(&self) -> Color {
        self.color
    }
}

impl Debug for BlindBadgeWidgetState {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("BlindBadgeWidgetState")
            .field("color", &self.color)
            .finish_non_exhaustive()
    }
}

/// [`StatefulWidget`] for depicting [`balatro_tui_core::blind::Blind`] with
/// text inside.
///
/// The badge circle is drawn as an image (rendered with unicode half blocks) so
/// it stays smooth at any size.
///
/// Widget construction uses builder pattern which can be started using the
/// [`Self::new()`] method.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::StatefulWidget, style::Color};
/// # use balatro_tui_widgets::{BlindBadgeWidget, BlindBadgeWidgetState};
/// let area = Rect::new(0, 0, 20, 10);
/// let mut buffer = Buffer::empty(area);
/// let mut state = BlindBadgeWidgetState::new(Color::Green);
///
/// BlindBadgeWidget::new()
///     .content("Small Blind")
///     .render(area, &mut buffer, &mut state);
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct BlindBadgeWidget<'text> {
    /// Text drawn on top of the badge.
    content: &'text str,
}

impl<'text> BlindBadgeWidget<'text> {
    /// Create new instance of [`BlindBadgeWidget`].
    #[must_use = "Created blind badge widget instance must be used."]
    #[inline]
    pub const fn new() -> Self {
        Self { content: "" }
    }

    /// Update the content to be displayed on the badge and return the
    /// [`BlindBadgeWidget`] instance.
    #[must_use = "Blind badge widget builder returned instance must be used."]
    #[inline]
    pub const fn content(mut self, content: &'text str) -> Self {
        self.content = content;
        self
    }
}

impl StatefulWidget for BlindBadgeWidget<'_> {
    type State = BlindBadgeWidgetState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        StatefulImage::new(None)
            .resize(Resize::Fit(None))
            .render(area, buf, &mut state.protocol);

        let words = self.content.split_whitespace().collect::<Vec<_>>();
        let text_height = u16::try_from(words.len()).unwrap_or(u16::MAX);
        let first_row = area
            .y
            .saturating_add(area.height.saturating_sub(text_height) / 2);

        for (offset, word) in (0_u16..).zip(words) {
            let row = first_row.saturating_add(offset);
            if row >= area.bottom() {
                break;
            }
            // Only touch the cells of the text. Styling the whole row would turn
            // the half blocks of the image around it white.
            let width = u16::try_from(word.chars().count()).unwrap_or(u16::MAX);
            let x = area
                .x
                .saturating_add(area.width.saturating_sub(width) / 2);
            buf.set_stringn(
                x,
                row,
                word,
                usize::from(area.right().saturating_sub(x)),
                Style::new().white().bold(),
            );
        }
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn text_does_not_recolor_the_image_around_it() {
        let area = Rect::new(0, 0, 10, 5);
        let mut buffer = Buffer::empty(area);
        let mut state = BlindBadgeWidgetState::new(Color::Blue);

        BlindBadgeWidget::new()
            .content("Small Blind")
            .render(area, &mut buffer, &mut state);

        let white = (0..area.width)
            .flat_map(|x| (0..area.height).map(move |y| (x, y)))
            .filter(|position| buffer[*position].fg == Color::White)
            .count();
        // Only the letters of "Small" and "Blind" are white.
        assert!(white <= "Small".len() + "Blind".len(), "{white} white cells");
        assert!(white > 0);
    }
}
