//! Draws the shop and opened booster packs.

use std::str::FromStr;

use balatro_tui_core::{
    joker::MAX_JOKERS,
    pack::{OpenPack, PackItem},
    shop::{PACK_SLOTS, Shop, ShopItem},
};
use balatro_tui_widgets::{
    ITEM_SLOT_HEIGHT,
    ItemRowWidget,
    ItemSlot,
    TextBoxWidget,
    enhancement_color,
    render_big_text,
    theme::{
        CURSOR_COLOR, DANGER_COLOR, JOKER_COLOR, MONEY_COLOR, MULT_COLOR, PACK_COLOR, VOUCHER_COLOR,
    },
};
use color_eyre::Result;
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Margin, Rect},
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, Clear, Paragraph, Widget},
};

use super::{
    Game,
    GameWidgetCache,
    focus::ShopRow,
    items::{HitTarget, consumable_color},
    screens::{blind_name, help_line},
};
use crate::effects::draw_dimmed;

impl Game {
    /// Renders the shop.
    pub(super) fn render_shop(&self, cache: &mut GameWidgetCache, frame: &mut Frame<'_>, area: Rect, shop: &Shop) -> Result<()> {
        let cash_out = shop.cash_out();
        let focus = self.shop_focus;
        let in_pack = shop.open_pack().is_some();
        let focused_in = |row: ShopRow| {
            (focus.row == row && !in_pack).then_some(focus.column)
        };

        let slot_height = ITEM_SLOT_HEIGHT.saturating_add(2);
        let [_, header_area, offer_row, packs_row, held_row, help_area, _] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(5),
            Constraint::Length(slot_height),
            Constraint::Length(slot_height),
            Constraint::Length(slot_height),
            Constraint::Length(4),
            Constraint::Fill(1),
        ])
        .areas(area.inner(Margin::new(4, 0)));
        self.render_shop_header(frame, header_area, shop)?;
        let cursor_color = self.effects.cursor_color();
        let stock_revealed = self.effects.stock_revealed();
        let held_money = self.run.money();
        let affordable = |price: usize| price <= held_money;
        let [cash_out_area, offer_area] =
            Layout::horizontal([Constraint::Fill(2), Constraint::Fill(5)]).areas(offer_row);
        let [packs_area, voucher_area] =
            Layout::horizontal([Constraint::Fill(5), Constraint::Fill(3)]).areas(packs_row);
        let [jokers_area, consumables_area] =
            Layout::horizontal([Constraint::Fill(5), Constraint::Fill(3)]).areas(held_row);

        let money = |label: &str, amount: usize| {
            Line::from(vec![format!("{label:<22}").into(), format!("${amount}").fg(MONEY_COLOR)])
        };
        let cash_out_lines = vec![
            money("Blind reward", cash_out.blind_reward),
            money("Unused hands", cash_out.hands_bonus),
            money("Interest ($1 per $5)", cash_out.interest),
            money("Gold cards", cash_out.gold_cards),
            Line::from("-".repeat(26)),
            money("Cashed out", cash_out.total()),
            money("Money", self.effects.money.shown_or(self.run.money())),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, line)| {
            // The payout is counted out line by line.
            if index < stock_revealed {
                line
            } else {
                Line::default()
            }
        })
        .collect::<Vec<_>>();
        TextBoxWidget::bordered(cash_out_lines)
            .title("Cash Out")
            .padding(3)
            .flex(Flex::Center)
            .render(cash_out_area, frame.buffer_mut());

        let offer = shop
            .items()
            .iter()
            .map(|item| {
                item.map(|item| {
                    let price = self.run.price(item.cost().unwrap_or(0));
                    ItemSlot {
                        name: item.name(),
                        description: item.description(),
                        footer: format!("${price}"),
                        accent: Some(match &item {
                            ShopItem::Joker(_) => JOKER_COLOR,
                            ShopItem::Consumable(consumable) => consumable_color(consumable),
                        }),
                        unaffordable: !affordable(price),
                    }
                })
            })
            .collect::<Vec<_>>();
        let cards = offer.len();
        Self::render_row(
            cache,
            frame,
            offer_area,
            ItemRowWidget::new("Shop", cards, offer.clone())
                .focused(focused_in(ShopRow::Items))
                .cursor_color(cursor_color)
                .revealed(self.effects.items_revealed()),
            cards,
            &offer,
            |index| HitTarget::Shop(ShopRow::Items, index),
        );

        let packs = shop
            .packs()
            .iter()
            .map(|pack| {
                pack.map(|pack| {
                    let price = self.run.price(pack.cost());
                    ItemSlot {
                        name: pack.name(),
                        description: pack.description(),
                        footer: format!("${price}"),
                        accent: Some(PACK_COLOR),
                        unaffordable: !affordable(price),
                    }
                })
            })
            .collect::<Vec<_>>();
        let packs_focus = focused_in(ShopRow::Packs);
        Self::render_row(
            cache,
            frame,
            packs_area,
            ItemRowWidget::new("Booster Packs", PACK_SLOTS, packs.clone())
                .focused(packs_focus.filter(|column| *column < PACK_SLOTS))
                .cursor_color(cursor_color)
                .revealed(stock_revealed),
            PACK_SLOTS,
            &packs,
            |index| HitTarget::Shop(ShopRow::Packs, index),
        );
        let voucher = vec![shop.voucher().map(|voucher| {
            let price = self.run.price(voucher.cost());
            ItemSlot {
                name: voucher.to_string(),
                description: voucher.description().to_owned(),
                footer: format!("${price}"),
                accent: Some(VOUCHER_COLOR),
                unaffordable: !affordable(price),
            }
        })];
        Self::render_row(
            cache,
            frame,
            voucher_area,
            ItemRowWidget::new("Voucher", 1, voucher.clone())
                .focused(
                    packs_focus
                        .filter(|column| *column >= PACK_SLOTS)
                        .map(|_| 0),
                )
                .cursor_color(cursor_color)
                // The voucher is turned over after the packs.
                .revealed(stock_revealed.saturating_sub(PACK_SLOTS)),
            1,
            &voucher,
            |_| HitTarget::Shop(ShopRow::Packs, PACK_SLOTS),
        );

        let joker_slots = self.joker_slots(None);
        let consumable_slots = self.consumable_slots();
        let consumables_capacity = self.run.consumable_slots();
        Self::render_row(
            cache,
            frame,
            jokers_area,
            ItemRowWidget::new("Jokers", MAX_JOKERS, joker_slots.clone())
                .focused(focused_in(ShopRow::Jokers))
                .cursor_color(cursor_color),
            MAX_JOKERS,
            &joker_slots,
            |index| HitTarget::Shop(ShopRow::Jokers, index),
        );
        Self::render_row(
            cache,
            frame,
            consumables_area,
            ItemRowWidget::new("Consumables", consumables_capacity, consumable_slots.clone())
                .focused(focused_in(ShopRow::Consumables))
                .cursor_color(cursor_color),
            consumables_capacity,
            &consumable_slots,
            |index| HitTarget::Shop(ShopRow::Consumables, index),
        );

        let [message_area, help_area] =
            Layout::vertical([Constraint::Length(3), Constraint::Length(1)]).areas(help_area);
        if !in_pack {
            self.render_message(frame, message_area);
        }
        let enter = match focus.row {
            ShopRow::Items | ShopRow::Packs => "buy",
            ShopRow::Jokers => "sell",
            ShopRow::Consumables => "use",
        };
        frame.render_widget(
            help_line(&[
                ("\u{2190}\u{2192}", "select"),
                ("\u{2191}\u{2193}", "row"),
                ("Enter", enter),
                ("r", &format!("reroll (${})", shop.reroll_cost())),
                ("n", "next round"),
                ("click", "details"),
                ("i", "info"),
                ("q", "quit"),
            ]),
            help_area,
        );

        if let Some(open) = shop.open_pack() {
            self.render_open_pack(cache, frame, area, open);
        }

        Ok(())
    }

    /// Renders the title of the shop, next to what comes after it.
    pub(super) fn render_shop_header(&self, frame: &mut Frame<'_>, area: Rect, shop: &Shop) -> Result<()> {
        let next = shop.next();
        let target = next.blind.get_target_score(next.properties.ante)?;
        let blind_color = Color::from_str(next.blind.get_color()?)?;
        let [_, title_area, next_area] = Layout::horizontal([
            Constraint::Length(36),
            Constraint::Fill(1),
            Constraint::Length(36),
        ])
        .areas(area);

        render_big_text("SHOP", CURSOR_COLOR, title_area, frame.buffer_mut());
        let [next_area] = Layout::vertical([Constraint::Length(3)])
            .flex(Flex::Center)
            .areas(next_area);
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(vec![
                    "Next: ".into(),
                    blind_name(next.blind).fg(blind_color).bold(),
                ]),
                Line::from(vec![
                    "Score at least: ".into(),
                    target.to_string().fg(MULT_COLOR).bold(),
                ]),
                Line::from(vec![
                    "Ante: ".into(),
                    next.properties.ante.to_string().fg(CURSOR_COLOR).bold(),
                ]),
            ])
            .right_aligned(),
            next_area,
        );

        Ok(())
    }

    /// Renders the booster pack that is being opened, on top of the shop.
    pub(super) fn render_open_pack(&self, cache: &mut GameWidgetCache, frame: &mut Frame<'_>, area: Rect, open: &OpenPack) {
        let capacity = open.choices().len();
        let slot_height = ITEM_SLOT_HEIGHT.saturating_add(2);
        let [overlay] = Layout::vertical([Constraint::Length(slot_height.saturating_add(4))])
            .flex(Flex::Center)
            .areas(area);
        let [overlay] = Layout::horizontal([Constraint::Max(110)])
            .flex(Flex::Center)
            .areas(overlay.inner(Margin::new(4, 0)));

        let slots = open
            .choices()
            .iter()
            .map(|choice| {
                choice.as_ref().map(|item| ItemSlot {
                    name: item.name(),
                    description: item.description(),
                    footer: "pick".to_owned(),
                    accent: Some(match item {
                        PackItem::Joker(_) => JOKER_COLOR,
                        PackItem::Consumable(consumable) => consumable_color(consumable),
                        PackItem::Card(card) => {
                            card.enhancement.map_or(Color::White, enhancement_color)
                        }
                    }),
                    unaffordable: false,
                })
            })
            .collect::<Vec<_>>();
        let title = format!(
            "{} - choose {} ({} left)",
            open.pack().name(),
            open.pack().picks(),
            open.picks_left()
        );

        // What lies beneath cannot be clicked while the pack is open.
        cache.slot_hits.clear();
        draw_dimmed(area, frame.buffer_mut());
        Clear.render(overlay, frame.buffer_mut());
        let block = Block::bordered()
            .border_type(BorderType::Double)
            .border_style(Style::new().fg(PACK_COLOR));
        let inner = block.inner(overlay);
        frame.render_widget(block, overlay);
        let [row_area, message_area, help_area] = Layout::vertical([
            Constraint::Length(slot_height),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(inner);
        Self::render_row(
            cache,
            frame,
            row_area,
            ItemRowWidget::new(&title, capacity, slots.clone())
                .focused(Some(self.pack_focus))
                .cursor_color(self.effects.cursor_color())
                .revealed(self.effects.pack_revealed()),
            capacity,
            &slots,
            HitTarget::Pack,
        );
        frame.render_widget(
            help_line(&[
                ("\u{2190}\u{2192}", "select"),
                ("Enter", "pick"),
                ("s", "skip the pack"),
                ("click", "details"),
            ]),
            help_area,
        );
        if let Some(message) = self.message.as_deref() {
            frame.render_widget(
                Line::from(message.fg(DANGER_COLOR).bold()).centered(),
                message_area.offset(ratatui::layout::Offset {
                    x: i32::from(self.effects.shake_offset()),
                    y: 0,
                }).intersection(message_area),
            );
        }
    }
}
