use anyhow::Result;
use crossterm::{
    execute,
    terminal::{LeaveAlternateScreen, disable_raw_mode},
};

use crate::log_buffer::LogBuffer;

mod action;
mod app;
mod config;
mod db;
mod event;
mod filter;
mod log_buffer;
mod saved_views;
mod theme;
mod ui;

fn setup_panic_handler(buffer: log_buffer::LogBuffer) {
    let original_hook = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |panic_info| {
        let _ = disable_raw_mode();
        let _ = execute!(std::io::stdout(), LeaveAlternateScreen);

        let mut path = std::env::temp_dir();
        path.push("app_crash.log");

        let logs = buffer.get_flat_data();
        if std::fs::write(&path, logs).is_ok() {
            eprintln!("Recent logs saved to: {:?}", path);
        }

        // TODO: do not show runtime logs directly
        original_hook(panic_info);
    }));
}

#[tokio::main]
async fn main() -> Result<()> {
    // ~2MB circular queue
    // TODO: of course we need a better logging mechanism!
    let log_buffer = LogBuffer::new(2 * 1024 * 1024);

    setup_panic_handler(log_buffer.clone());

    tracing_subscriber::fmt()
        .with_writer(move || log_buffer.clone())
        .with_level(true)
        .with_ansi(false) // No colors in the crash file
        .init();

    let config = config::Config::load()?;
    app::App::new(config).run().await
}
