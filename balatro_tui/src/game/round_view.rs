//! Draws the screen of a round being played.

use std::{num::NonZeroUsize, str::FromStr};

use balatro_tui_core::{card::Card, joker::MAX_JOKERS, round::Round, scorer::Scorer};
use balatro_tui_widgets::{
    BlindBadgeWidgetState,
    CARD_CONTENT_HEIGHT,
    CardListWidget,
    ITEM_SLOT_HEIGHT,
    ItemRowWidget,
    PLAYED_HAND_HEIGHT,
    PlayedCard,
    PlayedHandWidget,
    ROUND_INFO_WIDGET_HEIGHT,
    ROUND_SCORE_CONTENT_HEIGHT,
    RUN_INFO_BUTTON_HEIGHT,
    RUN_INFO_BUTTON_WIDTH,
    RUN_STATS_CONTENT_HEIGHT,
    RoundInfoWidget,
    RoundScoreWidget,
    RunInfoButtonWidget,
    RunStatsWidget,
    RunStatsWidgetState,
    SCORER_PREVIEW_CONTENT_HEIGHT,
    ScorerPreviewWidget,
    ScorerPreviewWidgetState,
    theme::{CHIPS_COLOR, DANGER_COLOR, MULT_COLOR, MUTED_COLOR, SUCCESS_COLOR},
};
use color_eyre::{
    Result,
    eyre::{OptionExt, eyre},
};
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Margin, Rect},
    style::{Color, Style, Stylize},
    text::Line,
    widgets::{Block, BorderType, Borders, Clear, Gauge, Paragraph, Widget},
};

use super::{Game, GameWidgetCache, MAXIMUM_SELECTABLE_CARDS, items::HitTarget, screens::help_line};
use crate::{animation::ScorerAnimation, iter_index_ext::IterIndexExt};

/// What a card added to the score, shown next to it on the table.
fn card_score_label(chips: usize, multiplier: usize) -> Line<'static> {
    let mut label = Line::from(format!("+{chips}").fg(CHIPS_COLOR));
    if multiplier > 0 {
        label.push_span(format!(" +{multiplier} Mult").fg(MULT_COLOR));
    }

    label.bold()
}

/// Distance left to go, out of `distance`, at `progress`.
fn slide_offset(distance: u16, progress: f32) -> i32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Intended: the result is within 0..=distance."
    )]
    {
        (f32::from(distance) * (1.0 - progress.clamp(0.0, 1.0))).round() as i32
    }
}

impl Game {
    /// Renders the base game screen for the round being played.
    #[expect(
        clippy::too_many_lines,
        reason = "Refactor: Create CoreRenderer structs to render core widgets."
    )]
    pub(super) fn render_round(&self, cache: &mut GameWidgetCache, frame: &mut Frame<'_>, area: Rect, round: &Round) -> Result<()> {
        // Prepare variables
        let selected_cards = round
            .hand()
            .try_read()
            .map_err(|err| eyre!("Could not attain read lock for hand: {err}."))?
            .peek_at_index_set(cache.card_list()?.selected())?;
        cache.card_list()?.set_rules(round.score_rules());
        cache
            .card_list()?
            .set_cursor_color(Some(self.effects.cursor_color()));
        // Cards that are face down must not give away what hand they make.
        let selected_hand = if selected_cards.iter().any(|card| card.face_down) {
            None
        } else {
            Scorer::get_scoring_hand(&selected_cards)?.0
        };
        let selected_hand_text = selected_hand.map(|scoring_hand| scoring_hand.to_string());
        let (chips, multiplier, level, hand_text, round_score) =
            if let Some(animation) = self.animation.as_ref() {
                (
                    animation.chips(),
                    animation.multiplier(),
                    animation.level(),
                    Some(animation.scoring_hand_text()),
                    animation.round_score(),
                )
            } else {
                let (level, chips, multiplier) = match selected_hand {
                    Some(scoring_hand) => self.run.preview_base(scoring_hand)?,
                    None => (NonZeroUsize::MIN, 0, 0),
                };
                (
                    chips,
                    multiplier,
                    level,
                    selected_hand_text.as_deref(),
                    round.score(),
                )
            };
        let round_score = self.effects.score.shown_or(round_score);
        let target_score = round.target_score()?;
        let blind = round.blind();
        let blind_color = Color::from_str(blind.get_color()?)?;
        let blind_text = blind.to_string();

        if cache
            .blind_badge
            .as_ref()
            .is_none_or(|badge| badge.color() != blind_color)
        {
            cache.blind_badge = Some(BlindBadgeWidgetState::new(blind_color));
        }

        // Prepare areas. Heights are inferred from the widgets' content.
        let [meta_area, play_area] =
            Layout::horizontal([Constraint::Percentage(25), Constraint::Fill(1)]).areas(area);
        let [
            round_info_area,
            round_score_area,
            progress_area,
            scoring_area,
            run_stats_area,
        ] = Layout::vertical([
            Constraint::Length(ROUND_INFO_WIDGET_HEIGHT.saturating_add(2)),
            Constraint::Length(ROUND_SCORE_CONTENT_HEIGHT.saturating_add(2)),
            Constraint::Length(1),
            Constraint::Length(SCORER_PREVIEW_CONTENT_HEIGHT.saturating_add(2)),
            Constraint::Length(RUN_STATS_CONTENT_HEIGHT.saturating_add(2)),
        ])
        .flex(Flex::Center)
        .areas(meta_area.inner(Margin::new(1, 0)));
        let [top_area, deck_area] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(10)]).areas(play_area);
        let [deck_area, help_area] = Layout::vertical([
            Constraint::Length(CARD_CONTENT_HEIGHT),
            Constraint::Length(1),
        ])
        .areas(deck_area);
        let [button_row, panels_area, table_area] = Layout::vertical([
            Constraint::Length(RUN_INFO_BUTTON_HEIGHT),
            Constraint::Length(ITEM_SLOT_HEIGHT.saturating_add(2)),
            Constraint::Fill(1),
        ])
        .areas(top_area);
        let [message_area, run_info_button_area] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(RUN_INFO_BUTTON_WIDTH),
        ])
        .areas(button_row);
        let [jokers_area, consumables_area] =
            Layout::horizontal([Constraint::Fill(5), Constraint::Fill(2)]).areas(panels_area);
        cache.run_info_button_area = Some(run_info_button_area);
        self.render_message(frame, message_area);

        // Render containers
        frame.render_widget(
            Block::new().borders(Borders::LEFT | Borders::RIGHT),
            meta_area,
        );
        frame.render_widget(
            Block::bordered()
                .border_type(BorderType::Rounded)
                .border_style(Style::new().fg(blind_color)),
            round_info_area,
        );
        frame.render_widget(
            Block::bordered().border_type(BorderType::Rounded),
            round_score_area,
        );
        frame.render_widget(
            Block::bordered().border_type(BorderType::Rounded),
            scoring_area,
        );

        // Render widgets
        frame.render_stateful_widget(
            RoundInfoWidget::new()
                .blind_text(&blind_text)
                .description(blind.get_description())
                .reward(blind.get_reward()?)
                .target_score(target_score),
            round_info_area.inner(Margin::new(1, 1)),
            cache
                .blind_badge
                .as_mut()
                .ok_or_eyre("Blind badge state not initialized yet.")?,
        );
        frame.render_stateful_widget(
            RoundScoreWidget::new(),
            round_score_area.inner(Margin::new(1, 1)),
            &mut { round_score },
        );
        Self::render_progress(
            frame,
            progress_area.inner(Margin::new(1, 0)),
            round_score,
            target_score,
        );
        frame.render_stateful_widget(
            ScorerPreviewWidget::new()
                .scoring_hand_text(hand_text)
                .lit(
                    self.effects.chips.is_active(),
                    self.effects.multiplier.is_active(),
                ),
            scoring_area.inner(Margin::new(1, 1)),
            &mut ScorerPreviewWidgetState {
                chips,
                level,
                multiplier,
            },
        );
        frame.render_stateful_widget(
            RunStatsWidget::new(),
            run_stats_area,
            &mut RunStatsWidgetState {
                hands: round.hands_count(),
                discards: round.discards_count(),
                money: self.effects.money.shown_or(self.run.money()),
                ante: round.properties().ante,
                round: round.properties().round_number,
            },
        );
        frame.render_widget(
            RunInfoButtonWidget::new().highlighted(self.hover_run_info),
            run_info_button_area,
        );
        let active = self
            .animation
            .as_ref()
            .and_then(ScorerAnimation::active_trigger);
        let joker_slots = self.joker_slots(active);
        let consumable_slots = self.consumable_slots();
        let consumables_capacity = self.run.consumable_slots();
        Self::render_row(
            cache,
            frame,
            jokers_area,
            ItemRowWidget::new("Jokers", MAX_JOKERS, joker_slots.clone())
                .active(active.map(|trigger| trigger.index))
                .cursor_color(self.effects.cursor_color()),
            MAX_JOKERS,
            &joker_slots,
            |_| HitTarget::None,
        );
        Self::render_row(
            cache,
            frame,
            consumables_area,
            ItemRowWidget::new("Consumables", consumables_capacity, consumable_slots.clone()),
            consumables_capacity,
            &consumable_slots,
            |_| HitTarget::None,
        );
        self.render_table(frame, table_area, round, &selected_cards);
        frame.render_stateful_widget(CardListWidget::new(), deck_area, cache.card_list()?);
        frame.render_widget(
            help_line(&[
                ("\u{2190}\u{2192}", "move"),
                ("\u{2191}\u{2193}", "select / deselect"),
                ("Enter", "play"),
                ("x", "discard"),
                ("1-9", "use consumable"),
                ("i", "info"),
                ("q", "quit"),
            ]),
            help_area,
        );
        self.render_card_tooltip(cache, frame, area, round)?;

        Ok(())
    }

    /// Shows the message to the player, if there is one, in a box that shakes
    /// when it is new.
    pub(super) fn render_message(&self, frame: &mut Frame<'_>, area: Rect) {
        let Some(message) = self.message.as_deref() else {
            return;
        };
        let width = u16::try_from(message.chars().count().saturating_add(4)).unwrap_or(u16::MAX);
        let [mut message_area] = Layout::horizontal([Constraint::Length(width)])
            .flex(Flex::Center)
            .areas(area);
        message_area.x = message_area.x.saturating_add(self.effects.shake_offset());

        frame.render_widget(
            Paragraph::new(Line::from(message.bold()).centered())
                .fg(DANGER_COLOR)
                .block(Block::bordered().border_type(BorderType::Rounded)),
            message_area.intersection(area),
        );
    }

    /// Shows how much of the target score was reached.
    pub(super) fn render_progress(frame: &mut Frame<'_>, area: Rect, score: usize, target: usize) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "Intended: the bar is far less precise than the score."
        )]
        let ratio = (score as f64 / target.max(1) as f64).clamp(0.0, 1.0);
        let color = if score >= target {
            SUCCESS_COLOR
        } else {
            MULT_COLOR
        };

        frame.render_widget(
            Gauge::default()
                .ratio(ratio)
                .use_unicode(true)
                .label(format!("{:.0}%", ratio * 100.0).bold())
                .gauge_style(Style::new().fg(color).bg(Color::Rgb(45, 45, 45))),
            area,
        );
    }

    /// Shows the cards that are being scored or were just discarded, or how
    /// many cards are selected.
    pub(super) fn render_table(&self, frame: &mut Frame<'_>, area: Rect, round: &Round, selected: &[Card]) {
        let [table] = Layout::vertical([Constraint::Length(PLAYED_HAND_HEIGHT)]).areas(area);
        let rules = round.score_rules();
        let on_table = |card: &Card, label: Option<Line<'static>>| PlayedCard {
            card: *card,
            label,
            debuffed: rules.is_debuffed(card),
        };

        if let Some(animation) = self.animation.as_ref() {
            let cards = self
                .played
                .iter()
                .enumerate()
                .map(|(index, card)| {
                    let label = animation
                        .card_score(index)
                        .map(|(chips, multiplier)| card_score_label(chips, multiplier));
                    on_table(card, label)
                })
                .collect::<Vec<_>>();
            frame.render_widget(
                PlayedHandWidget::new(cards)
                    .active(animation.active_card())
                    .offset(0, slide_offset(table.height, self.effects.slide.progress())),
                table,
            );
        } else if self.effects.discard.is_active() {
            let cards = self
                .effects
                .discarded
                .iter()
                .map(|card| on_table(card, None))
                .collect::<Vec<_>>();
            // Discarded cards leave to the right, faster and faster.
            let gone = self.effects.discard.elapsed_share().powi(2);
            frame.render_widget(
                PlayedHandWidget::new(cards).offset(slide_offset(table.width, 1.0 - gone), 0),
                table,
            );
        } else {
            let count = format!("{} / {MAXIMUM_SELECTABLE_CARDS} selected", selected.len());
            let hint = if selected.is_empty() {
                Line::from(format!("Select up to {MAXIMUM_SELECTABLE_CARDS} cards"))
                    .fg(MUTED_COLOR)
            } else if let Ok(Some(rule)) = round.broken_rule(selected) {
                Line::from(format!("{count}, will score nothing. {rule}")).fg(DANGER_COLOR)
            } else {
                Line::from(count)
                    .fg(self.effects.cursor_color())
            };
            let [hint_area] = Layout::vertical([Constraint::Length(1)])
                .flex(Flex::Center)
                .areas(table);
            frame.render_widget(hint.centered(), hint_area);
        }
    }

    /// Shows what is special about the card under the cursor or the mouse.
    pub(super) fn render_card_tooltip(&self, cache: &mut GameWidgetCache, frame: &mut Frame<'_>, area: Rect, round: &Round) -> Result<()> {
        let Some(index) = cache.card_list()?.pos() else {
            return Ok(());
        };
        let Some(card) = round
            .hand()
            .try_read()
            .map_err(|err| eyre!("Could not attain read lock for hand: {err}."))?
            .get(index)
            .copied()
        else {
            return Ok(());
        };
        let Some(card_area) = cache.card_list()?.hit_area(index) else {
            return Ok(());
        };

        let mut lines = vec![];
        if card.face_down {
            lines.push(Line::from("Face down".bold()));
        } else {
            if let Some(enhancement) = card.enhancement {
                lines.push(Line::from(enhancement.name().bold()));
                lines.push(Line::from(enhancement.description()));
            }
            if let Some(seal) = card.seal {
                lines.push(Line::from(seal.name().bold()));
                lines.push(Line::from(seal.description()));
            }
            if round.score_rules().is_debuffed(&card) {
                lines.push(Line::from("Debuffed: scores nothing".red()));
            }
        }
        if lines.is_empty() {
            return Ok(());
        }

        let width = lines
            .iter()
            .map(Line::width)
            .max()
            .unwrap_or(0)
            .saturating_add(4);
        let width = u16::try_from(width).unwrap_or(u16::MAX).min(area.width);
        let height = u16::try_from(lines.len()).unwrap_or(0).saturating_add(2);
        let x = card_area
            .x
            .min(area.right().saturating_sub(width));
        let y = card_area.y.saturating_sub(height);
        let tooltip = Rect::new(x, y, width, height);

        Clear.render(tooltip, frame.buffer_mut());
        frame.render_widget(
            Paragraph::new(lines).block(Block::bordered().border_type(BorderType::Rounded)),
            tooltip,
        );

        Ok(())
    }
}
