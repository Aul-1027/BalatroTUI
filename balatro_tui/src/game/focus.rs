//! Position of the cursor on the shop screen.

use balatro_tui_core::{joker::MAX_JOKERS, shop::PACK_SLOTS};

/// Row of the shop screen that has the cursor.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum ShopRow {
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
pub(super) struct ShopSizes {
    /// Item card slots on offer.
    pub(super) cards: usize,
    /// Consumable slots.
    pub(super) consumables: usize,
}

/// Cursor position on the shop screen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct ShopFocus {
    /// Row with the cursor.
    pub(super) row: ShopRow,
    /// Slot within the row.
    pub(super) column: usize,
}

impl ShopFocus {
    /// Number of slots in the focused row.
    pub(super) const fn row_len(self, sizes: ShopSizes) -> usize {
        match self.row {
            ShopRow::Items => sizes.cards,
            // The voucher comes after the packs.
            ShopRow::Packs => PACK_SLOTS.saturating_add(1),
            ShopRow::Jokers => MAX_JOKERS,
            ShopRow::Consumables => sizes.consumables,
        }
    }

    /// Moves the cursor along the row, wrapping around.
    pub(super) fn step(&mut self, forward: bool, sizes: ShopSizes) {
        let len = self.row_len(sizes).max(1);
        self.column = if forward {
            self.column.saturating_add(1) % len
        } else {
            self.column.checked_sub(1).unwrap_or(len.saturating_sub(1))
        };
    }

    /// Moves the cursor to the row below or above.
    pub(super) fn switch_row(&mut self, down: bool, sizes: ShopSizes) {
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
