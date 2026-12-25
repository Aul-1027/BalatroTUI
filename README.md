# Balatro TUI

A minimal clone of Balatro built in Rust that runs in your terminal.

![Demo Video](assets/demo.gif)

> NOTE: This project is WIP. Please check [TODO](TODO) for feature tracking list.

---

## Features

- Play a game of Balatro in your terminal 🃏
- Fast, minimal, and cross-platform
- Modular codebase with core logic and widgets

## Project Structure

- `balatro_tui/` - Main TUI application
- `balatro_tui_core/` - Game logic and core types
- `balatro_tui_widgets/` - UI widgets for the TUI

## Getting Started

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) (latest stable recommended)

### Build and Run

```sh
cargo run --release --package balatro_tui
```

### Options

```sh
cargo run --release --package balatro_tui -- [OPTIONS]
```

| Option           | Description                                                           |
| ---------------- | --------------------------------------------------------------------- |
| `--seed <SEED>`  | Seed for the run. Shuffling is deterministic for a given seed. Use `--seed=<SEED>` if it starts with a dash. |
| `--true-shuffle` | Shuffle with true randomness instead of deriving it from the seed.    |
| `--endless`      | Keep playing past ante 8 with ever-increasing target scores.          |
| `--gallery`      | Show every look a card can have instead of playing, to check colors.  |
| `-h`, `--help`   | Show the options.                                                     |

### Controls

| Input                 | Action                                           |
| --------------------- | ------------------------------------------------ |
| `←` / `→`             | Move the cursor over the cards                   |
| `↑` / `↓`             | Select / deselect the card under the cursor      |
| `Enter`               | Play selected cards (or start the next blind)    |
| `x`                   | Discard selected cards                           |
| `1` / `2`             | Use the consumable in that slot (`The Devil` acts on the selected card) |
| `i`                   | Show run info (seed, hand levels)                |
| `q` / `Esc` / `Ctrl+C`| Quit (`Esc` first closes a pop up or booster pack) |
| Mouse hover / click   | Hover to focus a card, click to (de)select it    |
| Right click           | Play selected cards                              |

In the shop: `←` / `→` pick a slot, `↑` / `↓` switch between rows (shop, packs
and voucher, jokers, consumables), `Enter` buys / sells / uses (selling asks for a
second `Enter`), `r` rerolls and `n` moves on to the next blind. Click anything to read its full description.

The terminal must be at least 150x40 characters. If it is smaller, the game
waits until it is enlarged.

### The Shop

After every cleared blind you are paid out: the blind's reward, $1 per unused
hand, $1 interest per $5 held (up to $5) and $3 per gold card still in hand.
The shop then offers cards, booster packs and a voucher.

- **Jokers** (5 slots) apply from left to right on every scored hand. There
  are 21: some add chips or multiplier when the hand contains a pair, a
  straight and so on, some count scored suits or face cards, and `The Duo`,
  `Trio`, `Family`, `Order` and `Tribe` multiply the multiplier. Order matters:
  jokers that add come before the ones that multiply. Sell them for half their
  price.
- **Planet cards** level up a poker hand.
- **Tarot cards** (2 consumable slots, shared with planets and spectrals) work on
  the cards in your hand during a round: select cards, then press `1` / `2` to
  use the consumable in that slot.
  - `The Devil` (gold), `The Hierophant` (bonus, +30 chips) and `The Empress`
    (mult, +4 multiplier) enhance up to 1 / 2 cards. `Strength` raises ranks,
    `The Hanged Man` destroys, `Death` copies the right card onto the left one,
    and `The Star`, `Moon`, `Sun` and `World` change suits.
  - `The Hermit` doubles your money (up to +$20), `Temperance` pays the sell
    value of your jokers (up to $50), `The High Priestess` levels up two random
    hands, `The Emperor` creates tarots and `Judgement` a joker.
- **Spectral cards** (only from packs): `Black Hole` levels up every hand,
  `Immolate` destroys 5 cards for $20, `Ankh` copies a joker and destroys the
  rest and `Wraith` creates a joker but sets your money to $0.

Rerolls cost $5 and go up by $1 every time, resetting in the next shop.

**Booster packs** are bought with `Enter` and open right away: pick a card with
`Enter` (`s` or `Esc` skips the rest). Arcana packs hold tarots, Celestial
packs planets, Buffoon packs jokers, Spectral packs spectral cards and Standard
packs playing cards that are added to your deck (some come as bonus, mult or
gold cards). Normal packs ($4) let you pick 1, Jumbo ($6) 1 and Mega ($8) 2.
Planets and tarots that need no cards in hand take effect the moment you pick
them.

**Vouchers** ($10, one per shop, each only once) are permanent upgrades: more
card slots in the shop (`Overstock`), 25% off everything (`Clearance Sale`),
+1 hand (`Grabber`), +1 discard (`Wasteful`), +1 hand size (`Paint Brush`),
$2 cheaper rerolls (`Reroll Surplus`), interest up to $10 (`Seed Money`) and
+1 consumable slot (`Crystal Ball`).

The cards you play are laid out on the table and light up one after another as
they score, each showing the chips and multiplier it adds. After that, every
joker that applies lights up in the same way.

### Boss Blinds

Every boss power is implemented: debuffed cards (`Club`, `Goad`, `Window`,
`Head`, `Plant`, `Pillar`) score nothing and are drawn dimmed with a cross,
face-down cards (`House`, `Wheel`, `Fish`, `Mark`) hide their value until you
play or discard them and are kept behind the sorted ones, `Psychic`, `Eye` and
`Mouth` restrict what scores (any other hand can be played, but is used up for
nothing), `Hook` discards cards after every hand, `Serpent` always draws 3,
`Arm` lowers the level of the hand you play, `Flint` halves its chips and
multiplier, `Tooth` costs $1 per card, `Ox` empties your pockets when you play
your most played hand, `Wall` and `Needle` change the target and `Water`,
`Needle` and `Manacle` change discards, hands and hand size.

### Cargo Features

| Feature          | Default | Effect when disabled                                         |
| ---------------- | ------- | ------------------------------------------------------------ |
| `multithreading` | yes     | Shared state uses `Rc<RefCell<_>>` instead of `Arc<RwLock<_>>` |
| `tokio`          | yes     | Events are driven by `std::sync::mpsc` and a reader thread   |

`balatro_tui_core` has no UI dependencies, see
[`examples/headless.rs`](balatro_tui_core/examples/headless.rs) for playing a run
without a TUI.

### Test

```sh
cargo test --workspace
```

### Format and Lint

```sh
cargo fmt
cargo clippy
```

### Run Tests

```sh
cargo test --workspace
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines.

## License

This project is licensed under the GNU General Public License v3.0. See [LICENSE](LICENSE) for details.

*NOTE: All rights of Balatro the game reside with the original developer LocalThunk.*
