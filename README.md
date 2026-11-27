# Riku Code

A local terminal-first coding and game modding agent in development. Written in Rust.

**Status: private developer preview (v0.1.0).** Interactive terminal, animated pixel fox, basic local streaming chat and commands. Not yet a repository-writing coding agent. The private portable CPU preview bundles a pinned llama.cpp runtime but not model weights. No public release.

## Development

Windows 11 and a modern terminal are the initial target. Install Rust stable with a supported Windows toolchain. Windows CI builds with MSVC.

```powershell
cargo check --locked
cargo test --locked
cargo run --locked
```

Use only devices where development and execution are authorized. On a managed device where execution is denied, ask IT or test on an authorized personal machine. The CI artifact is an unsigned preview, not a production release.

## Portable CPU preview (private)

Download the private CI artifact named Riku-Code-v0.1.0-Windows-x64-CPU-portable, extract the inner ZIP and run riku-code.exe on an authorized personal computer. The package contains the pinned CPU runtime, not GGUF weights. In the terminal:

```text
/setup
/setup download
/engine start
Ahoj
```

Wait for successful SHA-256 verification and model readiness between commands. /setup download explicitly downloads approximately 3.03 GB from Hugging Face; no download at startup. It needs around 4.1 GB of free storage, an internet connection, and a filesystem supporting hard links (e.g. NTFS). Existing model files are verified but never overwritten; cancellation removes the temporary download on normal exit. Use /engine gguf PATH instead to select a model you already have. CPU profile only; GPU runtime and broader recommendations are still planned. Model execution and hardware compatibility remain manually unverified. See [THIRD_PARTY.md](THIRD_PARTY.md).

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

`/engine stop` stops Riku's own process. On Windows, Riku also attaches the server to a kill-on-close Job Object immediately after launch. Riku stops the child if attachment fails. Abrupt termination before attachment has a small race window. Riku does not send the prompt if the managed server is not ready. The process is monitored for exit, not continuously health-checked after startup. Startup timeout is five minutes. Exit errors include the process status and whether the server reached readiness. Common Windows loader errors include a targeted hint. Full server logs are not captured. `/engine ctx N` accepts 1024–32768 and `/engine gpu N` accepts 0–999 (CPU=0); GPU offload requires a compatible runtime and sufficient VRAM. Default recommendations use available RAM, not GPU detection or a model-fit estimate. `/models` lists up to 50 GGUF files from the folder next to Riku; the model path is still explicitly selected. Settings are session-only.

**External llama.cpp:** alternatively start the server manually on loopback, e.g.:

```powershell
.\llama-server.exe -m "C:\models\model.gguf" --host 127.0.0.1 --port 8080
```

In Riku, select /backend native, then /model NAME if the server requires a particular model identifier. Model support, server flags, acceleration and chat templates depend on the model and server build. Native thinking is configured on the server, not by /think. Ollama thinking is requested only via its API and depends on model support.

The app streams model text and separately labels reasoning only when the server supplies it. Esc cancels the local request while busy; server-side cancellation depends on the server. The short in-memory context contains only completed turns, capped at four turns and 12 KB. /clear resets it. No permanent memory yet. The 1024 generated-token request limit is intentionally conservative; responses may be truncated. Server health and real token rates are not continuously measured.

### Commands

- /help, /status, /clear, /quit
- /engine, /engine status, /engine exe PATH, /engine gguf PATH, /engine auto, /engine ctx N, /engine gpu N, /engine start, /engine stop
- /hardware, /models, /setup, /setup download
- /backend native or /backend ollama
- /model NAME
- /think on or /think off (Ollama)
- Page Up / Page Down scroll; Esc or Ctrl+C cancel/exit.

## Design and roadmap

Dark terminal, orange accents, original pixel fox, no tagline. Ratatui and Crossterm. See [ROADMAP.md](ROADMAP.md). Model and runtime distribution licenses and the final public product name must be reviewed before publication. GPU detection, additional model catalog entries, tool execution and Git integration are later milestones. The actual backend integration needs a manual test with a running local model; automated tests validate parsing and UI behavior.
