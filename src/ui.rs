use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
};

use crate::{
    app::{App, MessageKind, Mood},
    mascot::{self, BACKGROUND, ORANGE},
};

const MUTED: Color = Color::Rgb(148, 158, 174);
const GREEN: Color = Color::Rgb(118, 214, 162);
const BORDER: Color = Color::Rgb(48, 54, 64);
const TEXT: Color = Color::Rgb(226, 232, 240);

fn accent(color: Color) -> Style {
    Style::default().fg(color)
}

pub fn render(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(BACKGROUND).fg(TEXT)), area);
    if area.width < 24 || area.height < 8 {
        frame.render_widget(Paragraph::new("Riku Code - enlarge terminal. Esc exits."), area);
        return;
    }

    let header_height = if area.height >= 17 { 8 } else { 4 };
    let sections = Layout::vertical([
        Constraint::Length(header_height),
        Constraint::Min(1),
        Constraint::Length(3),
        Constraint::Length(1),
    ]).split(area);

    let header = Block::default().borders(Borders::ALL).border_style(accent(BORDER));
    let inner = header.inner(sections[0]);
    frame.render_widget(header, sections[0]);
    let mood = app.mood();
    let show_fox = inner.width >= 45 && inner.height >= 6;
    let info = if show_fox {
        let columns = Layout::horizontal([Constraint::Length(16), Constraint::Min(0)]).split(inner);
        frame.render_widget(Paragraph::new(mascot::render_fox(mood)), columns[0]);
        columns[1]
    } else {
        inner
    };

    let status = if mood == Mood::Sleeping { "☾ Resting" } else { "● Ready (UI)" };
    let mut title = vec![
        Line::from(Span::styled("Riku Code", accent(ORANGE).add_modifier(Modifier::BOLD))),
        Line::from(Span::styled(concat!("v", env!("CARGO_PKG_VERSION"), " · Developer Preview"), accent(MUTED))),
    ];
    if info.height >= 5 {
        title.extend([
            Line::from(""),
            Line::from(Span::styled(status, accent(GREEN))),
            Line::from(Span::styled("AI engine: Not connected", accent(MUTED))),
            Line::from("What are we building today?"),
        ]);
    }
    frame.render_widget(Paragraph::new(title), info);

    let messages = app.history.iter().map(|message| {
        let (prefix, color) = match message.kind {
            MessageKind::User => ("❯ ", ORANGE),
            MessageKind::Info => ("• ", TEXT),
            MessageKind::Warning => ("! ", Color::Yellow),
        };
        Line::from(vec![Span::styled(prefix, accent(color)), Span::styled(message.text.as_str(), accent(color))])
    }).collect::<Vec<_>>();
    // Keep the newest messages visible. Long wrapped lines may be clipped
    // in this initial preview; full transcript scrolling is a later step.
    let visible = sections[1].height as usize;
    let start = messages.len().saturating_sub(visible);
    frame.render_widget(
        Paragraph::new(messages[start..].to_vec()).wrap(Wrap { trim: false }),
        sections[1],
    );

    let capacity = sections[2].width.saturating_sub(6) as usize;
    let tail: String = app.input.chars().rev().take(capacity).collect::<Vec<_>>().into_iter().rev().collect();
    let prompt = Paragraph::new(Line::from(vec![
        Span::styled("❯ ", accent(ORANGE)),
        Span::raw(tail),
        Span::styled("▌", accent(ORANGE)),
    ])).block(Block::default().borders(Borders::ALL).border_style(accent(BORDER)));
    frame.render_widget(prompt, sections[2]);
    frame.render_widget(
        Paragraph::new(Span::styled("Preview · AI offline | /help · Commands | Esc · Exit", accent(MUTED))),
        sections[3],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn renders_normal_and_small_terminals() {
        for (width, height) in [(80, 24), (40, 12), (15, 6)] {
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| render(frame, &App::new())).unwrap();
        }
    }
}
