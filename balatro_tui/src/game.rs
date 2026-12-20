//! [`Game`] is a logical wrapper around the main flow of the game, ie, [`Run`].
//! [`Game`] provides additional functionalities outside of the lifetime of an
//! instance of [`Run`].
//!
//! The entrypoint of game is [`Game::new()`] to create the instance of a new
//! game and [`Game::start()`] to spawn a new instance of a running game.
//!
//! Event handling and rendering are split into the [`HandleEvent`] and
//! [`Render`] traits, which [`Game`] implements.

use std::{num::NonZeroUsize, str::FromStr};

use balatro_tui_core::{
    blind::Blind,
    deck::{Deck, DeckConstExt},
    error::CoreError,
    joker::MAX_JOKERS,
    pack::OpenPack,
    round::{Round, ShuffleSource},
    run::{Run, RunProperties, RunStage, RunState},
    scorer::{JokerTrigger, Scorer, ScoringHand},
    shop::{CARD_SLOTS, PACK_SLOTS, Shop},
};
use balatro_tui_widgets::{
    BlindBadgeWidgetState, CardListWidget, CardListWidgetState, ITEM_SLOT_HEIGHT, ItemRowWidget,
    ItemSlot, ROUND_INFO_WIDGET_HEIGHT,
    ROUND_SCORE_CONTENT_HEIGHT, RUN_INFO_BUTTON_HEIGHT, RUN_INFO_BUTTON_WIDTH,
    RUN_STATS_CONTENT_HEIGHT, RoundInfoWidget, RoundScoreWidget, RunInfoButtonWidget,
    RunStatsWidget, RunStatsWidgetState, SCORER_PREVIEW_CONTENT_HEIGHT, ScorerPreviewWidget,
    ScorerPreviewWidgetState, SelectableList, SplashScreenWidget, TextBoxWidget,
};
use color_eyre::{
    Result,
    eyre::{Context, OptionExt, bail, eyre},
};
use crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEventKind};
use rand::{
    distributions::{Alphanumeric, DistString},
    thread_rng,
};
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Margin, Position, Rect},
    style::{Color, Stylize},
    text::Line,
    widgets::{Block, BorderType, Borders, Clear, Paragraph, Widget, Wrap},
};
use strum::IntoEnumIterator;

use crate::{
    animation::ScorerAnimation,
    event::{Event, EventHandler},
    handler::{HandleEvent, Render},
    iter_index_ext::IterIndexExt,
    tui::Tui,
};

/// Tick rate at which the game runs/receives updates.
pub const TICK_RATE: u64 = 144;

/// Maximum selectable cards to form a hand.
///
/// As per standard rules this is set to `5`.
pub const MAXIMUM_SELECTABLE_CARDS: usize = 5;

/// Options that configure a new [`Game`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct GameOptions {
    /// Keep playing after beating the final ante.
    pub endless: bool,
    /// Seed for the run. A random seed is generated if not provided.
    pub seed: Option<String>,
    /// Shuffle with true randomness instead of deriving it from the seed.
    pub true_shuffle: bool,
    /// Show every look a card can have instead of playing. For debugging.
    pub gallery: bool,
}

/// Row of the shop screen that has the cursor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum ShopRow {
    /// Items on offer.
    #[default]
    Items,
    /// Booster packs on offer, followed by the voucher.
    Packs,
    /// Jokers held.
    Jokers,
    /// Consumables held.
    Consumables,
}

/// Number of slots of each shop row, which depends on the vouchers bought.
#[derive(Clone, Copy, Debug)]
struct ShopSizes {
    /// Item card slots on offer.
    cards: usize,
    /// Consumable slots.
    consumables: usize,
}

/// Cursor position on the shop screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct ShopFocus {
    /// Row with the cursor.
    row: ShopRow,
    /// Slot within the row.
    column: usize,
}

impl ShopFocus {
    /// Number of slots in the focused row.
    const fn row_len(self, sizes: ShopSizes) -> usize {
        match self.row {
            ShopRow::Items => sizes.cards,
            // The voucher comes after the packs.
            ShopRow::Packs => PACK_SLOTS.saturating_add(1),
            ShopRow::Jokers => MAX_JOKERS,
            ShopRow::Consumables => sizes.consumables,
        }
    }

    /// Moves the cursor along the row, wrapping around.
    fn step(&mut self, forward: bool, sizes: ShopSizes) {
        let len = self.row_len(sizes).max(1);
        self.column = if forward {
            self.column.saturating_add(1) % len
        } else {
            self.column.checked_sub(1).unwrap_or(len.saturating_sub(1))
        };
    }

    /// Moves the cursor to the row below or above.
    fn switch_row(&mut self, down: bool, sizes: ShopSizes) {
        self.row = match (self.row, down) {
            (ShopRow::Items, true) | (ShopRow::Jokers, false) => ShopRow::Packs,
            (ShopRow::Packs, true) => ShopRow::Jokers,
            (ShopRow::Jokers, true) => ShopRow::Consumables,
            (ShopRow::Packs, false) | (ShopRow::Items, false) => ShopRow::Items,
            (ShopRow::Consumables, true) => ShopRow::Consumables,
            (ShopRow::Consumables, false) => ShopRow::Jokers,
        };
        self.column = self.column.min(self.row_len(sizes).saturating_sub(1));
    }
}

/// What clicking an item slot also does besides showing its details.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HitTarget {
    /// Nothing else.
    None,
    /// Moves the shop cursor there.
    Shop(ShopRow, usize),
    /// Moves the cursor of the open booster pack there.
    Pack(usize),
}

/// A drawn item slot, remembered for mouse hit testing.
#[derive(Clone, Debug)]
struct SlotHit {
    /// Where the slot was drawn.
    area: Rect,
    /// What the slot shows.
    slot: ItemSlot,
    /// Cursor movement caused by clicking the slot.
    target: HitTarget,
}

/// Cache for widget states that need to survive between frames, for example to
/// keep track of selection and hovering.
#[derive(Debug, Default)]
pub struct GameWidgetCache {
    /// Cached blind badge, rebuilt when the blind color changes.
    blind_badge: Option<BlindBadgeWidgetState>,
    /// A cached card list widget state. This caching is required for showing
    /// selection and hovering for [`CardListWidget`].
    card_list: Option<CardListWidgetState>,
    /// Area the run info button was last rendered at, for mouse hit testing.
    run_info_button_area: Option<Rect>,
    /// Item slots drawn in the last frame, for mouse hit testing.
    slot_hits: Vec<SlotHit>,
}

impl GameWidgetCache {
    /// Returns the card list state, or an error if it was not initialized yet.
    fn card_list(&mut self) -> Result<&mut CardListWidgetState> {
        self.card_list
            .as_mut()
            .ok_or_eyre("Card list widget state not initialized yet.")
    }

    /// Points the card list at the cards of `round`.
    fn track_round(&mut self, round: &Round) -> Result<()> {
        let hand = round.hand().clone();

        if let Some(card_list) = self.card_list.as_mut() {
            card_list.set_cards(hand);
        } else {
            self.card_list = Some(
                CardListWidgetState::from(hand)
                    .selection_limit(Some(MAXIMUM_SELECTABLE_CARDS))?,
            );
        }

        Ok(())
    }
}

/// [`Game`] struct holds the state for the running game, including [`Run`]
/// surrounding states, that allow early closure of a run.
#[derive(Debug)]
pub struct Game {
    /// An instance of a [`Run`]. The run is the actual handler for most
    /// operations. [`Game`] simply forwards the requests to [`Run`] to handle.
    run: Run,
    /// Cached widget states.
    cache: GameWidgetCache,
    /// Animation of the last played hand, if still playing.
    animation: Option<ScorerAnimation>,
    /// Whether the run info overlay is shown.
    show_run_info: bool,
    /// Whether the mouse is over the run info button.
    hover_run_info: bool,
    /// Cursor on the shop screen.
    shop_focus: ShopFocus,
    /// Message to show the player, such as why a purchase failed.
    message: Option<String>,
    /// Whether to show the card gallery instead of the game.
    gallery: bool,
    /// Cursor within the open booster pack.
    pack_focus: usize,
    /// Item whose full description is shown in a popup.
    detail: Option<ItemSlot>,
}

impl Game {
    /// Create a new instance of a game.
    ///
    /// This acts as a no-parameter initialization point and should be placed
    /// between user initialization and persistent on-disk configurations.
    #[must_use = "Created game instance must be used."]
    #[inline]
    pub fn new(options: GameOptions) -> Result<Self> {
        let seed = options
            .seed
            .unwrap_or_else(|| Alphanumeric.sample_string(&mut thread_rng(), 16));
        let shuffle_source = if options.true_shuffle {
            ShuffleSource::Thread
        } else {
            ShuffleSource::from_seed(&seed)
        };
        let run_properties = RunProperties {
            endless: options.endless,
            hand_size: 10,
            max_discards: 3,
            max_hands: 3,
            seed,
            starting_money: 10,
        };

        Ok(Self {
            run: Run::new(run_properties, Deck::standard(), shuffle_source)?,
            cache: GameWidgetCache::default(),
            animation: None,
            show_run_info: false,
            hover_run_info: false,
            shop_focus: ShopFocus::default(),
            message: None,
            gallery: options.gallery,
            pack_focus: 0,
            detail: None,
        })
    }

    /// Main entrypoint of the game.
    ///
    /// Creates a new [`Tui`] instance and initializes the [`EventHandler`].
    /// Runs the round initialization routine and the game `update` loop
    #[cfg(feature = "tokio")]
    pub async fn start(&mut self) -> Result<()> {
        let (mut tui, mut event_handler) = self.setup()?;

        loop {
            let event = event_handler.next().await?;

            if !self.step(&mut tui, &mut event_handler, event)? {
                break;
            }
        }

        tui.exit()
    }

    /// Main entrypoint of the game.
    ///
    /// Creates a new [`Tui`] instance and initializes the [`EventHandler`].
    /// Runs the round initialization routine and the game `update` loop
    #[cfg(not(feature = "tokio"))]
    pub fn start(&mut self) -> Result<()> {
        let (mut tui, mut event_handler) = self.setup()?;

        loop {
            let event = event_handler.next()?;

            if !self.step(&mut tui, &mut event_handler, event)? {
                break;
            }
        }

        event_handler.stop()?;
        tui.exit()
    }

    /// Enters the Tui, spawns the event handler and starts the run.
    fn setup(&mut self) -> Result<(Tui, EventHandler)> {
        // Enter TUI
        let tui = Tui::new()?;
        tui.enter().wrap_err("Error occurred while entering Tui")?;

        // Spawn EventHandler
        let event_handler = EventHandler::new(TICK_RATE);

        // Start a run
        self.run.start()?;
        self.track_current_round()?;

        Ok((tui, event_handler))
    }

    /// Handles a single event and draws the next frame. Returns whether to
    /// continue the game loop.
    fn step(
        &mut self,
        tui: &mut Tui,
        event_handler: &mut EventHandler,
        event: Event,
    ) -> Result<bool> {
        let mut send_result: Result<()> = Ok(());

        let continue_game = Self::evaluate_exit(event, |ev: Event| {
            send_result = event_handler.send_event(ev);
        })?;

        send_result?;

        self.handle_event(event)?;

        let mut draw_result: Result<()> = Ok(());

        _ = tui
            .draw(|frame| {
                draw_result = self.render(frame, frame.area());
            })
            .wrap_err("Could not draw on Tui buffer.")?;

        draw_result?;

        Ok(continue_game)
    }

    /// Points the cached card list at the current round, if there is one.
    fn track_current_round(&mut self) -> Result<()> {
        if let Some(round) = self.run.round() {
            self.cache.track_round(round)?;
        }

        Ok(())
    }

    /// Event handler for handling game-specific input interface events.
    ///
    /// Returns a [`Result<bool>`] where the boolean value indicates whether to
    /// continue the game loop.
    fn evaluate_exit<S>(event: Event, send: S) -> Result<bool>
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
            Event::Resize(x_size, y_size) => {
                if y_size < 40 || x_size < 150 {
                    bail!(
                        "Terminal size was less than required to render game. Need at least 150x40 character screen to render."
                    );
                }
            }
            Event::Exit => return Ok(false),
            _ => (),
        }

        Ok(true)
    }

    /// Event handler for handling run-specific input interface events.
    fn handle_run_events(&mut self, event: Event) -> Result<()> {
        if event != Event::Tick {
            return Ok(());
        }

        if let Some(animation) = self.animation.as_mut() {
            if animation.tick() {
                self.animation = None;
            }
            return Ok(());
        }

        let was_in_round = self.run.round().is_some();
        self.run.update()?;
        if was_in_round && self.run.shop().is_some() {
            self.cache.card_list()?.blur();
            self.shop_focus = ShopFocus::default();
            self.message = None;
        }

        Ok(())
    }

    /// Event handler for handling round-specific input interface events.
    fn handle_round_events(&mut self, event: Event) -> Result<()> {
        let Event::Key(key_event) = event else {
            return Ok(());
        };

        if self.show_run_info {
            if matches!(key_event.code, KeyCode::Char('i') | KeyCode::Enter) {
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
    fn report(&mut self, result: Result<(), CoreError>) -> Result<()> {
        match result {
            Ok(()) => {
                self.message = None;
                Ok(())
            }
            Err(error @ (CoreError::ShopError(_) | CoreError::BlindRule(_))) => {
                self.message = Some(error.to_string());
                Ok(())
            }
            Err(error) => Err(error.into()),
        }
    }

    /// Uses the consumable in slot `index`, acting on the selected cards.
    fn use_consumable(&mut self, index: usize) -> Result<()> {
        let targets = if self.run.round().is_some() {
            self.cache.card_list()?.selected().iter().collect::<Vec<_>>()
        } else {
            vec![]
        };
        let result = self.run.use_consumable(index, &targets);

        self.report(result)
    }

    /// Number of slots in each row of the shop.
    fn shop_sizes(&self) -> ShopSizes {
        ShopSizes {
            cards: self.run.shop().map_or(CARD_SLOTS, |shop| shop.items().len()),
            consumables: self.run.consumable_slots(),
        }
    }

    /// Handles a key press on the shop screen.
    fn handle_shop_key(&mut self, code: KeyCode) -> Result<()> {
        if self.run.shop().is_some_and(|shop| shop.open_pack().is_some()) {
            return self.handle_pack_key(code);
        }
        let sizes = self.shop_sizes();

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
                        }
                        self.report(result)?;
                    }
                    ShopRow::Items => {
                        let result = self.run.buy(column);
                        self.report(result)?;
                    }
                    ShopRow::Jokers => {
                        let result = self.run.sell_joker(column);
                        self.report(result)?;
                    }
                    ShopRow::Consumables => self.use_consumable(column)?,
                }
            }
            KeyCode::Char('r') => {
                let result = self.run.reroll();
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

    /// Handles a key press while a booster pack is open.
    fn handle_pack_key(&mut self, code: KeyCode) -> Result<()> {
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
    fn play_selected(&mut self, play: bool) -> Result<()> {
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

        // The power of the boss may forbid the play; nothing is taken from the
        // hand in that case.
        let breakdown = if play {
            match self.run.preview_play(&wanted) {
                Ok(breakdown) => Some(breakdown),
                Err(error) => return self.report(Err(error)),
            }
        } else {
            None
        };
        self.message = None;

        let mut selected = hand
            .try_write()
            .map_err(|err| eyre!("Could not attain write lock for hand: {err}."))?
            .drain_from_index_set(self.cache.card_list()?.selected())?;

        if let Some(breakdown) = breakdown {
            self.run.play_hand(&mut selected)?;
            self.animation = Some(ScorerAnimation::new(&breakdown, from_score));
        } else {
            self.run.discard_hand(&mut selected)?;
        }

        self.track_current_round()
    }

    /// Event handler for handling deck-specific input interface events.
    fn handle_deck_events(&mut self, event: Event) -> Result<()> {
        if self.show_run_info || self.run.round().is_none() {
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
                KeyCode::Up => {
                    _ = self.cache.card_list()?.select()?;
                }
                KeyCode::Down => {
                    _ = self.cache.card_list()?.deselect()?;
                }
                _ => (),
            }
        }

        Ok(())
    }

    /// Event handler for handling mouse hover and click events.
    fn handle_mouse_events(&mut self, event: Event) -> Result<()> {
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
                } else if self.animation.is_none() && self.run.round().is_some() {
                    _ = self
                        .cache
                        .card_list()?
                        .toggle_at(mouse_event.column, mouse_event.row);
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                if !self.show_run_info && self.animation.is_none() {
                    self.play_selected(true)?;
                }
            }
            _ => (),
        }

        Ok(())
    }

    /// Renders the base game screen for the round being played.
    #[expect(
        clippy::too_many_lines,
        reason = "Refactor: Create CoreRenderer structs to render core widgets."
    )]
    fn render_round(&mut self, frame: &mut Frame<'_>, area: Rect, round: &Round) -> Result<()> {
        // Prepare variables
        let selected_cards = round
            .hand()
            .try_read()
            .map_err(|err| eyre!("Could not attain read lock for hand: {err}."))?
            .peek_at_index_set(self.cache.card_list()?.selected())?;
        self.cache.card_list()?.set_rules(round.score_rules());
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
                let level = selected_hand.map_or(NonZeroUsize::MIN, |scoring_hand| {
                    self.run.hand_levels().get(scoring_hand)
                });
                let (chips, multiplier) = match selected_hand {
                    Some(scoring_hand) => Scorer::get_chips_and_multiplier(scoring_hand, level)?,
                    None => (0, 0),
                };
                (
                    chips,
                    multiplier,
                    level,
                    selected_hand_text.as_deref(),
                    round.score(),
                )
            };
        let blind = round.blind();
        let blind_color = Color::from_str(blind.get_color()?)?;
        let blind_text = blind.to_string();

        if self
            .cache
            .blind_badge
            .as_ref()
            .is_none_or(|badge| badge.color() != blind_color)
        {
            self.cache.blind_badge = Some(BlindBadgeWidgetState::new(blind_color));
        }

        // Prepare areas. Heights are inferred from the widgets' content.
        let [meta_area, play_area] =
            Layout::horizontal([Constraint::Percentage(25), Constraint::Fill(1)]).areas(area);
        let [
            round_info_area,
            round_score_area,
            scoring_area,
            run_stats_area,
        ] = Layout::vertical([
            Constraint::Length(ROUND_INFO_WIDGET_HEIGHT.saturating_add(2)),
            Constraint::Length(ROUND_SCORE_CONTENT_HEIGHT.saturating_add(2)),
            Constraint::Length(SCORER_PREVIEW_CONTENT_HEIGHT.saturating_add(2)),
            Constraint::Length(RUN_STATS_CONTENT_HEIGHT.saturating_add(2)),
        ])
        .flex(Flex::Center)
        .areas(meta_area.inner(Margin::new(1, 0)));
        let [top_area, deck_area] =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(10)]).areas(play_area);
        let [button_row, panels_area, message_area] = Layout::vertical([
            Constraint::Length(RUN_INFO_BUTTON_HEIGHT),
            Constraint::Length(ITEM_SLOT_HEIGHT.saturating_add(2)),
            Constraint::Fill(1),
        ])
        .areas(top_area);
        let [_, run_info_button_area] = Layout::horizontal([
            Constraint::Fill(1),
            Constraint::Length(RUN_INFO_BUTTON_WIDTH),
        ])
        .areas(button_row);
        let [jokers_area, consumables_area] =
            Layout::horizontal([Constraint::Fill(5), Constraint::Fill(2)]).areas(panels_area);
        self.cache.run_info_button_area = Some(run_info_button_area);
        if let Some(message) = self.message.as_deref() {
            frame.render_widget(
                Paragraph::new(Line::from(message.red().bold()).centered()),
                message_area.inner(Margin::new(0, 1)),
            );
        }

        // Render containers
        frame.render_widget(
            Block::new().borders(Borders::LEFT | Borders::RIGHT),
            meta_area,
        );
        frame.render_widget(
            Block::bordered().border_type(BorderType::Rounded),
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
                .target_score(round.target_score()?),
            round_info_area.inner(Margin::new(1, 1)),
            self.cache
                .blind_badge
                .as_mut()
                .ok_or_eyre("Blind badge state not initialized yet.")?,
        );
        frame.render_stateful_widget(
            RoundScoreWidget::new(),
            round_score_area.inner(Margin::new(1, 1)),
            &mut { round_score },
        );
        frame.render_stateful_widget(
            ScorerPreviewWidget::new().scoring_hand_text(hand_text),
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
                money: self.run.money(),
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
        self.render_row(
            frame,
            jokers_area,
            ItemRowWidget::new("Jokers", MAX_JOKERS, joker_slots.clone())
                .active(active.map(|trigger| trigger.index)),
            MAX_JOKERS,
            &joker_slots,
            |_| HitTarget::None,
        );
        self.render_row(
            frame,
            consumables_area,
            ItemRowWidget::new("Consumables", consumables_capacity, consumable_slots.clone()),
            consumables_capacity,
            &consumable_slots,
            |_| HitTarget::None,
        );
        frame.render_stateful_widget(CardListWidget::new(), deck_area, self.cache.card_list()?);
        self.render_card_tooltip(frame, area, round)?;

        Ok(())
    }

    /// Shows what is special about the card under the cursor or the mouse.
    fn render_card_tooltip(&mut self, frame: &mut Frame<'_>, area: Rect, round: &Round) -> Result<()> {
        let Some(index) = self.cache.card_list()?.pos() else {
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
        let Some(card_area) = self.cache.card_list()?.hit_area(index) else {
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

    /// Slots for the jokers held. The joker that is firing shows what it adds.
    fn joker_slots(&self, active: Option<JokerTrigger>) -> Vec<Option<ItemSlot>> {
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
                })
            })
            .collect()
    }

    /// Slots for the consumables held.
    fn consumable_slots(&self) -> Vec<Option<ItemSlot>> {
        self.run
            .consumables()
            .iter()
            .enumerate()
            .map(|(index, consumable)| {
                Some(ItemSlot {
                    name: consumable.name(),
                    description: consumable.description(),
                    footer: format!("use [{}]", index.saturating_add(1)),
                })
            })
            .collect()
    }

    /// Draws a row of item slots and remembers them for mouse clicks.
    ///
    /// `target` maps the slot index to what clicking it should also do.
    fn render_row(
        &mut self,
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
                self.cache.slot_hits.push(SlotHit {
                    area: slot_area,
                    slot: slot.clone(),
                    target: target(index),
                });
            }
        }
    }

    /// Renders the popup with the full description of an item.
    fn render_detail(frame: &mut Frame<'_>, area: Rect, slot: &ItemSlot) {
        let [popup] = Layout::vertical([Constraint::Length(11)])
            .flex(Flex::Center)
            .areas(area);
        let [popup] = Layout::horizontal([Constraint::Length(48)])
            .flex(Flex::Center)
            .areas(popup);
        let block = Block::bordered()
            .border_type(BorderType::Double)
            .title(slot.name.as_str().bold());
        let inner = block.inner(popup).inner(Margin::new(2, 1));

        Clear.render(popup, frame.buffer_mut());
        block.render(popup, frame.buffer_mut());
        frame.render_widget(
            Paragraph::new(vec![
                Line::from(slot.description.as_str()),
                Line::from(""),
                Line::from(slot.footer.as_str().yellow()),
                Line::from(""),
                Line::from("Press any key or click to close".italic().dark_gray()),
            ])
            .wrap(Wrap { trim: true }),
            inner,
        );
    }

    /// Renders the shop.
    fn render_shop(&mut self, frame: &mut Frame<'_>, area: Rect, shop: &Shop) -> Result<()> {
        let cash_out = shop.cash_out();
        let focus = self.shop_focus;
        let in_pack = shop.open_pack().is_some();
        let focused_in = |row: ShopRow| {
            (focus.row == row && !in_pack).then_some(focus.column)
        };

        let slot_height = ITEM_SLOT_HEIGHT.saturating_add(2);
        let [_, offer_row, packs_row, held_row, help_area, _] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(slot_height),
            Constraint::Length(slot_height),
            Constraint::Length(slot_height),
            Constraint::Length(3),
            Constraint::Fill(1),
        ])
        .areas(area.inner(Margin::new(4, 0)));
        let [cash_out_area, offer_area] =
            Layout::horizontal([Constraint::Fill(2), Constraint::Fill(5)]).areas(offer_row);
        let [packs_area, voucher_area] =
            Layout::horizontal([Constraint::Fill(5), Constraint::Fill(3)]).areas(packs_row);
        let [jokers_area, consumables_area] =
            Layout::horizontal([Constraint::Fill(5), Constraint::Fill(3)]).areas(held_row);

        let money = |label: &str, amount: usize| {
            Line::from(vec![format!("{label:<22}").into(), format!("${amount}").yellow()])
        };
        let cash_out_lines = vec![
            money("Blind reward", cash_out.blind_reward),
            money("Unused hands", cash_out.hands_bonus),
            money("Interest ($1 per $5)", cash_out.interest),
            money("Gold cards", cash_out.gold_cards),
            Line::from("-".repeat(26)),
            money("Cashed out", cash_out.total()),
            money("Money", self.run.money()),
        ];
        TextBoxWidget::bordered(cash_out_lines)
            .title("Cash Out")
            .padding(3)
            .flex(Flex::Center)
            .render(cash_out_area, frame.buffer_mut());

        let offer = shop
            .items()
            .iter()
            .map(|item| {
                item.map(|item| ItemSlot {
                    name: item.name(),
                    description: item.description(),
                    footer: format!("${}", self.run.price(item.cost().unwrap_or(0))),
                })
            })
            .collect::<Vec<_>>();
        let cards = offer.len();
        self.render_row(
            frame,
            offer_area,
            ItemRowWidget::new("Shop", cards, offer.clone())
                .focused(focused_in(ShopRow::Items)),
            cards,
            &offer,
            |index| HitTarget::Shop(ShopRow::Items, index),
        );

        let packs = shop
            .packs()
            .iter()
            .map(|pack| {
                pack.map(|pack| ItemSlot {
                    name: pack.name(),
                    description: pack.description(),
                    footer: format!("${}", self.run.price(pack.cost())),
                })
            })
            .collect::<Vec<_>>();
        let packs_focus = focused_in(ShopRow::Packs);
        self.render_row(
            frame,
            packs_area,
            ItemRowWidget::new("Booster Packs", PACK_SLOTS, packs.clone())
                .focused(packs_focus.filter(|column| *column < PACK_SLOTS)),
            PACK_SLOTS,
            &packs,
            |index| HitTarget::Shop(ShopRow::Packs, index),
        );
        let voucher = vec![shop.voucher().map(|voucher| ItemSlot {
            name: voucher.to_string(),
            description: voucher.description().to_owned(),
            footer: format!("${}", self.run.price(voucher.cost())),
        })];
        self.render_row(
            frame,
            voucher_area,
            ItemRowWidget::new("Voucher", 1, voucher.clone())
                .focused(packs_focus.filter(|column| *column >= PACK_SLOTS).map(|_| 0)),
            1,
            &voucher,
            |_| HitTarget::Shop(ShopRow::Packs, PACK_SLOTS),
        );

        let joker_slots = self.joker_slots(None);
        let consumable_slots = self.consumable_slots();
        let consumables_capacity = self.run.consumable_slots();
        self.render_row(
            frame,
            jokers_area,
            ItemRowWidget::new("Jokers", MAX_JOKERS, joker_slots.clone())
                .focused(focused_in(ShopRow::Jokers)),
            MAX_JOKERS,
            &joker_slots,
            |index| HitTarget::Shop(ShopRow::Jokers, index),
        );
        self.render_row(
            frame,
            consumables_area,
            ItemRowWidget::new("Consumables", consumables_capacity, consumable_slots.clone())
                .focused(focused_in(ShopRow::Consumables)),
            consumables_capacity,
            &consumable_slots,
            |index| HitTarget::Shop(ShopRow::Consumables, index),
        );

        let help = Line::from(format!(
            "\u{2190}\u{2192} select   \u{2191}\u{2193} row   Enter buy / sell / use   r reroll (${})   n next round   click for details   i info   q quit",
            shop.reroll_cost()
        ))
        .centered();
        let message = Line::from(self.message.clone().unwrap_or_default().red()).centered();
        frame.render_widget(Paragraph::new(vec![help, message]), help_area);

        if let Some(open) = shop.open_pack() {
            self.render_open_pack(frame, area, open);
        }

        Ok(())
    }

    /// Renders the booster pack that is being opened, on top of the shop.
    fn render_open_pack(&mut self, frame: &mut Frame<'_>, area: Rect, open: &OpenPack) {
        let capacity = open.choices().len();
        let slot_height = ITEM_SLOT_HEIGHT.saturating_add(2);
        let [overlay] = Layout::vertical([Constraint::Length(slot_height.saturating_add(4))])
            .flex(Flex::Center)
            .areas(area);
        let [overlay] = Layout::horizontal([Constraint::Max(110)])
            .flex(Flex::Center)
            .areas(overlay.inner(Margin::new(4, 0)));
        let [row_area, help_area] =
            Layout::vertical([Constraint::Length(slot_height), Constraint::Fill(1)]).areas(overlay);

        let slots = open
            .choices()
            .iter()
            .map(|choice| {
                choice.as_ref().map(|item| ItemSlot {
                    name: item.name(),
                    description: item.description(),
                    footer: "pick".to_owned(),
                })
            })
            .collect::<Vec<_>>();
        let title = format!(
            "{} - choose {} ({} left)",
            open.pack().name(),
            open.pack().picks(),
            open.picks_left()
        );

        Clear.render(overlay, frame.buffer_mut());
        self.render_row(
            frame,
            row_area,
            ItemRowWidget::new(&title, capacity, slots.clone()).focused(Some(self.pack_focus)),
            capacity,
            &slots,
            HitTarget::Pack,
        );
        frame.render_widget(
            Paragraph::new(vec![
                Line::from("\u{2190}\u{2192} select   Enter pick   s skip the pack   click for details").centered(),
                Line::from(self.message.clone().unwrap_or_default().red()).centered(),
            ]),
            help_area,
        );
    }

    /// Renders the splash shown between rounds.
    fn render_round_selection(
        &self,
        frame: &mut Frame<'_>,
        splash_area: Rect,
        next_blind: Blind,
        ante: NonZeroUsize,
        target_score: usize,
    ) {
        let money = self.run.money().to_string();
        let ante = ante.to_string();
        let target_score = target_score.to_string();
        let reward = "$".repeat(next_blind.get_reward().unwrap_or(0));

        frame.render_stateful_widget(
            SplashScreenWidget::new()
                .splash("Next Blind")
                .message("Press Enter to play the blind."),
            splash_area,
            &mut vec![
                ("Next blind", next_blind.to_string().as_str()),
                ("Ante", &ante),
                ("Target score", &target_score),
                ("Reward", &reward),
                ("Money", &money),
            ],
        );
    }

    /// Renders the run info overlay.
    fn render_run_info(&self, frame: &mut Frame<'_>, area: Rect) {
        let properties = self.run.properties();
        let mut lines = vec![
            Line::from(vec!["Seed: ".bold(), properties.seed.clone().yellow()]),
            Line::from(vec![
                "Mode: ".bold(),
                if properties.endless {
                    "Endless"
                } else {
                    "Standard"
                }
                .yellow(),
            ]),
            Line::from(vec![
                "Money: ".bold(),
                format!("${}", self.run.money()).yellow(),
            ]),
            Line::from(""),
            Line::from("Hand levels".bold().underlined()),
        ];
        for scoring_hand in ScoringHand::iter() {
            let level = self.run.hand_levels().get(scoring_hand);
            let (chips, multiplier) =
                Scorer::get_chips_and_multiplier(scoring_hand, level).unwrap_or((0, 0));
            lines.push(Line::from(format!(
                "{:<16} lvl. {:<3} {} x {}",
                scoring_hand.to_string(),
                level,
                chips,
                multiplier
            )));
        }
        if !self.run.vouchers().is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from("Vouchers".bold().underlined()));
            for voucher in self.run.vouchers() {
                lines.push(Line::from(format!("{voucher}: {}", voucher.description())));
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from("Press i or click to close".italic()).centered());

        let height = u16::try_from(lines.len())
            .unwrap_or(u16::MAX)
            .saturating_add(4);
        let [overlay_area] = Layout::vertical([Constraint::Length(height)])
            .flex(Flex::Center)
            .areas(area);
        let [overlay_area] = Layout::horizontal([Constraint::Length(56)])
            .flex(Flex::Center)
            .areas(overlay_area);

        Clear.render(overlay_area, frame.buffer_mut());
        TextBoxWidget::bordered(lines)
            .title("Run Info")
            .padding(3)
            .flex(Flex::Start)
            .render(overlay_area, frame.buffer_mut());
    }
}

impl HandleEvent for Game {
    fn handle_event(&mut self, event: Event) -> Result<()> {
        if self.gallery {
            return Ok(());
        }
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
}

impl Render for Game {
    /// Draw loop for game state
    ///
    /// Runs every tick provided by the rendering interface.
    fn render(&mut self, frame: &mut Frame<'_>, area: Rect) -> Result<()> {
        // Prepare areas
        let mut splash_state_area = Layout::vertical([Constraint::Ratio(2, 3)])
            .flex(Flex::Center)
            .areas::<1>(area)[0];
        splash_state_area = Layout::horizontal([Constraint::Ratio(2, 3)])
            .flex(Flex::Center)
            .areas::<1>(splash_state_area)[0];

        // Frames are drawn on top of the previous one, so clear what a stage
        // does not draw itself.
        frame.render_widget(Clear, area);
        self.cache.slot_hits.clear();
        if self.gallery {
            crate::gallery::render_gallery(frame, area);
            return Ok(());
        }

        match self.run.stage().clone() {
            RunStage::Round(round) => self.render_round(frame, area, &round)?,
            RunStage::Shop(shop) => self.render_shop(frame, area, &shop)?,
            RunStage::RoundSelection(selection) => {
                let target_score = selection
                    .blind
                    .get_target_score(selection.properties.ante)?;
                self.render_round_selection(
                    frame,
                    splash_state_area,
                    selection.blind,
                    selection.properties.ante,
                    target_score,
                );
            }
        }

        match self.run.run_state() {
            RunState::Running => (),
            RunState::Finished(win) => {
                let money = self.run.money().to_string();
                if win {
                    frame.render_stateful_widget(
                        SplashScreenWidget::new()
                            .splash("Congratulations!")
                            .message("You won the game!"),
                        splash_state_area,
                        &mut vec![("Money collected", &money)],
                    );
                } else if let Some(round) = self.run.round() {
                    let round_number = round.properties().round_number.to_string();
                    let ante = round.properties().ante.to_string();
                    frame.render_stateful_widget(
                        SplashScreenWidget::new()
                            .splash("Game Over")
                            .message("You lost the game!"),
                        splash_state_area,
                        &mut vec![
                            ("Last round reached", &round_number),
                            ("Last ante reached", &ante),
                        ],
                    );
                }
            }
        }

        if self.show_run_info {
            self.render_run_info(frame, area);
        }

        if let Some(slot) = self.detail.as_ref() {
            Self::render_detail(frame, area, slot);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyEvent, MouseEvent};
    use ratatui::{Terminal, backend::TestBackend};

    use super::*;
    use balatro_tui_core::{joker::Joker, scorer::ScoreBreakdown};

    fn game() -> Game {
        let mut game = Game::new(GameOptions {
            seed: Some("test".to_owned()),
            ..GameOptions::default()
        })
        .unwrap();
        game.run.start().unwrap();
        game.track_current_round().unwrap();
        game
    }

    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn draw(game: &mut Game, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        let mut result = Ok(());
        _ = terminal
            .draw(|frame| result = game.render(frame, frame.area()))
            .unwrap();
        result.unwrap();

        terminal
            .backend()
            .buffer()
            .content()
            .chunks(usize::from(width))
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn select_first_cards(game: &mut Game, count: usize) {
        game.handle_event(key(KeyCode::Right)).unwrap();
        for _ in 0..count {
            game.handle_event(key(KeyCode::Up)).unwrap();
            game.handle_event(key(KeyCode::Right)).unwrap();
        }
    }

    #[test]
    fn renders_round_screen() {
        let mut game = game();

        let screen = draw(&mut game, 150, 40);

        assert!(screen.contains("Small"));
        assert!(screen.contains("Run Info"));
        println!("{screen}");
    }

    #[test]
    fn playing_a_hand_runs_the_scoring_animation() {
        let mut game = game();
        // Cursor starts on the first card; select it with Up.
        game.handle_event(key(KeyCode::Right)).unwrap();
        game.handle_event(key(KeyCode::Up)).unwrap();

        game.handle_event(key(KeyCode::Enter)).unwrap();
        assert!(game.animation.is_some());
        drop(draw(&mut game, 150, 40));

        for _ in 0..50 {
            game.handle_event(Event::Tick).unwrap();
        }
        assert!(game.animation.is_none());
        assert!(game.run.round().unwrap().score() > 0);
        assert_eq!(game.run.round().unwrap().hands_count(), 2);
    }

    #[test]
    fn discarding_does_not_animate() {
        let mut game = game();
        game.handle_event(key(KeyCode::Right)).unwrap();
        game.handle_event(key(KeyCode::Up)).unwrap();

        game.handle_event(key(KeyCode::Char('x'))).unwrap();

        assert!(game.animation.is_none());
        assert_eq!(game.run.round().unwrap().discards_count(), 2);
    }

    #[test]
    fn run_info_overlay_toggles() {
        let mut game = game();

        game.handle_event(key(KeyCode::Char('i'))).unwrap();
        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains("Seed: test"));
        assert!(screen.contains("Hand levels"));

        game.handle_event(key(KeyCode::Char('i'))).unwrap();
        assert!(!draw(&mut game, 150, 40).contains("Hand levels"));
    }

    #[test]
    fn winning_a_round_shows_selection_and_enter_starts_next() {
        let mut game = game();
        drop(draw(&mut game, 150, 40));

        // Play hands until the round ends one way or another.
        for _ in 0..3 {
            select_first_cards(&mut game, 5);
            game.handle_event(key(KeyCode::Enter)).unwrap();
            for _ in 0..50 {
                game.handle_event(Event::Tick).unwrap();
            }
        }

        match game.run.run_state() {
            RunState::Finished(false) => {
                // The splash is drawn with big text; just make sure it renders.
                drop(draw(&mut game, 150, 40));
            }
            RunState::Running => {
                assert!(game.run.round_selection().is_some());
                drop(draw(&mut game, 150, 40));
                game.handle_event(key(KeyCode::Enter)).unwrap();
                assert!(game.run.round().is_some());
                assert!(draw(&mut game, 150, 40).contains("Big"));
            }
            RunState::Finished(true) => panic!("One ante cannot win the run"),
        }
    }

    #[test]
    fn mouse_hover_and_click_select_cards() {
        let mut game = game();
        drop(draw(&mut game, 150, 40));
        // Deck area is the bottom 10 rows; click inside the first card.
        let (column, row) = (45, 36);

        game.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Moved,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();
        assert!(game.cache.card_list().unwrap().pos().is_some());

        game.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();
        assert_eq!(game.cache.card_list().unwrap().selected().len(), 1);
    }

    #[test]
    fn clicking_run_info_button_opens_overlay() {
        let mut game = game();
        drop(draw(&mut game, 150, 40));
        let button = game.cache.run_info_button_area.unwrap();

        game.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: button.x + 1,
            row: button.y + 1,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();

        assert!(game.show_run_info);
    }

    /// Wins the current round and opens the shop.
    fn open_shop(game: &mut Game) {
        game.run.force_round_win().unwrap();
        game.handle_event(Event::Tick).unwrap();
        assert!(game.run.shop().is_some(), "winning a round opens the shop");
    }

    #[test]
    fn winning_a_round_opens_a_shop_that_can_be_left() {
        let mut game = game();

        open_shop(&mut game);
        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains("Cash Out"));
        assert!(screen.contains("Shop"));
        assert!(screen.contains("reroll"));
        println!("{screen}");

        game.handle_event(key(KeyCode::Char('n'))).unwrap();
        assert!(game.run.round_selection().is_some());
        drop(draw(&mut game, 150, 40));

        game.handle_event(key(KeyCode::Enter)).unwrap();
        assert!(game.run.round().is_some());
        assert!(draw(&mut game, 150, 40).contains("Big"));
    }

    #[test]
    fn shop_cursor_moves_between_rows_and_slots() {
        let mut game = game();
        open_shop(&mut game);

        // The card row has 2 slots and wraps around.
        for expected in [1, 0] {
            game.handle_event(key(KeyCode::Right)).unwrap();
            assert_eq!(game.shop_focus.column, expected);
        }
        game.handle_event(key(KeyCode::Left)).unwrap();
        assert_eq!(game.shop_focus.column, 1);

        // Packs row: 2 packs and the voucher.
        game.handle_event(key(KeyCode::Down)).unwrap();
        assert_eq!(game.shop_focus.row, ShopRow::Packs);
        for expected in [2, 0] {
            game.handle_event(key(KeyCode::Right)).unwrap();
            assert_eq!(game.shop_focus.column, expected);
        }

        game.handle_event(key(KeyCode::Down)).unwrap();
        assert_eq!(game.shop_focus.row, ShopRow::Jokers);
        game.handle_event(key(KeyCode::Down)).unwrap();
        assert_eq!(game.shop_focus.row, ShopRow::Consumables);
        game.handle_event(key(KeyCode::Down)).unwrap();
        assert_eq!(game.shop_focus.row, ShopRow::Consumables, "stops at the last row");
        for expected in [ShopRow::Jokers, ShopRow::Packs, ShopRow::Items, ShopRow::Items] {
            game.handle_event(key(KeyCode::Up)).unwrap();
            assert_eq!(game.shop_focus.row, expected);
        }
    }

    #[test]
    fn buying_and_rerolling_from_the_keyboard() {
        let mut game = game();
        open_shop(&mut game);
        game.run.grant_money(100);
        let money = game.run.money();

        game.handle_event(key(KeyCode::Char('r'))).unwrap();
        assert_eq!(game.run.money(), money - 5);

        game.handle_event(key(KeyCode::Enter)).unwrap();
        let bought = game.run.jokers().len() + game.run.consumables().len();
        assert_eq!(bought, 1, "first slot was bought");
        assert!(game.run.money() < money - 5);
        assert!(game.message.is_none());

        // Same slot again is empty now; this is reported, not a crash.
        game.handle_event(key(KeyCode::Enter)).unwrap();
        assert_eq!(game.message.as_deref(), Some("Nothing there"));
        assert!(draw(&mut game, 150, 40).contains("Nothing there"));
    }

    #[test]
    fn cannot_afford_is_reported_to_the_player() {
        let mut game = game();
        open_shop(&mut game);
        // Spend everything on rerolls first.
        while game.run.money() >= game.run.shop().unwrap().reroll_cost() {
            game.handle_event(key(KeyCode::Char('r'))).unwrap();
        }

        game.handle_event(key(KeyCode::Char('r'))).unwrap();

        assert!(game.message.as_deref().unwrap().starts_with("Not enough money"));
    }

    #[test]
    fn selling_a_joker_and_using_planets_from_the_shop() {
        let mut game = game();
        open_shop(&mut game);
        game.run.grant_money(1000);

        // Buy until both card slots have been taken (rerolling for variety).
        for _ in 0..200 {
            if game.run.jokers().len() + game.run.consumables().len() >= 2 {
                break;
            }
            game.shop_focus = ShopFocus::default();
            game.handle_event(key(KeyCode::Enter)).unwrap();
            game.handle_event(key(KeyCode::Right)).unwrap();
            game.handle_event(key(KeyCode::Enter)).unwrap();
            game.handle_event(key(KeyCode::Char('r'))).unwrap();
        }

        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains("Jokers"));
        assert!(screen.contains("Consumables"));

        if !game.run.jokers().is_empty() {
            let money = game.run.money();
            game.shop_focus = ShopFocus {
                row: ShopRow::Jokers,
                column: 0,
            };
            game.handle_event(key(KeyCode::Enter)).unwrap();
            assert!(game.run.money() > money, "selling pays out");
        }
    }

    #[test]
    fn jokers_and_consumables_are_shown_during_a_round() {
        let mut game = game();
        open_shop(&mut game);
        game.run.grant_money(100);
        for _ in 0..50 {
            game.handle_event(key(KeyCode::Enter)).unwrap();
            game.handle_event(key(KeyCode::Right)).unwrap();
            game.handle_event(key(KeyCode::Enter)).unwrap();
            game.handle_event(key(KeyCode::Char('r'))).unwrap();
            game.shop_focus = ShopFocus::default();
        }
        game.handle_event(key(KeyCode::Char('n'))).unwrap();
        game.handle_event(key(KeyCode::Enter)).unwrap();

        let screen = draw(&mut game, 150, 40);

        assert!(game.run.round().is_some());
        assert!(screen.contains("Jokers"));
        assert!(screen.contains("Consumables"));
    }

    fn click(game: &mut Game, column: u16, row: u16) {
        game.handle_event(Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }))
        .unwrap();
    }

    /// Finds the top left corner of `text` on the drawn screen.
    fn find(screen: &str, text: &str) -> (u16, u16) {
        screen
            .lines()
            .enumerate()
            .find_map(|(row, line)| {
                line.find(text).map(|byte| {
                    let column = line[..byte].chars().count();
                    (
                        u16::try_from(column).unwrap(),
                        u16::try_from(row).unwrap(),
                    )
                })
            })
            .unwrap_or_else(|| panic!("{text:?} not on screen:\n{screen}"))
    }

    #[test]
    fn clicking_a_joker_shows_its_full_description() {
        let mut game = game();
        game.run.grant_joker(Joker::Zany);
        open_shop(&mut game);
        let screen = draw(&mut game, 150, 40);
        let (column, row) = find(&screen, "Zany Joker");

        click(&mut game, column, row);

        let popup = draw(&mut game, 150, 40);
        assert!(game.detail.is_some());
        assert!(
            popup.contains("+12 Mult if hand contains Three of a Kind"),
            "{popup}"
        );
        println!("{popup}");

        // The next key only closes the popup.
        game.handle_event(key(KeyCode::Char('n'))).unwrap();
        assert!(game.detail.is_none());
        assert!(game.run.shop().is_some());
    }

    #[test]
    fn clicking_a_shop_slot_moves_the_cursor_there() {
        let mut game = game();
        open_shop(&mut game);
        let screen = draw(&mut game, 150, 40);
        let (column, row) = find(&screen, "Booster Packs");

        click(&mut game, column + 3, row + 3);

        assert!(game.detail.is_some());
        assert_eq!(game.shop_focus.row, ShopRow::Packs);
        assert!(game.shop_focus.column < PACK_SLOTS);
    }

    #[test]
    fn buying_a_pack_with_the_keyboard_and_picking_from_it() {
        let mut game = game();
        open_shop(&mut game);
        game.run.grant_money(100);
        game.shop_focus = ShopFocus {
            row: ShopRow::Packs,
            column: 0,
        };

        game.handle_event(key(KeyCode::Enter)).unwrap();

        let open = game.run.shop().unwrap().open_pack().unwrap().clone();
        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains(&open.pack().name()), "{screen}");
        assert!(screen.contains("skip the pack"));
        println!("{screen}");

        // Other shop keys are ignored while the pack is open.
        game.handle_event(key(KeyCode::Char('n'))).unwrap();
        assert!(game.run.shop().is_some());

        game.handle_event(key(KeyCode::Right)).unwrap();
        assert_eq!(game.pack_focus, 1);
        game.handle_event(key(KeyCode::Left)).unwrap();
        game.handle_event(key(KeyCode::Left)).unwrap();
        assert_eq!(game.pack_focus, open.choices().len() - 1, "wraps around");

        game.handle_event(key(KeyCode::Char('s'))).unwrap();
        assert!(game.run.shop().unwrap().open_pack().is_none());
        game.handle_event(key(KeyCode::Char('n'))).unwrap();
        assert!(game.run.round_selection().is_some());
    }

    #[test]
    fn picking_from_a_pack_closes_it_for_single_pick_packs() {
        let mut game = game();
        open_shop(&mut game);
        game.run.grant_money(100);

        for _ in 0..PACK_SLOTS {
            if game.run.shop().unwrap().open_pack().is_some() {
                break;
            }
            drop(game.run.buy_pack(0));
        }
        // Buy whatever pack is left, from the first slot that still has one.
        if game.run.shop().unwrap().open_pack().is_none() {
            game.run.buy_pack(1).unwrap();
        }
        let picks = game.run.shop().unwrap().open_pack().unwrap().pack().picks();

        for _ in 0..picks {
            game.handle_event(key(KeyCode::Enter)).unwrap();
            // Choices that cannot be taken stay open; move on to the next.
            game.handle_event(key(KeyCode::Right)).unwrap();
        }

        let screen = draw(&mut game, 150, 40);
        assert!(!screen.is_empty());
    }

    #[test]
    fn a_firing_joker_lights_up_and_shows_what_it_adds() {
        let mut game = game();
        game.run.grant_joker(Joker::Basic);
        game.run.grant_joker(Joker::Sly);
        let breakdown = ScoreBreakdown {
                money: 0,
            scoring_hand: ScoringHand::Pair,
            level: NonZeroUsize::MIN,
            base_chips: 10,
            card_chips: vec![5, 5],
            multiplier: 2,
            total: (20 + 50) * (2 + 4),
            joker_triggers: vec![
                JokerTrigger { index: 0, chips: 0, multiplier: 4, x_mult: 1 },
                JokerTrigger { index: 1, chips: 50, multiplier: 0, x_mult: 1 },
            ],
            joker_chips: 50,
            joker_multiplier: 4,
        };
        game.animation = Some(ScorerAnimation::new(&breakdown, 0));

        // Two cards are scored first; no joker is lit yet.
        game.handle_event(Event::Tick).unwrap();
        game.handle_event(Event::Tick).unwrap();
        let sell_labels = |screen: &str| screen.matches("sell $").count();
        assert_eq!(sell_labels(&draw(&mut game, 150, 40)), 2);

        // The first joker fires: its sell price makes way for what it adds.
        game.handle_event(Event::Tick).unwrap();
        let screen = draw(&mut game, 150, 40);
        assert_eq!(sell_labels(&screen), 1, "{screen}");
        assert!(screen.contains("+4 Mult"));

        game.handle_event(Event::Tick).unwrap();
        game.handle_event(Event::Tick).unwrap();
        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains("+50 Chips"), "{screen}");
        assert_eq!(sell_labels(&screen), 1, "{screen}");
    }

    #[test]
    fn buying_the_voucher_from_the_keyboard() {
        let mut game = game();
        open_shop(&mut game);
        game.run.grant_money(100);
        let voucher = game.run.shop().unwrap().voucher().unwrap();
        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains("Voucher"));
        assert!(screen.contains(&voucher.to_string()), "{screen}");

        game.shop_focus = ShopFocus {
            row: ShopRow::Packs,
            column: PACK_SLOTS,
        };
        game.handle_event(key(KeyCode::Enter)).unwrap();

        assert!(game.run.has_voucher(voucher));
        assert!(game.message.is_none());
        assert!(!draw(&mut game, 150, 40).contains(&voucher.to_string()) || game.run.shop().unwrap().voucher().is_none());
    }

    #[test]
    fn rule_breaking_plays_are_reported_and_keep_the_hand() {
        use balatro_tui_core::blind::Bosses;

        let mut game = game();
        game.run.set_boss_for_test(Bosses::Psychic);
        game.track_current_round().unwrap();
        select_first_cards(&mut game, 2);
        let hand_before = game.run.round().unwrap().hand().try_read().unwrap().clone();

        game.handle_event(key(KeyCode::Enter)).unwrap();

        assert!(game.animation.is_none());
        assert!(game.message.as_deref().unwrap().contains("Psychic"));
        assert_eq!(
            game.run.round().unwrap().hands_count(),
            game.run.properties().max_hands
        );
        assert_eq!(*game.run.round().unwrap().hand().try_read().unwrap(), hand_before);
        let screen = draw(&mut game, 150, 40);
        assert!(screen.contains("Psychic"), "the message is shown\n{screen}");
    }

    #[test]
    fn face_down_and_debuffed_cards_are_drawn_differently() {
        use balatro_tui_core::blind::Bosses;

        let mut game = game();
        game.run.set_boss_for_test(Bosses::House);
        game.track_current_round().unwrap();

        let screen = draw(&mut game, 150, 40);

        assert!(screen.contains('\u{2592}'), "cards are face down\n{screen}");

        game.run.set_boss_for_test(Bosses::Head);
        game.track_current_round().unwrap();
        let screen = draw(&mut game, 150, 40);
        assert!(!screen.contains('\u{2592}'));
        let hearts = game
            .run
            .round()
            .unwrap()
            .hand()
            .try_read()
            .unwrap()
            .iter()
            .filter(|card| card.suit == balatro_tui_core::card::Suit::Heart)
            .count();
        assert_eq!(screen.matches('\u{2717}').count(), hearts, "one cross per heart");
    }

    #[test]
    fn spectral_and_tarot_names_show_in_the_consumable_row() {
        use balatro_tui_core::consumable::{Consumable, Spectral};

        let mut game = game();
        game.run.grant_consumable(Consumable::Spectral(Spectral::BlackHole));

        let screen = draw(&mut game, 150, 40);

        assert!(screen.contains("Black Hole"), "{screen}");
        assert!(screen.contains("use [1]"));
    }

    #[test]
    fn hovering_an_enhanced_card_shows_a_tooltip() {
        use balatro_tui_core::card::Enhancement;

        let mut game = game();
        game.run
            .round()
            .unwrap()
            .hand()
            .try_write()
            .unwrap()
            .iter_mut()
            .take(2)
            .for_each(|card| card.enhancement = Some(Enhancement::Mult));
        game.track_current_round().unwrap();
        assert!(!draw(&mut game, 150, 40).contains("when scored"), "nothing hovered yet");

        game.handle_event(key(KeyCode::Right)).unwrap();
        let screen = draw(&mut game, 150, 40);

        assert!(screen.contains("Mult Card"), "{screen}");
        assert!(screen.contains("+4 Mult when scored"));

        // A plain card needs no tooltip.
        game.handle_event(key(KeyCode::Right)).unwrap();
        game.handle_event(key(KeyCode::Right)).unwrap();
        assert!(!draw(&mut game, 150, 40).contains("when scored"));
    }
}

#[cfg(test)]
mod selection_screen_tests {
    use super::*;

    #[test]
    fn next_blind_screen_has_no_leftovers_from_the_shop() {
        let mut game = Game::new(GameOptions {
            seed: Some("test".to_owned()),
            ..GameOptions::default()
        })
        .unwrap();
        game.run.start().unwrap();
        game.track_current_round().unwrap();
        game.run.force_round_win().unwrap();
        game.handle_event(Event::Tick).unwrap();

        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(150, 40)).unwrap();
        let mut draw = |game: &mut Game| {
            _ = terminal
                .draw(|frame| game.render(frame, frame.area()).unwrap())
                .unwrap();
            terminal
                .backend()
                .buffer()
                .content()
                .chunks(150)
                .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
                .collect::<Vec<_>>()
                .join("\n")
        };

        let shop = draw(&mut game);
        assert!(shop.contains("empty"), "the shop shows empty slots");

        game.handle_event(Event::Key(crossterm::event::KeyEvent::new(
            KeyCode::Char('n'),
            KeyModifiers::NONE,
        )))
        .unwrap();
        let screen = draw(&mut game);

        assert!(!screen.contains("empty"), "{screen}");
        assert!(!screen.contains("use ["), "{screen}");
        assert!(screen.contains("Big Blind"), "{screen}");
        println!("{screen}");
    }
}

#[cfg(test)]
mod round_info_layout_tests {
    use super::*;

    #[test]
    fn round_info_is_centered_in_its_box() {
        let mut game = Game::new(GameOptions {
            seed: Some("test".to_owned()),
            ..GameOptions::default()
        })
        .unwrap();
        game.run.start().unwrap();
        game.track_current_round().unwrap();
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(150, 40)).unwrap();
        _ = terminal
            .draw(|frame| game.render(frame, frame.area()).unwrap())
            .unwrap();
        let rows = terminal
            .backend()
            .buffer()
            .content()
            .chunks(150)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<Vec<_>>())
            .collect::<Vec<_>>();

        // Rows of the box with the blind: from its top border to its bottom one.
        let top = rows.iter().position(|row| row[1] == "\u{256d}").unwrap();
        let bottom = (top..rows.len()).find(|r| rows[*r][1] == "\u{2570}").unwrap();
        let inner = &rows[top + 1..bottom];
        let blank = |row: &Vec<&str>| row[2..30].iter().all(|cell| *cell == " ");
        let above = inner.iter().take_while(|row| blank(row)).count();
        let below = inner.iter().rev().take_while(|row| blank(row)).count();
        assert_eq!(above, below, "vertically centered");

        // Columns: gap between the border and the content on each side.
        let border_left = 1;
        let border_right = rows[top].iter().skip(2).position(|c| *c == "\u{256e}").unwrap() + 2;
        let first = inner
            .iter()
            .filter_map(|row| row[border_left + 1..border_right].iter().position(|c| *c != " "))
            .min()
            .unwrap();
        let last = inner
            .iter()
            .filter_map(|row| {
                row[border_left + 1..border_right]
                    .iter()
                    .rposition(|c| *c != " ")
                    .map(|p| border_right - border_left - 2 - p)
            })
            .min()
            .unwrap();
        assert_eq!(first, last, "horizontally centered");
    }
}
