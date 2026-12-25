//! Item slots: jokers, consumables and whatever the shop sells.

use balatro_tui_core::{consumable::Consumable, scorer::JokerTrigger};
use balatro_tui_widgets::{
    ItemRowWidget,
    ItemSlot,
    theme::{JOKER_COLOR, MONEY_COLOR, PLANET_COLOR, SPECTRAL_COLOR, TAROT_COLOR},
};
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Margin, Rect},
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, Clear, Paragraph, Widget, Wrap},
};

use super::{Game, GameWidgetCache, focus::ShopRow};

/// What clicking an item slot also does besides showing its details.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum HitTarget {
    /// Nothing else.
    None,
    /// Moves the shop cursor there.
    Shop(ShopRow, usize),
    /// Moves the cursor of the open booster pack there.
    Pack(usize),
}

/// A drawn item slot, remembered for mouse hit testing.
#[derive(Clone, Debug)]
pub(super) struct SlotHit {
    /// Where the slot was drawn.
    pub(super) area: Rect,
    /// What the slot shows.
    pub(super) slot: ItemSlot,
    /// Cursor movement caused by clicking the slot.
    pub(super) target: HitTarget,
}

/// Color that tells consumables apart.
pub(super) const fn consumable_color(consumable: &Consumable) -> Color {
    match consumable {
        Consumable::Planet(_) => PLANET_COLOR,
        Consumable::Tarot(_) => TAROT_COLOR,
        Consumable::Spectral(_) => SPECTRAL_COLOR,
    }
}

impl Game {
    /// Slots for the jokers held. The joker that is firing shows what it adds.
    pub(super) fn joker_slots(&self, active: Option<JokerTrigger>) -> Vec<Option<ItemSlot>> {
        self.run
            .jokers()
            .iter()
            .enumerate()
            .map(|(index, joker)| {
                let footer = match active.filter(|trigger| trigger.index == index) {
                    Some(trigger) => {
                        let mut parts = vec![];
                        if trigger.chips > 0 {
                            parts.push(format!("+{} Chips", trigger.chips));
                        }
                        if trigger.multiplier > 0 {
                            parts.push(format!("+{} Mult", trigger.multiplier));
                        }
                        if trigger.x_mult > 1 {
                            parts.push(format!("X{} Mult", trigger.x_mult));
                        }
                        parts.join(" ")
                    }
                    None => format!("sell ${}", joker.sell_value()),
                };

                Some(ItemSlot {
                    name: joker.to_string(),
                    description: joker.description().to_owned(),
                    footer,
                    accent: Some(JOKER_COLOR),
                    unaffordable: false,
                })
            })
            .collect()
    }

    /// Slots for the consumables held.
    pub(super) fn consumable_slots(&self) -> Vec<Option<ItemSlot>> {
        self.run
            .consumables()
            .iter()
            .enumerate()
            .map(|(index, consumable)| {
                Some(ItemSlot {
                    name: consumable.name(),
                    description: consumable.description(),
                    footer: format!("use [{}]", index.saturating_add(1)),
                    accent: Some(consumable_color(consumable)),
                    unaffordable: false,
                })
            })
            .collect()
    }

    /// Draws a row of item slots and remembers them for mouse clicks.
    ///
    /// `target` maps the slot index to what clicking it should also do.
    pub(super) fn render_row(
        cache: &mut GameWidgetCache,
        frame: &mut Frame<'_>,
        area: Rect,
        widget: ItemRowWidget<'_>,
        capacity: usize,
        slots: &[Option<ItemSlot>],
        target: impl Fn(usize) -> HitTarget,
    ) {
        frame.render_widget(widget, area);

        for (index, slot_area) in ItemRowWidget::slot_areas(area, capacity)
            .into_iter()
            .enumerate()
        {
            if let Some(Some(slot)) = slots.get(index) {
                cache.slot_hits.push(SlotHit {
                    area: slot_area,
                    slot: slot.clone(),
                    target: target(index),
                });
            }
        }
    }

    /// Renders the popup with the full description of an item.
    pub(super) fn render_detail(frame: &mut Frame<'_>, area: Rect, slot: &ItemSlot) {
        let [popup] = Layout::vertical([Constraint::Length(11)])
            .flex(Flex::Center)
            .areas(area);
        let [popup] = Layout::horizontal([Constraint::Length(48)])
            .flex(Flex::Center)
            .areas(popup);
        let block = Block::bordered()
            .border_type(BorderType::Double)
            .border_style(Style::new().fg(slot.accent.unwrap_or(Color::White)))
            .title(Line::from(format!(" {} ", slot.name).bold()).centered());
        let inner = block.inner(popup).inner(Margin::new(2, 1));

        Clear.render(popup, frame.buffer_mut());
        block.render(popup, frame.buffer_mut());
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(slot.description.as_str()),
                Line::from(""),
                Line::from(slot.footer.as_str().fg(MONEY_COLOR)),
                Line::from(""),
                Line::from("Press any key or click to close".italic().dark_gray()),
            ])
            .wrap(Wrap { trim: true }),
            inner,
        );
    }
}
