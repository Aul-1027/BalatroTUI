//! Plays a full run without any UI, showing that `balatro_tui_core` can back
//! other frontends than the TUI.
//!
//! The strategy is naive: always play the first five cards in hand.
//!
//! ```sh
//! cargo run --example headless -p balatro_tui_core -- <seed> [--endless]
//! ```

use balatro_tui_core::{
    deck::{Deck, DeckConstExt},
    round::ShuffleSource,
    run::{Run, RunProperties, RunState},
};

fn main() {
    let mut args = std::env::args().skip(1);
    let seed = args.next().unwrap_or_else(|| "headless".to_owned());
    let endless = args.next().is_some_and(|arg| arg == "--endless");

    let properties = RunProperties {
        endless,
        hand_size: 8,
        max_discards: 3,
        max_hands: 4,
        seed: seed.clone(),
        starting_money: 4,
    };
    let mut run = Run::new(properties, Deck::standard(), ShuffleSource::from_seed(&seed))
        .expect("run can be created");
    run.start().expect("run can be started");

    while run.run_state() == RunState::Running {
        if run.shop().is_some() {
            run.leave_shop();
            continue;
        }

        if let Some(selection) = run.round_selection() {
            println!(
                "Ante {} - {} (target {})",
                selection.properties.ante,
                selection.blind,
                selection
                    .blind
                    .get_target_score(selection.properties.ante)
                    .expect("target score can be computed"),
            );
            run.begin_round().expect("round can be started");
            continue;
        }

        let Some(round) = run.round() else {
            break;
        };
        let hand = round.hand().clone();
        let mut played = {
            let mut hand = hand.try_write().expect("hand is not locked");
            let count = hand.len().min(5);
            hand.drain(..count).collect::<Vec<_>>()
        };

        if run.play_hand(&mut played).is_err() {
            break;
        }
        run.update().expect("run can be updated");
    }

    println!(
        "Seed {seed}: {:?} with ${} (endless: {endless})",
        run.run_state(),
        run.money()
    );
}
