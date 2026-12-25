//! Balatro TUI
//!
//! A toy TUI based implementation for the game `Balatro` by [LocalThunk](https://x.com/LocalThunk).
//!
//! All rights are reserved by `LocalThunk` for the original game.

use color_eyre::{Result, eyre::Context};
use game::{Game, GameOptions};
use options::{HELP, parse_options};

pub mod animation;
pub mod effects;
pub mod event;
pub mod game;
pub mod gallery;
pub mod handler;
pub mod iter_index_ext;
pub mod options;
pub mod tui;

/// Reads the command line arguments. Prints the help and returns [`None`] if the
/// user asked for it.
#[expect(
    clippy::print_stdout,
    reason = "Intended: The terminal is not taken over by the game yet."
)]
fn read_options() -> Result<Option<GameOptions>> {
    let options = parse_options(std::env::args().skip(1))?;
    if options.is_none() {
        println!("{HELP}");
    }

    Ok(options)
}

#[cfg(feature = "tokio")]
#[tokio::main]
async fn main() -> Result<()> {
    let Some(options) = read_options()? else {
        return Ok(());
    };
    let mut game = Game::new(options)?;
    game.start()
        .await
        .wrap_err("Error encountered while running the game.")?;

    Ok(())
}

#[cfg(not(feature = "tokio"))]
fn main() -> Result<()> {
    let Some(options) = read_options()? else {
        return Ok(());
    };
    let mut game = Game::new(options)?;
    game.start()
        .wrap_err("Error encountered while running the game.")?;

    Ok(())
}
