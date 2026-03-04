use crossterm::event::{Event as CrosstermEvent, EventStream, KeyEvent, MouseEvent};
use futures::StreamExt;
use sqlx::PgPool;

use crate::db::introspect::TableData;
use tokio::{
    sync::mpsc::{self, UnboundedReceiver, UnboundedSender},
    time::{self, Duration},
};

#[derive(Debug)]
pub enum Event {
    /// A key was pressed on the terminal (maps `crossterm::event::KeyEvent`).
    Key(KeyEvent),
    /// A mouse event occurred (maps `crossterm::event::MouseEvent`).
    Mouse(MouseEvent),
    /// The terminal was resized (maps `u16` width and `u16` height).
    Resize(u16, u16),
    /// Empty event that triggers a refresh.
    ///
    /// Sent when no other events are fired in `tick_rate_ms` milliseconds.
    Tick,
    // Database results injected from async tasks
    DbConnected(PgPool),
    DbError(String),
    SchemasLoaded(Vec<String>),
    SchemaObjectsLoaded {
        schema: String,
        tables: Vec<String>,
        views: Vec<String>,
    },
    TableDataLoaded(TableData),
    FieldSuggestionsLoaded {
        column: String,
        suggestions: Vec<String>,
    },
    UpdateExecuted,
}

pub struct EventHandler {
    rx: UnboundedReceiver<Event>,
    tx: UnboundedSender<Event>,
}

impl EventHandler {
    pub fn new(tick_rate_ms: u64) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(poll_loop(tx.clone(), tick_rate_ms));
        Self { rx, tx }
    }

    pub fn sender(&self) -> UnboundedSender<Event> {
        self.tx.clone()
    }

    /// Receives the next event from the event loop.
    /// Returns `None` if the event loop has been terminated.
    pub async fn next(&mut self) -> Option<Event> {
        self.rx.recv().await
    }
}

/// Spawns an event loop that monitors terminal input and a periodic tick timer.
///
/// It aggregates `CrosstermEvent`s and `Tick` signals into a unified `Event` enum
/// and sends them through the provided `UnboundedSender`.
///
/// The loop runs indefinitely until the receiver side of the channel is dropped,
/// at which point it terminates gracefully.
async fn poll_loop(tx: UnboundedSender<Event>, tick_rate_ms: u64) {
    let mut reader = EventStream::new();
    let mut tick = time::interval(Duration::from_millis(tick_rate_ms));

    loop {
        tokio::select! {
            _ = tick.tick() => {
                if tx.send(Event::Tick).is_err() { break; }
            }
            Some(Ok(event)) = reader.next() => {
                let mapped = match event {
                    CrosstermEvent::Key(k) => Event::Key(k),
                    CrosstermEvent::Mouse(m) => Event::Mouse(m),
                    CrosstermEvent::Resize(w, h) => Event::Resize(w, h),
                    _ => continue,
                };
                if tx.send(mapped).is_err() { break; }
            }
        }
    }
}
