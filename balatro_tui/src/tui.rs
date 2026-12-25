//! This module provides a [`Tui`] wrapper, implementing standard entry and
//! exit procedures to prepare rendering on the terminal.

use std::{
    io::{Stderr, stderr},
    ops::{Deref, DerefMut},
    panic::set_hook,
    process::exit,
};

use color_eyre::{Result, config::HookBuilder, eyre::Context};
use crossterm::{
    cursor,
    event::{DisableMouseCapture, EnableMouseCapture},
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend as Backend};
use tracing::error;

/// [`Tui`] is a thin wrapper over [`ratatui`] with [`crossterm`] backend
/// providing methods to handle terminal based operations.
#[derive(Debug)]
pub struct Tui {
    /// Crossterm backend terminal instance.
    terminal: Terminal<Backend<Stderr>>,
    /// Whether the terminal was taken over and has to be restored.
    entered: bool,
}

impl Tui {
    /// Creates new Tui instance with crossterm backend.
    #[inline]
    pub fn new() -> Result<Self> {
        Ok(Self {
            terminal: Terminal::new(Backend::new(stderr()))
                .wrap_err("Unable to create a terminal instance using crossterm backend")?,
            entered: false,
        })
    }

    /// Activates Tui instance and registers panic handlers.
    pub fn enter(&mut self) -> Result<()> {
        init_panic_hook()?;
        // Set first, so that dropping restores whatever succeeded.
        self.entered = true;
        enable_raw_mode()?;
        crossterm::execute!(
            stderr(),
            EnterAlternateScreen,
            EnableMouseCapture,
            cursor::Hide
        )?;
        Ok(())
    }

    /// Deactivates Tui instance. Does nothing if it is not active.
    pub fn exit(&mut self) -> Result<()> {
        if !self.entered {
            return Ok(());
        }
        self.entered = false;

        restore_terminal()
    }
}

impl Deref for Tui {
    type Target = Terminal<Backend<Stderr>>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.terminal
    }
}

impl DerefMut for Tui {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.terminal
    }
}

impl Drop for Tui {
    #[inline]
    fn drop(&mut self) {
        // Panicking here would abort the program if it is already panicking.
        if let Err(err) = self.exit() {
            error!("Unable to restore the terminal: {err:?}.");
        }
    }
}

/// Gives the terminal back to the shell.
///
/// Every step is attempted, even if an earlier one fails.
fn restore_terminal() -> Result<()> {
    let screen = crossterm::execute!(
        stderr(),
        LeaveAlternateScreen,
        DisableMouseCapture,
        cursor::Show
    );
    let raw_mode = disable_raw_mode();
    screen?;
    raw_mode?;

    Ok(())
}

/// Whether the user asked for backtraces on panic (`RUST_BACKTRACE=1`).
fn backtrace_enabled() -> bool {
    std::env::var("RUST_BACKTRACE").is_ok_and(|value| value == "1")
}

/// Percent-encodes a string for use in a URL query value.
fn percent_encode(input: &str) -> String {
    use std::fmt::Write as _;

    input.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

/// Builds a prefilled GitHub issue URL describing the panic.
fn issue_template_url(panic_info: &std::panic::PanicHookInfo<'_>) -> String {
    let location = panic_info
        .location()
        .map_or_else(|| "unknown".to_owned(), ToString::to_string);
    let payload = panic_info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|msg| (*msg).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic payload".to_owned());
    let body = format!(
        "**Version**: {}\n**OS**: {} ({})\n**Location**: {}\n**Message**: {}\n\n\
         **Steps to reproduce**:\n1. \n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        location,
        message,
    );
    format!(
        "{}/issues/new?title={}&body={}",
        env!("CARGO_PKG_REPOSITORY").trim_end_matches('/'),
        percent_encode(&format!("Panic: {message}")),
        percent_encode(&body),
    )
}

/// Installs custom panic hook to work with `color_eyre`, `human_panic` and
/// `better_panic`.
fn init_panic_hook() -> Result<()> {
    let (panic_hook, eyre_hook) = HookBuilder::default()
        .panic_section(format!(
            "This is a bug. Consider reporting it at {}.",
            env!("CARGO_PKG_REPOSITORY")
        ))
        .display_location_section(true)
        .display_env_section(true)
        .into_hooks();

    eyre_hook.install()?;

    set_hook(Box::new(move |panic_info| {
        if let Err(err) = restore_terminal() {
            error!("Unable to restore the terminal: {err:?}.");
        }

        let msg = format!("{}", panic_hook.panic_report(panic_info));
        let issue_url = issue_template_url(panic_info);
        let msg = format!("{msg}\nReport this panic with a prefilled issue:\n{issue_url}\n");

        if !cfg!(debug_assertions) {
            eprintln!("{}", msg); // prints color-eyre stack trace to stderr
            use human_panic::{Metadata, handle_dump, print_msg};
            let meta = Metadata::new(env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
                .authors(env!("CARGO_PKG_AUTHORS").replace(':', ", "))
                .homepage(env!("CARGO_PKG_HOMEPAGE"));

            let file_path = handle_dump(&meta, panic_info);
            // prints human-panic message
            print_msg(file_path, &meta)
                .expect("human-panic: printing error message to console failed");
        }

        error!("Error: {}", strip_ansi_escapes::strip_str(msg));

        if cfg!(debug_assertions) && backtrace_enabled() {
            use better_panic::{Settings, Verbosity};
            // Better Panic stacktrace that is only enabled when debugging and
            // `RUST_BACKTRACE=1` is set.
            Settings::auto()
                .most_recent_first(false)
                .lineno_suffix(true)
                .verbosity(Verbosity::Full)
                .create_panic_handler()(panic_info);
        }

        #[expect(
            clippy::exit,
            reason = "Intended: Calling exit inside panic hook is acceptable."
        )]
        exit(libc::EXIT_FAILURE);
    }));

    Ok(())
}
