//! Purely visual effects: transitions, pop ups growing, numbers that count up
//! and so on.
//!
//! Effects never change the state of the game, and the game never waits for
//! them. They advance with [`crate::event::Event::Frame`], and are at rest when
//! nothing happens so that the screen does not have to be drawn again.

use balatro_tui_core::card::Card;
use balatro_tui_widgets::theme::{CURSOR_COLOR, CURSOR_DIM_COLOR};
use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
    style::{Color, Modifier, Style},
};

/// Frames that a new screen takes to open.
const TRANSITION_FRAMES: u16 = 12;
/// Frames that a pop up takes to open.
const OVERLAY_FRAMES: u16 = 6;
/// Frames between two items being turned over.
const REVEAL_STEP: u16 = 4;
/// Frames that turning over a row of items takes, enough for 7 items.
const REVEAL_FRAMES: u16 = REVEAL_STEP * 8;
/// Frames that a message shakes for.
const SHAKE_FRAMES: u16 = 10;
/// Frames that a number that changed is lit for.
const FLASH_FRAMES: u16 = 5;
/// Frames that played cards take to slide onto the table.
const SLIDE_FRAMES: u16 = 8;
/// Frames that discarded cards take to leave the screen.
const DISCARD_FRAMES: u16 = 14;
/// Frames of each phase of the pulsing cursor.
const PULSE_FRAMES: u64 = 15;
/// Frames that falling confetti needs for one row.
const CONFETTI_FRAMES: u64 = 3;
/// Rows between two pieces of confetti in the same column.
const CONFETTI_SPACING: u64 = 17;

/// Counts frames up to a fixed length.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timer {
    /// Frames that went by.
    elapsed: u16,
    /// Frames until the timer is done.
    length: u16,
}

impl Timer {
    /// Starts the timer over.
    const fn start(&mut self, length: u16) {
        self.elapsed = 0;
        self.length = length;
    }

    /// Jumps to the end.
    const fn finish(&mut self) {
        self.elapsed = self.length;
    }

    /// Advances by one frame. Returns whether anything changed.
    fn advance(&mut self) -> bool {
        let active = self.is_active();
        if active {
            self.elapsed = self.elapsed.saturating_add(1);
        }

        active
    }

    /// Whether the timer is still running.
    #[must_use = "Result must be used."]
    pub const fn is_active(&self) -> bool {
        self.elapsed < self.length
    }

    /// Share of the frames that went by, from `0.0` to `1.0`.
    #[must_use = "Share must be used."]
    pub fn elapsed_share(&self) -> f32 {
        if self.is_active() {
            f32::from(self.elapsed) / f32::from(self.length)
        } else {
            1.0
        }
    }

    /// Progress from `0.0` to `1.0`, fast at first and slowing down.
    #[must_use = "Progress must be used."]
    pub fn progress(&self) -> f32 {
        1.0 - (1.0 - self.elapsed_share()).powi(3)
    }
}

/// A number that counts towards its actual value.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rolling {
    /// The value on screen, [`None`] before the first one is known.
    shown: Option<usize>,
    /// The actual value.
    target: usize,
}

impl Rolling {
    /// Sets the actual value.
    fn set(&mut self, value: usize) {
        self.target = value;
        if self.shown.is_none() {
            self.shown = Some(value);
        }
    }

    /// Jumps to the actual value.
    const fn finish(&mut self) {
        if self.shown.is_some() {
            self.shown = Some(self.target);
        }
    }

    /// Advances by one frame. Returns whether the value on screen changed.
    fn advance(&mut self) -> bool {
        let Some(shown) = self.shown.filter(|shown| *shown != self.target) else {
            return false;
        };
        let step = (shown.abs_diff(self.target) / 4).max(1);
        self.shown = Some(if shown < self.target {
            shown.saturating_add(step)
        } else {
            shown.saturating_sub(step)
        });

        true
    }

    /// The value to show, given the actual one.
    #[must_use = "Value must be used."]
    pub fn shown_or(&self, actual: usize) -> usize {
        self.shown.unwrap_or(actual)
    }
}

/// Which screen is shown. Changing it plays a transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    /// Playing a round.
    Round,
    /// The shop.
    Shop,
    /// Between the shop and the next round.
    RoundSelection,
    /// The run is over, and whether it was won.
    Finished(bool),
}

/// The parts of the game state that effects react to.
#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    /// Which screen is shown.
    pub screen: Screen,
    /// Whether a pop up is open.
    pub overlay: bool,
    /// Score of the round.
    pub score: usize,
    /// Money held.
    pub money: usize,
    /// Chips and multiplier of the hand that is being scored, if any.
    pub scoring: Option<(usize, usize)>,
}

/// State of all visual effects.
#[derive(Clone, Debug, Default)]
pub struct Effects {
    /// Frames since the start of the game.
    clock: u64,
    /// The last state that effects reacted to.
    last: Option<Snapshot>,
    /// The new screen opening.
    pub transition: Timer,
    /// The pop up opening.
    pub overlay: Timer,
    /// Items of the shop being turned over.
    items: Timer,
    /// Packs, voucher and payout of the shop being shown.
    stock: Timer,
    /// Cards of an opened pack being turned over.
    pack: Timer,
    /// A message shaking.
    shake: Timer,
    /// The chips being lit.
    pub chips: Timer,
    /// The multiplier being lit.
    pub multiplier: Timer,
    /// The played cards sliding onto the table.
    pub slide: Timer,
    /// The discarded cards leaving the screen.
    pub discard: Timer,
    /// Cards that were discarded last.
    pub discarded: Vec<Card>,
    /// Score of the round.
    pub score: Rolling,
    /// Money held.
    pub money: Rolling,
}

impl Effects {
    /// Every timer, to treat them all alike.
    const fn timers(&mut self) -> [&mut Timer; 10] {
        [
            &mut self.transition,
            &mut self.overlay,
            &mut self.items,
            &mut self.stock,
            &mut self.pack,
            &mut self.shake,
            &mut self.chips,
            &mut self.multiplier,
            &mut self.slide,
            &mut self.discard,
        ]
    }

    /// Advances all effects by one frame. Returns whether the screen has to be
    /// drawn again.
    pub fn advance(&mut self) -> bool {
        self.clock = self.clock.wrapping_add(1);

        let mut changed = self.score.advance();
        changed |= self.money.advance();
        for timer in self.timers() {
            changed |= timer.advance();
        }
        let confetti = self
            .last
            .is_some_and(|last| last.screen == Screen::Finished(true));
        changed |= confetti && self.clock % CONFETTI_FRAMES == 0;
        changed |= self.clock % PULSE_FRAMES == 0;

        changed
    }

    /// Ends all effects at once.
    pub fn settle(&mut self) {
        for timer in self.timers() {
            timer.finish();
        }
        self.score.finish();
        self.money.finish();
    }

    /// Starts the effects for whatever changed since the last call.
    pub fn react(&mut self, now: Snapshot) {
        let last = self.last.replace(now);

        if last.is_none_or(|last| last.screen != now.screen) {
            self.transition.start(TRANSITION_FRAMES);
            if now.screen == Screen::Shop {
                self.items.start(REVEAL_FRAMES);
                self.stock.start(REVEAL_FRAMES);
            }
        }
        if now.overlay && last.is_none_or(|last| !last.overlay) {
            self.overlay.start(OVERLAY_FRAMES);
        }
        if let Some((chips, multiplier)) = now.scoring {
            let before = last.and_then(|last| last.scoring);
            if before.is_none_or(|before| before.0 != chips) {
                self.chips.start(FLASH_FRAMES);
            }
            if before.is_none_or(|before| before.1 != multiplier) {
                self.multiplier.start(FLASH_FRAMES);
            }
        }

        self.score.set(now.score);
        if last.is_some_and(|last| now.score < last.score) {
            // A new round starts at 0; do not count down to it.
            self.score.finish();
        }
        self.money.set(now.money);
    }

    /// Turns over the items of the shop again, after a reroll.
    pub const fn reveal_items(&mut self) {
        self.items.start(REVEAL_FRAMES);
    }

    /// Turns over the cards of a pack that was just opened.
    pub const fn reveal_pack(&mut self) {
        self.pack.start(REVEAL_FRAMES);
    }

    /// Shakes the message, because something was not possible.
    pub const fn shake(&mut self) {
        self.shake.start(SHAKE_FRAMES);
    }

    /// Slides played cards onto the table.
    pub const fn play_cards(&mut self) {
        self.slide.start(SLIDE_FRAMES);
    }

    /// Lets discarded cards leave the screen.
    pub fn discard_cards(&mut self, cards: Vec<Card>) {
        self.discarded = cards;
        self.discard.start(DISCARD_FRAMES);
    }

    /// How many entries of a row are visible, given the timer revealing it.
    fn revealed(timer: Timer) -> usize {
        if timer.is_active() {
            usize::from(timer.elapsed / REVEAL_STEP)
        } else {
            usize::MAX
        }
    }

    /// Number of items of the shop that are face up.
    #[must_use = "Count must be used."]
    pub fn items_revealed(&self) -> usize {
        Self::revealed(self.items)
    }

    /// Number of packs, vouchers and lines of the payout that are visible.
    #[must_use = "Count must be used."]
    pub fn stock_revealed(&self) -> usize {
        Self::revealed(self.stock)
    }

    /// Number of cards of the open pack that are face up.
    #[must_use = "Count must be used."]
    pub fn pack_revealed(&self) -> usize {
        Self::revealed(self.pack)
    }

    /// Columns that a shaking message is moved by.
    #[must_use = "Offset must be used."]
    pub const fn shake_offset(&self) -> u16 {
        if self.shake.is_active() && self.shake.elapsed % 4 < 2 {
            2
        } else {
            0
        }
    }

    /// Color of the cursor, which pulses.
    #[must_use = "Color must be used."]
    pub const fn cursor_color(&self) -> Color {
        if (self.clock / PULSE_FRAMES) % 2 == 0 {
            CURSOR_COLOR
        } else {
            CURSOR_DIM_COLOR
        }
    }

    /// Drops confetti onto the blank cells of `area`, except for those in
    /// `keep_clear`.
    pub fn draw_confetti(&self, area: Rect, keep_clear: Rect, buf: &mut Buffer) {
        const COLORS: [Color; 5] = [
            Color::Rgb(240, 80, 75),
            Color::Rgb(70, 150, 240),
            Color::Rgb(240, 195, 70),
            Color::Rgb(90, 200, 110),
            Color::Rgb(185, 130, 235),
        ];
        const SYMBOLS: [&str; 4] = ["\u{2660}", "\u{2665}", "\u{2663}", "\u{2666}"];

        let fallen = self.clock / CONFETTI_FRAMES;
        for position in area.intersection(buf.area).positions() {
            if position.x % 3 != 0 || keep_clear.contains(position) {
                continue;
            }
            // Scatter the columns, so that the pieces do not fall in rows.
            let column = u64::from(position.x).wrapping_mul(2_654_435_761) >> 7;
            let row = u64::from(position.y).wrapping_add(CONFETTI_SPACING);
            let phase = column.wrapping_add(fallen).wrapping_sub(row);
            let cell = &buf[position];
            let blank = cell.symbol() == " " && cell.bg == Color::Reset;
            if phase % CONFETTI_SPACING != 0 || !blank {
                continue;
            }
            let piece = usize::try_from(column % 1000).unwrap_or(0);
            let color = COLORS.get(piece % COLORS.len()).copied();
            let symbol = SYMBOLS.get(piece % SYMBOLS.len()).copied();
            _ = buf[position]
                .set_symbol(symbol.unwrap_or("*"))
                .set_style(Style::new().fg(color.unwrap_or(Color::White)));
        }
    }
}

/// Part of `length` that is covered at `progress`.
fn part_of(length: u16, progress: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "Intended: progress is within 0..=1, so the result is within 0..=length."
    )]
    {
        (f32::from(length) * progress.clamp(0.0, 1.0)).round() as u16
    }
}

/// Opens the screen from the center to the sides: columns that were not
/// reached yet are blank.
pub fn draw_transition(area: Rect, progress: f32, buf: &mut Buffer) {
    let covered = area.width.saturating_sub(part_of(area.width, progress)) / 2;
    if covered == 0 {
        return;
    }
    let left = area.x.saturating_add(covered);
    let right = area.right().saturating_sub(covered);

    for position in area.intersection(buf.area).positions() {
        if position.x < left || position.x >= right {
            buf[position].reset();
        } else if position.x == left || position.x.saturating_add(1) == right {
            buf[position].reset();
            _ = buf[position]
                .set_symbol("\u{2502}")
                .set_style(Style::new().fg(CURSOR_COLOR));
        }
    }
}

/// Opens a pop up from its center row: rows that were not reached yet show what
/// was drawn `before` it.
pub fn draw_opening(area: Rect, progress: f32, before: &Buffer, buf: &mut Buffer) {
    let covered = area.height.saturating_sub(part_of(area.height, progress)) / 2;
    let top = area.y.saturating_add(covered);
    let bottom = area.bottom().saturating_sub(covered);

    for position in area.intersection(buf.area).positions() {
        if position.y < top || position.y >= bottom {
            if let Some(cell) = before.cell(position) {
                buf[position] = cell.clone();
            }
        }
    }
}

/// Dims everything drawn so far, so that a pop up on top of it stands out.
pub fn draw_dimmed(area: Rect, buf: &mut Buffer) {
    for position in area.intersection(buf.area).positions() {
        let cell = &mut buf[Position::new(position.x, position.y)];
        if cell.bg != Color::Reset {
            cell.bg = Color::Rgb(50, 50, 50);
        }
        cell.fg = Color::Rgb(85, 85, 85);
        cell.modifier.remove(Modifier::BOLD);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Snapshot = Snapshot {
        screen: Screen::Round,
        overlay: false,
        score: 0,
        money: 10,
        scoring: None,
    };

    #[test]
    fn effects_come_to_rest() {
        let mut effects = Effects::default();
        effects.react(START);
        effects.react(Snapshot {
            screen: Screen::Shop,
            overlay: true,
            money: 1000,
            ..START
        });
        assert!(effects.transition.is_active());

        for _ in 0..200 {
            _ = effects.advance();
        }

        // Only the cursor still pulses.
        let redraws = (0..150).filter(|_| effects.advance()).count();
        assert_eq!(redraws, 10);
        assert_eq!(effects.money.shown_or(0), 1000);
        assert_eq!(effects.items_revealed(), usize::MAX);
    }

    #[test]
    fn numbers_count_up_but_a_new_round_starts_at_zero() {
        let mut effects = Effects::default();
        effects.react(START);
        effects.react(Snapshot { score: 400, ..START });

        assert_eq!(effects.score.shown_or(400), 0);
        assert!(effects.advance());
        assert_eq!(effects.score.shown_or(400), 100);

        effects.react(START);
        assert_eq!(effects.score.shown_or(0), 0);
    }

    #[test]
    fn the_same_state_does_not_start_anything() {
        let mut effects = Effects::default();
        effects.react(START);
        effects.settle();

        effects.react(START);

        assert!(!effects.transition.is_active());
        assert!(!effects.overlay.is_active());
    }

    #[test]
    fn transitions_open_from_the_center() {
        let area = Rect::new(0, 0, 20, 2);
        let mut buffer = Buffer::empty(area);
        buffer.set_style(area, Style::new());
        for position in area.positions() {
            _ = buffer[position].set_symbol("x");
        }

        draw_transition(area, 0.5, &mut buffer);

        assert_eq!(buffer[(0, 0)].symbol(), " ");
        assert_eq!(buffer[(10, 0)].symbol(), "x");
        assert_eq!(buffer[(19, 1)].symbol(), " ");
    }

    #[test]
    fn confetti_stays_out_of_the_way() {
        let area = Rect::new(0, 0, 60, 40);
        let keep_clear = Rect::new(20, 10, 20, 20);
        let mut buffer = Buffer::empty(area);
        let mut effects = Effects::default();
        for _ in 0..100 {
            _ = effects.advance();
        }

        effects.draw_confetti(area, keep_clear, &mut buffer);

        let blank = |position: &Position| buffer[*position].symbol() == " ";
        assert!(keep_clear.positions().all(|position| blank(&position)));
        assert!(!area.positions().all(|position| blank(&position)));
    }

    #[test]
    fn a_finished_opening_hides_nothing() {
        let area = Rect::new(0, 0, 4, 5);
        let before = Buffer::empty(area);
        let mut buffer = Buffer::empty(area);
        for position in area.positions() {
            _ = buffer[position].set_symbol("x");
        }
        let full = buffer.clone();

        draw_opening(area, 1.0, &before, &mut buffer);
        assert_eq!(buffer, full);

        draw_opening(area, 0.2, &before, &mut buffer);
        assert_eq!(buffer[(0, 0)].symbol(), " ");
        assert_eq!(buffer[(0, 2)].symbol(), "x");
    }
}
