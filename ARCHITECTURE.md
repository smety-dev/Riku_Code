# Architecture map — private v0.1.0 preview

Use this map to navigate directly to the relevant source. It describes the baseline after PR #8; inspect the latest checkout for subsequent changes. It is not an instruction to read every module.

| File | Responsibility / entry points |
| --- | --- |
| Cargo.toml / Cargo.lock | Rust 2024, crossterm 0.29, ratatui 0.30.2, serde_json 1.0.145, sha2 0.10.9, unicode-width, windows-sys 0.61.2 for Windows APIs. Prefer existing dependencies. |
| src/main.rs | Terminal initialization/restoration, bracketed paste, event loop, App::new, tick and ui::render; 100 ms poll. |
| src/app.rs | Application state and command dispatch (submit, engine_command, set_backend, set_reasoning); active inference/download; keyboard cancellation; bounded conversation; transcript and completion status. Start here for commands/settings. |
| src/ui.rs | Ratatui layout, transcript/status rendering. Preserve visual identity. |
| src/mascot.rs | Original fox visual assets/animation. |
| src/engine.rs | Config, Manager, State/Event, OwnedChild, run_engine, runtime_preflight, engine_ready, probe_status, validate_gguf, package_root, discover_models. Managed engine startup/stop and authentication. |
| src/engine_job.rs | Windows job ownership and kill-on-close cleanup; child-fixture regression test. |
| src/hardware.rs, src/windows_hardware.rs | Memory and CPU topology snapshot, background DXGI and Direct3D 12 adapter inventory, separate shared/dedicated memory and conservative CPU recommendations. |
| src/runtime_install.rs, src/extract_runtime.ps1 | Explicit Windows x64 catalog install: bounded HTTPS download, pinned size/digest, constrained ZIP extraction and same-volume no-replace publication. The retained pinned ZIP authenticates the installed manifest and file tree before runtime use. |
| src/runtime.rs | Supported local runtime families, package candidates, strict native device list parsing and runtime-reported model layer offload. |
| src/catalog.rs | Typed model metadata, size estimates, transfer bounds, license, source and pinned URL/digest. |
| src/inference.rs | Backend, ReasoningMode, Request::body, Job, Update, decode, stream, curl_path; SSE/native and Ollama NDJSON decoding, bounded transport and cancellation. PR #8 added TokenMetrics and usage parsing. |
| src/setup.rs | Fixed GGUF catalog, shared local verification and download workers, size and SHA-256 checks, temporary directories and non-overwriting hard-link publication. |
| src/settings.rs | Versioned portable preferences, bounded validation, relative and absolute model paths, same-directory file replacement. |
| .github/workflows/ | Windows CI always reports `test-build` and skips Cargo for Markdown-only changes. Windows Portable Preview builds release and packages artifacts on manual dispatch. |
| README.md / THIRD_PARTY.md | User instructions, compatibility, pinned runtime/model and license/hash provenance. |

## Data flow

User input -> App command dispatch -> Request -> inference worker -> local curl -> backend -> decoded Update channel -> App::tick -> UI/transcript. The active turn collects final text and reasoning separately. Only successful nonempty final answers enter bounded conversational history. Esc signals cancellation. Do not block the UI thread on network, hashing, model loading or unbounded I/O.

Managed engine: Config -> validate model and selected runtime -> probe local GPU devices when requested -> CPU fallback if the device plan fails -> model-free version preflight -> reserve/release local port -> spawn owned llama-server -> attach Windows job -> health + unauthorized/authenticated model-list probes -> Connection (port, private launch key) -> inference. Closing/stopping the owned job must not terminate unrelated servers. Authentication is local HTTP, not TLS or a same-user security sandbox.

Download: explicit /setup download ID -> worker -> fixed HTTPS URL -> temporary file -> size/magic/SHA-256 checks -> non-overwriting publication -> selected model. Existing catalog files are verified before selection. A persisted ID selects the correct digest and older catalog selections default to the original Qwen.

## Known integration contracts

- Bundled llama.cpp b10897, upstream sources at https://github.com/ggml-org/llama.cpp/tree/b10897.
- Managed requests use chat_template_kwargs.enable_thinking (boolean), reasoning_budget_tokens when enabled; verified upstream in tools/server/server-common.cpp. Do not confuse startup CLI flags with request fields.
- Native streaming uses choices[0].delta.content / reasoning_content and finish_reason, followed by [DONE]. PR #8 added stream_options.include_usage requests a final usage-only chunk; timings.predicted_per_second is backend-provided. See upstream tools/server/server-task.cpp.
- Ollama uses /api/chat, boolean think, message.content/thinking, done/done_reason. Final eval_count and eval_duration (ns) can yield generation rate as implemented in #8. External native requests are not forced to use managed-only options.
- System curl.exe is invoked without shell, proxy, or public endpoint for inference. Managed key and JSON travel through stdin, not command-line arguments. Preserve these properties.
- Engine defaults: context based on available RAM; GPU layers 0. Config currently holds executable, selected optional model and Profile. Paths can contain spaces and Unicode. Portable root is the executable's directory.
- Model identity and exact pinned SHA are in THIRD_PARTY.md and catalog.rs. Do not duplicate or invent catalog hashes.

## Suggested change locations

- Portable preferences: App loads settings on startup and saves only through explicit commands. A restored catalog model path is verified on explicit engine start before the runtime is spawned. Runtime selection and GPU layer mode are saved, but manual runtime trust is session-only.
- Model discovery/selection: engine discovery and setup verification helpers; do not bypass catalog verification just because a file name matches.
- Hardware inventory: hardware.rs or a small platform module, explicit unknown values and no claim that detection equals acceleration.
- Metrics: inference decoding + App active response state; distinguish backend counts from UI wall-clock metrics.
- Future workspace: separate module with path containment and permission policy, not arbitrary shell calls from inference.

## Invariants and validation

Preserve low-memory CPU support, no network for ordinary offline generation, authenticated loopback, responsive TUI, bounded input/output and safe cancellation. Tests are co-located in Rust modules; add small fixture-based regression tests. A Windows CI build does not prove inference, GPU performance or UI experience on physical hardware.

An accelerated attempt owns its process and Job Object. A single CPU retry is eligible only before readiness, after the process is confirmed reaped and provided cancellation has not been requested. Benchmark requests use fixed inference inputs and bypass transcript and turn retention.
