//! Draws the screens around the rounds, and pieces shared by all screens.

use std::{num::NonZeroUsize, str::FromStr};

use balatro_tui_core::{
    blind::Blind,
    round::Round,
    scorer::{Scorer, ScoringHand},
};
use balatro_tui_widgets::{
    SplashScreenWidget,
    TextBoxWidget,
    theme::{CURSOR_COLOR, DANGER_COLOR, SUCCESS_COLOR},
};
use ratatui::{
    Frame,
    layout::{Constraint, Flex, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, BorderType, Clear, Paragraph, Widget},
};
use strum::IntoEnumIterator;

use super::{Game, MINIMUM_HEIGHT, MINIMUM_WIDTH};

/// Name of a blind. Bosses go by their own name.
pub(super) fn blind_name(blind: Blind) -> String {
    match blind {
        Blind::Boss(boss) => boss.to_string(),
        Blind::Small | Blind::Big => blind.to_string(),
    }
}

/// A line that lists keys and what they do.
pub(super) fn help_line(keys: &[(&str, &str)]) -> Line<'static> {
    let spans = keys.iter().enumerate().flat_map(|(index, (key, action))| {
        [
            Span::raw(if index == 0 { "" } else { "   " }),
            Span::styled((*key).to_owned(), Style::new().fg(CURSOR_COLOR).bold()),
            Span::styled(format!(" {action}"), Style::new().fg(Color::Gray)),
        ]
    });

    Line::from(spans.collect::<Vec<_>>()).centered()
}

/// Asks for a bigger terminal instead of drawing the game.
pub(super) fn render_too_small(frame: &mut Frame<'_>, area: Rect) {
    let [message_area] = Layout::vertical([Constraint::Length(3)])
        .flex(Flex::Center)
        .areas(area);
    frame.render_widget(
        Paragraph::new(vec![
            Line::from("The terminal is too small".fg(DANGER_COLOR).bold()).centered(),
            Line::from(format!(
                "{}x{}, needs {MINIMUM_WIDTH}x{MINIMUM_HEIGHT}",
                area.width, area.height
            ))
            .centered(),
            Line::from("Enlarge it to go on, or press q to quit").centered(),
        ]),
        message_area,
    );
}

impl Game {
    /// Renders the splash shown between rounds.
    pub(super) fn render_round_selection(
        &self,
        frame: &mut Frame<'_>,
        splash_area: Rect,
        next_blind: Blind,
        ante: NonZeroUsize,
        target_score: usize,
    ) {
        let money = format!("${}", self.run.money());
        let ante = ante.to_string();
        let target_score = target_score.to_string();
        let reward = "$".repeat(next_blind.get_reward().unwrap_or(0));
        let blind_name = blind_name(next_blind);
        let accent = next_blind
            .get_color()
            .ok()
            .and_then(|color| Color::from_str(color).ok());
        let mut stats = vec![("Next blind", blind_name.as_str())];
        // The power of a boss should not come as a surprise.
        if let Some(power) = next_blind.get_description() {
            stats.push(("Power", power));
        }
        stats.extend([
            ("Ante", ante.as_str()),
            ("Target score", &target_score),
            ("Reward", &reward),
            ("Money", &money),
        ]);

        frame.render_stateful_widget(
            SplashScreenWidget::new()
                .splash("Next Blind")
                .message("Press Enter to play the blind.")
                .accent(accent),
            splash_area,
            &mut stats,
        );
    }

    /// Renders the splash shown when the run is over.
    pub(super) fn render_result(&self, frame: &mut Frame<'_>, area: Rect, win: bool) {
        let money = format!("${}", self.run.money());
        let round = self.run.round().map(Round::properties);
        let round_number = round.map_or_else(String::new, |round| round.round_number.to_string());
        let ante = round.map_or_else(String::new, |round| round.ante.to_string());

        if win {
            frame.render_stateful_widget(
                SplashScreenWidget::new()
                    .splash("Congratulations!")
                    .message("You won the game!")
                    .accent(Some(SUCCESS_COLOR)),
                area,
                &mut vec![("Money collected", &money)],
            );
        } else {
            frame.render_stateful_widget(
                SplashScreenWidget::new()
                    .splash("Game Over")
                    .message("You lost the game!")
                    .accent(Some(DANGER_COLOR)),
                area,
                &mut vec![
                    ("Last round reached", &round_number),
                    ("Last ante reached", &ante),
                ],
            );
        }
    }

    /// Renders the run info overlay.
    pub(super) fn render_run_info(&self, frame: &mut Frame<'_>, area: Rect) {
        let properties = self.run.properties();
        let mut lines = vec![
            Line::from(vec!["Seed: ".bold(), properties.seed.clone().yellow()]),
            Line::from(vec![
                "Mode: ".bold(),
                if properties.endless {
                    "Endless"
                } else {
                    "Standard"
                }
                .yellow(),
            ]),
            Line::from(vec![
                "Money: ".bold(),
                format!("${}", self.run.money()).yellow(),
            ]),
            Line::from(""),
            Line::from("Hand levels".bold().underlined()),
        ];
        for scoring_hand in ScoringHand::iter() {
            let level = self.run.hand_levels().get(scoring_hand);
            let (chips, multiplier) =
                Scorer::get_chips_and_multiplier(scoring_hand, level).unwrap_or((0, 0));
            lines.push(Line::from(format!(
                "{:<16} lvl. {:<3} {} x {}",
                scoring_hand.to_string(),
                level,
                chips,
                multiplier
            )));
        }
        if !self.run.vouchers().is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::from("Vouchers".bold().underlined()));
            for voucher in self.run.vouchers() {
                lines.push(Line::from(format!("{voucher}: {}", voucher.description())));
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from("Press i or click to close".italic()).centered());

        let height = u16::try_from(lines.len())
            .unwrap_or(u16::MAX)
            .saturating_add(4);
        let [overlay_area] = Layout::vertical([Constraint::Length(height)])
            .flex(Flex::Center)
            .areas(area);
        let [overlay_area] = Layout::horizontal([Constraint::Length(56)])
            .flex(Flex::Center)
            .areas(overlay_area);

        Clear.render(overlay_area, frame.buffer_mut());
        TextBoxWidget::bordered(lines)
            .border_block(
                Block::bordered()
                    .border_type(BorderType::Double)
                    .border_style(Style::new().fg(CURSOR_COLOR)),
            )
            .title(" Run Info ".bold())
            .padding(3)
            .flex(Flex::Start)
            .render(overlay_area, frame.buffer_mut());
    }
}
