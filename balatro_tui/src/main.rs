//! Balatro TUI
//!
//! A toy TUI based implementation for the game `Balatro` by [LocalThunk](https://x.com/LocalThunk).
//!
//! All rights are reserved by `LocalThunk` for the original game.

use color_eyre::{
    Result,
    eyre::{Context, OptionExt, bail},
};
use game::{Game, GameOptions};

pub mod animation;
pub mod event;
pub mod game;
pub mod gallery;
pub mod handler;
pub mod iter_index_ext;
pub mod tui;

/// Parses command line arguments into [`GameOptions`].
fn parse_options() -> Result<GameOptions> {
    let mut options = GameOptions::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seed" => {
                options.seed = Some(args.next().ok_or_eyre("`--seed` requires a value")?);
            }
            "--true-shuffle" => options.true_shuffle = true,
            "--endless" => options.endless = true,
            "--gallery" => options.gallery = true,
            other => {
                bail!(
                    "Unknown argument `{other}`. Supported: --seed <SEED>, --true-shuffle, --endless, --gallery"
                );
            }
        }
    }

    Ok(options)
}

#[cfg(feature = "tokio")]
#[tokio::main]
async fn main() -> Result<()> {
    let mut game = Game::new(parse_options()?)?;
    game.start()
        .await
        .wrap_err("Error encountered while running the game.")?;

    Ok(())
}

#[cfg(not(feature = "tokio"))]
fn main() -> Result<()> {
    let mut game = Game::new(parse_options()?)?;
    game.start()
        .wrap_err("Error encountered while running the game.")?;

    Ok(())
}
