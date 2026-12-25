//! This module provides [`EventHandler`] struct that handles sending and
//! receiving events asynchronously.
//!
//! The event handler provides a multi-read, multi-write wrapper that returns
//! [`Event`] using [`EventHandler::next()`].

use crossterm::event::{KeyEvent, MouseEvent};

#[cfg(feature = "tokio")]
pub use self::tokio_handler::EventHandler;
#[cfg(not(feature = "tokio"))]
pub use self::thread_handler::EventHandler;

/// This enum specifies the different events that can be sent over the
/// [`EventHandler`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// [`Event::Tick`] event corresponds to a tick of the underlying game loop.
    /// This can be used for constant evaluation per tick. Consider creating a
    /// `select!` arm for this when making arbitrary checks on the state of the
    /// game loop.
    Tick,
    /// [`Event::Frame`] event is sent many times per second to move visual
    /// effects. A new one is only sent once the previous one was received, so
    /// that slow terminals skip frames instead of falling behind.
    Frame,
    /// [`Event::Key`] event is sent when a key is pressed or released on the
    /// event-accepting interface.
    Key(KeyEvent),
    /// [`Event::Mouse`] event is sent when a mouse is moved or mouse buttons
    /// are pressed or released on the event-accepting interface.
    Mouse(MouseEvent),
    /// [`Event::Resize`] event is sent when the event-accepting interface is
    /// resized. Use this for recomputing render requirements.
    Resize(u16, u16),
    /// [`Event::Exit`] asks the game loop to end. It is sent by the game itself,
    /// never by the event handler.
    Exit,
}

/// Asynchronous [`EventHandler`] built on `tokio` (feature `tokio`).
#[cfg(feature = "tokio")]
mod tokio_handler {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };

    use color_eyre::eyre::{Context, OptionExt, Result};
    use crossterm::event::{Event as CrosstermEvent, EventStream, KeyEventKind};
    use futures::{FutureExt, StreamExt};
    use tokio::{
        select, spawn,
        sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel},
        task::JoinHandle,
        time::{MissedTickBehavior, interval},
    };
    use tokio_util::sync::CancellationToken;

    use super::Event;

    /// [`EventHandler`] is a wrapper interface that keeps track of and propagates
    /// events from an event-accepting interface to the game loop.
    #[derive(Debug)]
    pub struct EventHandler {
        /// Sender allows asynchronous, thread-safe sends to the event handler.
        sender: UnboundedSender<Event>,
        /// Receiver allows asynchronous, thread-safe consumption from the event
        /// handler.
        receiver: UnboundedReceiver<Event>,
        /// Taking from handler marks the end of the [`EventHandler`]. It safely
        /// closes both sender and receiver objects.
        handler: Option<JoinHandle<Result<()>>>,
        /// Signals cancellation from consumer to exit the [`EventHandler`].
        cancellation_token: CancellationToken,
        /// Whether an [`Event::Frame`] was sent but not received yet.
        frame_pending: Arc<AtomicBool>,
    }

    impl EventHandler {
        /// Creates a new [`EventHandler`] instance and creates a handler for
        /// sending [`Event`] instances.
        #[must_use = "Created event handler instance must be used."]
        pub fn new(tick_interval: u64, frame_interval: u64) -> Self {
            let (sender, receiver) = unbounded_channel();
            let frame_pending = Arc::new(AtomicBool::new(false));

            let cancellation_token = CancellationToken::new();

            let handler = spawn(Self::event_handler_future(
                Duration::from_millis(tick_interval),
                Duration::from_millis(frame_interval),
                sender.clone(),
                cancellation_token.clone(),
                Arc::clone(&frame_pending),
            ));

            Self {
                sender,
                receiver,
                handler: Some(handler),
                cancellation_token,
                frame_pending,
            }
        }

        /// Send an event to the event handler
        #[inline]
        pub fn send_event(&mut self, event: Event) -> Result<()> {
            self.sender
                .send(event)
                .wrap_err("Failed to send message into the event handler sender")
        }

        /// Event handler future to be spawned as a tokio task.
        async fn event_handler_future(
            tick_duration: Duration,
            frame_duration: Duration,
            sender: UnboundedSender<Event>,
            cancellation_token: CancellationToken,
            frame_pending: Arc<AtomicBool>,
        ) -> Result<()> {
            let mut reader = EventStream::new();
            let mut tick = interval(tick_duration);
            let mut frame = interval(frame_duration);
            frame.set_missed_tick_behavior(MissedTickBehavior::Skip);

            #[expect(
                clippy::pattern_type_mismatch,
                clippy::ignored_unit_patterns,
                clippy::integer_division_remainder_used,
                reason = "False positive: Tokio's select! macro has different semantics than match statements."
            )]
            loop {
                let tick_delay = tick.tick();
                let crossterm_event = reader.next().fuse();
                select! {
                    _ = sender.closed() => {
                        break Ok(());
                    }
                    _ = tick_delay => {
                        sender.send(Event::Tick).wrap_err("Unable to send Tick event over sender channel.")?;
                    }
                    _ = frame.tick() => {
                        if !frame_pending.swap(true, Ordering::AcqRel) {
                            sender.send(Event::Frame).wrap_err("Unable to send Frame event over sender channel.")?;
                        }
                    }
                    _ = cancellation_token.cancelled() => {
                        break Ok(());
                    }
                    Some(Ok(event)) = crossterm_event => {
                        match event {
                            CrosstermEvent::Key(key) => {
                                if key.kind == KeyEventKind::Press {
                                    sender.send(Event::Key(key)).wrap_err("Unable to send Key event over sender channel.")?;
                                }
                            },
                            CrosstermEvent::Mouse(mouse) => {
                                sender.send(Event::Mouse(mouse)).wrap_err("Unable to send Mouse event over sender channel.")?;
                            },
                            CrosstermEvent::Resize(x, y) => {
                                sender.send(Event::Resize(x, y)).wrap_err("Unable to send Resize event over sender channel.")?;
                            },
                            CrosstermEvent::FocusLost
                            | CrosstermEvent::FocusGained
                            | CrosstermEvent::Paste(_) => { },
                        }
                    }
                };
            }
        }

        /// Sends the next asynchronous [`Event`] instance.
        ///
        /// This requires an `await` call on the returning [`Event`] instance or it
        /// can be chained with other `async` tasks.
        pub async fn next(&mut self) -> Result<Event> {
            let event = self
                .receiver
                .recv()
                .await
                .ok_or_eyre("Cannot receive next event.")?;
            if event == Event::Frame {
                self.frame_pending.store(false, Ordering::Release);
            }

            Ok(event)
        }

        /// Halts the [`Event`] stream via a cancellation token and waits for it
        /// to end.
        pub async fn stop(&mut self) -> Result<()> {
            self.cancellation_token.cancel();
            if let Some(handle) = self.handler.take() {
                return handle
                    .await
                    .wrap_err("Cannot attain join on event listener task handle.")?
                    .wrap_err("An error occurred in the event handler future");
            }
            Ok(())
        }
    }
}

/// Thread based [`EventHandler`] built on [`std::sync::mpsc`] (used when the
/// `tokio` feature is disabled).
#[cfg(not(feature = "tokio"))]
mod thread_handler {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
            mpsc::{Receiver, Sender, channel},
        },
        thread::{JoinHandle, spawn},
        time::{Duration, Instant},
    };

    use color_eyre::eyre::{Context, OptionExt, Result, eyre};
    use crossterm::event::{Event as CrosstermEvent, KeyEventKind, poll, read};

    use super::Event;

    /// [`EventHandler`] is a wrapper interface that keeps track of and
    /// propagates events from an event-accepting interface to the game loop.
    #[derive(Debug)]
    pub struct EventHandler {
        /// Sender allows sends to the event handler from any thread.
        sender: Sender<Event>,
        /// Receiver blocks until the next event is available.
        receiver: Receiver<Event>,
        /// Reader thread; taken when stopping.
        handler: Option<JoinHandle<Result<()>>>,
        /// Signals the reader thread to exit.
        stopped: Arc<AtomicBool>,
        /// Whether an [`Event::Frame`] was sent but not received yet.
        frame_pending: Arc<AtomicBool>,
    }

    impl EventHandler {
        /// Creates a new [`EventHandler`] instance and spawns a thread that
        /// sends [`Event`] instances.
        #[must_use = "Created event handler instance must be used."]
        pub fn new(tick_interval: u64, frame_interval: u64) -> Self {
            let tick_duration = Duration::from_millis(tick_interval);
            let frame_duration = Duration::from_millis(frame_interval);
            let (sender, receiver) = channel();
            let frame_pending = Arc::new(AtomicBool::new(false));
            let stopped = Arc::new(AtomicBool::new(false));
            let handler = spawn({
                let sender = sender.clone();
                let stopped = Arc::clone(&stopped);
                let frame_pending = Arc::clone(&frame_pending);
                move || {
                    Self::event_handler_loop(
                        tick_duration,
                        frame_duration,
                        &sender,
                        &stopped,
                        &frame_pending,
                    )
                }
            });

            Self {
                sender,
                receiver,
                handler: Some(handler),
                stopped,
                frame_pending,
            }
        }

        /// Send an event to the event handler
        #[inline]
        pub fn send_event(&mut self, event: Event) -> Result<()> {
            self.sender
                .send(event)
                .wrap_err("Failed to send message into the event handler sender")
        }

        /// Reader loop: forwards terminal events and emits ticks.
        fn event_handler_loop(
            tick_duration: Duration,
            frame_duration: Duration,
            sender: &Sender<Event>,
            stopped: &AtomicBool,
            frame_pending: &AtomicBool,
        ) -> Result<()> {
            let mut last_tick = Instant::now();
            let mut last_frame = Instant::now();

            while !stopped.load(Ordering::Relaxed) {
                let timeout = tick_duration
                    .saturating_sub(last_tick.elapsed())
                    .min(frame_duration.saturating_sub(last_frame.elapsed()));

                if poll(timeout).wrap_err("Unable to poll terminal events.")? {
                    match read().wrap_err("Unable to read terminal event.")? {
                        CrosstermEvent::Key(key) => {
                            if key.kind == KeyEventKind::Press {
                                sender.send(Event::Key(key)).map_err(|err| eyre!("{err}"))?;
                            }
                        }
                        CrosstermEvent::Mouse(mouse) => {
                            sender.send(Event::Mouse(mouse)).map_err(|err| eyre!("{err}"))?;
                        }
                        CrosstermEvent::Resize(x, y) => {
                            sender.send(Event::Resize(x, y)).map_err(|err| eyre!("{err}"))?;
                        }
                        CrosstermEvent::FocusLost
                        | CrosstermEvent::FocusGained
                        | CrosstermEvent::Paste(_) => {}
                    }
                }

                if last_tick.elapsed() >= tick_duration {
                    sender.send(Event::Tick).map_err(|err| eyre!("{err}"))?;
                    last_tick = Instant::now();
                }
                if last_frame.elapsed() >= frame_duration {
                    if !frame_pending.swap(true, Ordering::AcqRel) {
                        sender.send(Event::Frame).map_err(|err| eyre!("{err}"))?;
                    }
                    last_frame = Instant::now();
                }
            }

            Ok(())
        }

        /// Blocks until the next [`Event`] is available.
        pub fn next(&mut self) -> Result<Event> {
            let event = self
                .receiver
                .recv()
                .ok()
                .ok_or_eyre("Cannot receive next event.")?;
            if event == Event::Frame {
                self.frame_pending.store(false, Ordering::Release);
            }

            Ok(event)
        }

        /// Halts the reader thread.
        pub fn stop(&mut self) -> Result<()> {
            self.stopped.store(true, Ordering::Relaxed);
            if let Some(handle) = self.handler.take() {
                return handle
                    .join()
                    .map_err(|_| eyre!("Cannot attain join on event listener thread handle."))?
                    .wrap_err("An error occurred in the event handler thread");
            }
            Ok(())
        }
    }
}
