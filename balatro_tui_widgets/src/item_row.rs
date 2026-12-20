use ratatui::{
    buffer::Buffer,
    layout::{Constraint, Layout, Margin, Rect},
    style::{Color, Modifier, Style, Stylize},
    symbols::border,
    text::Line,
    widgets::{Block, BorderType, Paragraph, Widget, Wrap},
};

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
}

impl Widget for ItemRowWidget<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let outer = Block::bordered()
            .border_type(BorderType::Rounded)
            .title(self.title.bold());
        outer.render(area, buf);

        for (index, slot_area) in Self::slot_areas(area, self.capacity).into_iter().enumerate() {
            let focused = self.focused == Some(index);
            let slot = self.slots.get(index).and_then(Option::as_ref);
            let block = Block::bordered()
                .border_set(if focused {
                    border::THICK
                } else {
                    border::ROUNDED
                })
                .border_style(if self.active == Some(index) {
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)
                } else if slot.is_some() {
                    Style::new()
                } else {
                    Style::new().fg(Color::DarkGray)
                });
            let content_area = block.inner(slot_area);
            block.render(slot_area, buf);

            let Some(slot) = slot else {
                Line::from("empty")
                    .centered()
                    .style(Style::new().fg(Color::DarkGray))
                    .render(content_area.inner(Margin::new(0, 1)), buf);
                continue;
            };

            let [name_area, description_area, footer_area] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Fill(1),
                Constraint::Length(1),
            ])
            .areas(content_area);

            Line::from(slot.name.as_str())
                .centered()
                .style(Style::new().add_modifier(Modifier::BOLD))
                .render(name_area, buf);
            Paragraph::new(slot.description.as_str())
                .centered()
                .wrap(Wrap { trim: true })
                .render(description_area, buf);
            Line::from(slot.footer.as_str())
                .centered()
                .yellow()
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
