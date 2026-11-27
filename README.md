# Riku Code

A local terminal-first coding and game modding agent in development. Written in Rust.

**Status: private developer preview (v0.1.0).** Interactive terminal, animated pixel fox, basic local streaming chat and commands. Not yet a repository-writing coding agent. No model or inference runtime is bundled. No public release.

## Development

Windows 11 and a modern terminal are the initial target. Install Rust stable with a supported Windows toolchain. Windows CI builds with MSVC.

```powershell
cargo check --locked
cargo test --locked
cargo run --locked
```

Use only devices where development and execution are authorized. On a managed device where execution is denied, ask IT or test on an authorized personal machine. The CI artifact is an unsigned preview, not a production release.

## Local chat preview

Start an existing local server before sending a prompt. No server is automatically launched, downloaded or verified at startup. The Windows preview uses the system curl.exe, fixed loopback HTTP endpoints, no proxy and JSON request bodies. It does not send prompts to external AI services.

**Ollama:** start Ollama normally with a model already installed. In Riku:

```text
/backend ollama
/model qwen3.5:4b
/think off
Ahoj
```

**Native llama.cpp:** obtain a compatible official llama.cpp distribution and licensed GGUF model separately. On an authorized personal computer, start the server on loopback, e.g.:

```powershell
.\llama-server.exe -m "C:\models\model.gguf" --host 127.0.0.1 --port 8080
```

In Riku, select /backend native, then /model NAME if the server requires a particular model identifier. Model support, server flags, acceleration and chat templates depend on the model and server build. Native thinking is configured on the server, not by /think. Ollama thinking is requested only via its API and depends on model support.

The app streams model text and separately labels reasoning only when the server supplies it. Esc cancels the local request while busy; server-side cancellation depends on the server. The short in-memory context contains only completed turns, capped at four turns and 12 KB. /clear resets it. No permanent memory yet. The 1024 generated-token request limit is intentionally conservative; responses may be truncated. Server health and real token rates are not continuously measured.

### Commands

- /help, /status, /clear, /quit
- /backend native or /backend ollama
- /model NAME
- /think on or /think off (Ollama)
- Page Up / Page Down scroll; Esc or Ctrl+C cancel/exit.

## Design and roadmap

Dark terminal, orange accents, original pixel fox, no tagline. Ratatui and Crossterm. See [ROADMAP.md](ROADMAP.md). Model and runtime distribution licenses and the final public product name must be reviewed before publication. Model downloads, native process management, tool execution and Git integration are later milestones. The actual backend integration needs a manual test with a running local model; automated tests validate parsing and UI behavior.
