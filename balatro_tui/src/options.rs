//! Command line arguments.

use color_eyre::{Result, eyre::eyre};

use crate::game::GameOptions;

/// Text shown for `--help`.
pub const HELP: &str = "\
Balatro in your terminal

Usage: balatro_tui [OPTIONS]

Options:
  --seed <SEED>   Seed for the run. Use --seed=<SEED> if it starts with a dash
  --true-shuffle  Shuffle with true randomness instead of deriving it from the seed
  --endless       Keep playing past ante 8 with ever-increasing target scores
  --gallery       Show every look a card can have instead of playing
  -h, --help      Show this help";

/// Parses command line arguments, not including the name of the program.
///
/// Returns [`None`] if the user asked for help.
pub fn parse_options(args: impl IntoIterator<Item = String>) -> Result<Option<GameOptions>> {
    let mut options = GameOptions::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--seed" => match args.next() {
                Some(seed) if !seed.starts_with('-') => options.seed = Some(seed),
                Some(other) => {
                    return Err(eyre!(
                        "`--seed` requires a value, but `{other}` follows. Use `--seed={other}` \
                         if that is the seed"
                    ));
                }
                None => return Err(eyre!("`--seed` requires a value")),
            },
            "--true-shuffle" => options.true_shuffle = true,
            "--endless" => options.endless = true,
            "--gallery" => options.gallery = true,
            other => match other.strip_prefix("--seed=") {
                Some("") => return Err(eyre!("`--seed` requires a value")),
                Some(seed) => options.seed = Some(seed.to_owned()),
                None => {
                    return Err(eyre!(
                        "Unknown argument `{other}`. See --help for what is supported"
                    ));
                }
            },
        }
    }

    Ok(Some(options))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<GameOptions>> {
        parse_options(args.iter().map(|arg| (*arg).to_owned()))
    }

    #[test]
    fn options_are_read_in_any_order() {
        let expected = GameOptions {
            endless: true,
            seed: Some("abc".to_owned()),
            true_shuffle: true,
            gallery: false,
        };

        for args in [
            ["--seed", "abc", "--endless", "--true-shuffle"].as_slice(),
            ["--true-shuffle", "--endless", "--seed=abc"].as_slice(),
        ] {
            assert_eq!(parse(args).unwrap(), Some(expected.clone()));
        }
        assert_eq!(parse(&[]).unwrap(), Some(GameOptions::default()));
    }

    #[test]
    fn a_seed_does_not_swallow_the_next_option() {
        assert!(parse(&["--seed", "--endless"]).is_err());
        assert!(parse(&["--seed"]).is_err());
        assert!(parse(&["--seed="]).is_err());

        let options = parse(&["--seed=--endless"]).unwrap().unwrap();
        assert_eq!(options.seed.as_deref(), Some("--endless"));
        assert!(!options.endless);
    }

    #[test]
    fn help_and_unknown_arguments() {
        assert_eq!(parse(&["--endless", "--help"]).unwrap(), None);
        assert_eq!(parse(&["-h"]).unwrap(), None);
        assert!(parse(&["--sed", "abc"]).is_err());
        for option in ["--seed", "--true-shuffle", "--endless", "--gallery", "--help"] {
            assert!(HELP.contains(option), "{option} is documented");
        }
    }
}
