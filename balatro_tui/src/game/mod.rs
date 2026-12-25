//! [`Game`] is a logical wrapper around the main flow of the game, ie, [`Run`].
//! [`Game`] provides additional functionalities outside of the lifetime of an
//! instance of [`Run`].
//!
//! The entrypoint of game is [`Game::new()`] to create the instance of a new
//! game and [`Game::start()`] to spawn a new instance of a running game.
//!
//! Event handling and rendering are split into the [`HandleEvent`] and
//! [`Render`] traits, which [`Game`] implements.
//!
//! The rest of [`Game`] is split over the child modules: reacting to input, and
//! drawing each of the screens.

mod focus;
mod input;
mod items;
mod round_view;
mod screens;
mod shop_view;
#[cfg(test)]
mod tests;

use std::mem;

use balatro_tui_core::{
    card::Card,
    deck::{Deck, DeckConstExt},
    round::{Round, ShuffleSource},
    run::{Run, RunProperties, RunStage, RunState},
};
use balatro_tui_widgets::{BlindBadgeWidgetState, CardListWidgetState, ItemSlot};
use color_eyre::{
    Result,
    eyre::{Context, OptionExt},
};
use rand::{
    distributions::{Alphanumeric, DistString},
    thread_rng,
};
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Rect},
    widgets::Clear,
};

use self::{focus::ShopFocus, items::SlotHit, screens::render_too_small};
use crate::{
    animation::ScorerAnimation,
    effects::{Effects, Screen, Snapshot, draw_dimmed, draw_opening, draw_transition},
    event::{Event, EventHandler},
    handler::{HandleEvent, Render},
    tui::Tui,
};

/// Milliseconds between two updates of the game.
pub const TICK_INTERVAL: u64 = 144;
/// Milliseconds between two frames of visual effects.
pub const FRAME_INTERVAL: u64 = 33;

/// Smallest terminal, in columns, that the game fits in.
pub const MINIMUM_WIDTH: u16 = 150;
/// Smallest terminal, in rows, that the game fits in.
pub const MINIMUM_HEIGHT: u16 = 40;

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

/// Cache for widget states that need to survive between frames, for example to
/// keep track of selection and hovering.
#[derive(Debug, Default)]
pub struct GameWidgetCache {
    /// Cached blind badge, rebuilt when the blind color changes.
    blind_badge: Option<BlindBadgeWidgetState>,
    /// A cached card list widget state. This caching is required for showing
    /// selection and hovering for [`balatro_tui_widgets::CardListWidget`].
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
                    .selection_limit(Some(MAXIMUM_SELECTABLE_CARDS))?
                    .animated(true),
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
    /// Joker that is sold if the player confirms it.
    pending_sale: Option<usize>,
    /// Item whose full description is shown in a popup.
    detail: Option<ItemSlot>,
    /// Visual effects.
    effects: Effects,
    /// Cards on the table while a hand is being scored.
    played: Vec<Card>,
    /// Whether anything changed since the last frame was drawn.
    redraw: bool,
    /// Whether the terminal was too small for the game when it was last drawn.
    too_small: bool,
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
        let run_properties = RunProperties::standard(seed, options.endless);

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
            pending_sale: None,
            detail: None,
            effects: Effects::default(),
            played: vec![],
            redraw: true,
            too_small: false,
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

        event_handler.stop().await?;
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
        let mut tui = Tui::new()?;
        tui.enter().wrap_err("Error occurred while entering Tui")?;

        // Spawn EventHandler
        let event_handler = EventHandler::new(TICK_INTERVAL, FRAME_INTERVAL);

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

        let continue_game = self.goes_back(event)
            || Self::evaluate_exit(event, |ev: Event| {
                send_result = event_handler.send_event(ev);
            })?;

        send_result?;

        self.handle_event(event)?;
        if !self.redraw {
            return Ok(continue_game);
        }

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

    /// Moves visual effects by one frame. Returns whether to draw the game
    /// again.
    fn advance_frame(&mut self) -> bool {
        let mut changed = self.effects.advance();
        if self.run.round().is_some() {
            if let Some(card_list) = self.cache.card_list.as_mut() {
                changed |= card_list.advance();
            }
        }

        changed
    }

    /// Starts visual effects for whatever the last event changed.
    fn react(&mut self) {
        let screen = match (self.run.run_state(), self.run.stage()) {
            (RunState::Finished(win), _) => Screen::Finished(win),
            (RunState::Running, RunStage::Round(_)) => Screen::Round,
            (RunState::Running, RunStage::Shop(_)) => Screen::Shop,
            (RunState::Running, RunStage::RoundSelection(_)) => Screen::RoundSelection,
        };
        let score = self.animation.as_ref().map_or_else(
            || self.run.round().map_or(0, Round::score),
            ScorerAnimation::round_score,
        );

        self.effects.react(Snapshot {
            screen,
            overlay: self.show_run_info || self.detail.is_some(),
            score,
            money: self.run.money(),
            scoring: self
                .animation
                .as_ref()
                .map(|animation| (animation.chips(), animation.multiplier())),
        });
    }

    /// Draws the stage that the run is in.
    fn render_stage(
        &self,
        cache: &mut GameWidgetCache,
        frame: &mut Frame<'_>,
        area: Rect,
        splash_area: Rect,
    ) -> Result<()> {
        match self.run.stage() {
            RunStage::Round(round) => self.render_round(cache, frame, area, round),
            RunStage::Shop(shop) => self.render_shop(cache, frame, area, shop),
            RunStage::RoundSelection(selection) => {
                let target_score = selection
                    .blind
                    .get_target_score(selection.properties.ante)?;
                self.render_round_selection(
                    frame,
                    splash_area,
                    selection.blind,
                    selection.properties.ante,
                    target_score,
                );

                Ok(())
            }
        }
    }
}

impl HandleEvent for Game {
    fn handle_event(&mut self, event: Event) -> Result<()> {
        self.redraw = event != Event::Frame;
        if self.gallery {
            return Ok(());
        }
        if event == Event::Frame {
            self.redraw = self.advance_frame();
            return Ok(());
        }
        // Do not play blindly while the game is not visible.
        if self.too_small && matches!(event, Event::Key(_) | Event::Mouse(_)) {
            return Ok(());
        }

        self.dispatch_event(event)?;
        self.react();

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
        self.cache.run_info_button_area = None;
        if self.gallery {
            crate::gallery::render_gallery(frame, area);
            return Ok(());
        }
        self.too_small = area.width < MINIMUM_WIDTH || area.height < MINIMUM_HEIGHT;
        if self.too_small {
            render_too_small(frame, area);
            return Ok(());
        }

        // Drawing only changes the cache. Taking it out for that long allows to
        // borrow everything else.
        let mut cache = mem::take(&mut self.cache);
        let result = self.render_stage(&mut cache, frame, area, splash_state_area);
        self.cache = cache;
        result?;

        if let RunState::Finished(win) = self.run.run_state() {
            draw_dimmed(area, frame.buffer_mut());
            let before = frame.buffer_mut().clone();
            self.render_result(frame, splash_state_area, win);
            draw_opening(
                splash_state_area,
                self.effects.transition.progress(),
                &before,
                frame.buffer_mut(),
            );
            if win {
                self.effects
                    .draw_confetti(area, splash_state_area, frame.buffer_mut());
            }
        } else {
            draw_transition(
                area,
                self.effects.transition.progress(),
                frame.buffer_mut(),
            );
        }

        if self.show_run_info || self.detail.is_some() {
            draw_dimmed(area, frame.buffer_mut());
            let before = self
                .effects
                .overlay
                .is_active()
                .then(|| frame.buffer_mut().clone());
            if self.show_run_info {
                self.render_run_info(frame, area);
            }
            if let Some(slot) = self.detail.as_ref() {
                Self::render_detail(frame, area, slot);
            }
            if let Some(before) = before {
                draw_opening(
                    area,
                    self.effects.overlay.progress(),
                    &before,
                    frame.buffer_mut(),
                );
            }
        }

        Ok(())
    }
}
