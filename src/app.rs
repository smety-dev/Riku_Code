use std::{collections::VecDeque, sync::mpsc::TryRecvError, time::{Duration, Instant}};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crate::inference::{Backend, Job, Request, Turn, Update};

const INPUT_LIMIT: usize = 2048;
const HISTORY_LIMIT: usize = 100;
const RESPONSE_LIMIT: usize = 32_768;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mood { Awake, Blink, Sleeping }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageKind { User, Info, Warning, Assistant, Reasoning }

pub struct Message {
    pub kind: MessageKind,
    pub text: String,
}

struct Active {
    job: Job,
    prompt: String,
    started: Instant,
    answer: String,
    reasoning: String,
    cancelling: bool,
}

pub struct App {
    pub input: String,
    pub history: VecDeque<Message>,
    pub should_quit: bool,
    pub backend: Backend,
    pub model: String,
    pub think: bool,
    active: Option<Active>,
    turns: VecDeque<Turn>,
    last_activity: Instant,
    pub scroll: u16,
}

impl App {
    pub fn new() -> Self {
        let mut app = Self {
            input: String::new(), history: VecDeque::new(), should_quit: false,
            backend: Backend::Native, model: Backend::Native.default_model().into(), think: false,
            active: None, turns: VecDeque::new(), last_activity: Instant::now(), scroll: 0,
        };
        app.log(MessageKind::Info, "Local server not checked. /help for commands; /backend ollama to use Ollama.");
        app
    }

    pub fn mood(&self) -> Mood {
        if self.active.is_some() { mood_at(Duration::from_millis(self.last_activity.elapsed().as_millis() as u64 % 4000)) }
        else { mood_at(self.last_activity.elapsed()) }
    }
    pub fn busy(&self) -> bool { self.active.is_some() }
    pub fn activity(&self) -> String {
        match &self.active {
            Some(a) => {
                let phase = if a.cancelling { "Cancelling" } else if !a.answer.is_empty() { "Generating" }
                    else if !a.reasoning.is_empty() { "Model reasoning" } else { "Waiting for local server" };
                format!("{phase} · {}s · {} chars", a.started.elapsed().as_secs(), a.answer.chars().count())
            }
            None => "Idle · server not continuously monitored".into(),
        }
    }
    pub fn live_messages(&self) -> Vec<(MessageKind, &str)> {
        let mut lines: Vec<_> = self.history.iter().map(|m| (m.kind, m.text.as_str())).collect();
        if let Some(a) = &self.active {
            if !a.reasoning.is_empty() { lines.push((MessageKind::Reasoning, &a.reasoning)); }
            if !a.answer.is_empty() { lines.push((MessageKind::Assistant, &a.answer)); }
        }
        lines
    }

    pub fn insert_text(&mut self, text: &str) {
        if self.busy() { return; }
        self.last_activity = Instant::now();
        let available = INPUT_LIMIT.saturating_sub(self.input.chars().count());
        self.input.extend(text.chars().filter(|c| !c.is_control()).take(available));
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release { return; }
        self.last_activity = Instant::now();
        if key.code == KeyCode::PageUp { self.scroll = self.scroll.saturating_add(8); return; }
        if key.code == KeyCode::PageDown { self.scroll = self.scroll.saturating_sub(8); return; }
        if key.code == KeyCode::Esc
            || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
        {
            if let Some(a) = &mut self.active {
                a.cancelling = true;
                a.job.cancel();
            } else { self.should_quit = true; }
            return;
        }
        if self.busy() { return; }
        match key.code {
            KeyCode::Enter => self.submit(),
            KeyCode::Backspace => { self.input.pop(); }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL)
                && !key.modifiers.contains(KeyModifiers::ALT) => self.insert_text(&c.to_string()),
            _ => {}
        }
    }

    fn submit(&mut self) {
        let input = std::mem::take(&mut self.input);
        let input = input.trim();
        if input.is_empty() { return; }
        self.scroll = 0;
        self.log(MessageKind::User, input);
        match input {
            "/help" => self.log(MessageKind::Info,
                "/backend native|ollama | /model NAME | /think on|off (Ollama) | /status | /clear | /quit | PgUp/PgDn scroll | Esc cancel/exit"),
            "/status" => self.log(MessageKind::Info, format!("{} · {} · thinking {} (Ollama only). Server not continuously monitored.",
                self.backend.name(), self.model, if self.think { "on" } else { "off" })),
            "/clear" => { self.history.clear(); self.turns.clear(); }
            "/quit" => self.should_quit = true,
            "/backend native" => self.set_backend(Backend::Native),
            "/backend ollama" => self.set_backend(Backend::Ollama),
            "/think on" => { self.think = true; self.log(MessageKind::Info, "Ollama thinking requested. Native thinking is controlled by llama-server."); }
            "/think off" => { self.think = false; self.log(MessageKind::Info, "Ollama thinking disabled when supported."); }
            _ if input.starts_with("/model ") => {
                let model = input[7..].trim();
                if !model.is_empty() && model.len() <= 128 && !model.chars().any(char::is_control) {
                    self.model = model.into(); self.turns.clear();
                    self.log(MessageKind::Info, format!("Model selected: {}. Availability not yet checked.", self.model));
                } else { self.log(MessageKind::Warning, "Invalid model name."); }
            }
            _ if input.starts_with('/') => self.log(MessageKind::Warning, "Unknown command. Use /help."),
            _ => {
                let request = Request { backend: self.backend, model: self.model.clone(), think: self.think,
                    history: self.turns.iter().cloned().collect(), prompt: input.into() };
                self.active = Some(Active { job: Job::start(request), prompt: input.into(),
                    started: Instant::now(), answer: String::new(), reasoning: String::new(), cancelling: false });
            }
        }
    }

    fn set_backend(&mut self, backend: Backend) {
        self.backend = backend; self.model = backend.default_model().into(); self.turns.clear();
        self.log(MessageKind::Info, format!("{} selected. Model: {}. Start the local server before sending a prompt.", backend.name(), self.model));
    }

    pub fn tick(&mut self) {
        let mut terminal = None;
        if let Some(active) = &mut self.active {
            // Bound work per UI frame even if the backend produces a fast stream.
            for _ in 0..128 {
                match active.job.rx.try_recv() {
                    Ok(Update::Text(s)) => append_bounded(&mut active.answer, &s),
                    Ok(Update::Reasoning(s)) => append_bounded(&mut active.reasoning, &s),
                    Ok(update) => { terminal = Some(update); break; }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        terminal = Some(Update::Error("Inference worker stopped unexpectedly.".into())); break;
                    }
                }
                if active.answer.len() >= RESPONSE_LIMIT || active.reasoning.len() >= RESPONSE_LIMIT {
                    active.job.cancel();
                    terminal = Some(Update::Error("Response size limit reached.".into())); break;
                }
            }
        }
        if let Some(update) = terminal {
            if let Some(active) = self.active.take() {
                let completed = update == Update::Done && !active.cancelling;
                if !active.reasoning.is_empty() { self.log(MessageKind::Reasoning, active.reasoning.clone()); }
                if !active.answer.is_empty() { self.log(MessageKind::Assistant, active.answer.clone()); }
                if completed && !active.answer.is_empty() {
                    self.turns.push_back(Turn { user: active.prompt.clone(), assistant: active.answer.clone() });
                    while self.turns.len() > 4 || self.turns.iter().map(|t| t.user.len()+t.assistant.len()).sum::<usize>() > 12_000 {
                        self.turns.pop_front();
                    }
                }
                match update {
                    Update::Done if completed => self.log(MessageKind::Info, format!("Stream completed in {:.1}s", active.started.elapsed().as_secs_f32())),
                    Update::Done | Update::Cancelled => self.log(MessageKind::Warning, "Generation cancelled; partial output not added to model context."),
                    Update::Error(error) => self.log(MessageKind::Warning, error),
                    _ => {}
                }
            }
            self.last_activity = Instant::now();
        }
    }

    fn log(&mut self, kind: MessageKind, text: impl Into<String>) {
        if self.history.len() >= HISTORY_LIMIT { self.history.pop_front(); }
        self.history.push_back(Message { kind, text: text.into() });
    }
}

fn append_bounded(target: &mut String, value: &str) {
    for c in value.chars() {
        if target.len() + c.len_utf8() > RESPONSE_LIMIT { break; }
        target.push(c);
    }
}

fn mood_at(elapsed: Duration) -> Mood {
    if elapsed >= Duration::from_secs(45) { Mood::Sleeping }
    else if elapsed.as_millis() % 4_000 >= 3_800 { Mood::Blink }
    else { Mood::Awake }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn send(app: &mut App, text: &str) {
        app.insert_text(text);
        app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    }
    #[test]
    fn commands_and_exit() {
        let mut app = App::new();
        send(&mut app, "/help");
        assert!(app.history.back().unwrap().text.contains("/status"));
        send(&mut app, "/clear"); assert!(app.history.is_empty());
        send(&mut app, "/quit"); assert!(app.should_quit);
    }
    #[test]
    fn backend_and_model() {
        let mut app = App::new();
        send(&mut app, "/backend ollama"); assert_eq!(app.backend, Backend::Ollama);
        send(&mut app, "/model test:4b"); assert_eq!(app.model, "test:4b");
        send(&mut app, "/think on"); assert!(app.think);
        send(&mut app, "/backend native"); assert_eq!(app.model, "local");
    }
    #[test]
    fn unicode_input_and_backspace() {
        let mut app = App::new(); app.insert_text("Ahoj ž");
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.input, "Ahoj ");
    }
    #[test]
    fn input_and_history_are_bounded() {
        let mut app = App::new(); app.insert_text(&"x".repeat(INPUT_LIMIT + 10));
        assert_eq!(app.input.chars().count(), INPUT_LIMIT);
        app.input.clear(); app.insert_text("a\u{1b}\nb"); assert_eq!(app.input, "ab");
        app.input.clear();
        for _ in 0..HISTORY_LIMIT { send(&mut app, "/status"); }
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
        let mut app = App::new(); app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.should_quit);
    }
    #[test]
    fn bounded_unicode_output() {
        let mut s = "x".repeat(RESPONSE_LIMIT - 1);
        append_bounded(&mut s, "ž"); assert_eq!(s.len(), RESPONSE_LIMIT - 1);
    }
}
