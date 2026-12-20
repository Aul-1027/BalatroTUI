//! Vouchers are permanent upgrades. One is offered in every shop, and each can
//! be bought once per run.

use strum::{Display, EnumCount, EnumIter, EnumProperty, VariantArray};

/// Price of every voucher.
pub const VOUCHER_COST: usize = 10;

/// A voucher and the upgrade it gives.
#[derive(
    Clone, Copy, Debug, Display, EnumCount, EnumIter, EnumProperty, Eq, Hash, PartialEq, VariantArray,
)]
pub enum Voucher {
    /// One more item card slot in the shop.
    #[strum(props(description = "+1 card slot in the shop"))]
    Overstock,
    /// Everything in the shop is cheaper.
    #[strum(
        serialize = "Clearance Sale",
        props(description = "Everything in the shop costs 25% less")
    )]
    ClearanceSale,
    /// One more hand every round.
    #[strum(props(description = "+1 hand each round"))]
    Grabber,
    /// One more discard every round.
    #[strum(props(description = "+1 discard each round"))]
    Wasteful,
    /// One more card in hand.
    #[strum(
        serialize = "Paint Brush",
        props(description = "+1 hand size")
    )]
    PaintBrush,
    /// Rerolls cost less.
    #[strum(
        serialize = "Reroll Surplus",
        props(description = "Rerolls cost $2 less")
    )]
    RerollSurplus,
    /// Interest is paid on more money.
    #[strum(
        serialize = "Seed Money",
        props(description = "Interest on savings is capped at $10 instead of $5")
    )]
    SeedMoney,
    /// One more consumable slot.
    #[strum(
        serialize = "Crystal Ball",
        props(description = "+1 consumable slot")
    )]
    CrystalBall,
}

impl Voucher {
    /// Money that [`Voucher::RerollSurplus`] takes off the price of rerolls.
    pub const REROLL_DISCOUNT: usize = 2;

    /// Price of the voucher.
    #[must_use = "Cost must be used."]
    pub const fn cost(&self) -> usize {
        VOUCHER_COST
    }

    /// Short description of the upgrade.
    pub fn description(&self) -> &'static str {
        self.get_str("description").unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_voucher_is_described() {
        for voucher in Voucher::VARIANTS {
            assert!(!voucher.description().is_empty(), "{voucher}");
        }
    }
}
