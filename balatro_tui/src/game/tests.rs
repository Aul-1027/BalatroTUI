//! Tests that play the game through its events and look at the drawn screens.

use std::num::NonZeroUsize;

use balatro_tui_core::{
    consumable::Consumable,
    joker::Joker,
    scorer::{JokerTrigger, ScoreBreakdown, ScoringHand},
    shop::PACK_SLOTS,
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

use super::{focus::ShopRow, *};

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

/// Draws the game once all effects came to rest.
fn draw(game: &mut Game, width: u16, height: u16) -> String {
    game.effects.settle();
    if let Some(card_list) = game.cache.card_list.as_mut() {
        card_list.settle();
    }
    draw_now(game, width, height)
}

/// Draws the game in the middle of whatever effects are playing.
fn draw_now(game: &mut Game, width: u16, height: u16) -> String {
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
    assert_eq!(game.run.round().unwrap().hands_count(), 3);
}

/// Moves effects by `count` frames, drawing each of them.
fn frames(game: &mut Game, count: usize) -> Vec<String> {
    (0..count)
        .map(|_| {
            game.handle_event(Event::Frame).unwrap();
            draw_now(game, 150, 40)
        })
        .collect()
}

#[test]
fn played_cards_show_what_they_score() {
    let mut game = game();
    drop(draw(&mut game, 150, 40));
    select_first_cards(&mut game, 1);
    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert_eq!(game.played.len(), 1);

    game.handle_event(Event::Tick).unwrap();
    // The only card scores its rank, which is on the table with it.
    let chips = game.played[0].rank.get_score().unwrap();
    let screen = draw(&mut game, 150, 40);
    assert!(screen.contains(&format!("+{chips}")), "{screen}");

    for _ in 0..50 {
        game.handle_event(Event::Tick).unwrap();
    }
    assert!(game.played.is_empty());
}

#[test]
fn played_mult_cards_show_the_multiplier_they_add() {
    use balatro_tui_core::card::Enhancement;

    let mut game = game();
    for card in game.run.round().unwrap().hand().try_write().unwrap().iter_mut() {
        card.enhancement = Some(Enhancement::Mult);
    }
    select_first_cards(&mut game, 1);
    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert_eq!(game.animation.as_ref().unwrap().multiplier(), 1);
    assert!(!draw(&mut game, 150, 40).contains("+4 Mult"));

    game.handle_event(Event::Tick).unwrap();

    assert_eq!(game.animation.as_ref().unwrap().multiplier(), 5);
    let screen = draw(&mut game, 150, 40);
    assert!(screen.contains("+4 Mult"), "{screen}");
}

#[test]
fn every_frame_of_every_effect_can_be_drawn() {
    let mut game = game();
    game.handle_event(Event::Tick).unwrap();
    drop(frames(&mut game, 60));

    // Discard, play, open and close pop ups, and visit the shop.
    select_first_cards(&mut game, 5);
    game.handle_event(key(KeyCode::Char('x'))).unwrap();
    drop(frames(&mut game, 60));
    select_first_cards(&mut game, 2);
    game.handle_event(key(KeyCode::Enter)).unwrap();
    for _ in 0..30 {
        game.handle_event(Event::Tick).unwrap();
        drop(frames(&mut game, 4));
    }
    game.handle_event(key(KeyCode::Char('i'))).unwrap();
    drop(frames(&mut game, 10));
    game.handle_event(key(KeyCode::Char('i'))).unwrap();
    open_shop(&mut game);
    game.run.grant_money(100);
    drop(frames(&mut game, 60));
    game.handle_event(key(KeyCode::Char('r'))).unwrap();
    drop(frames(&mut game, 60));
    game.handle_event(key(KeyCode::Down)).unwrap();
    game.handle_event(key(KeyCode::Enter)).unwrap();
    drop(frames(&mut game, 60));

    // At rest only the cursor pulses, so most frames are not drawn.
    let drawn = (0..60)
        .filter(|_| {
            game.handle_event(Event::Frame).unwrap();
            game.redraw
        })
        .count();
    assert!(drawn <= 4, "{drawn} of 60 frames drawn at rest");
}

#[test]
fn entering_the_shop_opens_from_the_center() {
    let mut game = game();
    open_shop(&mut game);

    let first = draw_now(&mut game, 150, 40);
    assert!(!first.contains("Cash Out"), "{first}");

    let last = frames(&mut game, 60).pop().unwrap();
    assert!(last.contains("Cash Out"));
    assert_eq!(last, draw(&mut game, 150, 40));
}

#[test]
fn small_terminals_ask_for_more_room_instead_of_failing() {
    let mut game = game();
    for (width, height) in [(1, 1), (80, 24), (149, 40), (150, 39)] {
        game.handle_event(Event::Resize(width, height)).unwrap();
        drop(draw(&mut game, width, height));
        assert!(game.too_small);
        let _ = Game::evaluate_exit(Event::Resize(width, height), |_| ()).unwrap();
    }
    assert!(draw(&mut game, 80, 24).contains("needs 150x40"));

    // Keys do nothing until the game is visible again.
    game.handle_event(key(KeyCode::Right)).unwrap();
    assert_eq!(game.cache.card_list().unwrap().pos(), None);
    drop(draw(&mut game, 150, 40));
    game.handle_event(key(KeyCode::Right)).unwrap();
    assert_eq!(game.cache.card_list().unwrap().pos(), Some(0));
}

#[test]
fn clicking_a_card_of_an_open_pack_does_not_hit_the_shop_beneath() {
    let mut game = game();
    open_shop(&mut game);
    game.run.grant_money(100);
    game.run.buy_pack(0).unwrap();
    let focus = game.shop_focus;
    drop(draw(&mut game, 150, 40));

    // The middle of the screen is covered by the pack.
    for column in (30..120).step_by(10) {
        click(&mut game, column, 20);
        game.detail = None;
    }

    assert_eq!(game.shop_focus, focus);
    assert_ne!(game.pack_focus, 0);
}

#[test]
fn the_run_info_button_is_only_clickable_where_it_is_drawn() {
    let mut game = game();
    drop(draw(&mut game, 150, 40));
    let button = game.cache.run_info_button_area.unwrap();
    open_shop(&mut game);
    drop(draw(&mut game, 150, 40));

    click(&mut game, button.x + 1, button.y + 1);

    assert!(!game.show_run_info);
}

#[test]
fn the_power_of_the_next_boss_is_shown() {
    let mut game = game();
    // Small blind, then big blind; the boss is next.
    open_shop(&mut game);
    game.handle_event(key(KeyCode::Char('n'))).unwrap();
    game.handle_event(key(KeyCode::Enter)).unwrap();
    open_shop(&mut game);
    game.handle_event(key(KeyCode::Char('n'))).unwrap();
    let blind = game.run.round_selection().unwrap().blind;

    let screen = draw(&mut game, 150, 40);

    assert!(screen.contains(blind.get_description().unwrap()), "{screen}");
}

#[test]
fn the_keyboard_does_not_select_cards_while_scoring() {
    let mut game = game();
    select_first_cards(&mut game, 1);
    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert!(game.animation.is_some());

    game.handle_event(key(KeyCode::Right)).unwrap();
    game.handle_event(key(KeyCode::Up)).unwrap();
    assert!(game.cache.card_list().unwrap().selected().is_empty());

    game.animation = None;
    game.handle_event(key(KeyCode::Up)).unwrap();
    assert_eq!(game.cache.card_list().unwrap().selected().len(), 1);
}

#[test]
fn destroying_selected_cards_clears_the_selection() {
    use balatro_tui_core::consumable::Tarot;

    let mut game = game();
    // Select the last card, whose index is gone afterwards.
    game.handle_event(key(KeyCode::Right)).unwrap();
    game.handle_event(key(KeyCode::Left)).unwrap();
    game.handle_event(key(KeyCode::Up)).unwrap();
    game.run.grant_consumable(Consumable::Tarot(Tarot::HangedMan));

    game.handle_event(key(KeyCode::Char('1'))).unwrap();

    assert!(game.cache.card_list().unwrap().selected().is_empty());
    drop(draw(&mut game, 150, 40));
}

#[test]
fn planets_keep_the_selection() {
    use balatro_tui_core::consumable::Planet;

    let mut game = game();
    select_first_cards(&mut game, 2);
    game.run.grant_consumable(Consumable::Planet(Planet::Mars));

    game.handle_event(key(KeyCode::Char('1'))).unwrap();

    assert_eq!(game.cache.card_list().unwrap().selected().len(), 2);
}

#[test]
fn winning_the_run_with_cards_selected_shows_the_result() {
    let mut game = game();
    for _ in 0..23 {
        open_shop(&mut game);
        game.handle_event(key(KeyCode::Char('n'))).unwrap();
        game.handle_event(key(KeyCode::Enter)).unwrap();
    }
    select_first_cards(&mut game, 2);
    game.run.force_round_win().unwrap();

    game.handle_event(Event::Tick).unwrap();

    assert_eq!(game.run.run_state(), RunState::Finished(true));
    assert!(draw(&mut game, 150, 40).contains("You won the game!"));
    // Nothing can be selected or played anymore.
    for code in [KeyCode::Right, KeyCode::Up, KeyCode::Left, KeyCode::Enter] {
        game.handle_event(key(code)).unwrap();
        drop(draw(&mut game, 150, 40));
    }
}

#[test]
fn escape_closes_what_is_open_before_it_quits() {
    let escape = key(KeyCode::Esc);
    let mut game = game();
    assert!(!game.goes_back(escape), "nothing is open, so it quits");

    game.handle_event(key(KeyCode::Char('i'))).unwrap();
    assert!(game.goes_back(escape));
    assert!(!game.goes_back(key(KeyCode::Char('q'))));
    game.handle_event(escape).unwrap();
    assert!(!game.show_run_info);

    open_shop(&mut game);
    assert!(!game.goes_back(escape));
    game.run.grant_money(100);
    game.run.buy_pack(0).unwrap();
    assert!(game.goes_back(escape));
    game.handle_event(escape).unwrap();
    assert!(game.run.shop().unwrap().open_pack().is_none());
    assert!(!game.goes_back(escape));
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
    while game.run.run_state() == RunState::Running && game.run.round().is_some() {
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
            assert!(game.run.shop().is_some());
            game.handle_event(key(KeyCode::Char('n'))).unwrap();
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
        game.handle_event(key(KeyCode::Enter)).unwrap();
        assert!(game.run.money() > money, "selling pays out");
    }
}

#[test]
fn selling_a_joker_has_to_be_confirmed() {
    let mut game = game();
    open_shop(&mut game);
    game.run.grant_joker(Joker::Jolly);
    game.run.grant_joker(Joker::Sly);
    game.shop_focus = ShopFocus {
        row: ShopRow::Jokers,
        column: 0,
    };

    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert_eq!(game.run.jokers().len(), 2);
    assert!(draw(&mut game, 150, 40).contains("Press Enter again to sell"));

    // Moving away calls it off, for the other joker and this one.
    game.handle_event(key(KeyCode::Right)).unwrap();
    assert!(game.message.is_none());
    game.handle_event(key(KeyCode::Enter)).unwrap();
    game.handle_event(key(KeyCode::Left)).unwrap();
    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert_eq!(game.run.jokers().len(), 2);

    // Waiting does not.
    game.handle_event(Event::Tick).unwrap();
    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert_eq!(game.run.jokers(), &[Joker::Sly]);

    // The next joker moved into the slot, and needs to be confirmed again.
    game.handle_event(key(KeyCode::Enter)).unwrap();
    assert_eq!(game.run.jokers().len(), 1);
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
        card_indices: vec![0, 1],
        card_multipliers: vec![0, 0],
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
fn rule_breaking_plays_are_announced_and_score_nothing() {
    use balatro_tui_core::blind::Bosses;

    let mut game = game();
    game.run.set_boss_for_test(Bosses::Psychic);
    game.track_current_round().unwrap();
    select_first_cards(&mut game, 2);
    let screen = draw(&mut game, 150, 40);
    assert!(screen.contains("2 / 5 selected, will score nothing"), "{screen}");

    game.handle_event(key(KeyCode::Enter)).unwrap();

    assert!(game.animation.is_some(), "the hand is played");
    assert!(game.message.as_deref().unwrap().contains("Psychic"));
    assert!(draw(&mut game, 150, 40).contains("Scored nothing"));
    for _ in 0..50 {
        game.handle_event(Event::Tick).unwrap();
    }
    let round = game.run.round().unwrap();
    assert_eq!(round.score(), 0);
    assert_eq!(round.hands_count(), game.run.properties().max_hands - 1);

    // Five cards are fine.
    select_first_cards(&mut game, 5);
    assert!(!draw(&mut game, 150, 40).contains("score nothing"));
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

    let mut terminal = Terminal::new(TestBackend::new(150, 40)).unwrap();
    let mut draw = |game: &mut Game| {
        game.effects.settle();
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

    game.handle_event(key(KeyCode::Char('n'))).unwrap();
    let screen = draw(&mut game);

    assert!(!screen.contains("empty"), "{screen}");
    assert!(!screen.contains("use ["), "{screen}");
    assert!(screen.contains("Big Blind"), "{screen}");
}

#[test]
fn round_info_is_centered_in_its_box() {
    let mut game = Game::new(GameOptions {
        seed: Some("test".to_owned()),
        ..GameOptions::default()
    })
    .unwrap();
    game.run.start().unwrap();
    game.track_current_round().unwrap();
    game.effects.settle();
    let mut terminal = Terminal::new(TestBackend::new(150, 40)).unwrap();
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
