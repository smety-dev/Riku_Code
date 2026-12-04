use std::{collections::VecDeque, path::PathBuf, sync::mpsc::{self, Receiver, TryRecvError}, time::{Duration, Instant}};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crate::{catalog::{self, ModelSpec}, engine::{self, Manager}, hardware::{self, Hardware}, inference::{Backend, BenchmarkMode, FinishReason, Job, ReasoningMode, Request, TokenMetrics, Turn, Update}, runtime::{self, Runtime}, runtime_install::{self, Install}, settings::{self, Preferences, RuntimePreference, SavedModel}, setup::{self, Download}};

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
    benchmark: Option<BenchmarkRun>,
}

struct BenchmarkRun {
    mode: BenchmarkMode,
    model_load: Option<Duration>,
    runtime: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ModelSelection {
    #[default]
    Manual,
    CatalogVerified(&'static ModelSpec),
    CatalogPending(&'static ModelSpec),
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
    runtime_install: Option<Install>,
    engine: Manager,
    settings_root: Option<PathBuf>,
    inventory_result: Option<Receiver<String>>,
    model_selection: ModelSelection,
    start_after_verify: bool,
    managed_native: bool,
    managed_request_sent: bool,
    turns: VecDeque<Turn>,
    last_activity: Instant,
    pub scroll: u16,
}

impl App {
    pub fn new() -> Self {
        let root = std::env::current_exe().ok().and_then(|path| path.parent().map(PathBuf::from));
        Self::at_root(root)
    }

    fn at_root(settings_root: Option<PathBuf>) -> Self {
        let mut app = Self {
            input: String::new(), history: VecDeque::new(), should_quit: false,
            backend: Backend::Native, model: Backend::Native.default_model().into(), reasoning_mode: ReasoningMode::Auto, show_reasoning: false,
            active: None, download: None, runtime_install: None, engine: Manager::new(), settings_root,
            model_selection: ModelSelection::Manual, start_after_verify: false, inventory_result: None,
            managed_native: false, managed_request_sent: false, turns: VecDeque::new(), last_activity: Instant::now(), scroll: 0,
        };
        app.log(MessageKind::Info, "/setup for native setup; /settings for portable preferences; /backend ollama to use Ollama.");
        if let Some(root) = &app.settings_root {
            match settings::load(root) {
                Ok(preferences) => app.restore_preferences(preferences),
                Err(error) => app.log(MessageKind::Warning, format!(
                    "Settings could not be loaded: {error}. Using defaults. The original file was kept. Use /settings reset to replace it intentionally."
                )),
            }
        }
        app
    }

    fn restore_preferences(&mut self, preferences: Preferences) {
        if let Some(context) = preferences.context { self.engine.config.profile.context = context; }
        if let Some(layers) = preferences.gpu_layers { self.engine.config.profile.gpu_layers = layers; }
        self.engine.config.automatic_layers = preferences.automatic_layers.unwrap_or(preferences.gpu_layers.is_none());
        if let Some(runtime) = preferences.runtime {
            self.engine.config.runtime = runtime.runtime;
            self.engine.config.binary = runtime.executable.unwrap_or_else(|| runtime.runtime.bundled_path(&engine::package_root()));
            self.engine.config.clear_runtime_trust();
        }
        self.reasoning_mode = preferences.reasoning.unwrap_or_default();
        self.show_reasoning = preferences.show_reasoning.unwrap_or_default();
        if let Some(model) = preferences.model {
            self.managed_native = true;
            let Some(root) = &self.settings_root else { return; };
            match model.resolve(root) {
                Ok(path) => {
                    self.engine.config.model = Some(path);
                    if let Some(spec) = model.catalog_id.as_deref().and_then(catalog::find) {
                        self.model_selection = ModelSelection::CatalogPending(spec);
                        self.log(MessageKind::Info, "Saved catalog model found. /engine start will verify its SHA-256 before starting.");
                    } else {
                        self.log(MessageKind::Info, "Saved model path restored. /engine start checks its GGUF header.");
                    }
                }
                Err(error) => self.log(MessageKind::Warning, format!(
                    "Saved model unavailable: {error}. Choose an existing catalog copy with /setup use PATH or a trusted GGUF with /engine gguf PATH."
                )),
            }
        }
    }

    fn settings_command(&mut self, reset: bool) -> Result<String, String> {
        let root = self.settings_root.as_ref().ok_or("Cannot locate the executable folder.")?;
        if reset {
            if self.engine.running() { return Err("Stop the managed engine before resetting settings.".into()); }
            settings::save(root, &Preferences::default(), true).map_err(|e| format!("Settings reset failed: {e}"))?;
            self.apply_cpu_profile(None);
            self.engine.config.automatic_layers = true;
            self.engine.config.runtime = Runtime::Cpu;
            self.engine.config.binary = Runtime::Cpu.bundled_path(&engine::package_root());
            self.engine.config.clear_runtime_trust();
            self.engine.config.model = None;
            self.reasoning_mode = ReasoningMode::Auto;
            self.show_reasoning = false;
            self.model_selection = ModelSelection::Manual;
            return Ok("Portable settings reset. Model files were kept.".into());
        }
        let catalog_id = self.selected_catalog().map(|model| model.id);
        let model = self.engine.config.model.as_deref()
            .map(|path| SavedModel::from_selection(root, path, catalog_id)).transpose()
            .map_err(|e| format!("Cannot save selected model path: {e}"))?;
        let runtime = self.engine.config.runtime;
        let selected = &self.engine.config.binary;
        let executable = if runtime == Runtime::Custom || selected != &runtime.bundled_path(&engine::package_root()) {
            Some(if selected.is_absolute() { selected.clone() } else {
                std::path::absolute(selected).map_err(|error| format!("Cannot save runtime path: {error}"))?
            })
        } else { None };
        let preferences = Preferences {
            context: Some(self.engine.config.profile.context),
            gpu_layers: Some(self.engine.config.profile.gpu_layers),
            automatic_layers: Some(self.engine.config.automatic_layers),
            runtime: Some(RuntimePreference { runtime, executable }),
            reasoning: Some(self.reasoning_mode),
            show_reasoning: Some(self.show_reasoning),
            model,
        };
        settings::save(root, &preferences, false)
            .map_err(|e| format!("Settings save failed: {e}. To replace an invalid file intentionally, use /settings reset."))?;
        Ok("Portable settings saved.".into())
    }

    pub fn mood(&self) -> Mood {
        if self.busy() || self.engine.starting() { mood_at(Duration::from_millis(self.last_activity.elapsed().as_millis() as u64 % 4000)) }
        else { mood_at(self.last_activity.elapsed()) }
    }
    pub fn busy(&self) -> bool { self.active.is_some() || self.download.is_some() || self.runtime_install.is_some() }
    pub fn engine_status(&self) -> String {
        if self.backend == Backend::Native && self.managed_native { self.engine.status() }
        else { format!("External {} · not checked", self.backend.name()) }
    }
    pub fn reasoning_status(&self) -> &'static str {
        if self.backend == Backend::Native && !self.managed_native {
            "Server settings"
        } else {
            self.reasoning_mode.label()
        }
    }
    pub fn activity(&self) -> String {
        if self.runtime_install.is_some() { return "Installing verified runtime package · Esc cancels".into(); }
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
            if a.benchmark.is_none() && self.show_reasoning && !a.reasoning.is_empty() { lines.push((MessageKind::Reasoning, &a.reasoning)); }
            if a.benchmark.is_none() && !a.answer.is_empty() { lines.push((MessageKind::Assistant, &a.answer)); }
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
            } else if let Some(install) = &self.runtime_install {
                install.cancel();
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
                "/setup - first-time setup | /engine - native setup | /hardware | /runtime | /models | /settings | /backend native|ollama | /model NAME | /think auto|fast|deep | /reasoning show|hide | /benchmark cold|warm | /status | /clear | /quit | PgUp/PgDn scroll | Esc cancel/exit"),
            "/status" => self.log(MessageKind::Info, format!("{} · {} · Reasoning: {}. {}",
                self.backend.name(), self.model, self.reasoning_status(), self.engine_status())),
            "/hardware" => self.scan_hardware(),
            "/runtime" => {
                let active = self.engine.active_runtime().unwrap_or("no managed engine ready");
                self.log(MessageKind::Info, format!(
                    "Selected: {} · active: {active}\n{}\n/runtime trust (manual binaries) | /runtime auto | /runtime cpu | /runtime cuda [PATH] | /runtime vulkan [PATH] | /runtime hip [PATH]",
                    self.engine.config.runtime.label(), runtime::inventory(&engine::package_root()),
                ));
            }
            "/runtime trust" => {
                if self.engine.running() {
                    self.log(MessageKind::Warning, "Stop the engine before trusting a manual runtime.");
                } else {
                    match self.engine.config.trust_selected_runtime() {
                        Ok(()) => self.log(MessageKind::Info, "Selected manual runtime explicitly trusted for this session. Trust its executable and adjacent DLLs."),
                        Err(error) => self.log(MessageKind::Warning, error),
                    }
                }
            }
            "/runtime packages" => self.log(MessageKind::Info, format!("{}\nTo approve download and installation: /runtime install vulkan", runtime_install::summary())),
            _ if input.starts_with("/runtime install ") => self.install_runtime(&input["/runtime install ".len()..]),
            _ if input.starts_with("/runtime ") => self.select_runtime(&input[9..]),
            "/settings" => {
                let location = self.settings_root.as_ref().map_or_else(
                    || "Executable folder unavailable".into(),
                    |root| root.join(settings::FILE_NAME).display().to_string(),
                );
                let model = self.engine.config.model.as_ref().map_or_else(
                    || "not selected".into(),
                    |path| path.display().to_string(),
                );
                self.log(MessageKind::Info, format!(
                    "{location}\nContext {} | GPU layers {} | Reasoning {} | Transcript {}\nModel: {model}\n/settings save | /settings reset",
                    self.engine.config.profile.context, self.engine.config.profile.gpu_layers,
                    self.reasoning_mode.label(), if self.show_reasoning { "visible" } else { "hidden" },
                ));
            }
            "/settings save" | "/settings reset" => {
                match self.settings_command(input == "/settings reset") {
                    Ok(message) => self.log(MessageKind::Info, message),
                    Err(message) => self.log(MessageKind::Warning, message),
                }
            }
            "/setup" => self.setup_guide(),
            _ if input == "/setup download" || input.starts_with("/setup download ") => {
                let id = input.strip_prefix("/setup download ").unwrap_or(catalog::DEFAULT.id);
                self.setup_download(id);
            }
            _ if input == "/setup use" || input.starts_with("/setup use ") => {
                self.setup_use(input.strip_prefix("/setup use ").unwrap_or(""), false);
            }
            _ if input.starts_with("/models select ") => self.setup_use(&input["/models select ".len()..], true),
            "/models" => {
                let folder = self.models_folder();
                let recommended = catalog::recommend(Hardware::detect().available_ram, self.engine.gpu_memory());
                self.log(MessageKind::Info, format!(
                    "{}\n\n{}\nMemory-based suggestion: {} ({}). Quality has not been compared.\n/models select ID [PATH] | /setup download ID\n{}",
                    catalog::summary(), catalog::installed(&folder), recommended.id,
                    if self.engine.gpu_memory().is_some() { "includes verified pre-load GPU capacity" } else { "RAM only; no verified GPU capacity" }, engine::discover_models(),
                ));
            }
            "/engine" | "/engine status" => self.log(MessageKind::Info, format!("{} | {}\n/engine exe PATH | /engine gguf PATH | /engine auto | /engine ctx N | /engine gpu auto|N | /engine threads N | /engine start | /engine stop", self.engine.status(), self.engine.config.summary())),
            _ if input.starts_with("/engine ") => self.engine_command(&input[8..]),
            "/benchmark cold" => self.benchmark(BenchmarkMode::Cold),
            "/benchmark warm" => self.benchmark(BenchmarkMode::Warm),
            "/benchmark" => self.log(MessageKind::Info, "Use /benchmark cold after a fresh managed start, or /benchmark warm for a cache-enabled repeat."),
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
                    history: self.turns.iter().cloned().collect(), prompt: input.into(), benchmark: None };
                self.managed_request_sent |= request.managed.is_some();
                let started = Instant::now();
                self.active = Some(Active { job: Job::start(request), prompt: input.into(),
                    started, answer: String::new(), reasoning: String::new(), cancelling: false,
                    finish: None, first_output: None, first_answer: None, metrics: TokenMetrics::default(), benchmark: None });
            }
        }
    }

    fn benchmark(&mut self, mode: BenchmarkMode) {
        let Some(connection) = self.engine.connection() else {
            self.log(MessageKind::Warning, "Start the managed engine before benchmarking.");
            return;
        };
        if mode == BenchmarkMode::Cold && self.managed_request_sent {
            self.log(MessageKind::Warning, "Cold benchmark needs a fresh managed engine. Stop and start it, then benchmark before chatting.");
            return;
        }
        let benchmark = BenchmarkRun {
            mode,
            model_load: self.engine.model_loading(),
            runtime: self.engine.active_runtime().unwrap_or("runtime unverified").into(),
        };
        let started = Instant::now();
        let job = Job::start(Request::benchmark(connection, mode));
        self.managed_request_sent = true;
        self.active = Some(Active {
            job,
            prompt: String::new(),
            started,
            answer: String::new(),
            reasoning: String::new(),
            cancelling: false,
            finish: None,
            first_output: None,
            first_answer: None,
            metrics: TokenMetrics::default(),
            benchmark: Some(benchmark),
        });
        self.log(MessageKind::Info, format!("Benchmark: {}. Esc cancels.", mode.label()));
    }

    fn scan_hardware(&mut self) {
        if self.inventory_result.is_some() {
            self.log(MessageKind::Info, "Hardware inventory in progress.");
            return;
        }
        let model = self.engine.config.model.clone();
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new().name("riku-hardware".into()).spawn(move || {
            let report = hardware::inventory(hardware::model_size(model.as_deref()));
            let _ = tx.send(report);
        }) {
            Ok(_) => {
                self.inventory_result = Some(rx);
                self.log(MessageKind::Info, "Scanning local hardware…");
            }
            Err(error) => self.log(MessageKind::Warning, format!("Cannot start hardware inventory: {error}")),
        }
    }

    fn apply_cpu_profile(&mut self, model_bytes: Option<u64>) {
        let hardware = Hardware::detect();
        self.engine.config.profile = hardware.recommend(model_bytes.unwrap_or(crate::catalog::DEFAULT.estimated_bytes));
        self.engine.config.automatic_layers = false;
        self.engine.config.threads = hardware.recommended_threads() as u32;
    }

    fn select_runtime(&mut self, input: &str) {
        if self.engine.running() {
            self.log(MessageKind::Warning, "Stop the managed engine before switching runtime.");
            return;
        }
        let (kind, path) = input.split_once(' ').unwrap_or((input, ""));
        let Some(runtime) = Runtime::from_command(kind) else {
            self.log(MessageKind::Warning, "Choose /runtime auto, cpu, cuda, vulkan or hip.");
            return;
        };
        let path = engine::input_path(path);
        if matches!(runtime, Runtime::Cpu | Runtime::Auto) && !path.as_os_str().is_empty() {
            self.log(MessageKind::Warning, "CPU and Auto use package runtime folders. Use /engine exe PATH for a trusted custom binary.");
            return;
        }
        self.engine.config.runtime = runtime;
        if runtime != Runtime::Auto { self.engine.config.clear_runtime_trust(); }
        self.engine.config.binary = if path.as_os_str().is_empty() {
            runtime.bundled_path(&engine::package_root())
        } else { path };
        self.log(MessageKind::Info, format!(
            "{} selected for the session. Select /engine gpu auto or /engine gpu N. A manual runtime needs /runtime trust.",
            runtime.label(),
        ));
    }

    fn set_reasoning(&mut self, mode: ReasoningMode) {
        self.reasoning_mode = mode;
        if self.backend == Backend::Native && !self.managed_native {
            self.log(MessageKind::Info, format!("{} selected for managed llama.cpp and Ollama. External llama.cpp uses its server settings.", mode.label()));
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

    fn selected_catalog(&self) -> Option<&'static ModelSpec> {
        match self.model_selection {
            ModelSelection::CatalogPending(model) | ModelSelection::CatalogVerified(model) => Some(model),
            ModelSelection::Manual => None,
        }
    }

    fn models_folder(&self) -> PathBuf {
        self.settings_root.clone().unwrap_or_else(engine::package_root).join("models")
    }

    fn setup_guide(&mut self) {
        let hardware = Hardware::detect();
        let model = catalog::recommend(hardware.available_ram, self.engine.gpu_memory());
        let suggestion = if self.models_folder().join(model.file_name).is_file() {
            format!("Verify the existing suggested model: /models select {}", model.id)
        } else {
            format!("Suggested model: {} ({:.2} GB). Approve with /setup download {} or reuse a copy with /models select {} PATH.",
                model.id, model.estimated_bytes as f64 / 1_000_000_000.0, model.id, model.id)
        };
        self.log(MessageKind::Info, format!(
            "1. /hardware scans this computer. CPU is ready to use with the portable package. To try acceleration, review /runtime packages, approve /runtime install vulkan and select /runtime auto.\n2. {suggestion}\n3. /engine start loads the verified model; /setup download ID remains available if no copy exists. /settings save remembers the selection.\n4. Optional: /benchmark cold after a fresh engine start, or /benchmark warm for a repeat."
        ));
    }

    fn install_runtime(&mut self, id: &str) {
        if self.engine.running() {
            self.log(MessageKind::Warning, "Stop the managed engine before installing a runtime.");
            return;
        }
        let Some(root) = self.settings_root.clone() else {
            self.log(MessageKind::Warning, "Cannot locate the executable folder.");
            return;
        };
        match Install::start(root, id) {
            Ok(job) => {
                self.runtime_install = Some(job);
                self.log(MessageKind::Info, "Runtime download approved. Verification and extraction follow. Esc cancels.");
            }
            Err(error) => self.log(MessageKind::Warning, error),
        }
    }

    fn setup_download(&mut self, id: &str) {
        if self.engine.running() {
            self.log(MessageKind::Warning, "Stop the managed engine first.");
            return;
        }
        let Some(model) = catalog::find(id) else {
            self.log(MessageKind::Warning, "Unknown model ID. Use /models.");
            return;
        };
        if self.selected_catalog() == Some(model)
            && let Some(path) = self.engine.config.model.clone().filter(|path| path.is_file())
        {
            if let Err(error) = self.verify_model(path, model, false) { self.log(MessageKind::Warning, error); }
            return;
        }
        match Download::start(self.models_folder(), model) {
            Ok(download) => {
                self.download = Some(download);
                self.log(MessageKind::Info, format!("Download requested for {}. An existing catalog file will be verified in place. Esc cancels.", model.id));
            }
            Err(error) => self.log(MessageKind::Warning, error),
        }
    }

    fn setup_use(&mut self, args: &str, require_id: bool) {
        let (first, rest) = args.split_once(' ').unwrap_or((args, ""));
        let (model, path) = match catalog::find(first) {
            Some(model) => (model, rest),
            None if !require_id => (catalog::DEFAULT, args),
            None => {
                self.log(MessageKind::Warning, "Choose a catalog ID from /models.");
                return;
            }
        };
        let path = if !path.is_empty() {
            engine::input_path(path)
        } else if self.selected_catalog() == Some(model)
            && let Some(saved) = self.engine.config.model.clone().filter(|path| path.is_file())
        {
            saved
        } else {
            self.models_folder().join(model.file_name)
        };
        if let Err(error) = self.verify_model(path, model, false) { self.log(MessageKind::Warning, error); }
    }

    fn verify_model(&mut self, path: PathBuf, model: &'static ModelSpec, start_after: bool) -> Result<(), String> {
        if self.engine.running() { return Err("Stop the managed engine before verifying a model.".into()); }
        if path.as_os_str().is_empty() { return Err("Choose a catalog model path.".into()); }
        self.download = Some(Download::use_existing(path, model)?);
        self.start_after_verify = start_after;
        self.log(MessageKind::Info, "Verifying the existing catalog model offline. Esc cancels.");
        Ok(())
    }

    fn start_engine(&mut self) -> Result<String, String> {
        self.engine.config.catalog_model = self.selected_catalog();
        self.engine.start()?;
        self.managed_request_sent = false;
        self.backend = Backend::Native;
        self.managed_native = true;
        self.model = "local".into();
        self.turns.clear();
        Ok("Starting owned llama-server. Waiting for model readiness.".into())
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
        if command == "start" && let ModelSelection::CatalogPending(model) = self.model_selection {
            let result = self.engine.config.model.clone()
                .ok_or_else(|| "Saved catalog model unavailable.".into())
                .and_then(|path| self.verify_model(path, model, true));
            if let Err(error) = result { self.log(MessageKind::Warning, error); }
            return;
        }
        let result = match command {
            "start" => self.start_engine(),
            "auto" => {
                let size = hardware::model_size(self.engine.config.model.as_deref());
                self.apply_cpu_profile(Some(size));
                Ok(format!("Estimated CPU profile: context {}, GPU layers 0, {} generation threads. Model fit is not guaranteed.",
                    self.engine.config.profile.context, self.engine.config.threads))
            }
            _ if command.starts_with("exe ") => {
                let path = engine::input_path(&command[4..]);
                if path.as_os_str().is_empty() { Err("Choose an executable path.".into()) }
                else {
                    self.engine.config.binary = path;
                    self.engine.config.runtime = Runtime::Custom;
                    self.engine.config.clear_runtime_trust();
                    self.engine.config.automatic_layers = false;
                    Ok("Executable selected. Review its executable and DLLs before using /runtime trust.".into())
                }
            }
            _ if command.starts_with("gguf ") => {
                let path = engine::input_path(&command[5..]);
                if path.as_os_str().is_empty() { Err("Choose a model path.".into()) }
                else {
                    self.engine.config.model = Some(path);
                    self.model_selection = ModelSelection::Manual;
                    if self.backend == Backend::Native { self.managed_native = true; }
                    Ok("Trusted GGUF selected. Startup checks its header. For the catalog SHA-256 check use /setup use PATH.".into())
                }
            }
            _ if command.starts_with("ctx ") => self.engine.config.set_context(&command[4..]).map(|_| "Context updated.".into()),
            "gpu auto" => {
                self.engine.config.automatic_layers = true;
                Ok("Automatic GPU layers enabled. Verified device and catalog metadata are required.".into())
            }
            _ if command.starts_with("gpu ") => self.engine.config.set_layers(&command[4..]).map(|_| "GPU layer preference updated. An accelerated runtime must be selected and verified.".into()),
            _ if command.starts_with("threads ") => {
                match command[8..].parse::<u32>() {
                    Ok(threads @ 1..=256) => {
                        self.engine.config.threads = threads;
                        Ok("CPU thread count updated for this session.".into())
                    }
                    _ => Err("CPU threads must be 1–256.".into()),
                }
            }
            _ => Err("Unknown engine command. Use /engine.".into()),
        };
        match result {
            Ok(text) => self.log(MessageKind::Info, text),
            Err(error) => self.log(MessageKind::Warning, error),
        }
    }

    pub fn tick(&mut self) {
        self.poll_runtime_install();
        let inventory = self.inventory_result.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(report) => Some((MessageKind::Info, report)),
            Err(TryRecvError::Disconnected) => Some((MessageKind::Warning, "Hardware scan stopped unexpectedly.".into())),
            Err(TryRecvError::Empty) => None,
        });
        if let Some((kind, report)) = inventory {
            self.inventory_result = None;
            self.log(kind, report);
        }
        let downloaded = self.download.as_ref().and_then(|download| match download.rx.try_recv() {
            Ok(result) => Some((download.model(), result)),
            Err(TryRecvError::Disconnected) => Some((download.model(), Err("Model download worker ended unexpectedly.".into()))),
            Err(TryRecvError::Empty) => None,
        });
        if let Some((model, result)) = downloaded {
            let cancelled = self.download.take().is_some_and(|job| job.cancelled());
            let start_after = std::mem::take(&mut self.start_after_verify);
            match result {
                Ok(_) if cancelled => self.log(MessageKind::Warning, "Model setup cancelled."),
                Ok(path) => {
                    self.engine.config.model = Some(path);
                    self.model_selection = ModelSelection::CatalogVerified(model);
                    if self.backend == Backend::Native { self.managed_native = true; }
                    self.log(MessageKind::Info, format!("Catalog model {} SHA-256 verified and selected.", model.id));
                    if start_after {
                        match self.start_engine() {
                            Ok(message) => self.log(MessageKind::Info, message),
                            Err(error) => self.log(MessageKind::Warning, error),
                        }
                    } else {
                        self.log(MessageKind::Info, "Use /settings save to remember this model or /engine start to load it.");
                    }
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
                if active.benchmark.is_none() {
                    if !active.reasoning.is_empty() { self.log(MessageKind::Reasoning, active.reasoning.clone()); }
                    if !active.answer.is_empty() { self.log(MessageKind::Assistant, active.answer.clone()); }
                }
                if active.benchmark.is_none() && completed && !active.answer.is_empty() {
                    self.turns.push_back(Turn { user: active.prompt.clone(), assistant: active.answer.clone() });
                    while self.turns.len() > 4 || self.turns.iter().map(|t| t.user.len()+t.assistant.len()).sum::<usize>() > 12_000 {
                        self.turns.pop_front();
                    }
                }
                let timing = |time: Option<Duration>| {
                    time.map_or_else(|| "unavailable".into(), |time| format!("{:.1}s", time.as_secs_f32()))
                };
                if let Some(benchmark) = &active.benchmark {
                    self.log(MessageKind::Info, format!("Benchmark {} · model load {} · {}",
                        benchmark.mode.label(), timing(benchmark.model_load), benchmark.runtime));
                }
                let (kind, label) = match result {
                    Ok(()) if active.benchmark.is_some() => (MessageKind::Info, "Benchmark complete".into()),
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

    fn poll_runtime_install(&mut self) {
        let result = self.runtime_install.as_ref().and_then(|install| match install.rx.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => Some(Err("Runtime installer stopped unexpectedly.".into())),
            Err(TryRecvError::Empty) => None,
        });
        if let Some(result) = result {
            self.runtime_install.take();
            match result {
                Ok(()) => self.log(MessageKind::Info, "Verified Vulkan installed. Use /runtime auto for a memory-based plan, or /runtime vulkan with an explicit GPU-layer preference."),
                Err(error) => self.log(MessageKind::Warning, error),
            }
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
        let mut app = App::at_root(None);
        send(&mut app, "/help");
        assert!(app.history.back().unwrap().text.contains("/status"));
        send(&mut app, "/clear"); assert!(app.history.is_empty());
        send(&mut app, "/quit"); assert!(app.should_quit);
    }
    #[test]
    fn backend_and_model() {
        let mut app = App::at_root(None);
        send(&mut app, "/backend ollama"); assert_eq!(app.backend, Backend::Ollama);
        send(&mut app, "/model test:4b"); assert_eq!(app.model, "test:4b");
        send(&mut app, "/think on"); assert_eq!(app.reasoning_mode, ReasoningMode::Deep);
        send(&mut app, "/backend native"); assert_eq!(app.model, "local");
    }
    #[test]
    fn unicode_input_and_backspace() {
        let mut app = App::at_root(None); app.insert_text("Ahoj ž");
        app.handle_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE));
        assert_eq!(app.input, "Ahoj ");
    }
    #[test]
    fn input_and_history_are_bounded() {
        let mut app = App::at_root(None); app.insert_text(&"x".repeat(INPUT_LIMIT + 10));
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
        let mut app = App::at_root(None); app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
        assert!(app.should_quit);
    }
    #[test]
    fn engine_configuration_commands_do_not_launch() {
        let mut app = App::at_root(None);
        send(&mut app, "/engine ctx 4096");
        assert_eq!(app.engine.config.profile.context, 4096);
        send(&mut app, "/engine gpu 0");
        assert_eq!(app.engine.config.profile.gpu_layers, 0);
        send(&mut app, "/engine gguf \"some folder/model.gguf\"");
        assert_eq!(app.engine.config.model.as_deref(), Some(std::path::Path::new("some folder/model.gguf")));
        assert!(!app.engine.running());
    }
    #[test]
    fn settings_restore_without_launch_and_reset_preserves_models() {
        let root = settings::TestRoot::new();
        let models = root.0.join("models");
        let model = models.join("liš ka.gguf");
        std::fs::create_dir(&models).unwrap();
        std::fs::write(&model, b"GGUF fixture").unwrap();
        let mut first = App::at_root(Some(root.0.clone()));
        send(&mut first, &format!("/engine gguf \"{}\"", model.display()));
        send(&mut first, "/engine ctx 4096");
        send(&mut first, "/engine gpu 12");
        send(&mut first, "/think deep");
        send(&mut first, "/reasoning show");
        send(&mut first, "/backend ollama");
        send(&mut first, "/model private-session-model");
        send(&mut first, "/engine exe runtime-selected-only.exe");
        first.turns.push_back(Turn { user: "private-prompt".into(), assistant: "private-answer".into() });
        assert!(!root.0.join(settings::FILE_NAME).exists());
        send(&mut first, "/settings save");
        let saved = std::fs::read_to_string(root.0.join(settings::FILE_NAME)).unwrap();
        assert!(!saved.contains("private-"));
        assert!(saved.contains("runtime-selected-only.exe"));
        assert!(!saved.contains("api_key"));
        assert!(saved.contains("\"kind\": \"portable\""));

        let mut restored = App::at_root(Some(root.0.clone()));
        assert_eq!(restored.engine.config.model.as_ref(), Some(&model));
        assert_eq!(restored.engine.config.profile.context, 4096);
        assert_eq!(restored.engine.config.profile.gpu_layers, 12);
        assert!(!restored.engine.config.automatic_layers);
        assert_eq!(restored.engine.config.runtime, Runtime::Custom);
        assert_eq!(restored.reasoning_mode, ReasoningMode::Deep);
        assert!(restored.show_reasoning);
        assert_eq!(restored.backend, Backend::Native);
        assert_eq!(restored.engine_status(), "Managed engine stopped");
        assert!(!restored.engine.running());
        assert!(!restored.busy());

        let moved = models.join("renamed.gguf");
        std::fs::rename(&model, &moved).unwrap();
        let missing = App::at_root(Some(root.0.clone()));
        assert!(missing.engine.config.model.is_none());
        assert!(missing.history.iter().any(|message| message.text.contains("Saved model unavailable")));
        send(&mut restored, "/settings reset");
        assert_eq!(std::fs::read(&moved).unwrap().as_slice(), b"GGUF fixture");
        assert!(restored.engine.config.model.is_none());
        assert_eq!(settings::load(&root.0).unwrap(), Preferences::default());
    }

    #[test]
    fn restored_catalog_is_verified_only_after_explicit_start() {
        let root = settings::TestRoot::new();
        let model = root.0.join(catalog::DEFAULT.file_name);
        std::fs::write(&model, b"GGUF wrong hash").unwrap();
        let preferences = Preferences {
            model: Some(SavedModel::from_selection(&root.0, &model, Some(catalog::DEFAULT.id)).unwrap()),
            ..Preferences::default()
        };
        settings::save(&root.0, &preferences, false).unwrap();
        let mut app = App::at_root(Some(root.0.clone()));
        assert!(!app.busy());
        assert!(!app.engine.running());
        send(&mut app, "/engine start");
        assert!(app.busy());
        let deadline = Instant::now() + Duration::from_secs(2);
        while app.busy() && Instant::now() < deadline {
            app.tick();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!app.busy());
        assert!(!app.engine.running());
        assert!(app.history.iter().any(|message| message.text.contains("SHA-256 mismatch")));
        assert_eq!(std::fs::read(&model).unwrap().as_slice(), b"GGUF wrong hash");
    }

    #[test]
    fn setup_information_does_not_download() {
        let mut app = App::at_root(None);
        send(&mut app, "/setup");
        assert!(!app.busy());
        assert!(app.history.back().unwrap().text.contains("/setup download"));
    }
    #[test]
    fn managed_chat_requires_ready_engine() {
        let mut app = App::at_root(None);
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
        let mut app = App::at_root(None);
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
            metrics: TokenMetrics::default(), benchmark: None,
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
    fn benchmark_results_and_cancellation_stay_out_of_chat() {
        let mut app = App::at_root(None);
        app.turns.push_back(Turn { user: "existing".into(), assistant: "context".into() });
        for cancel in [false, true] {
            app.active = Some(Active {
                job: Job::from_updates([Update::Text("fixture-benchmark-text".into()), Update::Done]),
                prompt: "fixture-benchmark-prompt".into(),
                started: Instant::now(),
                answer: String::new(),
                reasoning: String::new(),
                cancelling: false,
                finish: None,
                first_output: None,
                first_answer: None,
                metrics: TokenMetrics::default(),
                benchmark: Some(BenchmarkRun { mode: BenchmarkMode::Cold, model_load: Some(Duration::from_secs(2)), runtime: "CPU".into() }),
            });
            if cancel {
                app.handle_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
            }
            app.tick();
            assert_eq!(app.turns.len(), 1);
            assert_eq!(app.turns[0].user, "existing");
            assert!(!app.history.iter().any(|message| message.text.contains("fixture-benchmark-text")));
            let last = &app.history.back().unwrap().text;
            assert!(last.contains(if cancel { "cancelled" } else { "Benchmark complete" }));
        }
    }

    #[test]
    fn completed_turn_displays_backend_metrics_and_preserves_history() {
        let mut app = App::at_root(None);
        app.active = Some(Active {
            job: Job::from_updates([
                Update::Text("Ahoj".into()),
                Update::Finish(FinishReason::Stop),
                Update::Metrics(TokenMetrics {
                    input_tokens: Some(20), output_tokens: Some(4), generation_tps: Some(5.5), ..TokenMetrics::default()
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
            metrics: TokenMetrics::default(), benchmark: None,
        });
        app.tick();
        assert_eq!(app.turns.back().unwrap().assistant, "Ahoj");
        assert!(app.history.iter().any(|m| m.text.contains("5.50 tok/s") && m.text.contains("generated 4 tokens")));
        assert!(app.history.back().unwrap().text.contains("Response complete"));
    }

    #[test]
    fn reasoning_transcript_is_hidden_until_requested() {
        let mut app = App::at_root(None);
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
