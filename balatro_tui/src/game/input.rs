//! Reacts to keys, the mouse and the passing of time.

use balatro_tui_core::{
    consumable::Consumable,
    error::CoreError,
    run::RunState,
    shop::{CARD_SLOTS, PACK_SLOTS, Shop},
};
use balatro_tui_widgets::SelectableList;
use color_eyre::{Result, eyre::eyre};
use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use ratatui::layout::Position;

use super::{
    Game,
    focus::{ShopFocus, ShopRow, ShopSizes},
    items::HitTarget,
};
use crate::{animation::ScorerAnimation, event::Event, iter_index_ext::IterIndexExt};

impl Game {
    /// Passes an event on to the part of the game it is meant for.
    pub(super) fn dispatch_event(&mut self, event: Event) -> Result<()> {
        // Any key or click first closes the details popup.
        if self.detail.is_some()
            && matches!(
                event,
                Event::Key(_)
                    | Event::Mouse(crossterm::event::MouseEvent {
                        kind: MouseEventKind::Down(_),
                        ..
                    })
            )
        {
            self.detail = None;
            return Ok(());
        }

        self.handle_run_events(event)?;
        self.handle_round_events(event)?;
        self.handle_deck_events(event)?;
        self.handle_mouse_events(event)?;

        Ok(())
    }

    /// Whether the event only closes what is open on top of the game, such as a
    /// pop up or a booster pack, instead of quitting.
    pub(super) fn goes_back(&self, event: Event) -> bool {
        let escape = matches!(event, Event::Key(key) if key.code == KeyCode::Esc);
        let in_pack = self
            .run
            .shop()
            .is_some_and(|shop| shop.open_pack().is_some());

        escape && !self.too_small && (self.show_run_info || self.detail.is_some() || in_pack)
    }

    /// Event handler for handling game-specific input interface events.
    ///
    /// Returns a [`Result<bool>`] where the boolean value indicates whether to
    /// continue the game loop.
    pub(super) fn evaluate_exit<S>(event: Event, send: S) -> Result<bool>
    where
        S: FnOnce(Event),
    {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Intended: Unused events may skip implementation as required."
        )]
        match event {
            Event::Key(key_event) => match key_event.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    send(Event::Exit);
                }
                KeyCode::Char('c' | 'C') => {
                    if key_event.modifiers == KeyModifiers::CONTROL {
                        send(Event::Exit);
                    }
                }
                _ => (),
            },
            Event::Exit => return Ok(false),
            _ => (),
        }

        Ok(true)
    }

    /// Event handler for handling run-specific input interface events.
    pub(super) fn handle_run_events(&mut self, event: Event) -> Result<()> {
        if event != Event::Tick {
            return Ok(());
        }

        if let Some(animation) = self.animation.as_mut() {
            if animation.tick() {
                self.animation = None;
                self.played.clear();
            }
            return Ok(());
        }

        let was_in_round = self.run.round().is_some();
        self.run.update()?;
        if self.run.run_state() != RunState::Running {
            // A finished round may have returned its cards to the deck, so
            // nothing may be selected anymore.
            self.track_current_round()?;
        }
        if was_in_round && self.run.shop().is_some() {
            self.cache.card_list()?.blur();
            self.shop_focus = ShopFocus::default();
            self.message = None;
        }

        Ok(())
    }

    /// Event handler for handling round-specific input interface events.
    pub(super) fn handle_round_events(&mut self, event: Event) -> Result<()> {
        let Event::Key(key_event) = event else {
            return Ok(());
        };

        if self.show_run_info {
            if matches!(
                key_event.code,
                KeyCode::Char('i') | KeyCode::Enter | KeyCode::Esc
            ) {
                self.show_run_info = false;
            }
            return Ok(());
        }

        if let KeyCode::Char('i') = key_event.code {
            self.show_run_info = true;
            return Ok(());
        }

        if self.run.run_state() != RunState::Running {
            return Ok(());
        }

        if let Some(animation) = self.animation.as_mut() {
            // Any play key skips the animation instead of starting another hand.
            if matches!(key_event.code, KeyCode::Enter | KeyCode::Char('x')) {
                animation.skip();
            }
            return Ok(());
        }

        if self.run.shop().is_some() {
            return self.handle_shop_key(key_event.code);
        }

        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Intended: Unused events may skip implementation as required."
        )]
        match key_event.code {
            KeyCode::Enter => {
                if self.run.round_selection().is_some() {
                    self.run.begin_round()?;
                    self.track_current_round()?;
                    self.cache.card_list()?.deal_again();
                } else {
                    self.play_selected(true)?;
                }
            }
            KeyCode::Char('x') => self.play_selected(false)?,
            KeyCode::Char(digit @ '1'..='9') => {
                let index = usize::from(u8::try_from(digit).unwrap_or(b'1').saturating_sub(b'1'));
                self.use_consumable(index)?;
            }
            _ => (),
        }

        Ok(())
    }

    /// Reports expected shop errors to the player instead of failing.
    pub(super) fn report(&mut self, result: Result<(), CoreError>) -> Result<()> {
        match result {
            Ok(()) => {
                self.message = None;
                Ok(())
            }
            Err(error @ CoreError::ShopError(_)) => {
                self.message = Some(error.to_string());
                self.effects.shake();
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Uses the consumable in slot `index`, acting on the selected cards.
    pub(super) fn use_consumable(&mut self, index: usize) -> Result<()> {
        let targets = if self.run.round().is_some() {
            self.cache.card_list()?.selected().iter().collect::<Vec<_>>()
        } else {
            vec![]
        };
        let changes_hand = self
            .run
            .consumables()
            .get(index)
            .is_some_and(Consumable::needs_round);
        let result = self.run.use_consumable(index, &targets);
        if result.is_ok() && changes_hand {
            // The cards were changed, destroyed or sorted again, so the
            // selection no longer points at the same ones.
            self.track_current_round()?;
        }

        self.report(result)
    }

    /// Number of slots in each row of the shop.
    pub(super) fn shop_sizes(&self) -> ShopSizes {
        ShopSizes {
            cards: self.run.shop().map_or(CARD_SLOTS, |shop| shop.items().len()),
            consumables: self.run.consumable_slots(),
        }
    }

    /// Handles a key press on the shop screen.
    pub(super) fn handle_shop_key(&mut self, code: KeyCode) -> Result<()> {
        if self.run.shop().is_some_and(|shop| shop.open_pack().is_some()) {
            return self.handle_pack_key(code);
        }
        let sizes = self.shop_sizes();
        let pending_sale = self.cancel_sale();

        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Intended: Unused events may skip implementation as required."
        )]
        match code {
            KeyCode::Left => self.shop_focus.step(false, sizes),
            KeyCode::Right => self.shop_focus.step(true, sizes),
            KeyCode::Up => self.shop_focus.switch_row(false, sizes),
            KeyCode::Down => self.shop_focus.switch_row(true, sizes),
            KeyCode::Enter => {
                let column = self.shop_focus.column;
                match self.shop_focus.row {
                    ShopRow::Packs if column >= PACK_SLOTS => {
                        let result = self.run.buy_voucher();
                        self.report(result)?;
                    }
                    ShopRow::Packs => {
                        let result = self.run.buy_pack(column);
                        if result.is_ok() {
                            self.pack_focus = 0;
                            self.effects.reveal_pack();
                        }
                        self.report(result)?;
                    }
                    ShopRow::Items => {
                        let result = self.run.buy(column);
                        self.report(result)?;
                    }
                    ShopRow::Jokers => self.sell_joker(column, pending_sale == Some(column))?,
                    ShopRow::Consumables => self.use_consumable(column)?,
                }
            }
            KeyCode::Char('r') => {
                let result = self.run.reroll();
                if result.is_ok() {
                    self.effects.reveal_items();
                }
                self.report(result)?;
            }
            KeyCode::Char('n') => {
                self.run.leave_shop();
                self.message = None;
            }
            _ => (),
        }

        Ok(())
    }

    /// Sells a joker, or asks to confirm it first.
    fn sell_joker(&mut self, index: usize, confirmed: bool) -> Result<()> {
        if let Some(joker) = self.run.jokers().get(index).filter(|_| !confirmed) {
            self.message = Some(format!(
                "Press Enter again to sell {joker} for ${}",
                joker.sell_value()
            ));
            self.pending_sale = Some(index);
            return Ok(());
        }
        let result = self.run.sell_joker(index);

        self.report(result)
    }

    /// Forgets about the joker that was about to be sold, and returns it.
    fn cancel_sale(&mut self) -> Option<usize> {
        let pending = self.pending_sale.take();
        if pending.is_some() {
            self.message = None;
        }

        pending
    }

    /// Handles a key press while a booster pack is open.
    pub(super) fn handle_pack_key(&mut self, code: KeyCode) -> Result<()> {
        let choices = self
            .run
            .shop()
            .and_then(Shop::open_pack)
            .map_or(0, |open| open.choices().len());

        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Intended: Unused events may skip implementation as required."
        )]
        match code {
            KeyCode::Left if choices > 0 => {
                self.pack_focus = self
                    .pack_focus
                    .checked_sub(1)
                    .unwrap_or(choices.saturating_sub(1));
            }
            KeyCode::Right if choices > 0 => {
                self.pack_focus = self.pack_focus.saturating_add(1) % choices;
            }
            KeyCode::Enter => {
                let result = self.run.pick_pack_item(self.pack_focus);
                self.report(result)?;
            }
            KeyCode::Char('s') | KeyCode::Esc => {
                let result = self.run.skip_pack();
                self.report(result)?;
            }
            _ => (),
        }

        Ok(())
    }

    /// Plays (or discards) the currently selected cards.
    pub(super) fn play_selected(&mut self, play: bool) -> Result<()> {
        let Some(round) = self.run.round() else {
            return Ok(());
        };
        if (play && round.hands_count() == 0) || (!play && round.discards_count() == 0) {
            return Ok(());
        }
        let hand = round.hand().clone();
        let from_score = round.score();

        let wanted = hand
            .try_read()
            .map_err(|err| eyre!("Could not attain read lock for hand: {err}."))?
            .peek_at_index_set(self.cache.card_list()?.selected())?;
        if wanted.is_empty() {
            return Ok(());
        }

        let breakdown = if play {
            Some(self.run.preview_play(&wanted)?)
        } else {
            None
        };
        let broken_rule = round.broken_rule(&wanted)?;
        self.message = None;

        let mut selected = hand
            .try_write()
            .map_err(|err| eyre!("Could not attain write lock for hand: {err}."))?
            .drain_from_index_set(self.cache.card_list()?.selected())?;

        if let Some(breakdown) = breakdown {
            self.run.play_hand(&mut selected)?;
            if let Some(rule) = broken_rule {
                self.message = Some(format!("Scored nothing. {rule}"));
                self.effects.shake();
            }
            self.animation = Some(ScorerAnimation::new(&breakdown, from_score));
            self.played = wanted;
            // Played cards are always face up.
            for card in &mut self.played {
                card.face_down = false;
            }
            self.effects.play_cards();
        } else {
            self.run.discard_hand(&mut selected)?;
            self.effects.discard_cards(wanted);
        }

        self.track_current_round()
    }

    /// Event handler for handling deck-specific input interface events.
    pub(super) fn handle_deck_events(&mut self, event: Event) -> Result<()> {
        if self.show_run_info
            || self.run.round().is_none()
            || self.run.run_state() != RunState::Running
        {
            return Ok(());
        }

        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Intended: Unused events may skip implementation as required."
        )]
        if let Event::Key(key_event) = event {
            match key_event.code {
                KeyCode::Right => {
                    self.cache.card_list()?.move_next()?;
                }
                KeyCode::Left => {
                    self.cache.card_list()?.move_prev()?;
                }
                // Like with the mouse, cards cannot be selected while a hand is
                // being scored.
                KeyCode::Up if self.animation.is_none() => {
                    _ = self.cache.card_list()?.select()?;
                }
                KeyCode::Down if self.animation.is_none() => {
                    _ = self.cache.card_list()?.deselect()?;
                }
                _ => (),
            }
        }

        Ok(())
    }

    /// Event handler for handling mouse hover and click events.
    pub(super) fn handle_mouse_events(&mut self, event: Event) -> Result<()> {
        let Event::Mouse(mouse_event) = event else {
            return Ok(());
        };
        let position = Position::new(mouse_event.column, mouse_event.row);
        let over_run_info_button = self
            .cache
            .run_info_button_area
            .is_some_and(|area| area.contains(position));

        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "Intended: Unused events may skip implementation as required."
        )]
        match mouse_event.kind {
            MouseEventKind::Moved | MouseEventKind::Drag(_) => {
                self.hover_run_info = over_run_info_button;
                if !self.show_run_info && self.run.round().is_some() {
                    self.cache
                        .card_list()?
                        .hover_at(mouse_event.column, mouse_event.row);
                }
            }
            MouseEventKind::Down(MouseButton::Left) => {
                _ = self.cancel_sale();
                if self.show_run_info || over_run_info_button {
                    self.show_run_info = !self.show_run_info;
                } else if let Some(hit) = self
                    .cache
                    .slot_hits
                    .iter()
                    .find(|hit| hit.area.contains(position))
                    .cloned()
                {
                    match hit.target {
                        HitTarget::Shop(row, column) => self.shop_focus = ShopFocus { row, column },
                        HitTarget::Pack(index) => self.pack_focus = index,
                        HitTarget::None => (),
                    }
                    self.detail = Some(hit.slot);
                } else if self.animation.is_none()
                    && self.run.round().is_some()
                    && self.run.run_state() == RunState::Running
                {
                    _ = self
                        .cache
                        .card_list()?
                        .toggle_at(mouse_event.column, mouse_event.row);
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                if !self.show_run_info
                    && self.animation.is_none()
                    && self.run.run_state() == RunState::Running
                {
                    self.play_selected(true)?;
                }
            }
            _ => (),
        }

        Ok(())
    }
}
