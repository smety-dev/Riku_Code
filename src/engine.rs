//! Own only a user-selected llama-server process. No shell or downloads.
//! A private loopback port is selected per launch; unrelated processes are
//! never terminated. Health is checked before enabling managed chat.
use std::{
    fs::{self, File},
    io::{Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Arc, atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver, TryRecvError}},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{catalog, hardware::{Hardware, Profile}, runtime::{self, Device, GpuMemory, Runtime}, runtime_install};
#[cfg(windows)]
use crate::engine_job::EngineJob;

const START_TIMEOUT: Duration = Duration::from_secs(300);
const PROBE_TIMEOUT: Duration = Duration::from_millis(300);
const POLL_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Clone)]
pub struct Config {
    pub binary: PathBuf,
    pub model: Option<PathBuf>,
    pub profile: Profile,
    pub runtime: Runtime,
    pub automatic_layers: bool,
    pub catalog_model: Option<&'static catalog::ModelSpec>,
    trusted_manual: Option<PathBuf>,
    pub threads: u32,
}

impl Config {
    fn new() -> Self {
        let hardware = Hardware::detect();
        Self {
            binary: Runtime::Cpu.bundled_path(&package_root()),
            model: None,
            profile: hardware.recommend(catalog::DEFAULT.estimated_bytes),
            runtime: Runtime::Cpu,
            automatic_layers: true,
            catalog_model: None,
            trusted_manual: None,
            threads: hardware.recommended_threads() as u32,
        }
    }

    pub fn summary(&self) -> String {
        format!("Runtime: {} | executable: {} | GGUF: {} | context: {} | GPU layers: {} | CPU threads: {}",
            self.runtime.label(), self.binary.display(),
            self.model.as_ref().map_or_else(|| "not selected".into(), |p| p.display().to_string()),
            self.profile.context, self.profile.gpu_layers, self.threads)
    }

    pub fn set_context(&mut self, value: &str) -> Result<(), String> {
        self.profile.context = value.parse::<u32>().ok().filter(|&n| valid_context(n))
            .ok_or("Context must be 1024–32768.")?;
        Ok(())
    }
    pub fn set_layers(&mut self, value: &str) -> Result<(), String> {
        self.profile.gpu_layers = value.parse::<u32>().ok().filter(|&n| valid_layers(n))
            .ok_or("GPU layers must be 0–999; 0 is CPU.")?;
        self.automatic_layers = false;
        Ok(())
    }

    pub fn trust_selected_runtime(&mut self) -> Result<(), String> {
        if matches!(self.runtime, Runtime::Cpu | Runtime::Auto) {
            return Err("Select a trusted manual runtime before using /runtime trust.".into());
        }
        let binary = validate_runtime(&self.binary)?;
        if catalog_root(&self.binary).or_else(|| catalog_root(&binary)).is_some() {
            return Err("Catalog Vulkan requires the pinned archive and a valid manifest. Reinstall it or select a manual runtime outside the catalog directory.".into());
        }
        self.trusted_manual = Some(binary);
        Ok(())
    }

    pub fn clear_runtime_trust(&mut self) { self.trusted_manual = None; }

    fn validate_model(&self) -> Result<PathBuf, String> {
        let model = self.model.as_ref().ok_or("Select a model with /setup use, /setup use PATH, or /engine gguf PATH.")?;
        let model = fs::canonicalize(model).map_err(|e| format!("Model unavailable: {e}"))?;
        validate_gguf(&model)?;
        Ok(model)
    }
}

fn catalog_root(path: &Path) -> Option<PathBuf> {
    let parent = path.parent()?.canonicalize().ok()?;
    let slot = Runtime::Vulkan.bundled_path(&package_root());
    let reserved = slot.parent().and_then(|folder| folder.canonicalize().ok());
    if reserved.as_ref() == Some(&parent) || runtime_install::has_install_record(&parent) { Some(parent) } else { None }
}

fn authorized_runtime(config: &Config, path: &Path, cpu: &Path, cancel: &AtomicBool) -> Result<PathBuf, String> {
    let binary = validate_runtime(path)?;
    if let Some(root) = catalog_root(path).or_else(|| catalog_root(&binary)) {
        if binary.parent() != Some(root.as_path()) {
            return Err("Catalog runtime executable resolves outside its verified installation.".into());
        }
        runtime_install::verify_installed(&root, cancel)?;
    } else if !manual_or_bundled_allowed(&binary, packaged_cpu(cpu).as_deref(), config.trusted_manual.as_deref()) {
        return Err("Manual runtime requires explicit trust. Select it, then use /runtime trust for this session.".into());
    }
    Ok(binary)
}

fn packaged_cpu(path: &Path) -> Option<PathBuf> {
    let root = path.parent()?.parent()?.canonicalize().ok()?;
    let expected = Runtime::Cpu.bundled_path(&root);
    let actual = validate_runtime(&expected).ok()?;
    // Do not implicitly trust a package slot redirected through a link.
    (actual == expected).then_some(actual)
}

fn manual_or_bundled_allowed(binary: &Path, cpu: Option<&Path>, trusted: Option<&Path>) -> bool {
    cpu == Some(binary) || trusted == Some(binary)
}

fn validate_runtime(path: &Path) -> Result<PathBuf, String> {
    let binary = fs::canonicalize(path).map_err(|e| format!("Engine executable unavailable: {e}"))?;
    let expected = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
    if !binary.is_file() || !binary.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(expected)) {
        return Err(format!("Choose a trusted {expected} executable."));
    }
    Ok(binary)
}

pub(crate) fn valid_context(value: u32) -> bool { (1024..=32768).contains(&value) }

pub(crate) fn valid_layers(value: u32) -> bool { value <= 999 }

fn validate_gguf(path: &Path) -> Result<(), String> {
    if !path.is_file() || !path.extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("gguf")) {
        return Err("Choose a local .gguf file.".into());
    }
    let mut file = File::open(path).map_err(|e| format!("Cannot open GGUF: {e}"))?;
    let mut magic = [0; 4];
    file.read_exact(&mut magic).map_err(|e| format!("Cannot read GGUF header: {e}"))?;
    if &magic != b"GGUF" { return Err("File does not have a GGUF header.".into()); }
    Ok(())
}

pub(crate) fn package_root() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn discover_models() -> String {
    let root = package_root().join("models");
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(_) => return format!("No readable model folder at {}. Use /setup use PATH for a catalog file in a previous package, or /engine gguf PATH for a trusted model.", root.display()),
    };
    let mut models = Vec::new();
    for entry in entries.take(500).flatten() {
        if entry.file_type().is_ok_and(|t| t.is_file()) &&
            entry.path().extension().and_then(|s| s.to_str()).is_some_and(|s| s.eq_ignore_ascii_case("gguf")) {
            models.push(entry.file_name().to_string_lossy().into_owned());
        }
        if models.len() >= 50 { break; }
    }
    models.sort();
    format!("{}: {}. Use /setup use for the catalog file or /engine gguf PATH for a trusted model.",
        root.display(), if models.is_empty() { "no GGUF files".into() } else { models.join(", ") })
}

pub fn input_path(value: &str) -> PathBuf {
    let value = value.trim();
    PathBuf::from(value.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(value))
}

#[derive(Clone, PartialEq, Eq)]
pub struct Connection {
    pub port: u16,
    pub api_key: Arc<str>,
}

#[derive(PartialEq, Eq)]
enum State { Stopped, Starting, Ready(Connection), Stopping, Failed }

enum Event { Ready(Connection, Duration, String, Option<GpuMemory>), Diagnostic(String), End(Result<(), String>) }

struct Task {
    cancel: Arc<AtomicBool>,
    rx: Receiver<Event>,
    worker: Option<JoinHandle<()>>,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

pub struct Manager {
    pub config: Config,
    state: State,
    task: Option<Task>,
    started: Option<Instant>,
    active_runtime: Option<String>,
    model_loading: Option<Duration>,
    gpu_memory: Option<GpuMemory>,
}

impl Manager {
    pub fn new() -> Self {
        Self { config: Config::new(), state: State::Stopped, task: None, started: None, active_runtime: None, model_loading: None, gpu_memory: None }
    }

    pub fn running(&self) -> bool { self.task.is_some() }
    pub fn starting(&self) -> bool { self.state == State::Starting }
    pub fn connection(&self) -> Option<Connection> {
        if let State::Ready(connection) = &self.state { Some(connection.clone()) } else { None }
    }

    pub fn active_runtime(&self) -> Option<&str> { self.active_runtime.as_deref() }
    pub fn model_loading(&self) -> Option<Duration> { self.model_loading }
    pub fn gpu_memory(&self) -> Option<GpuMemory> { self.gpu_memory }

    pub fn status(&self) -> String {
        match &self.state {
            State::Stopped => "Managed engine stopped".into(),
            State::Starting => format!("Loading local model · {}s", self.started.map_or(0, |s| s.elapsed().as_secs())),
            State::Ready(connection) => format!("Managed engine ready · 127.0.0.1:{} · {}", connection.port,
                self.active_runtime().unwrap_or("runtime unverified")),
            State::Stopping => "Stopping managed engine".into(),
            State::Failed => "Managed engine failed · see transcript".into(),
        }
    }

    pub fn start(&mut self) -> Result<(), String> {
        if self.running() { return Err("Stop the current managed engine first.".into()); }
        let config = self.config.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (tx, rx) = mpsc::channel();
        let worker = thread::Builder::new().name("riku-engine".into()).spawn(move || {
            let result = run_engine(config, &flag, &tx);
            let _ = tx.send(Event::End(result));
        }).map_err(|e| format!("Cannot start engine worker: {e}"))?;
        self.task = Some(Task { cancel, rx, worker: Some(worker) });
        self.state = State::Starting;
        self.started = Some(Instant::now());
        Ok(())
    }

    pub fn stop(&mut self) -> bool {
        if let Some(task) = &self.task {
            task.cancel.store(true, Ordering::Relaxed);
            self.state = State::Stopping;
            self.active_runtime = None;
            self.model_loading = None;
            self.gpu_memory = None;
            true
        } else { false }
    }

    pub fn tick(&mut self) -> Option<Result<String, String>> {
        let task = self.task.as_ref()?;
        match task.rx.try_recv() {
            Ok(Event::Ready(connection, elapsed, runtime, gpu_memory)) if self.state == State::Starting => {
                let port = connection.port;
                self.state = State::Ready(connection);
                self.active_runtime = Some(runtime.clone());
                self.model_loading = Some(elapsed);
                self.gpu_memory = gpu_memory;
                Some(Ok(format!("Model loaded in {:.1}s. Authenticated local server ready on 127.0.0.1:{port}. {runtime}.", elapsed.as_secs_f32())))
            }
            Ok(Event::Ready(..)) | Err(TryRecvError::Empty) => None,
            Ok(Event::Diagnostic(message)) => Some(Ok(message)),
            Ok(Event::End(result)) => {
                self.task.take();
                self.active_runtime = None;
                self.model_loading = None;
                self.gpu_memory = None;
                self.state = if result.is_ok() { State::Stopped } else { State::Failed };
                Some(result.map(|_| "Managed engine stopped.".into()))
            }
            Err(TryRecvError::Disconnected) => {
                self.task.take();
                self.active_runtime = None;
                self.model_loading = None;
                self.gpu_memory = None;
                self.state = State::Failed;
                Some(Err("Engine worker ended unexpectedly.".into()))
            }
        }
    }
}

struct OwnedChild(Child);
impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run_engine(config: Config, cancel: &AtomicBool, tx: &mpsc::Sender<Event>) -> Result<(), String> {
    let model = config.validate_model()?;
    if cancel.load(Ordering::Relaxed) { return Ok(()); }
    let cpu_path = Runtime::Cpu.bundled_path(&package_root());
    let choice = prepare_runtime(&config, &cpu_path, cancel);
    if cancel.load(Ordering::Relaxed) { return Ok(()); }
    let plan = choice?;
    let mut attempt = AttemptState { ready: false, reaped: true };
    let result = run_attempt(&config, &model, &plan, cancel, tx, &mut attempt);
    match result {
        Err(error) if may_retry_cpu(plan.device.is_some(), &attempt, cancel) => {
            // run_attempt has returned: its owned child was killed/reaped and
            // its Windows Job Object handle closed before a second process starts.
            let fallback = cpu_fallback(&cpu_path, format!("Accelerated startup failed: {error}"))?;
            if cancel.load(Ordering::Relaxed) { return Ok(()); }
            run_attempt(&config, &model, &fallback, cancel, tx, &mut attempt)
        }
        other => other,
    }
}

struct AttemptState {
    ready: bool,
    reaped: bool,
}

struct AttemptChild<'a>(Child, &'a mut bool);

impl Drop for AttemptChild<'_> {
    fn drop(&mut self) {
        let _ = self.0.kill();
        *self.1 = self.0.wait().is_ok();
    }
}

fn may_retry_cpu(accelerated: bool, attempt: &AttemptState, cancel: &AtomicBool) -> bool {
    accelerated && !attempt.ready && attempt.reaped && !cancel.load(Ordering::Relaxed)
}

struct LaunchPlan {
    binary: PathBuf,
    device: Option<Device>,
    layers: u32,
    diagnostic: Option<String>,
    gpu_memory: Option<GpuMemory>,
}

fn run_attempt(config: &Config, model: &Path, plan: &LaunchPlan, cancel: &AtomicBool, tx: &mpsc::Sender<Event>, attempt: &mut AttemptState) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { return Ok(()); }
    let cpu = Runtime::Cpu.bundled_path(&package_root());
    let binary = authorized_runtime(config, &plan.binary, &cpu, cancel)?;
    let device = plan.device.as_ref();
    if let Some(reason) = &plan.diagnostic {
        let _ = tx.send(Event::Diagnostic(format!("{reason} Using bundled CPU for this launch. GPU preferences are unchanged.")));
    }
    if let Some(device) = device {
        let model_bytes = fs::metadata(model).map_err(|e| format!("Cannot read model size: {e}"))?.len();
        let headroom_mib = model_bytes.div_ceil(1_048_576).saturating_add(2048);
        let memory = device.free_mib.map_or_else(|| "free memory unknown".into(), |mib| format!("{mib} MiB reported free"));
        let caution = if device.free_mib.is_none_or(|mib| mib < headroom_mib) {
            " Full offload may not fit with a 2 GiB reserve."
        } else { "" };
        let source = if config.automatic_layers { "Recommended" } else { "Requested" };
        let _ = tx.send(Event::Diagnostic(format!(
            "{} validated {} ({memory}). {source} {} GPU layers.{caution}",
            device.family.label(), device.id, plan.layers,
        )));
    }

    #[cfg(windows)]
    let job = {
        let job = EngineJob::new().map_err(|e| format!("Cannot create Windows engine job: {e}"))?;
        if !runtime_preflight(&binary, cancel, &job)? {
            return Ok(());
        }
        job
    };

    // Reserve a free loopback port, then release it immediately before spawn.
    // A small bind race remains; this is not an authentication boundary.
    let reservation = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| format!("Cannot reserve local port: {e}"))?;
    let port = reservation.local_addr().map_err(|e| e.to_string())?.port();
    let api_key = new_api_key().map_err(|error| format!("Cannot generate a local engine API key: {error}"))?;
    let mut command = Command::new(&binary);
    command.env("LLAMA_API_KEY", api_key.as_ref()).env_remove("LLAMA_ARG_API_KEY_FILE");
    command.arg("-m").arg(model)
        .args(["--host", "127.0.0.1", "--port", &port.to_string(),
            "--alias", "local", "--ctx-size", &config.profile.context.to_string(),
            "--n-gpu-layers", &plan.layers.to_string(), "--threads", &config.threads.to_string(), "--parallel", "1"])
        .stdin(Stdio::null()).stdout(Stdio::null());
    if let Some(device) = device {
        command.args(["--device", &device.id]).stderr(Stdio::piped());
    } else {
        command.env_remove("LLAMA_ARG_DEVICE").stderr(Stdio::null());
        if config.runtime != Runtime::Custom || plan.diagnostic.is_some() {
            command.args(["--device", "none"]);
        }
    }
    if let Some(parent) = binary.parent() { command.current_dir(parent); }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    if cancel.load(Ordering::Relaxed) { return Ok(()); }
    drop(reservation);
    let child = command.spawn().map_err(|e| format!("Cannot start llama-server: {e}"))?;
    attempt.reaped = false;
    let mut child = AttemptChild(child, &mut attempt.reaped);
    #[cfg(windows)]
    if let Err(error) = job.attach(&child.0) {
        if let Some(status) = child.0.try_wait().map_err(|e| format!("Cannot check engine process: {e}"))? {
            return Err(engine_exit_message(status, false));
        }
        return Err(format!("Cannot attach llama-server to the Windows engine job: {error}"));
    }
    let offload_report = child.0.stderr.take().map(read_offload_report);
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) { return Ok(()); }
        if let Some(status) = child.0.try_wait().map_err(|e| format!("Cannot check engine process: {e}"))? {
            return Err(engine_exit_message(status, attempt.ready));
        }
        if !attempt.ready {
            let remaining = START_TIMEOUT.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(format!(
                    "llama-server did not become ready on 127.0.0.1:{port} within {} seconds. Check model compatibility, available memory and the context size ({}).",
                    START_TIMEOUT.as_secs(), config.profile.context
                ));
            }
            if engine_ready(port, &api_key, remaining.min(PROBE_TIMEOUT))? {
                if let Some(status) = child.0.try_wait().map_err(|e| format!("Cannot check engine process: {e}"))? {
                    return Err(engine_exit_message(status, false));
                }
                attempt.ready = true;
                let elapsed = started.elapsed();
                let layers = offload_report.as_ref().and_then(|report| report.recv_timeout(Duration::from_millis(75)).ok());
                let runtime = runtime::active_label(device, layers);
                if tx.send(Event::Ready(Connection { port, api_key: api_key.clone() }, elapsed, runtime, plan.gpu_memory)).is_err() { return Ok(()); }
            }
        }
        let wait = if attempt.ready {
            POLL_INTERVAL
        } else {
            POLL_INTERVAL.min(START_TIMEOUT.saturating_sub(started.elapsed()))
        };
        thread::sleep(wait);
    }
}

fn prepare_runtime(config: &Config, cpu_path: &Path, cancel: &AtomicBool) -> Result<LaunchPlan, String> {
    if config.runtime == Runtime::Auto {
        if !config.automatic_layers && config.profile.gpu_layers == 0 {
            return cpu_fallback(cpu_path, "Manual CPU-only preference selected.".into());
        }
        let root = package_root();
        let canonical_root = root.canonicalize().map_err(|error| format!("Cannot locate packaged runtimes: {error}"))?;
        let hardware = Hardware::detect();
        let adapters = crate::hardware::detected_adapters();
        let order = if adapters.iter().any(|adapter| adapter.vendor_id == 0x10de) {
            [Runtime::Cuda, Runtime::Vulkan]
        } else { [Runtime::Vulkan, Runtime::Cuda] };
        let mut verified_memory = None;
        for family in order {
            if cancel.load(Ordering::Relaxed) { return Err("Engine startup cancelled.".into()); }
            let candidate = family.bundled_path(&canonical_root);
            let binary = match authorized_runtime(config, &candidate, cpu_path, cancel) {
                Ok(binary) => binary,
                Err(_) => continue,
            };
            if binary != candidate { continue; } // Auto only trusts the canonical package slot.
            let Ok(device) = probe_devices(&binary, family, cancel) else { continue; };
            let gpu_memory = runtime::usable_gpu_memory(&device, &adapters);
            if let Some(memory) = gpu_memory {
                verified_memory = match (verified_memory, memory) {
                    (Some(GpuMemory::Dedicated(previous)), GpuMemory::Dedicated(current)) => Some(GpuMemory::Dedicated(previous.max(current))),
                    (Some(previous @ GpuMemory::Dedicated(_)), GpuMemory::Uma(_)) => Some(previous),
                    _ => Some(memory),
                };
            }
            let layers = if config.automatic_layers {
                runtime::recommended_layers(gpu_memory, hardware.available_ram, config.catalog_model, config.profile.context)
            } else { config.profile.gpu_layers };
            if layers > 0 {
                return Ok(LaunchPlan { binary, device: Some(device), layers, diagnostic: None, gpu_memory });
            }
        }
        let mut plan = cpu_fallback(cpu_path, "Auto found no trusted compatible runtime with enough verified memory and model metadata for offload.".into())?;
        plan.gpu_memory = verified_memory;
        return Ok(plan);
    }
    if config.runtime.should_probe(if config.automatic_layers { 1 } else { config.profile.gpu_layers }) {
        let accelerated = authorized_runtime(config, &config.binary, cpu_path, cancel).and_then(|binary| {
            probe_devices(&binary, config.runtime, cancel).map(|device| (binary, device))
        });
        match accelerated {
            Ok((binary, device)) => {
                let gpu_memory = runtime::usable_gpu_memory(&device, &crate::hardware::detected_adapters());
                let layers = if config.automatic_layers {
                    runtime::recommended_layers(gpu_memory, Hardware::detect().available_ram, config.catalog_model, config.profile.context)
                } else { config.profile.gpu_layers };
                if layers == 0 {
                    let mut plan = cpu_fallback(cpu_path, "No automatic offload fits the verified device and model metadata.".into())?;
                    plan.gpu_memory = gpu_memory;
                    return Ok(plan);
                }
                return Ok(LaunchPlan { binary, device: Some(device), layers, diagnostic: None, gpu_memory });
            }
            Err(error) if !cancel.load(Ordering::Relaxed) => return cpu_fallback(cpu_path, error),
            Err(error) => return Err(error),
        }
    }
    if matches!(config.runtime, Runtime::Cuda | Runtime::Vulkan | Runtime::Hip) {
        return cpu_fallback(cpu_path, "GPU layers are set to zero.".into());
    }
    Ok(LaunchPlan { binary: authorized_runtime(config, &config.binary, cpu_path, cancel)?, device: None, layers: 0, diagnostic: None, gpu_memory: None })
}

fn cpu_fallback(cpu_path: &Path, reason: String) -> Result<LaunchPlan, String> {
    let binary = validate_runtime(cpu_path).map_err(|error| format!("{reason} Bundled CPU fallback unavailable: {error}"))?;
    Ok(LaunchPlan { binary, device: None, layers: 0, diagnostic: Some(reason), gpu_memory: None })
}

fn probe_devices(binary: &Path, requested: Runtime, cancel: &AtomicBool) -> Result<Device, String> {
    const OUTPUT_LIMIT: u64 = 32 * 1024;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut command = Command::new(binary);
    command.arg("--list-devices")
        .env_remove("LLAMA_API_KEY").env_remove("LLAMA_ARG_API_KEY_FILE").env_remove("LLAMA_ARG_DEVICE")
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    if let Some(parent) = binary.parent() { command.current_dir(parent); }
    #[cfg(windows)]
    let probe_job = {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
        EngineJob::new().map_err(|e| format!("Cannot create a runtime probe job: {e}"))?
    };
    let mut child = OwnedChild(command.spawn().map_err(|e| format!("Cannot launch device probe: {e}"))?);
    #[cfg(windows)]
    if let Err(error) = probe_job.attach(&child.0)
        && child.0.try_wait().map_err(|e| e.to_string())?.is_none()
    {
        return Err(format!("Cannot attach device probe to Windows job: {error}"));
    }
    let stdout = child.0.stdout.take().ok_or("Device probe output unavailable.")?;
    let (result_tx, result_rx) = mpsc::channel();
    let _reader = thread::Builder::new().name("riku-device-probe".into()).spawn(move || {
        let mut bytes = Vec::new();
        let result = stdout.take(OUTPUT_LIMIT + 1).read_to_end(&mut bytes);
        let _ = result_tx.send(result.map(|_| bytes));
    }).map_err(|e| e.to_string())?;
    loop {
        if cancel.load(Ordering::Relaxed) { return Err("Engine startup cancelled.".into()); }
        if Instant::now() >= deadline { return Err("llama-server --list-devices timed out.".into()); }
        if let Some(status) = child.0.try_wait().map_err(|e| e.to_string())? {
            if !status.success() { return Err(format!("Device probe failed ({status}).")); }
            let bytes = result_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()).min(Duration::from_millis(100)))
                .map_err(|_| "Device probe output unavailable or incomplete.")?
                .map_err(|e| format!("Cannot read device list: {e}"))?;
            if bytes.len() as u64 > OUTPUT_LIMIT { return Err("Device probe output exceeds its limit.".into()); }
            return runtime::select_device(requested, &String::from_utf8_lossy(&bytes))
                .ok_or_else(|| format!("{} device unavailable in this llama.cpp runtime.", requested.label()));
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn read_offload_report(stderr: std::process::ChildStderr) -> Receiver<u32> {
    use std::io::{BufRead, BufReader};

    let (tx, rx) = mpsc::sync_channel(1);
    // Inspect only a bounded startup prefix. Drain later output without keeping
    // it so pipe back-pressure cannot stall an otherwise healthy server.
    let _reader = thread::spawn(move || {
        let mut reader = BufReader::new(stderr);
        let mut prefix = BufReader::new((&mut reader).take(256 * 1024));
        let mut line = Vec::new();
        while prefix.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            if let Some(count) = runtime::reported_gpu_layers(&String::from_utf8_lossy(&line)) {
                let _ = tx.try_send(count);
                break;
            }
            line.clear();
        }
        drop(prefix);
        drop(tx);
        let _ = std::io::copy(&mut reader, &mut std::io::sink());
    });
    rx
}

fn engine_exit_message(status: ExitStatus, ready: bool) -> String {
    let (phase, default_hint) = if ready {
        ("after becoming ready", "Check available memory and the selected runtime.")
    } else {
        ("before becoming ready", "Check model compatibility, available memory and the selected runtime.")
    };
    #[cfg(windows)]
    let hint = status.code().and_then(windows_exit_hint).unwrap_or(default_hint);
    #[cfg(not(windows))]
    let hint = default_hint;
    format!("llama-server exited {phase} ({status}). {hint}")
}

#[cfg(windows)]
const VC_REDIST: &str = "https://aka.ms/vc14/vc_redist.x64.exe";

#[cfg(windows)]
fn runtime_preflight(binary: &Path, cancel: &AtomicBool, job: &EngineJob) -> Result<bool, String> {
    use std::os::windows::process::CommandExt;

    let mut command = Command::new(binary);
    command.arg("--version")
        .env_remove("LLAMA_API_KEY").env_remove("LLAMA_ARG_API_KEY_FILE")
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped())
        .creation_flags(0x08000000);
    if let Some(parent) = binary.parent() { command.current_dir(parent); }
    let mut child = OwnedChild(command.spawn().map_err(|error| {
        let hint = match error.raw_os_error() {
            Some(126 | 127 | 1114) => format!(" Check runtime DLLs and the Microsoft Visual C++ x64 Redistributable: {VC_REDIST}"),
            Some(193) => " Check that the executable and DLLs match the Windows architecture.".into(),
            _ => String::new(),
        };
        format!("Cannot launch llama-server --version: {error}.{hint}")
    })?);
    let attached = job.attach(&child.0);
    let (diagnostic_tx, diagnostic_rx) = mpsc::channel();
    if let Some(stderr) = child.0.stderr.take() {
        let _reader = thread::Builder::new().name("riku-version-diagnostic".into()).spawn(move || {
            let mut prefix = Vec::new();
            let _ = stderr.take(4096).read_to_end(&mut prefix);
            let _ = diagnostic_tx.send(preflight_dll_hint(&prefix));
        }).map_err(|e| format!("Cannot read runtime preflight diagnostics: {e}"))?;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if cancel.load(Ordering::Relaxed) { return Ok(false); }
        if let Some(status) = child.0.try_wait().map_err(|e| format!("Cannot check llama-server --version: {e}"))? {
            let result = preflight_status(status);
            if let Err(message) = &result
                && let Ok(Some(dll)) = diagnostic_rx.recv_timeout(Duration::from_millis(50))
            {
                return Err(format!("{message} The runtime mentioned {dll}. See the Microsoft Visual C++ x64 Redistributable: {VC_REDIST}"));
            }
            return result;
        }
        if let Err(error) = &attached {
            return Err(format!("Cannot attach llama-server --version to the Windows engine job: {error}"));
        }
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("llama-server --version timed out before loading a model. Check the selected runtime.".into());
        }
        thread::sleep(remaining.min(Duration::from_millis(50)));
    }
}

#[cfg(windows)]
fn preflight_dll_hint(stderr: &[u8]) -> Option<&'static str> {
    let text = String::from_utf8_lossy(stderr).to_ascii_lowercase();
    // Only a known DLL name can leave this classifier. Never display raw stderr.
    ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll"]
        .into_iter().find(|name| text.contains(*name))
}

#[cfg(windows)]
fn preflight_status(status: ExitStatus) -> Result<bool, String> {
    if status.success() {
        Ok(true)
    } else {
        Err(format!("Runtime preflight failed before loading a model. {}", engine_exit_message(status, false)))
    }
}

#[cfg(windows)]
fn windows_exit_hint(code: i32) -> Option<&'static str> {
    match code as u32 {
        0xC000_0005 => Some("Windows reported an access violation. An incompatible Visual C++ runtime is one possible cause. Check Windows Event Viewer and the Microsoft Visual C++ x64 Redistributable: https://aka.ms/vc14/vc_redist.x64.exe"),
        0xC000_0135 => Some("Windows could not find a required DLL. Check the complete runtime and the Microsoft Visual C++ x64 Redistributable: https://aka.ms/vc14/vc_redist.x64.exe"),
        0xC000_007B => Some("Windows could not load the executable or a DLL. Check that the runtime files match the Windows architecture."),
        0xC000_0139 => Some("Windows could not find a DLL entry point. Check that all runtime files come from the same release."),
        0xC000_001D => Some("The runtime hit an illegal CPU instruction. Check the build's CPU instruction-set requirements."),
        _ => None,
    }
}

fn new_api_key() -> std::io::Result<Arc<str>> {
    let mut bytes = [0u8; 32];
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{
            BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
        };
        // SAFETY: the system RNG needs no provider handle and the buffer is writable.
        let status = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status != 0 {
            return Err(std::io::Error::other(format!("Windows RNG status 0x{:08X}", status as u32)));
        }
    }
    #[cfg(not(windows))]
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;

    use std::fmt::Write as _;
    let mut key = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(key, "{byte:02x}");
    }
    Ok(key.into())
}

fn engine_ready(port: u16, api_key: &str, timeout: Duration) -> Result<bool, String> {
    let deadline = Instant::now() + timeout;
    if probe_status(port, "/health", None, deadline) != Some(200) {
        return Ok(false);
    }
    match probe_status(port, "/v1/models", None, deadline) {
        Some(401) => {}
        None => return Ok(false),
        Some(status) => return Err(format!(
            "llama-server did not enforce authentication (unauthenticated model list returned HTTP {status}, expected 401). Use the bundled build or a compatible runtime."
        )),
    }
    match probe_status(port, "/v1/models", Some(api_key), deadline) {
        Some(200) => Ok(true),
        None => Ok(false),
        Some(status) => Err(format!(
            "llama-server did not accept authenticated requests (model list returned HTTP {status}). Use the bundled build or a compatible runtime."
        )),
    }
}

fn probe_status(port: u16, path: &str, api_key: Option<&str>, deadline: Instant) -> Option<u16> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let timeout = deadline.saturating_duration_since(Instant::now());
    if timeout.is_zero() { return None; }
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() { return None; }
    stream.set_write_timeout(Some(remaining)).ok()?;
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n");
    if let Some(key) = api_key {
        request.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    read_http_status(&mut stream, deadline)
}

fn read_http_status(stream: &mut TcpStream, deadline: Instant) -> Option<u16> {
    let mut line = [0; 256];
    let mut used = 0;
    while used < line.len() {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { return None; }
        stream.set_read_timeout(Some(remaining)).ok()?;
        let count = stream.read(&mut line[used..]).ok()?;
        if count == 0 || Instant::now() >= deadline { return None; }
        if let Some(newline) = line[used..used + count].iter().position(|&byte| byte == b'\n') {
            return http_status(&String::from_utf8_lossy(&line[..used + newline + 1]));
        }
        used += count;
    }
    None
}

fn http_status(line: &str) -> Option<u16> {
    let mut parts = line.split_whitespace();
    if !matches!(parts.next(), Some("HTTP/1.0" | "HTTP/1.1")) { return None; }
    let status = parts.next()?;
    if status.len() != 3 || !status.bytes().all(|byte| byte.is_ascii_digit()) { return None; }
    status.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    #[cfg(windows)]
    #[test]
    fn engine_exit_diagnostics_report_phase_and_windows_loader_errors() {
        use std::os::windows::process::ExitStatusExt;

        let access_violation = preflight_status(ExitStatus::from_raw(0xC000_0005)).unwrap_err();
        assert!(access_violation.contains("before loading a model"));
        assert!(access_violation.contains("one possible cause"));
        assert!(access_violation.contains(VC_REDIST));
        assert_eq!(preflight_status(ExitStatus::from_raw(0)), Ok(true));
        assert_eq!(preflight_dll_hint(b"MSVCP140.dll failed; secret-key-123"), Some("msvcp140.dll"));
        assert_eq!(preflight_dll_hint(b"secret-key-123"), None);

        let missing_dll = engine_exit_message(ExitStatus::from_raw(0xC000_0135), false);
        assert!(missing_dll.contains("before becoming ready"));
        assert!(missing_dll.contains("could not find a required DLL"));

        let unexpected = engine_exit_message(ExitStatus::from_raw(1), true);
        assert!(unexpected.contains("after becoming ready"));
        assert!(unexpected.contains("available memory"));
    }

    #[test]
    fn profile_values_are_bounded() {
        let mut config = Config::new();
        assert!(config.set_context("32769").is_err());
        assert!(config.set_context("4096").is_ok());
        assert!(config.set_layers("-1").is_err());
        assert!(config.set_layers("999").is_ok());
        assert_eq!(config.profile.context, 4096);
    }

    #[test]
    fn quoted_path_preserves_spaces() {
        assert_eq!(input_path("\"some folder/model.gguf\""), PathBuf::from("some folder/model.gguf"));
    }

    #[test]
    fn parses_only_http_status_lines() {
        assert_eq!(http_status("HTTP/1.1 200 OK\r\n"), Some(200));
        assert_eq!(http_status("HTTP/1.1 503 Service Unavailable\r\n"), Some(503));
        assert_eq!(http_status("garbage 200 OK"), None);
    }

    #[test]
    fn local_health_fixture() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let worker = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reader = BufReader::new(&mut stream);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("GET /health "));
            loop {
                line.clear();
                if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" { break; }
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").unwrap();
        });
        assert_eq!(probe_status(port, "/health", None, Instant::now() + Duration::from_secs(2)), Some(200));
        worker.join().unwrap();
    }

    #[test]
    fn managed_readiness_requires_authentication() {
        for enforce_auth in [true, false] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            listener.set_nonblocking(true).unwrap();
            let worker = thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(2);
                let requests = if enforce_auth { 3 } else { 2 };
                for index in 0..requests {
                    let mut stream = loop {
                        match listener.accept() {
                            Ok((stream, _)) => break stream,
                            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock
                                && Instant::now() < deadline =>
                            {
                                thread::sleep(Duration::from_millis(5));
                            }
                            Err(error) => panic!("Fixture could not accept local probe: {error}"),
                        }
                    };
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                    let mut request = String::new();
                    let mut reader = BufReader::new(&mut stream);
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                        request.push_str(&line);
                    }
                    assert!(request.starts_with(if index == 0 { "GET /health " } else { "GET /v1/models " }));
                    assert_eq!(request.contains("Authorization: Bearer fixture-key\r\n"), index == 2);
                    let status = if enforce_auth && index == 1 { "401 Unauthorized" } else { "200 OK" };
                    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n").unwrap();
                }
            });
            let result = engine_ready(port, "fixture-key", Duration::from_secs(2));
            worker.join().unwrap();
            if enforce_auth {
                assert_eq!(result, Ok(true));
            } else {
                assert!(result.unwrap_err().contains("expected 401"));
            }
        }
    }

    #[test]
    fn health_status_rejects_response_after_deadline() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (mut server, _) = listener.accept().unwrap();
        server.write_all(b"HTTP/1.1 200 OK\r\n").unwrap();

        assert_eq!(read_http_status(&mut client, Instant::now()), None);
        assert_eq!(read_http_status(&mut client, Instant::now() + Duration::from_secs(2)), Some(200));
    }

    #[test]
    fn unavailable_accelerated_runtime_uses_validated_cpu_without_changing_override() {
        let root = crate::settings::TestRoot::new();
        let fallback = Runtime::Cpu.bundled_path(&root.0);
        fs::create_dir(fallback.parent().unwrap()).unwrap();
        fs::write(&fallback, b"test runtime path only").unwrap();
        let mut config = Config::new();
        config.runtime = Runtime::Cuda;
        config.binary = Runtime::Cuda.bundled_path(&root.0);
        config.profile.gpu_layers = 20;
        config.automatic_layers = false;
        let cancel = AtomicBool::new(false);
        let plan = prepare_runtime(&config, &fallback, &cancel).unwrap();
        assert_eq!(plan.binary, fallback.canonicalize().unwrap());
        assert!(plan.device.is_none() && plan.diagnostic.is_some());
        assert_eq!(plan.layers, 0);
        assert_eq!(config.profile.gpu_layers, 20);
    }

    #[test]
    fn executable_name_and_location_do_not_grant_manual_trust() {
        let manual = Path::new("manual/llama-server.exe");
        let cpu = Path::new("engine/llama-server.exe");
        assert!(!manual_or_bundled_allowed(manual, Some(cpu), None));
        assert!(!manual_or_bundled_allowed(manual, Some(cpu), Some(Path::new("elsewhere/llama-server.exe"))));
        assert!(manual_or_bundled_allowed(manual, Some(cpu), Some(manual)));
        assert!(manual_or_bundled_allowed(cpu, Some(cpu), None));
    }

    #[test]
    fn retry_only_applies_to_a_failed_accelerated_start_without_cancellation() {
        let cancel = AtomicBool::new(false);
        let mut attempt = AttemptState { ready: false, reaped: true };
        assert!(may_retry_cpu(true, &attempt, &cancel));
        assert!(!may_retry_cpu(false, &attempt, &cancel));
        attempt.reaped = false;
        assert!(!may_retry_cpu(true, &attempt, &cancel));
        attempt.reaped = true;
        attempt.ready = true;
        assert!(!may_retry_cpu(true, &attempt, &cancel));
        attempt.ready = false;
        cancel.store(true, Ordering::Relaxed);
        assert!(!may_retry_cpu(true, &attempt, &cancel));
    }

    #[test]
    fn invalid_engine_path_is_reported_without_launch() {
        let mut manager = Manager::new();
        manager.config.binary = PathBuf::from("missing-riku-test-engine/llama-server.exe");
        assert!(validate_runtime(&manager.config.binary).is_err());
        assert!(!manager.running());
        assert!(manager.connection().is_none());
    }
}
