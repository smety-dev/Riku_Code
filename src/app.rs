use std::{collections::VecDeque, time::{Duration, Instant}};

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

const INPUT_LIMIT: usize = 2048;
const HISTORY_LIMIT: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood {
    Awake,
    Blink,
    Sleeping,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind {
    User,
    Info,
    Warning,
}

pub struct Message {
    pub kind: MessageKind,
    pub text: String,
}

pub struct App {
    pub input: String,
    pub history: VecDeque<Message>,
    pub should_quit: bool,
    last_activity: Instant,
}

impl App {
    pub fn new() -> Self {
        let mut app = Self {
            input: String::new(),
            history: VecDeque::new(),
            should_quit: false,
            last_activity: Instant::now(),
        };
        app.log(MessageKind::Info, "AI engine is not connected. Type /help for available commands.");
        app
    }

    pub fn mood(&self) -> Mood {
        mood_at(self.last_activity.elapsed())
    }

    pub fn insert_text(&mut self, text: &str) {
        self.last_activity = Instant::now();
        let available = INPUT_LIMIT.saturating_sub(self.input.chars().count());
        self.input.extend(text.chars().filter(|c| !c.is_control()).take(available));
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        self.last_activity = Instant::now();
        if key.code == KeyCode::Esc
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            self.should_quit = true;
            return;
        }
        match key.code {
            KeyCode::Enter => self.submit(),
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Char(c)
                if !key.modifiers.contains(KeyModifiers::CONTROL)
                    && !key.modifiers.contains(KeyModifiers::ALT) =>
            {
                self.insert_text(&c.to_string());
            }
            _ => {}
        }
    }

    fn submit(&mut self) {
        let input = std::mem::take(&mut self.input);
        let input = input.trim();
        if input.is_empty() {
            return;
        }
        self.log(MessageKind::User, input);
        match input {
            "/help" => self.log(MessageKind::Info,
                "/help - commands | /status - runtime | /clear - clear messages | /quit - exit"),
            "/status" => self.log(MessageKind::Info,
                "Terminal ready. AI engine offline. No repository tools are enabled."),
            "/clear" => self.history.clear(),
            "/quit" => self.should_quit = true,
            _ if input.starts_with('/') => self.log(MessageKind::Warning,
                "Unknown command. Use /help."),
            _ => self.log(MessageKind::Warning,
                "AI engine offline. Your message was not sent."),
        }
    }

    fn log(&mut self, kind: MessageKind, text: impl Into<String>) {
        if self.history.len() >= HISTORY_LIMIT {
            self.history.pop_front();
        }
        self.history.push_back(Message { kind, text: text.into() });
    }
}

fn mood_at(elapsed: Duration) -> Mood {
    if elapsed >= Duration::from_secs(45) {
        Mood::Sleeping
    } else if elapsed.as_millis() % 4_000 >= 3_800 {
        Mood::Blink
    } else {
        Mood::Awake
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(app: &mut App, input: &str) {
        app.insert_text(input);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    }

    #[test]
    fn offline_message_is_not_reported_as_sent() {
        let mut app = App::new();
        send(&mut app, "Create a mod");
        let last = app.history.back().unwrap();
        assert_eq!(last.kind, MessageKind::Warning);
        assert!(last.text.contains("not sent"));
        assert!(app.input.is_empty());
    }

    #[test]
    fn commands_and_exit() {
        let mut app = App::new();
        send(&mut app, "/help");
        assert!(app.history.back().unwrap().text.contains("/status"));
        send(&mut app, "/clear");
        assert!(app.history.is_empty());
        send(&mut app, "/quit");
        assert!(app.should_quit);
    }

    #[test]
    fn unicode_input_and_backspace() {
        let mut app = App::new();
        app.insert_text("Ahoj ž");
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.input, "Ahoj ");
    }

    #[test]
    fn input_and_history_are_bounded() {
        let mut app = App::new();
        app.insert_text(&"x".repeat(INPUT_LIMIT + 10));
        assert_eq!(app.input.chars().count(), INPUT_LIMIT);
        app.input.clear();
        app.insert_text("a\u{1b}\nb");
        assert_eq!(app.input, "ab");
        app.input.clear();
        for _ in 0..HISTORY_LIMIT {
            send(&mut app, "/status");
        }
        assert_eq!(app.history.len(), HISTORY_LIMIT);
    }

    #[test]
    fn mascot_transitions() {
        assert_eq!(mood_at(Duration::ZERO), Mood::Awake);
        assert_eq!(mood_at(Duration::from_millis(3900)), Mood::Blink);
        assert_eq!(mood_at(Duration::from_secs(45)), Mood::Sleeping);
    }

    #[test]
    fn escape_exits() {
        let mut app = App::new();
        app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.should_quit);
    }
}
