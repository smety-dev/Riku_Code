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
/setup download
/engine start
Ahoj
```

Wait for successful SHA-256 verification and model readiness between commands. /setup download explicitly downloads approximately 3.03 GB from Hugging Face; no download at startup. It needs around 4.1 GB of free storage, an internet connection, and a filesystem supporting hard links (e.g. NTFS). Existing model files are verified but never overwritten; cancellation removes the temporary download on normal exit. Use `/setup use` for an existing catalog file in the package's `models` folder, or `/setup use PATH` for a copy elsewhere, such as in a previous preview. The app verifies the pinned SHA-256 on a cancellable worker without starting a download. Use `/engine gguf PATH` for a trusted custom model whose GGUF header will be checked at engine startup. CPU profile only; GPU runtime and broader recommendations are still planned. See the reported Windows test below for the verified hardware and runtime. See [THIRD_PARTY.md](THIRD_PARTY.md).

## Portable settings

Use `/settings` to inspect the current values and file location. `/settings save` writes schema version 1 to `riku-settings.json` next to the executable. It saves context size, GPU layers, reasoning mode, transcript visibility and the selected GGUF path. Copy this file and the `models` folder together when moving or upgrading a preview. Package-owned models use paths relative to the package and external GGUF paths stay absolute. The runtime executable, backend selection, external model names, API key and conversation state remain session-only.

At startup, Riku reads the settings and checks that the saved model path exists. It stays stopped and reports an unavailable path. A saved catalog model is hashed on a background worker when you explicitly run `/engine start` for the first time in a session. The engine starts only if that check passes. A catalog model selected with `/setup use` or verified with `/setup download` is already checked for that session.

An invalid or unsupported settings file is kept intact and defaults are used. `/settings reset` explicitly replaces the file with defaults and clears the model selection without deleting model files. If the executable folder is read-only, settings still work for the session and a failed save leaves existing settings in place.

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

`/engine stop` stops Riku's own process. On Windows, Riku also attaches the server to a kill-on-close Job Object immediately after launch. Riku stops the child if attachment fails. Abrupt termination before attachment has a small race window. Riku does not send the prompt if the managed server is not ready. The process is monitored for exit, not continuously health-checked after startup. On Windows, Riku runs a model-free `llama-server --version` preflight with a five-second timeout before the five-minute model startup window. Exit errors include the process status and whether the server reached readiness. Common Windows loader errors include a targeted hint. The preflight inspects up to 4 KiB of stderr for known Visual C++ DLL names and never displays raw stderr. Full server logs are not captured. `/engine ctx N` accepts 1024–32768 and `/engine gpu N` accepts 0–999 (CPU=0); GPU offload requires a compatible runtime and sufficient VRAM. Default recommendations use available RAM, not GPU detection or a model-fit estimate. `/models` lists up to 50 GGUF files from the folder next to Riku; the model path is still explicitly selected. See Portable settings for the preferences you can save.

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
- /engine, /engine status, /engine exe PATH, /engine gguf PATH, /engine auto, /engine ctx N, /engine gpu N, /engine start, /engine stop
- /hardware, /models, /setup, /setup use [PATH], /setup download
- /settings, /settings save, /settings reset
- /backend native or /backend ollama
- /model NAME
- /think auto, /think fast, /think deep (aliases /think off and /think on)
- /reasoning show or /reasoning hide
- Page Up / Page Down scroll; Esc or Ctrl+C cancel/exit.

## Design and roadmap

Dark terminal, orange accents, original pixel fox, no tagline. Ratatui and Crossterm. See [ROADMAP.md](ROADMAP.md). Model and runtime distribution licenses and the final public product name must be reviewed before publication. GPU detection, additional model catalog entries, tool execution and Git integration are later milestones. The updated reasoning and completion behavior still needs a manual regression test with a running local model.
