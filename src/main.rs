mod mascot;
use std::io;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::{
    style::{Color, Style, Modifier},
    text::{Line, Span},
    widgets::Paragraph,
    DefaultTerminal,
};

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();

    let result = run(&mut terminal);

    ratatui::restore();
    result
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    loop {
        terminal.draw(|frame| {
            let mut content = vec![
                Line::from(Span::styled(
                    "Riku Code",
                    Style::default()
                        .fg(Color::Rgb(240, 138, 57))
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(concat!(
                    "v", env!("CARGO_PKG_VERSION"),
                    " - Developer Preview"
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "● UI Ready",
                    Style::default().fg(Color::Green),
                )),
                Line::from("AI engine: Not connected"),
                Line::from(""),
                Line::from("What are we building today?"),
                Line::from(""),
                Line::from("Esc - Exit"),
            ];
            let mut screen = mascot::render_fox();

            screen.push(Line::from(""));
            screen.append(&mut content);
            let widget = Paragraph::new(screen);
            frame.render_widget(widget, frame.area());
        })?;

        if let Event::Key(key) = event::read()? {
            if key.kind == KeyEventKind::Press
                && key.code == KeyCode::Esc
            {
                return Ok(());
            }
        }
    }
}

