//! Traits that split the game loop into separate concerns: handling events
//! and rendering state.

use color_eyre::Result;
use ratatui::{Frame, layout::Rect};

use crate::event::Event;

/// Handles input and tick events by updating state. Implementors should not
/// draw anything, see [`Render`] for that.
pub trait HandleEvent {
    /// Handle a single event.
    fn handle_event(&mut self, event: Event) -> Result<()>;
}

/// Renders state to a [`Frame`]. Implementors should not change game state
/// outside of render caches, see [`HandleEvent`] for that.
pub trait Render {
    /// Render into `area` of the frame.
    fn render(&mut self, frame: &mut Frame<'_>, area: Rect) -> Result<()>;
}
