mod api;
mod error;
mod event;
mod state;
mod ui;
use crossterm::{
    cursor::Show,
    event::{DisableMouseCapture, EnableMouseCapture},
    execute,
    terminal::*,
};
use error::Result;
use ratatui::{backend::CrosstermBackend, Terminal};
use std::{io::stdout, panic};

struct Restore;
fn restore() {
    let _ = disable_raw_mode();
    let _ = execute!(stdout(), DisableMouseCapture, LeaveAlternateScreen, Show);
}
impl Drop for Restore {
    fn drop(&mut self) {
        restore()
    }
}
fn main() -> Result<()> {
    let original = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        restore();
        original(info);
        std::process::exit(1)
    }));
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run())
}
async fn run() -> Result<()> {
    let _guard = Restore;
    enable_raw_mode()?;
    execute!(stdout(), EnterAlternateScreen, EnableMouseCapture)?;
    let mut terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    let (tx, mut rx) = tokio::sync::mpsc::channel(256);
    let mut app = state::App::new(tx.clone())?;
    event::start(tx);
    loop {
        terminal.draw(|f| ui::render(f, &mut app))?;
        match rx.recv().await {
            Some(msg) => {
                if app.handle(msg) {
                    break;
                }
            }
            None => break,
        }
    }
    Ok(())
}
