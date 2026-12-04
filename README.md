# Riku Code

A local terminal-first coding and game modding agent in development. Written in Rust.

**Status: private developer preview (v0.1.0).** Interactive terminal, animated pixel fox, basic local streaming chat and commands. Not yet a repository-writing coding agent. The private portable CPU preview bundles a pinned llama.cpp runtime but not model weights. No public release.

## Development

Windows 11 and a modern terminal are the initial target. Install Rust stable with a supported Windows toolchain. Windows CI checks and tests Rust changes with MSVC. Markdown-only changes in the repository root or `docs/` skip Cargo steps while the `test-build` check still reports a result.

```powershell
cargo check --locked
cargo test --locked
cargo run --locked
```

Use only devices where development and execution are authorized. On a managed device where execution is denied, ask IT or test on an authorized personal machine. The Windows Portable Preview artifact is unsigned.

## Portable CPU preview (private)

In GitHub Actions, run **Windows Portable Preview** for the desired branch or tag. Download the private `Riku-Code-v0.1.0-Windows-x64-CPU-portable` artifact, check the inner ZIP against its SHA-256 sidecar, extract it and run `riku-code.exe` on an authorized personal computer. The package contains the pinned CPU runtime, not GGUF weights. In the terminal:

```text
/setup
/models
/setup download qwen3.5-2b
/engine start
Ahoj
```

Follow `/setup` to choose a model. `/models` lists catalog IDs, sizes, sources, licenses and files present in the portable `models` folder. `/models select ID [PATH]` verifies an existing copy offline. `/setup download ID` explicitly downloads that model and verifies an existing local copy in place when available. Allow free disk space for the model plus 512 MiB on a filesystem supporting hard links (e.g. NTFS). Cancellation cleans staging on normal exit. `/setup download` and `/setup use [PATH]` still work for `qwen3.5-4b`. Use `/engine gguf PATH` for a trusted custom model. Start the engine after successful verification. See [THIRD_PARTY.md](THIRD_PARTY.md).

## Portable settings

Use `/settings` to inspect the current values and file location. `/settings save` writes schema version 1 to `riku-settings.json` next to the executable. It saves context size, GPU layers, reasoning mode, transcript visibility, the selected GGUF path and catalog ID, runtime selection and automatic or manual GPU-layer mode. Older catalog settings resolve to Qwen3.5 4B. Copy this file and the `models` folder together when moving or upgrading a preview. Package-owned models use paths relative to the package and external GGUF paths stay absolute. Explicit runtime paths can be saved. Manual runtime trust, backend selection, external model names, API key and conversation state remain session-only. Restoring preferences never starts a runtime. Legacy files with a numeric GPU-layer preference keep it as manual mode.

At startup, Riku reads the settings and checks that the saved model path exists. It stays stopped and reports an unavailable path. A saved catalog model is hashed on a background worker when you explicitly run `/engine start` for the first time in a session. The engine starts only if that check passes. A catalog model selected with `/setup use` or verified with `/setup download` is already checked for that session.

An invalid or unsupported settings file is kept intact and defaults are used. `/settings reset` explicitly replaces the file with defaults and clears the model selection without deleting model files. If the executable folder is read-only, settings still work for the session and a failed save leaves existing settings in place.

## Hardware and managed runtimes

`/hardware` scans the hardware in the background. On Windows it reports CPU identity and topology, available and total RAM, DXGI adapters and their dedicated video memory and shared system-memory limit. Direct3D 12 creation and UMA classification are reported when verified. Shared memory is excluded from dedicated capacity recommendations, and reported capacity does not measure free VRAM.

`/engine auto` recommends a CPU context size and generation thread count using available RAM, selected file size where known, and a reserve for the runtime and context. The default is conservative on an 8 GB machine. Override with `/engine ctx N`, `/engine gpu N` and `/engine threads N`. Thread overrides are session-only. `/engine gpu auto` enables model-aware estimates and `/engine gpu N` keeps an explicit override. Fit estimates depend on the model, context, runtime and current memory use.

`/runtime` lists local candidates, the current session selection and the running managed-engine status. The bundled CPU runtime remains the default. For a trusted local llama.cpp build use `/runtime cuda [PATH]`, `/runtime vulkan [PATH]` or `/runtime hip [PATH]`. Without a path, Riku looks for a complete distribution in `engine-cuda`, `engine-vulkan` or `engine-hip`, respectively, beside the executable. Provide the appropriate build and drivers separately. `/runtime packages` shows the pinned Windows x64 Vulkan ZIP. `/runtime install vulkan` explicitly downloads, checks and stages that archive before publishing it to `engine-vulkan`; it keeps existing folders intact. It retains the pinned ZIP and creates a manifest for the executable, bundled DLLs and other installed files. Before probing or launching a catalog runtime, Riku checks the ZIP against the compiled size and SHA-256, derives file hashes from that ZIP and checks the manifest and installed tree. Older Vulkan folders without an installation record must be moved aside and reinstalled. Vulkan still requires an appropriate driver. For a manually provided runtime, select its executable and then run `/runtime trust` after checking its source and adjacent DLLs. Manual Vulkan must be outside the reserved `engine-vulkan` catalog directory. CUDA and HIP are supported as manually provided local builds. For an accelerated launch set a conservative nonzero `/engine gpu N`, then explicitly run `/engine start`. Riku requires the selected runtime's bounded device probe to return a matching device and falls back to the bundled CPU runtime if validation fails. Use `/runtime cpu` to select CPU explicitly. A successful probe establishes device availability. Riku confirms offload only when the runtime reports offloaded layers during model load. `/runtime auto` probes explicitly trusted package slots and selects conservative GPU layers where the reported device uniquely matches a Windows adapter and memory is sufficient. Shared UMA memory requires additional system RAM headroom. Automatic layer counts use the verified catalog model's repeating block count, context and a padded estimate of per-block memory. Custom GGUFs stay on CPU in automatic mode. Model suggestions use system RAM, plus a discrete VRAM estimate only when a trusted runtime probe supplied a matching pre-load snapshot. UMA never adds to system RAM. `/engine gpu N` overrides automatic layers, including 0 for CPU-only. If an accelerated startup fails before readiness, Riku waits for process cleanup and may try the bundled CPU runtime once, unless cancelled. A failure after readiness needs an explicit retry. External llama.cpp and Ollama keep their own runtime settings.

## Local benchmark

On a fresh managed engine, before chatting, use `/benchmark cold`. This disables prompt-cache reuse for that request. The OS filesystem cache is outside Riku's control. Use `/benchmark warm` for a cache-enabled repeat and check the reported cached tokens to see whether reuse occurred. Run it twice if the first warm request seeds the prompt cache. Both modes use the same fixed prompt, Fast reasoning, seed 42, temperature 0 and a 128-token limit, outside chat history. The report includes the prior engine model load duration (excluding verification), time to first output, total response time, runtime/offload and available backend token statistics. Esc cancels. Cross-model or driver comparisons require a controlled test.

## Local chat preview

Use a managed native server or start an existing local server before sending a prompt. No model or runtime is downloaded automatically at startup. The Windows preview uses the system curl.exe, fixed loopback HTTP endpoints, no proxy and JSON request bodies. It does not send prompts to external AI services.

**Ollama:** start Ollama normally with a model already installed. In Riku:

```text
/backend ollama
/model qwen3.5:4b
/think off
Ahoj
```

**Managed native llama.cpp:** obtain a compatible official llama.cpp distribution (including its DLLs) and a licensed GGUF model separately. Select only trusted local files on an authorized machine. In Riku:

```text
/hardware
/engine exe "C:\llama\llama-server.exe"
/engine gguf "C:\models\model.gguf"
/engine auto
/engine start
```

Wait until the authenticated server reports ready, then type a prompt. The managed engine requires a compatible llama.cpp build supporting `LLAMA_API_KEY`. Riku generates a fresh key at each launch and checks that the model-list API rejects unauthenticated requests and accepts authenticated ones. The public health endpoint carries no prompts. The server stays on loopback and uses model alias `local`. The key stays out of command-line arguments and Riku logs. The loopback connection uses HTTP and is intended for a trusted local machine.

`/engine stop` stops Riku's own process. On Windows, Riku also attaches the server to a kill-on-close Job Object immediately after launch. Riku stops the child if attachment fails. Abrupt termination before attachment has a small race window. Riku does not send the prompt if the managed server is not ready. The process is monitored for exit, not continuously health-checked after startup. On Windows, Riku runs a model-free `llama-server --version` preflight with a five-second timeout before the five-minute model startup window. Exit errors include the process status and whether the server reached readiness. Common Windows loader errors include a targeted hint. The preflight inspects up to 4 KiB of stderr for known Visual C++ DLL names and never displays raw stderr. Full server logs are not captured. `/engine ctx N` accepts 1024–32768 and `/engine gpu N` accepts 0–999 (CPU=0); GPU offload requires a compatible runtime and sufficient VRAM. Default recommendations leave model and runtime memory headroom and keep offload disabled. `/models` shows catalog files and up to 50 custom GGUF filenames. Model selection is explicit. See Portable settings for the preferences you can save.

**External llama.cpp:** alternatively start the server manually on loopback, e.g.:

```powershell
.\llama-server.exe -m "C:\models\model.gguf" --host 127.0.0.1 --port 8080
```

In Riku, select /backend native, then /model NAME if the server requires a particular model identifier. Model support, server flags, acceleration and chat templates depend on the model and server build. External llama.cpp uses its server's reasoning settings. Riku sends Ollama's boolean thinking option, which depends on model support. Auto and Fast request thinking off on Ollama. Deep requests thinking on.

Managed llama.cpp defaults to **Auto**. It uses direct answers for greetings and simple requests, a 64-token reasoning budget for recognized programming tasks, and a 256-token budget for recognized complex tasks. **Fast** requests thinking off. **Deep** requests a 256-token reasoning budget. Use `/think auto`, `/think fast` or `/think deep`. The server and chat template must support these settings. `/reasoning show` reveals the retained reasoning transcript and `/reasoning hide` hides it. Display settings do not change generation.

Esc cancels the local request while busy. Server-side cancellation depends on the server. Riku keeps partial final text visible and adds only complete, nonempty answers to the in-memory history, capped at four turns and 12 KB. `/clear` resets it. The 1024 generated-token request limit includes model-generated reasoning and final text. The effective context also has to fit the chat template, system prompt and history. Riku reports a length stop, a reported context error, or an empty final answer when it can distinguish them. Startup and response timings are local wall-clock measurements. First-output and first-answer timings measure receipt by the UI. Managed llama.cpp requests streamed usage totals and reads backend generation timings. Ollama reports final token counts and evaluation duration, which Riku uses to calculate generation tokens per second. External llama.cpp request options are unchanged; any metrics it supplies are read. Output token counts may include reasoning; they are not visible-answer counts. Missing counters or rates are explicitly unavailable. New metrics still require real-model regression testing.

### Reported Windows hardware test

The owner verified authenticated offline CPU inference on Windows 11 x64 with a Ryzen 5 3500U, 8 GB installed RAM, context 1024 and Qwen3.5-4B Q4_K_M using llama.cpp b10897. An initial download timed out, then passed SHA-256 verification after retry. A short greeting took 117.4 seconds, and a script request ended after 178.9 seconds without a final answer. The exact reason for the latter stop was not captured. The owner reported completing cancellation and engine-stop tests. Detailed outcomes and forced termination remain to be verified.

On that machine, `engine\llama-server.exe --version` exited with `0xC0000005` before model loading. Event Viewer identified `MSVCP140.dll` version 14.28.29334.0. Updating the Microsoft Visual C++ x64 Redistributable to 14.52.37029 resolved the crash on that machine. If the preflight reports a similar failure, check Event Viewer and Microsoft's [current x64 Redistributable](https://aka.ms/vc14/vc_redist.x64.exe). An access violation can also have other causes.

### Commands

- /help, /status, /clear, /quit
- /engine, /engine status, /engine exe PATH, /engine gguf PATH, /engine auto, /engine ctx N, /engine gpu N, /engine threads N, /engine start, /engine stop
- /hardware, /runtime, /runtime packages, /runtime install vulkan, /runtime auto|cpu|cuda|vulkan|hip
- /models, /models select ID [PATH], /setup, /setup use [PATH], /setup download [ID]
- /benchmark cold or /benchmark warm
- /settings, /settings save, /settings reset
- /backend native or /backend ollama
- /model NAME
- /think auto, /think fast, /think deep (aliases /think off and /think on)
- /reasoning show or /reasoning hide
- Page Up / Page Down scroll; Esc or Ctrl+C cancel/exit.

## Design and roadmap

Dark terminal, orange accents, original pixel fox, no tagline. Ratatui and Crossterm. See [ROADMAP.md](ROADMAP.md). Model and runtime distribution licenses and the final public product name must be reviewed before publication. Broader GPU distribution, tool execution and Git integration are later milestones. See TEST_RESULTS.md for the owner’s earlier offline tests. The new hardware, runtime-selection and prompt-timing behavior still needs a regression test with a running local model.
