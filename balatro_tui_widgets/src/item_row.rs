use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style, Stylize},
    symbols::border,
    text::Line,
    widgets::{Block, BorderType, Paragraph, Widget, Wrap},
};

use super::theme::{CURSOR_COLOR, DANGER_COLOR, MONEY_COLOR, MUTED_COLOR};

/// Height of a [`ItemRowWidget`] slot, borders included.
pub const ITEM_SLOT_HEIGHT: u16 = 7;

/// Contents of one slot of an [`ItemRowWidget`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemSlot {
    /// Name of the item, shown in bold.
    pub name: String,
    /// Description of what the item does.
    pub description: String,
    /// Line shown at the bottom of the slot, such as the price.
    pub footer: String,
    /// Color of the border and the name, which tells kinds of items apart.
    pub accent: Option<Color>,
    /// Whether the item costs more than the player has.
    pub unaffordable: bool,
}

/// [`Widget`] that shows a titled row of item slots, such as the shop offer,
/// held jokers or held consumables.
///
/// `capacity` slots are always drawn; slots without an item are drawn empty.
/// The focused slot is drawn with a thick border.
///
/// ```
/// # use ratatui::{buffer::Buffer, layout::Rect, prelude::Widget};
/// # use balatro_tui_widgets::{ItemRowWidget, ItemSlot};
/// let area = Rect::new(0, 0, 60, 9);
/// let mut buffer = Buffer::empty(area);
/// let slots = vec![Some(ItemSlot {
///     name: "Joker".to_owned(),
///     description: "+4 Mult".to_owned(),
///     footer: "$2".to_owned(),
///     ..ItemSlot::default()
/// })];
///
/// ItemRowWidget::new("Jokers", 5, slots)
///     .focused(Some(0))
///     .render(area, &mut buffer);
/// ```
#[derive(Clone, Debug)]
pub struct ItemRowWidget<'title> {
    /// Title of the row.
    title: &'title str,
    /// Number of slots to draw.
    capacity: usize,
    /// Slot contents, in order. Missing or [`None`] entries are empty slots.
    slots: Vec<Option<ItemSlot>>,
    /// Index of the focused slot.
    focused: Option<usize>,
    /// Index of the slot that is lit up, such as a joker that is firing.
    active: Option<usize>,
    /// Color of the border of the focused or active slot.
    cursor_color: Color,
    /// Number of slots that are face up. The others only show their back.
    revealed: usize,
}

impl ItemRowWidget<'_> {
    /// Areas of the `capacity` slots when the row is rendered into `area`.
    ///
    /// Useful for hit testing mouse clicks on slots.
    #[must_use = "Slot areas must be used."]
    pub fn slot_areas(area: Rect, capacity: usize) -> Vec<Rect> {
        if capacity == 0 {
            return vec![];
        }

        let inner = Block::bordered().inner(area);
        Layout::horizontal(vec![Constraint::Fill(1); capacity])
            .split(inner)
            .to_vec()
    }
}

impl<'title> ItemRowWidget<'title> {
    /// Create new instance of [`ItemRowWidget`].
    #[must_use = "Created item row widget instance must be used."]
    #[inline]
    pub const fn new(title: &'title str, capacity: usize, slots: Vec<Option<ItemSlot>>) -> Self {
        Self {
            title,
            capacity,
            slots,
            focused: None,
            active: None,
            cursor_color: CURSOR_COLOR,
            revealed: usize::MAX,
        }
    }

    /// Update the focused slot and return the [`ItemRowWidget`] instance.
    #[must_use = "Item row widget builder returned instance must be used."]
    #[inline]
    pub const fn focused(mut self, focused: Option<usize>) -> Self {
        self.focused = focused;
        self
    }
}

impl ItemRowWidget<'_> {
    /// Light up a slot and return the [`ItemRowWidget`] instance.
    #[must_use = "Item row widget builder returned instance must be used."]
    #[inline]
    pub const fn active(mut self, active: Option<usize>) -> Self {
        self.active = active;
        self
    }

    /// Update the color of the border of the focused or active slot and return
    /// the [`ItemRowWidget`] instance.
    #[must_use = "Item row widget builder returned instance must be used."]
    #[inline]
    pub const fn cursor_color(mut self, color: Color) -> Self {
        self.cursor_color = color;
        self
    }

    /// Only show the first `revealed` items, and the back of the others, and
    /// return the [`ItemRowWidget`] instance.
    #[must_use = "Item row widget builder returned instance must be used."]
    #[inline]
    pub const fn revealed(mut self, revealed: usize) -> Self {
        self.revealed = revealed;
        self
    }
}

impl Widget for ItemRowWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let outer = Block::bordered()
            .border_type(BorderType::Rounded)
            .title(self.title.bold());
        outer.render(area, buf);

        for (index, slot_area) in Self::slot_areas(area, self.capacity).into_iter().enumerate() {
            let focused = self.focused == Some(index);
            let active = self.active == Some(index);
            let slot = self.slots.get(index).and_then(Option::as_ref);
            let block = Block::bordered()
                .border_set(if focused || active {
                    border::THICK
                } else {
                    border::ROUNDED
                })
                .border_style(if focused || active {
                    Style::new()
                        .fg(self.cursor_color)
                        .add_modifier(Modifier::BOLD)
                } else if let Some(slot) = slot {
                    slot.accent
                        .map_or_else(Style::new, |accent| Style::new().fg(accent))
                } else {
                    Style::new().fg(MUTED_COLOR)
                });
            let content_area = block.inner(slot_area);
            block.render(slot_area, buf);

            let Some(slot) = slot else {
                Line::from("empty")
                    .centered()
                    .style(Style::new().fg(MUTED_COLOR))
                    .render(content_area.inner(Margin::new(0, 1)), buf);
                continue;
            };
            let name_style = slot
                .accent
                .map_or_else(Style::new, |accent| Style::new().fg(accent))
                .add_modifier(Modifier::BOLD);

            if index >= self.revealed {
                for position in content_area.intersection(buf.area).positions() {
                    let symbol = if position.x % 2 == position.y % 2 {
                        "\u{2592}"
                    } else {
                        "\u{2591}"
                    };
                    _ = buf[position].set_symbol(symbol).set_style(name_style);
                }
                continue;
            }

            let [name_area, description_area, footer_area] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(1),
            ])
            .areas(content_area);

            Line::from(slot.name.as_str())
                .centered()
                .style(name_style)
                .render(name_area, buf);
            Paragraph::new(slot.description.as_str())
                .centered()
                .wrap(Wrap { trim: true })
                .render(description_area, buf);
            Line::from(slot.footer.as_str())
                .centered()
                .fg(if slot.unaffordable {
                    DANGER_COLOR
                } else {
                    MONEY_COLOR
                })
                .render(footer_area, buf);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(widget: ItemRowWidget<'_>) -> String {
        let area = Rect::new(0, 0, 60, 9);
        let mut buffer = Buffer::empty(area);
        widget.render(area, &mut buffer);

        buffer
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect()
    }

    fn slot(name: &str) -> Option<ItemSlot> {
        Some(ItemSlot {
            name: name.to_owned(),
            description: "does things".to_owned(),
            footer: "$4".to_owned(),
            ..ItemSlot::default()
        })
    }

    #[test]
    fn shows_items_and_marks_missing_slots_as_empty() {
        let output = render(ItemRowWidget::new("Jokers", 3, vec![slot("Jolly Joker"), None]));

        assert!(output.contains("Jokers"));
        assert!(output.contains("Jolly Joker"));
        assert!(output.contains("$4"));
        assert_eq!(output.matches("empty").count(), 2);
    }

    #[test]
    fn items_that_are_not_revealed_only_show_their_back() {
        let widget = ItemRowWidget::new("Shop", 2, vec![slot("First"), slot("Second")]);

        let output = render(widget.revealed(1));

        assert!(output.contains("First"));
        assert!(!output.contains("Second"));
        assert!(output.contains('\u{2592}'));
    }

    #[test]
    fn focused_slot_has_a_thick_border() {
        let plain = render(ItemRowWidget::new("Shop", 2, vec![slot("A"), slot("B")]));
        let focused = render(
            ItemRowWidget::new("Shop", 2, vec![slot("A"), slot("B")]).focused(Some(1)),
        );

        assert!(!plain.contains('\u{250f}'));
        assert_eq!(focused.matches('\u{250f}').count(), 1);
    }

    #[test]
    fn slot_areas_match_where_slots_are_drawn() {
        let area = Rect::new(2, 1, 61, 9);

        let areas = ItemRowWidget::slot_areas(area, 3);

        assert_eq!(areas.len(), 3);
        assert!(areas.iter().all(|slot| area.contains(slot.as_position())));
        assert_eq!(areas[0].y, area.y + 1);
        assert!(areas[0].right() <= areas[1].x + 1);
        assert!(ItemRowWidget::slot_areas(area, 0).is_empty());
    }
}
