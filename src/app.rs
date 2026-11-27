use std::{collections::VecDeque, sync::mpsc::TryRecvError, time::{Duration, Instant}};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crate::{engine::{self, Manager}, hardware::Hardware, inference::{Backend, FinishReason, Job, ReasoningMode, Request, TokenMetrics, Turn, Update}, setup::{self, Download}};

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
    finish: Option<FinishReason>,
    first_output: Option<Duration>,
    first_answer: Option<Duration>,
    metrics: TokenMetrics,
}

pub struct App {
    pub input: String,
    pub history: VecDeque<Message>,
    pub should_quit: bool,
    pub backend: Backend,
    pub model: String,
    reasoning_mode: ReasoningMode,
    show_reasoning: bool,
    active: Option<Active>,
    download: Option<Download>,
    engine: Manager,
    managed_native: bool,
    turns: VecDeque<Turn>,
    last_activity: Instant,
    pub scroll: u16,
}

impl App {
    pub fn new() -> Self {
        let mut app = Self {
            input: String::new(), history: VecDeque::new(), should_quit: false,
            backend: Backend::Native, model: Backend::Native.default_model().into(), reasoning_mode: ReasoningMode::Auto, show_reasoning: false,
            active: None, download: None, engine: Manager::new(), managed_native: false, turns: VecDeque::new(), last_activity: Instant::now(), scroll: 0,
        };
        app.log(MessageKind::Info, "/setup for first-time native setup; /hardware for CPU recommendation; /backend ollama to use Ollama.");
        app
    }

    pub fn mood(&self) -> Mood {
        if self.busy() || self.engine.starting() { mood_at(Duration::from_millis(self.last_activity.elapsed().as_millis() as u64 % 4000)) }
        else { mood_at(self.last_activity.elapsed()) }
    }
    pub fn busy(&self) -> bool { self.active.is_some() || self.download.is_some() }
    pub fn engine_status(&self) -> String {
        if self.backend == Backend::Native && self.managed_native { self.engine.status() }
        else { "External local server · not checked".into() }
    }
    pub fn reasoning_status(&self) -> &'static str {
        if self.backend == Backend::Native && !self.managed_native {
            "Server settings"
        } else {
            self.reasoning_mode.label()
        }
    }
    pub fn activity(&self) -> String {
        if let Some(download) = &self.download { return download.status(); }
        match &self.active {
            Some(a) => {
                let phase = if a.cancelling { "Cancelling" } else if !a.answer.is_empty() { "Generating" }
                    else if !a.reasoning.is_empty() { "Model reasoning" } else { "Waiting for local server" };
                format!("{phase} · {}s · {} chars", a.started.elapsed().as_secs(), a.answer.chars().count())
            }
            None => "Idle".into(),
        }
    }
    pub fn live_messages(&self) -> Vec<(MessageKind, &str)> {
        let mut lines: Vec<_> = self.history.iter().filter(|m| self.show_reasoning || m.kind != MessageKind::Reasoning).map(|m| (m.kind, m.text.as_str())).collect();
        if let Some(a) = &self.active {
            if self.show_reasoning && !a.reasoning.is_empty() { lines.push((MessageKind::Reasoning, &a.reasoning)); }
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
            } else if let Some(download) = &self.download {
                download.cancel();
            } else if self.engine.starting() {
                self.engine.stop();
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
                "/setup - first-time setup | /engine - native setup | /hardware | /models | /backend native|ollama | /model NAME | /think auto|fast|deep | /reasoning show|hide | /status | /clear | /quit | PgUp/PgDn scroll | Esc cancel/exit"),
            "/status" => self.log(MessageKind::Info, format!("{} · {} · Reasoning: {}. {}",
                self.backend.name(), self.model, self.reasoning_status(), self.engine_status())),
            "/hardware" => self.log(MessageKind::Info, Hardware::detect().summary()),
            "/setup" => {
                let engine = if self.engine.config.binary.is_file() { "Engine executable found (not yet verified)." } else { "Engine missing. Use the private portable CPU package or /engine exe PATH." };
                self.log(MessageKind::Info, format!("{engine}\n{}\n{}\nAfter verification, use /engine start. /setup download requires about 4 GB free disk and internet.", setup::description(), Hardware::detect().summary()));
            }
            "/setup download" => {
                if self.engine.running() {
                    self.log(MessageKind::Warning, "Stop the managed engine first.");
                    return;
                }
                match Download::start(engine::package_root().join("models")) {
                    Ok(download) => { self.download = Some(download); self.log(MessageKind::Info, "Model download requested. Esc cancels. Existing files are not overwritten."); }
                    Err(error) => self.log(MessageKind::Warning, error),
                }
            }
            "/models" => self.log(MessageKind::Info, engine::discover_models()),
            "/engine" | "/engine status" => self.log(MessageKind::Info, format!("{} | {}\n/engine exe PATH | /engine gguf PATH | /engine auto | /engine ctx N | /engine gpu N | /engine start | /engine stop", self.engine.status(), self.engine.config.summary())),
            _ if input.starts_with("/engine ") => self.engine_command(&input[8..]),
            "/clear" => { self.history.clear(); self.turns.clear(); }
            "/quit" => self.should_quit = true,
            "/backend native" => self.set_backend(Backend::Native),
            "/backend ollama" => self.set_backend(Backend::Ollama),
            "/think auto" => self.set_reasoning(ReasoningMode::Auto),
            "/think fast" | "/think off" => self.set_reasoning(ReasoningMode::Fast),
            "/think deep" | "/think on" => self.set_reasoning(ReasoningMode::Deep),
            "/reasoning show" => {
                self.show_reasoning = true;
                self.log(MessageKind::Info, "Reasoning transcript visible.");
            }
            "/reasoning hide" => {
                self.show_reasoning = false;
                self.log(MessageKind::Info, "Reasoning transcript hidden.");
            }
            _ if input.starts_with("/model ") => {
                if self.backend == Backend::Native && self.managed_native {
                    self.log(MessageKind::Warning, "Managed engine uses alias local. Select its GGUF with /engine gguf PATH while stopped.");
                    return;
                }
                let model = input[7..].trim();
                if !model.is_empty() && model.len() <= 128 && !model.chars().any(char::is_control) {
                    self.model = model.into(); self.turns.clear();
                    self.log(MessageKind::Info, format!("Model selected: {}. Availability not yet checked.", self.model));
                } else { self.log(MessageKind::Warning, "Invalid model name."); }
            }
            _ if input.starts_with('/') => self.log(MessageKind::Warning, "Unknown command. Use /help."),
            _ => {
                let managed = if self.backend == Backend::Native && self.managed_native {
                    let Some(connection) = self.engine.connection() else {
                        self.log(MessageKind::Warning, "Managed engine is not ready. Use /engine start or /backend native for an external server.");
                        return;
                    };
                    Some(connection)
                } else { None };
                let request = Request { backend: self.backend, managed, model: self.model.clone(), reasoning: self.reasoning_mode,
                    history: self.turns.iter().cloned().collect(), prompt: input.into() };
                let started = Instant::now();
                self.active = Some(Active { job: Job::start(request), prompt: input.into(),
                    started, answer: String::new(), reasoning: String::new(), cancelling: false,
                    finish: None, first_output: None, first_answer: None, metrics: TokenMetrics::default() });
            }
        }
    }

    fn set_reasoning(&mut self, mode: ReasoningMode) {
        self.reasoning_mode = mode;
        if self.backend == Backend::Native && !self.managed_native {
            self.log(MessageKind::Info, format!("{} saved. External llama.cpp uses its server settings.", mode.label()));
        } else {
            self.log(MessageKind::Info, format!("Reasoning mode: {}.", mode.label()));
        }
    }

    fn set_backend(&mut self, backend: Backend) {
        if self.engine.running() {
            self.log(MessageKind::Warning, "Stop the managed engine before switching backend.");
            return;
        }
        self.managed_native = false;
        self.backend = backend; self.model = backend.default_model().into(); self.turns.clear();
        self.log(MessageKind::Info, format!("{} selected. Model: {}. Start the local server before sending a prompt.", backend.name(), self.model));
    }

    fn engine_command(&mut self, command: &str) {
        if command == "stop" {
            let message = if self.engine.stop() { "Stopping owned llama-server..." } else { "No managed engine running." };
            self.log(MessageKind::Info, message);
            return;
        }
        if self.engine.running() {
            self.log(MessageKind::Warning, "Stop the managed engine before changing settings.");
            return;
        }
        let result = match command {
            "start" => self.engine.start().map(|_| {
                self.backend = Backend::Native;
                self.managed_native = true;
                self.model = "local".into();
                self.turns.clear();
                "Starting owned llama-server. Waiting for model readiness.".to_string()
            }),
            "auto" => {
                self.engine.config.profile = Hardware::detect().recommend();
                Ok(format!("CPU profile selected: {:?}", self.engine.config.profile))
            }
            _ if command.starts_with("exe ") => {
                let path = engine::input_path(&command[4..]);
                if path.as_os_str().is_empty() { Err("Choose an executable path.".into()) }
                else { self.engine.config.binary = path; Ok("Executable selected. Only start trusted binaries.".into()) }
            }
            _ if command.starts_with("gguf ") => {
                let path = engine::input_path(&command[5..]);
                if path.as_os_str().is_empty() { Err("Choose a model path.".into()) }
                else { self.engine.config.model = Some(path); Ok("GGUF selected. Header is checked at startup.".into()) }
            }
            _ if command.starts_with("ctx ") => self.engine.config.set_context(&command[4..]).map(|_| "Context updated.".into()),
            _ if command.starts_with("gpu ") => self.engine.config.set_layers(&command[4..]).map(|_| "GPU layers updated. Compatibility not verified.".into()),
            _ => Err("Unknown engine command. Use /engine.".into()),
        };
        match result {
            Ok(text) => self.log(MessageKind::Info, text),
            Err(error) => self.log(MessageKind::Warning, error),
        }
    }

    pub fn tick(&mut self) {
        let downloaded = self.download.as_ref().and_then(|download| match download.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => Some(Err("Model download worker ended unexpectedly.".into())),
            Err(TryRecvError::Empty) => None,
        });
        if let Some(result) = downloaded {
            self.download.take();
            match result {
                Ok(path) => {
                    self.engine.config.model = Some(path);
                    self.log(MessageKind::Info, "Model SHA-256 verified and selected. Use /engine start when ready.");
                }
                Err(error) => self.log(MessageKind::Warning, error),
            }
            self.last_activity = Instant::now();
        }
        if let Some(event) = self.engine.tick() {
            match event {
                Ok(message) => self.log(MessageKind::Info, message),
                Err(message) => {
                    if let Some(active) = &mut self.active {
                        if self.backend == Backend::Native && self.managed_native {
                            active.cancelling = true;
                            active.job.cancel();
                        }
                    }
                    self.log(MessageKind::Warning, message);
                }
            }
        }
        let mut terminal = None;
        if let Some(active) = &mut self.active {
            // Bound work per UI frame even if the backend produces a fast stream.
            for _ in 0..128 {
                match active.job.rx.try_recv() {
                    Ok(Update::Text(s)) => {
                        if !s.trim().is_empty() {
                            let elapsed = active.started.elapsed();
                            active.first_output.get_or_insert(elapsed);
                            active.first_answer.get_or_insert(elapsed);
                        }
                        if !append_bounded(&mut active.answer, &s) {
                            active.job.cancel();
                            terminal = Some(Update::Error("Answer truncated at Riku's response size limit. Partial output stays out of chat context.".into()));
                            break;
                        }
                    }
                    Ok(Update::Reasoning(s)) => {
                        if !s.trim().is_empty() {
                            active.first_output.get_or_insert(active.started.elapsed());
                        }
                        append_bounded(&mut active.reasoning, &s);
                    }
                    Ok(Update::Finish(reason)) => active.finish = Some(reason),
                    Ok(Update::Metrics(metrics)) => active.metrics.merge(metrics),
                    Ok(update) => { terminal = Some(update); break; }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        terminal = Some(Update::Error("Inference worker stopped unexpectedly.".into())); break;
                    }
                }
            }
        }
        if let Some(update) = terminal {
            if let Some(active) = self.active.take() {
                let result = completion(update, active.finish, &active.answer, active.cancelling);
                let completed = result.is_ok();
                if !active.reasoning.is_empty() { self.log(MessageKind::Reasoning, active.reasoning.clone()); }
                if !active.answer.is_empty() { self.log(MessageKind::Assistant, active.answer.clone()); }
                if completed && !active.answer.is_empty() {
                    self.turns.push_back(Turn { user: active.prompt.clone(), assistant: active.answer.clone() });
                    while self.turns.len() > 4 || self.turns.iter().map(|t| t.user.len()+t.assistant.len()).sum::<usize>() > 12_000 {
                        self.turns.pop_front();
                    }
                }
                let timing = |time: Option<Duration>| {
                    time.map_or_else(|| "unavailable".into(), |time| format!("{:.1}s", time.as_secs_f32()))
                };
                let (kind, label) = match result {
                    Ok(()) => (MessageKind::Info, "Response complete".into()),
                    Err(error) => (MessageKind::Warning, error),
                };
                // A cancelled or failed request may not have final backend counters.
                // Never imply unavailable counters are zero or reuse a previous turn.
                self.log(MessageKind::Info, active.metrics.summary());
                self.log(kind, format!("{label} · total {:.1}s · first output {} · first answer {}",
                    active.started.elapsed().as_secs_f32(), timing(active.first_output), timing(active.first_answer)));
            }
            self.last_activity = Instant::now();
        }
    }

    fn log(&mut self, kind: MessageKind, text: impl Into<String>) {
        if self.history.len() >= HISTORY_LIMIT { self.history.pop_front(); }
        self.history.push_back(Message { kind, text: text.into() });
    }
}

fn completion(update: Update, reason: Option<FinishReason>, answer: &str, cancelling: bool) -> Result<(), String> {
    if cancelling || update == Update::Cancelled {
        return Err("Generation cancelled. Partial output stays out of chat context.".into());
    }
    match update {
        Update::Error(error) => Err(error),
        Update::Done if reason == Some(FinishReason::Length) => Err(if answer.trim().is_empty() {
            "Generation stopped at a length limit before a final answer. Try Fast mode, a shorter prompt, or /clear."
        } else {
            "Answer truncated at a length limit. Partial output stays out of chat context."
        }.into()),
        Update::Done if answer.trim().is_empty() => Err("Generation ended without a final answer. Try Fast mode or a shorter prompt.".into()),
        Update::Done if reason == Some(FinishReason::Other) => Err("The server stopped without confirming a complete answer.".into()),
        Update::Done => Ok(()),
        _ => Err("Generation did not complete.".into()),
    }
}

fn append_bounded(target: &mut String, value: &str) -> bool {
    for c in value.chars() {
        if target.len() + c.len_utf8() > RESPONSE_LIMIT { return false; }
        target.push(c);
    }
    true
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
        send(&mut app, "/think on"); assert_eq!(app.reasoning_mode, ReasoningMode::Deep);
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
    fn engine_configuration_commands_do_not_launch() {
        let mut app = App::new();
        send(&mut app, "/engine ctx 4096");
        assert_eq!(app.engine.config.profile.context, 4096);
        send(&mut app, "/engine gpu 0");
        assert_eq!(app.engine.config.profile.gpu_layers, 0);
        send(&mut app, "/engine gguf \"some folder/model.gguf\"");
        assert_eq!(app.engine.config.model.as_deref(), Some(std::path::Path::new("some folder/model.gguf")));
        assert!(!app.engine.running());
    }
    #[test]
    fn setup_information_does_not_download() {
        let mut app = App::new();
        send(&mut app, "/setup");
        assert!(!app.busy());
        assert!(app.history.back().unwrap().text.contains("/setup download"));
    }
    #[test]
    fn managed_chat_requires_ready_engine() {
        let mut app = App::new();
        app.managed_native = true;
        send(&mut app, "Ahoj");
        assert!(!app.busy());
        assert!(app.history.back().unwrap().text.contains("not ready"));
    }
    #[test]
    fn completion_distinguishes_empty_truncated_and_cancelled_responses() {
        let reasoning_only = completion(Update::Done, Some(FinishReason::Length), "", false).unwrap_err();
        assert!(reasoning_only.contains("length limit before a final answer"));
        assert!(completion(Update::Done, Some(FinishReason::Length), "partial", false).is_err());
        assert!(completion(Update::Done, Some(FinishReason::Stop), "  ", false).is_err());
        assert!(completion(Update::Done, Some(FinishReason::Stop), "answer", false).is_ok());
        assert!(completion(Update::Done, Some(FinishReason::Stop), "answer", true).unwrap_err().contains("cancelled"));
        assert!(completion(Update::Cancelled, None, "partial", false).is_err());
    }

    #[test]
    fn reasoning_only_length_stream_does_not_enter_chat_history() {
        let mut app = App::new();
        app.active = Some(Active {
            job: Job::from_updates([
                Update::Reasoning("some reasoning".into()),
                Update::Finish(FinishReason::Length),
                Update::Done,
            ]),
            prompt: "write a short program".into(),
            started: Instant::now(),
            answer: String::new(),
            reasoning: String::new(),
            cancelling: false,
            finish: None,
            first_output: None,
            first_answer: None,
            metrics: TokenMetrics::default(),
        });
        app.tick();
        assert!(app.turns.is_empty());
        assert!(!app.busy());
        let last = app.history.back().unwrap();
        assert_eq!(last.kind, MessageKind::Warning);
        assert!(last.text.contains("length limit before a final answer"));
        assert!(last.text.contains("first answer unavailable"));
    }

    #[test]
    fn completed_turn_displays_backend_metrics_and_preserves_history() {
        let mut app = App::new();
        app.active = Some(Active {
            job: Job::from_updates([
                Update::Text("Ahoj".into()),
                Update::Finish(FinishReason::Stop),
                Update::Metrics(TokenMetrics {
                    input_tokens: Some(20), output_tokens: Some(4), generation_tps: Some(5.5),
                }),
                Update::Done,
            ]),
            prompt: "hello".into(),
            started: Instant::now(),
            answer: String::new(),
            reasoning: String::new(),
            cancelling: false,
            finish: None,
            first_output: None,
            first_answer: None,
            metrics: TokenMetrics::default(),
        });
        app.tick();
        assert_eq!(app.turns.back().unwrap().assistant, "Ahoj");
        assert!(app.history.iter().any(|m| m.text.contains("5.50 tok/s") && m.text.contains("generated 4 tokens")));
        assert!(app.history.back().unwrap().text.contains("Response complete"));
    }

    #[test]
    fn reasoning_transcript_is_hidden_until_requested() {
        let mut app = App::new();
        app.log(MessageKind::Reasoning, "fixture");
        assert!(!app.live_messages().iter().any(|(kind, _)| *kind == MessageKind::Reasoning));
        send(&mut app, "/reasoning show");
        assert!(app.live_messages().iter().any(|(kind, _)| *kind == MessageKind::Reasoning));
    }

    #[test]
    fn bounded_unicode_output() {
        let mut s = "x".repeat(RESPONSE_LIMIT - 1);
        append_bounded(&mut s, "ž"); assert_eq!(s.len(), RESPONSE_LIMIT - 1);
    }
}
