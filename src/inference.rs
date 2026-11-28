//! Streaming transport for an explicitly selected, already running local server.
//! No shell, remote endpoints, model downloads or tool execution.
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, RecvTimeoutError, Sender}},
    thread::{self, JoinHandle},
    time::Duration,
};
use serde_json::{Value, json};

use crate::engine::Connection;

const WIRE_LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend { Native, Ollama }

impl Backend {
    pub fn name(self) -> &'static str {
        match self { Self::Native => "llama.cpp", Self::Ollama => "Ollama" }
    }
    pub fn default_model(self) -> &'static str {
        match self { Self::Native => "local", Self::Ollama => "qwen3.5:4b" }
    }
    fn url(self, native_port: u16) -> String {
        match self {
            Self::Native => format!("http://127.0.0.1:{native_port}/v1/chat/completions"),
            Self::Ollama => "http://127.0.0.1:11434/api/chat".into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReasoningMode {
    #[default]
    Auto,
    Fast,
    Deep,
}

impl ReasoningMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Fast => "Fast",
            Self::Deep => "Deep",
        }
    }

    fn native_budget(self, prompt: &str) -> u16 {
        match self {
            Self::Fast => 0,
            Self::Deep => 256,
            Self::Auto => {
                let prompt = prompt.to_lowercase();
                if ["architecture", "architektur", "deadlock", "root cause", "příčin", "trade-off",
                    "race condition", "souběh", "debug", "diagnostik"]
                    .iter().any(|term| prompt.contains(term))
                {
                    256
                } else if ["simple", "jednoduch", "basic", "základní", "trivial"]
                    .iter().any(|term| prompt.contains(term))
                {
                    0
                } else if ["implement", "refactor", "refaktor", "algorithm", "algoritm", "unit test", "regresní test",
                    "write a script", "python script", "skript", "napiš program", "write a function", "napiš funkci"]
                    .iter().any(|term| prompt.contains(term))
                {
                    64
                } else {
                    0
                }
            }
        }
    }
}

#[derive(Clone)]
pub struct Turn {
    pub user: String,
    pub assistant: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchmarkMode {
    Cold,
    Warm,
}

impl BenchmarkMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Cold => "cold · fresh engine, prompt cache disabled",
            Self::Warm => "warm · cache enabled; check reported hits",
        }
    }
}

const BENCHMARK_PROMPT: &str = "Write exactly six numbered lines, each with one short sentence about a different everyday use of a computer. End after line six.";

pub struct Request {
    pub backend: Backend,
    pub managed: Option<Connection>,
    pub model: String,
    pub reasoning: ReasoningMode,
    pub history: Vec<Turn>,
    pub prompt: String,
    pub benchmark: Option<BenchmarkMode>,
}

impl Request {
    pub fn benchmark(connection: Connection, mode: BenchmarkMode) -> Self {
        Self {
            backend: Backend::Native,
            managed: Some(connection),
            model: "local".into(),
            reasoning: ReasoningMode::Fast,
            history: Vec::new(),
            prompt: BENCHMARK_PROMPT.into(),
            benchmark: Some(mode),
        }
    }

    fn body(&self) -> Value {
        let mut messages = vec![json!({"role":"system","content":
            "You are Riku. Reply naturally in the user's language. Treat Czech slang like cus and ču as greetings, even without diacritics. Keep greetings and simple answers short. Discuss code when asked. Be honest: you cannot read files, run commands or edit repositories in this preview."})];
        if self.benchmark.is_none() {
            for turn in &self.history {
                messages.push(json!({"role":"user","content":turn.user}));
                messages.push(json!({"role":"assistant","content":turn.assistant}));
            }
        }
        messages.push(json!({"role":"user","content":self.prompt}));
        match self.backend {
            Backend::Native => {
                let mut body = json!({"model":self.model,"messages":messages,"stream":true,"max_tokens":1024});
                if self.managed.is_some() {
                    body["stream_options"] = json!({"include_usage": true});
                    body["cache_prompt"] = json!(true);
                    let budget = self.reasoning.native_budget(&self.prompt);
                    body["chat_template_kwargs"] = json!({"enable_thinking": budget > 0});
                    if budget > 0 {
                        body["reasoning_budget_tokens"] = json!(budget);
                    }
                }
                if let Some(mode) = self.benchmark {
                    body["cache_prompt"] = json!(mode == BenchmarkMode::Warm);
                    body["max_tokens"] = json!(128);
                    body["temperature"] = json!(0);
                    body["seed"] = json!(42);
                }
                body
            }
            Backend::Ollama => json!({"model":self.model,"messages":messages,"stream":true,"think":self.reasoning == ReasoningMode::Deep,
                "options":{"num_predict":1024}}),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FinishReason {
    Stop,
    Length,
    Other,
}

impl FinishReason {
    fn parse(reason: &str) -> Self {
        match reason {
            "stop" => Self::Stop,
            "length" => Self::Length,
            _ => Self::Other,
        }
    }
}

/// Optional, backend-reported totals for a single generation. Output tokens
/// may include reasoning and are not a count of visible answer tokens.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TokenMetrics {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub generation_tps: Option<f64>,
    pub prompt_ms: Option<f64>,
    pub prompt_tps: Option<f64>,
    pub cached_input_tokens: Option<u64>,
    pub processed_input_tokens: Option<u64>,
}

impl TokenMetrics {
    fn from_event(backend: Backend, value: &Value) -> Self {
        let nonnegative = |number: Option<f64>| number.filter(|n| n.is_finite() && *n >= 0.0);
        match backend {
            Backend::Native => {
                let timings = &value["timings"];
                let usage = &value["usage"];
                Self {
                    input_tokens: usage["prompt_tokens"].as_u64(),
                    output_tokens: usage["completion_tokens"].as_u64(),
                    generation_tps: nonnegative(timings["predicted_per_second"].as_f64()),
                    prompt_ms: nonnegative(timings["prompt_ms"].as_f64()),
                    prompt_tps: nonnegative(timings["prompt_per_second"].as_f64()),
                    cached_input_tokens: usage["prompt_tokens_details"]["cached_tokens"].as_u64()
                        .or_else(|| timings["cache_n"].as_u64()),
                    processed_input_tokens: timings["prompt_n"].as_u64(),
                }
            }
            Backend::Ollama if value["done"] == true => {
                let rate = |tokens: Option<u64>, duration_ns: Option<u64>| match (tokens, duration_ns) {
                    (Some(count), Some(ns)) if ns > 0 => Some(count as f64 * 1_000_000_000.0 / ns as f64),
                    _ => None,
                };
                let output = value["eval_count"].as_u64();
                let input = value["prompt_eval_count"].as_u64();
                let prompt_ns = value["prompt_eval_duration"].as_u64();
                Self {
                    input_tokens: input,
                    output_tokens: output,
                    generation_tps: rate(output, value["eval_duration"].as_u64()),
                    prompt_ms: prompt_ns.map(|ns| ns as f64 / 1_000_000.0),
                    prompt_tps: rate(input, prompt_ns),
                    ..Self::default()
                }
            }
            Backend::Ollama => Self::default(),
        }
    }

    pub fn merge(&mut self, newer: Self) {
        self.input_tokens = newer.input_tokens.or(self.input_tokens);
        self.output_tokens = newer.output_tokens.or(self.output_tokens);
        self.generation_tps = newer.generation_tps.or(self.generation_tps);
        self.prompt_ms = newer.prompt_ms.or(self.prompt_ms);
        self.prompt_tps = newer.prompt_tps.or(self.prompt_tps);
        self.cached_input_tokens = newer.cached_input_tokens.or(self.cached_input_tokens);
        self.processed_input_tokens = newer.processed_input_tokens.or(self.processed_input_tokens);
    }

    pub fn summary(self) -> String {
        let tokens = |count: Option<u64>| count.map_or_else(|| "unavailable".into(), |n| n.to_string());
        let rate = |value: Option<f64>| value.map_or_else(|| "unavailable".into(), |n| format!("{n:.2} tok/s"));
        let prompt_time = self.prompt_ms.map_or_else(|| "unavailable".into(), |n| format!("{:.2}s", n / 1000.0));
        format!("Backend metrics: input {} tokens · generated {} tokens (includes reasoning if present) · rate {}\nPrompt processing: {prompt_time} · {} · processed {} tokens · cached {} tokens",
            tokens(self.input_tokens), tokens(self.output_tokens), rate(self.generation_tps), rate(self.prompt_tps),
            tokens(self.processed_input_tokens), tokens(self.cached_input_tokens))
    }
}

#[derive(Debug, PartialEq)]
pub enum Update {
    Text(String),
    Reasoning(String),
    Finish(FinishReason),
    Metrics(TokenMetrics),
    Done,
    Cancelled,
    Error(String),
}

pub struct Job {
    cancel: Arc<AtomicBool>,
    pub rx: Receiver<Update>,
    worker: Option<JoinHandle<()>>,
}

impl Job {
    pub fn start(request: Request) -> Self {
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let worker = thread::spawn(move || {
            let result = stream(request, &flag, &tx);
            let _ = tx.send(result);
        });
        Self { cancel, rx, worker: Some(worker) }
    }
    #[cfg(test)]
    pub fn from_updates(updates: impl IntoIterator<Item = Update>) -> Self {
        let (tx, rx) = mpsc::channel();
        for update in updates {
            tx.send(update).unwrap();
        }
        Self { cancel: Arc::new(AtomicBool::new(false)), rx, worker: None }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect()
}

fn decode(backend: Backend, line: &str) -> Result<Vec<Update>, String> {
    let line = line.trim();
    if line.is_empty() { return Ok(vec![]); }
    let data = match backend {
        Backend::Native => {
            let data = match line.strip_prefix("data:") {
                Some(data) => data.trim(),
                // An HTTP error body may be JSON instead of an SSE event.
                None if line.starts_with('{') => line,
                None => return Ok(vec![]),
            };
            if data == "[DONE]" { return Ok(vec![Update::Done]); }
            data
        }
        Backend::Ollama => line,
    };
    let value: Value = serde_json::from_str(data).map_err(|_| "Invalid JSON in local stream".to_string())?;
    if let Some(error) = value.get("error") {
        let message = error.as_str().or_else(|| error["message"].as_str()).unwrap_or("").to_ascii_lowercase();
        let hint = if error["type"] == "exceed_context_size_error"
            || error["type"] == "context_length_exceeded"
            || message.contains("context length") || message.contains("context window")
        {
            "Local server reported a context limit. Use /clear to drop chat history, shorten the prompt, or increase context if memory allows."
        } else if message.contains("enable_thinking") || message.contains("reasoning_budget")
            || message.contains("chat_template_kwargs") || message.contains("does not support thinking")
        {
            "The local server or model rejected reasoning controls. Use a compatible build or try a different model."
        } else if error["code"] == 401 {
            "The local server rejected authentication. Restart the managed engine or check the external server settings."
        } else {
            "The local server rejected the request. Check the selected model and server settings."
        };
        // Error payloads can contain prompts or credentials. Report only a fixed hint.
        return Err(hint.into());
    }
    let part = match backend {
        Backend::Native => &value["choices"][0]["delta"],
        Backend::Ollama => &value["message"],
    };
    let mut updates = Vec::new();
    let reasoning = match backend {
        Backend::Native => part["reasoning_content"].as_str(),
        Backend::Ollama => part["thinking"].as_str(),
    };
    if let Some(text) = reasoning.filter(|s| !s.is_empty()) {
        updates.push(Update::Reasoning(clean(text)));
    }
    if let Some(text) = part["content"].as_str().filter(|s| !s.is_empty()) {
        updates.push(Update::Text(clean(text)));
    }
    // Native usage can arrive in a final SSE event with an empty choices
    // array. Ollama reports counters and nanosecond durations on done.
    let metrics = TokenMetrics::from_event(backend, &value);
    if metrics != TokenMetrics::default() {
        updates.push(Update::Metrics(metrics));
    }
    match backend {
        Backend::Native => {
            if let Some(reason) = value["choices"][0]["finish_reason"].as_str() {
                updates.push(Update::Finish(FinishReason::parse(reason)));
            }
        }
        Backend::Ollama if value["done"] == true => {
            if let Some(reason) = value["done_reason"].as_str() {
                updates.push(Update::Finish(FinishReason::parse(reason)));
            }
            updates.push(Update::Done);
        }
        Backend::Ollama => {}
    }
    Ok(updates)
}

pub(crate) fn curl_path() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("SystemRoot")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"))
            .join("System32").join("curl.exe")
    }
    #[cfg(not(windows))]
    { std::path::PathBuf::from("curl") }
}

// curl reads the header and JSON from its private stdin pipe. Escape both curl
// config metacharacters after JSON serialization, which escapes line breaks.
fn authenticated_curl_input(body: &str, api_key: &str) -> String {
    let body = body.replace('\\', "\\\\").replace('"', "\\\"");
    format!("header = \"Authorization: Bearer {api_key}\"\ndata-binary = \"{body}\"\n")
}

fn stream(request: Request, cancel: &AtomicBool, tx: &Sender<Update>) -> Update {
    if cancel.load(Ordering::Relaxed) { return Update::Cancelled; }
    let managed = request.managed.as_ref().filter(|_| request.backend == Backend::Native);
    let port = managed.map_or(8080, |connection| connection.port);
    let mut command = Command::new(curl_path());
    command.args(["--disable", "--noproxy", "*", "--proto", "=http",
        "--connect-timeout", "5", "--max-time", "900", "--fail-with-body", "--silent",
        "--no-buffer", "--header", "Content-Type: application/json"]);
    if managed.is_some() {
        command.args(["--config", "-"]);
    } else {
        command.args(["--data-binary", "@-"]);
    }
    command.arg(request.backend.url(port))
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Update::Error(format!("Cannot start local HTTP transport: {error}")),
    };
    let body = request.body().to_string();
    let input = match managed {
        Some(connection) => authenticated_curl_input(&body, &connection.api_key),
        None => body,
    };
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill(); let _ = child.wait();
        return Update::Error("Missing local transport output".into());
    };
    let (line_tx, line_rx) = mpsc::channel::<Result<String, String>>();
    let reader = thread::spawn(move || {
        let mut reader = BufReader::new(stdout.take(WIRE_LIMIT));
        loop {
            let mut line = String::new();
            match reader.read_line(&mut line) {
                Ok(0) => break,
                Ok(_) => { if line_tx.send(Ok(line)).is_err() { break; } }
                Err(error) => { let _ = line_tx.send(Err(error.to_string())); break; }
            }
        }
    });
    // Send the bounded JSON request over stdin, not through shell arguments.
    let writer = child.stdin.take().map(|mut stdin| thread::spawn(move || stdin.write_all(input.as_bytes())));
    let result = if writer.is_none() {
        Update::Error("Unable to send local request".into())
    } else {
        'read: loop {
            if cancel.load(Ordering::Relaxed) { break Update::Cancelled; }
            match line_rx.recv_timeout(Duration::from_millis(50)) {
                Ok(Ok(line)) => match decode(request.backend, &line) {
                    Ok(updates) => {
                        for update in updates {
                            if update == Update::Done { break 'read Update::Done; }
                            if tx.send(update).is_err() { break 'read Update::Cancelled; }
                        }
                    }
                    Err(error) => break Update::Error(error),
                },
                Ok(Err(error)) => break Update::Error(format!("Stream read failed: {error}")),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break Update::Error(
                    "Local stream ended without completion. Check that the selected server and model are running.".into()),
            }
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    drop(line_rx);
    let _ = reader.join();
    if let Some(writer) = writer { let _ = writer.join(); }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn managed_curl_input_keeps_json_on_one_config_line() {
        let body = json!({"prompt": "line 1\nurl = \"http://example.invalid\"\\path"}).to_string();
        let input = authenticated_curl_input(&body, "fixture-key");
        let lines: Vec<_> = input.lines().collect();
        assert_eq!(lines, [
            r#"header = "Authorization: Bearer fixture-key""#,
            r#"data-binary = "{\"prompt\":\"line 1\\nurl = \\\"http://example.invalid\\\"\\\\path\"}""#,
        ]);
    }

    #[test]
    fn benchmark_preserves_history_privacy_and_fixes_sampling() {
        let connection = Connection { port: 8080, api_key: "test".into() };
        let mut cold = Request::benchmark(connection.clone(), BenchmarkMode::Cold);
        cold.history.push(Turn { user: "private".into(), assistant: "answer".into() });
        let mut cold = cold.body();
        let mut warm = Request::benchmark(connection, BenchmarkMode::Warm).body();
        assert_eq!(cold["messages"].as_array().unwrap().len(), 2);
        assert_eq!(cold["cache_prompt"], false);
        assert_eq!(warm["cache_prompt"], true);
        assert_eq!(cold["max_tokens"], 128);
        assert_eq!(cold["temperature"], 0);
        cold.as_object_mut().unwrap().remove("cache_prompt");
        warm.as_object_mut().unwrap().remove("cache_prompt");
        assert_eq!(cold, warm);
    }

    #[test]
    fn native_reasoning_uses_pinned_request_fields_only_for_managed_server() {
        let mut req = Request {
            backend: Backend::Native,
            managed: Some(Connection { port: 8080, api_key: "test".into() }),
            model: "local".into(),
            reasoning: ReasoningMode::Auto,
            history: vec![],
            prompt: "ahoj riku jak se mas".into(),
            benchmark: None,
        };
        assert_eq!(req.body()["stream_options"]["include_usage"], true);
        assert_eq!(req.body()["chat_template_kwargs"]["enable_thinking"], false);
        req.prompt = "Napiš jednoduchý Python skript, který sečte dvě čísla.".into();
        assert_eq!(req.body()["chat_template_kwargs"]["enable_thinking"], false);
        req.prompt = "Implement a sorting algorithm".into();
        assert_eq!(req.body()["reasoning_budget_tokens"], 64);
        req.prompt = "Find the root cause of this deadlock".into();
        assert_eq!(req.body()["reasoning_budget_tokens"], 256);
        req.reasoning = ReasoningMode::Fast;
        assert_eq!(req.body()["chat_template_kwargs"]["enable_thinking"], false);
        assert!(req.body().get("reasoning_budget_tokens").is_none());
        req.reasoning = ReasoningMode::Deep;
        assert_eq!(req.body()["reasoning_budget_tokens"], 256);
        req.managed = None;
        assert!(req.body().get("chat_template_kwargs").is_none());
        assert!(req.body().get("stream_options").is_none());
    }

    #[test]
    fn parses_reasoning_only_length_termination() {
        assert_eq!(
            decode(Backend::Native, r#"data: {"choices":[{"delta":{"reasoning_content":"working"}}]}"#).unwrap(),
            vec![Update::Reasoning("working".into())]
        );
        assert_eq!(
            decode(Backend::Native, r#"data: {"choices":[{"delta":{},"finish_reason":"length"}]}"#).unwrap(),
            vec![Update::Finish(FinishReason::Length)]
        );
        assert_eq!(
            decode(Backend::Native, r#"data: {"choices":[{"delta":{},"finish_reason":"stop"}]}"#).unwrap(),
            vec![Update::Finish(FinishReason::Stop)]
        );
    }

    #[test]
    fn error_hints_do_not_echo_server_payload() {
        let error = decode(Backend::Native, r#"{"error":{"message":"secret-key-123","type":"exceed_context_size_error"}}"#).unwrap_err();
        assert!(error.contains("context limit"));
        assert!(!error.contains("secret-key-123"));
        let error = decode(Backend::Native, r#"{"error":{"message":"invalid enable_thinking"}}"#).unwrap_err();
        assert!(error.contains("rejected reasoning controls"));
    }

    #[test]
    fn native_stream_and_completion() {
        assert_eq!(decode(Backend::Native, r#"data: {"choices":[{"delta":{"content":"Ahoj"}}]}"#).unwrap(), vec![Update::Text("Ahoj".into())]);
        assert_eq!(decode(Backend::Native, "data: [DONE]").unwrap(), vec![Update::Done]);
    }

    #[test]
    fn ollama_reasoning_and_completion() {
        assert_eq!(decode(Backend::Ollama, r#"{"message":{"thinking":"check","content":"ok"},"done":true}"#).unwrap(),
            vec![Update::Reasoning("check".into()), Update::Text("ok".into()), Update::Done]);
    }

    #[test]
    fn native_metrics_accept_usage_only_final_chunk() {
        assert_eq!(decode(Backend::Native,
            r#"data: {"choices":[],"usage":{"prompt_tokens":100,"completion_tokens":40},"timings":{"predicted_per_second":5.25}}"#).unwrap(),
            vec![Update::Metrics(TokenMetrics {
                input_tokens: Some(100), output_tokens: Some(40), generation_tps: Some(5.25), ..TokenMetrics::default()
            })]);
    }

    #[test]
    fn ollama_metrics_precede_done_and_use_nanoseconds() {
        assert_eq!(decode(Backend::Ollama,
            r#"{"done":true,"done_reason":"stop","prompt_eval_count":15,"eval_count":20,"eval_duration":4000000000}"#).unwrap(),
            vec![Update::Metrics(TokenMetrics {
                input_tokens: Some(15), output_tokens: Some(20), generation_tps: Some(5.0), ..TokenMetrics::default()
            }), Update::Finish(FinishReason::Stop), Update::Done]);
    }

    #[test]
    fn native_prompt_metrics_use_reported_cache_and_processing_only() {
        let metrics = TokenMetrics::from_event(Backend::Native, &json!({
            "usage": {"prompt_tokens": 293, "prompt_tokens_details": {"cached_tokens": 100}},
            "timings": {"cache_n": 90, "prompt_n": 188, "prompt_ms": 1200.5, "prompt_per_second": 156.6}
        }));
        assert_eq!(metrics.cached_input_tokens, Some(100));
        assert_eq!(metrics.processed_input_tokens, Some(188));
        assert_eq!(metrics.prompt_ms, Some(1200.5));
        assert_eq!(metrics.prompt_tps, Some(156.6));
        assert_eq!(TokenMetrics::from_event(Backend::Native, &json!({
            "timings": {"cache_n": 0, "prompt_ms": -1}
        })).cached_input_tokens, Some(0));
        assert!(!metrics.summary().contains("processed 193"));
    }

    #[test]
    fn missing_or_invalid_metrics_are_not_invented() {
        assert_eq!(TokenMetrics::from_event(Backend::Native,
            &json!({"usage":{"prompt_tokens":-1,"completion_tokens":"10"},"timings":{"predicted_per_second":-4}})),
            TokenMetrics::default());
        assert_eq!(TokenMetrics::from_event(Backend::Ollama,
            &json!({"done":true,"eval_count":12,"eval_duration":0})),
            TokenMetrics { output_tokens: Some(12), ..TokenMetrics::default() });
        assert_eq!(TokenMetrics::from_event(Backend::Ollama,
            &json!({"done":false,"eval_count":12,"eval_duration":100})), TokenMetrics::default());
        let mut metrics = TokenMetrics { input_tokens: Some(80), ..TokenMetrics::default() };
        metrics.merge(TokenMetrics { output_tokens: Some(12), ..TokenMetrics::default() });
        assert_eq!(metrics.input_tokens, Some(80));
        assert_eq!(metrics.output_tokens, Some(12));
        assert!(metrics.summary().contains("rate unavailable"));
    }

    #[test]
    fn errors_and_control_chars() {
        assert!(decode(Backend::Ollama, r#"{"error":"model missing"}"#).is_err());
        assert!(decode(Backend::Ollama, "broken").is_err());
        assert_eq!(clean("a\u{1b}b\nc"), "ab\nc");
    }

    #[test]
    fn request_is_json_and_native_does_not_set_ollama_options() {
        let mut req = Request { backend: Backend::Ollama, managed: None, model: "qwen3.5:4b".into(), reasoning: ReasoningMode::Auto,
            history: vec![Turn { user:"previous".into(), assistant:"answer".into() }], prompt:"\"Ahoj\"\n".into(), benchmark: None };
        let body = req.body();
        assert_eq!(body["think"], false);
        assert_eq!(body["messages"][3]["content"], "\"Ahoj\"\n");
        req.backend = Backend::Native;
        assert!(req.body().get("think").is_none());
        assert!(req.body().get("options").is_none());
    }
}
