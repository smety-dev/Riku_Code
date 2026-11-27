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

#[derive(Clone)]
pub struct Turn {
    pub user: String,
    pub assistant: String,
}

pub struct Request {
    pub backend: Backend,
    pub managed: Option<Connection>,
    pub model: String,
    pub think: bool,
    pub history: Vec<Turn>,
    pub prompt: String,
}

impl Request {
    fn body(&self) -> Value {
        let mut messages = vec![json!({"role":"system","content":
            "You are Riku, a local coding and game modding assistant. Be concise, accurate and honest. Reply in the user's language. You cannot read files, execute commands or modify repositories in this preview."})];
        for turn in &self.history {
            messages.push(json!({"role":"user","content":turn.user}));
            messages.push(json!({"role":"assistant","content":turn.assistant}));
        }
        messages.push(json!({"role":"user","content":self.prompt}));
        match self.backend {
            Backend::Native => json!({"model":self.model,"messages":messages,"stream":true,"max_tokens":1024}),
            Backend::Ollama => json!({"model":self.model,"messages":messages,"stream":true,"think":self.think,
                "options":{"num_predict":1024}}),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Update {
    Text(String),
    Reasoning(String),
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
            let Some(data) = line.strip_prefix("data:") else { return Ok(vec![]); };
            let data = data.trim();
            if data == "[DONE]" { return Ok(vec![Update::Done]); }
            data
        }
        Backend::Ollama => line,
    };
    let value: Value = serde_json::from_str(data).map_err(|_| "Invalid JSON in local stream".to_string())?;
    if let Some(error) = value.get("error") {
        return Err(clean(error.as_str().or_else(|| error["message"].as_str()).unwrap_or("Local server reported an error")).chars().take(240).collect());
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
    if backend == Backend::Ollama && value["done"] == true {
        updates.push(Update::Done);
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
        "--connect-timeout", "5", "--max-time", "900", "--fail", "--silent",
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
    fn errors_and_control_chars() {
        assert!(decode(Backend::Ollama, r#"{"error":"model missing"}"#).is_err());
        assert!(decode(Backend::Ollama, "broken").is_err());
        assert_eq!(clean("a\u{1b}b\nc"), "ab\nc");
    }

    #[test]
    fn request_is_json_and_native_does_not_set_ollama_options() {
        let mut req = Request { backend: Backend::Ollama, managed: None, model: "qwen3.5:4b".into(), think: false,
            history: vec![Turn { user:"previous".into(), assistant:"answer".into() }], prompt:"\"Ahoj\"\n".into() };
        let body = req.body();
        assert_eq!(body["think"], false);
        assert_eq!(body["messages"][3]["content"], "\"Ahoj\"\n");
        req.backend = Backend::Native;
        assert!(req.body().get("think").is_none());
        assert!(req.body().get("options").is_none());
    }
}
