use ratatui::{
    Frame,
    layout::{Constraint, Layout},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use unicode_width::UnicodeWidthChar;
use crate::{
    app::{App, MessageKind},
    mascot::{self, BACKGROUND, ORANGE},
};

const MUTED: Color = Color::Rgb(148, 158, 174);
const BORDER: Color = Color::Rgb(48, 54, 64);
const TEXT: Color = Color::Rgb(226, 232, 240);

fn accent(color: Color) -> Style { Style::default().fg(color) }

// Wrap by display columns, keeping code newlines and showing the latest
// streamed text rather than clipping at the first screen of a response.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut result = Vec::new();
    let mut row = String::new();
    let mut used = 0;
    for c in text.chars() {
        if c == '\n' { result.push(std::mem::take(&mut row)); used = 0; continue; }
        let c = if c == '\t' { ' ' } else { c };
        let size = c.width().unwrap_or(0);
        if used + size > width && !row.is_empty() {
            result.push(std::mem::take(&mut row)); used = 0;
        }
        row.push(c); used += size;
    }
    result.push(row);
    result
}

fn assistant_rows(message: &str, width: usize) -> Vec<Line<'static>> {
    let mut rows = Vec::new();
    let mut code = false;
    let mut label = "Riku: ";
    for line in message.split('\n') {
        let trimmed = line.trim();
        if code && trimmed == "```" {
            code = false;
            continue;
        }
        if !code
            && let Some(language) = trimmed.strip_prefix("```")
            && language.len() <= 24
            && language.chars().all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '_' | '#'))
        {
            let heading = if language.is_empty() { "Code" } else { language };
            rows.extend(wrap(&format!("{label}{heading}"), width)
                .into_iter().map(|row| Line::from(Span::styled(row, accent(ORANGE)))));
            label = "";
            code = true;
            continue;
        }
        let text = if code { line.replace('\t', "    ") } else { format!("{label}{line}") };
        let style = if code { accent(TEXT).bg(BORDER) } else { accent(TEXT) };
        rows.extend(wrap(&text, width).into_iter().map(|row| Line::from(Span::styled(row, style))));
        label = "";
    }
    rows
}

pub fn render(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    frame.render_widget(Block::default().style(Style::default().bg(BACKGROUND).fg(TEXT)), area);
    if area.width < 24 || area.height < 8 {
        frame.render_widget(Paragraph::new("Riku Code - enlarge terminal. Esc cancel/exit."), area);
        return;
    }

    let header_height = if area.height >= 17 { 8 } else { 4 };
    let sections = Layout::vertical([
        Constraint::Length(header_height), Constraint::Min(1),
        Constraint::Length(3), Constraint::Length(1),
    ]).split(area);
    let header = Block::default().borders(Borders::ALL).border_style(accent(BORDER));
    let inner = header.inner(sections[0]);
    frame.render_widget(header, sections[0]);
    let info = if inner.width >= 45 && inner.height >= 6 {
        let cols = Layout::horizontal([Constraint::Length(16), Constraint::Min(0)]).split(inner);
        frame.render_widget(Paragraph::new(mascot::render_fox(app.mood())), cols[0]); cols[1]
    } else { inner };

    let status = if app.busy() { app.activity() } else { app.engine_status() };
    let mut title = vec![
        Line::from(Span::styled("Riku Code", accent(ORANGE).add_modifier(Modifier::BOLD))),
        Line::from(Span::styled(
            if info.height >= 5 {
                concat!("v", env!("CARGO_PKG_VERSION"), " · Developer Preview").into()
            } else {
                app.engine_status()
            },
            accent(MUTED),
        )),
    ];
    if info.height >= 5 {
        title.extend([
            Line::from(Span::styled(status, accent(if app.busy() { ORANGE } else { MUTED }))),
            Line::from(Span::styled(format!("{} · {} · Reasoning: {}", app.backend.name(), app.model, app.reasoning_status()), accent(MUTED))),
        ]);
        if app.busy() {
            title.push(Line::from(Span::styled(app.engine_status(), accent(MUTED))));
        }
    }
    frame.render_widget(Paragraph::new(title), info);

    let mut rows = Vec::new();
    for (kind, message) in app.live_messages() {
        if kind == MessageKind::Assistant {
            rows.extend(assistant_rows(message, sections[1].width as usize));
            continue;
        }
        let (prefix, color) = match kind {
            MessageKind::User => ("❯ ", ORANGE),
            MessageKind::Info => ("• ", TEXT),
            MessageKind::Warning => ("! ", Color::Yellow),
            MessageKind::Assistant => ("Riku: ", TEXT),
            MessageKind::Reasoning => ("Model reasoning: ", MUTED),
        };
        for row in wrap(&format!("{prefix}{message}"), sections[1].width as usize) {
            rows.push(Line::from(Span::styled(row, accent(color))));
        }
    }
    let visible = sections[1].height as usize;
    let max_scroll = rows.len().saturating_sub(visible);
    let start = max_scroll.saturating_sub(app.scroll as usize);
    frame.render_widget(Paragraph::new(rows.into_iter().skip(start).take(visible).collect::<Vec<_>>()), sections[1]);

    let capacity = sections[2].width.saturating_sub(6) as usize;
    let mut used = 0;
    let tail: String = app.input.chars().rev().take_while(|c| {
        used += c.width().unwrap_or(0); used <= capacity
    }).collect::<Vec<_>>().into_iter().rev().collect();
    let prompt = if app.busy() {
        Line::from(Span::styled(app.activity(), accent(ORANGE)))
    } else {
        Line::from(vec![Span::styled("❯ ", accent(ORANGE)), Span::raw(tail), Span::styled("▌", accent(ORANGE))])
    };
    frame.render_widget(Paragraph::new(prompt).block(Block::default().borders(Borders::ALL).border_style(accent(BORDER))), sections[2]);
    frame.render_widget(Paragraph::new(Span::styled("/help · PgUp/PgDn · Esc cancel/exit", accent(MUTED))), sections[3]);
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
    #[test]
    fn fenced_code_keeps_indentation_and_hides_markers() {
        let rows = assistant_rows("Example\n```python\n\tprint(2)\n```\nDone", 80);
        let text: Vec<_> = rows.iter().map(|row| row.spans[0].content.as_ref()).collect();
        assert_eq!(text, vec!["Riku: Example", "python", "    print(2)", "Done"]);
    }

    #[test]
    fn wrapping_preserves_newlines_and_wide_characters() {
        assert_eq!(wrap("ab\nčd", 2), vec!["ab", "čd"]);
        assert_eq!(wrap("a界b", 2), vec!["a", "界", "b"]);
    }
}
