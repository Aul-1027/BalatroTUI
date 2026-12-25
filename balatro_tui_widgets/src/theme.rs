//! Colors shared by the widgets and the game, so that one meaning always has
//! one color.

use ratatui::style::Color;

/// Chips, and everything that adds them.
pub const CHIPS_COLOR: Color = Color::Rgb(70, 150, 240);
/// Multiplier, and everything that adds to it.
pub const MULT_COLOR: Color = Color::Rgb(240, 80, 75);
/// Money.
pub const MONEY_COLOR: Color = Color::Rgb(240, 195, 70);
/// What the cursor is on.
pub const CURSOR_COLOR: Color = Color::Rgb(255, 170, 40);
/// Dimmer phase of the pulsing cursor.
pub const CURSOR_DIM_COLOR: Color = Color::Rgb(190, 115, 20);
/// Goals that were reached.
pub const SUCCESS_COLOR: Color = Color::Rgb(90, 200, 110);
/// Things that are not allowed, such as a price that is too high.
pub const DANGER_COLOR: Color = Color::Rgb(235, 70, 70);
/// Secondary text and empty slots.
pub const MUTED_COLOR: Color = Color::DarkGray;
/// Jokers.
pub const JOKER_COLOR: Color = Color::Rgb(235, 110, 95);
/// Planet cards.
pub const PLANET_COLOR: Color = Color::Rgb(80, 180, 230);
/// Tarot cards.
pub const TAROT_COLOR: Color = Color::Rgb(185, 130, 235);
/// Spectral cards.
pub const SPECTRAL_COLOR: Color = Color::Rgb(95, 215, 195);
/// Booster packs.
pub const PACK_COLOR: Color = Color::Rgb(235, 150, 80);
/// Vouchers.
pub const VOUCHER_COLOR: Color = Color::Rgb(225, 190, 90);
