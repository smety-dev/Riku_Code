# Riku Code

A local terminal-first coding and game modding agent in development. Written in Rust.

**Status: private developer preview (v0.1.0).** This foundation implements an interactive terminal, the animated pixel fox, basic commands and honest offline status. It is not an AI agent yet. No model, inference engine, GitHub credentials or repository-writing tools are included.

## Development

Windows 11 and a modern terminal are the initial target. Install Rust stable with a supported Windows toolchain. The GNU toolchain can be used for local development; Windows CI builds with MSVC.

```powershell
cargo check --locked
cargo test --locked
cargo run --locked
```

Use only machines where development and execution are authorized. On a managed device where execution is denied, ask IT or test on an authorized personal machine. The CI artifact is an unsigned interface preview, not an installer or production release.

### Terminal commands

- `/help`: available commands
- `/status`: actual engine status
- `/clear`: clear the session transcript
- `/quit`, Esc or Ctrl+C: exit

Ordinary prompts are recorded in this temporary session only; no model receives them yet. The mascot blinks and rests after inactivity. There is no fake inference activity.

## Design

Dark terminal, orange accents, original pixel fox, no tagline. The UI uses Ratatui and Crossterm. The eventual portable Windows package will contain a local inference runtime and optionally downloaded GGUF models; these are not checked into Git.

See [ROADMAP.md](ROADMAP.md) for the planned stages. Project visibility stays private until the beta decision. Model and dependency distribution licenses and the final public product name must be reviewed before publication.
