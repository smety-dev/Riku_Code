mod app;
mod catalog;
mod engine;
#[cfg(windows)]
mod engine_job;
mod hardware;
#[cfg(windows)]
mod windows_hardware;
mod inference;
mod mascot;
mod runtime;
mod runtime_install;
mod settings;
mod setup;
mod ui;

use std::{io, time::Duration};

use app::App;
use crossterm::{
    event::{self, DisableBracketedPaste, EnableBracketedPaste, Event},
    execute,
};
use ratatui::DefaultTerminal;

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = (|| {
        execute!(io::stdout(), EnableBracketedPaste)?;
        run(&mut terminal)
    })();
    let paste_result = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result.and(paste_result)
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new();
    while !app.should_quit {
        app.tick();
        terminal.draw(|frame| ui::render(frame, &app))?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) => app.handle_key(key),
                Event::Paste(text) => app.insert_text(&text),
                _ => {}
            }
        }
    }
    Ok(())
}
