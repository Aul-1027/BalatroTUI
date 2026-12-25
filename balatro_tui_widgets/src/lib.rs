//! Widgets and components for displaying elements of `BalatroTUI` on the
//! terminal.

#![expect(
    clippy::missing_docs_in_private_items,
    reason = "Intended: This module's contents are re-exported."
)]

mod blind_badge;
mod card;
mod card_list;
pub mod error;
mod item_row;
mod played_hand;
mod round_info;
mod round_score;
mod run_info_button;
mod run_stats;
mod scorer_preview;
mod splash_screen;
mod text_box;
pub mod theme;
mod utility;

pub use blind_badge::*;
pub use card::*;
pub use card_list::*;
pub use item_row::*;
pub use played_hand::*;
pub use round_info::*;
pub use round_score::*;
pub use run_info_button::*;
pub use run_stats::*;
pub use scorer_preview::*;
pub use splash_screen::*;
pub use text_box::*;
pub use utility::render_big_text;
