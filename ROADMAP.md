# Roadmap

## v0.1.0 — developer preview

- [x] Rust project and terminal dependencies
- [x] Terminal foundation: compact fox, blink/rest states, basic input and commands
- [x] Explicit offline state; no simulated AI output
- [x] Windows CI check, tests and unsigned preview artifact configuration
- [ ] Confirm CI result and manually test terminal rendering on authorized hardware
- [ ] Add streaming local inference and cancellation
- [ ] First real chat with a local model

## Next stages

1. Inference abstraction: native llama.cpp process bound to loopback, optional existing Ollama backend, actual readiness and token streaming, cancellation and cleanup.
2. Hardware and model manager: detect CPU, available RAM and GPU/VRAM where reliably available; recommend and benchmark models; manual overrides. Verify supported model licenses, checksums and engine binaries. No unapproved downloads.
3. Project workspace and safe file tools: explicit root, read-only plan mode, reviewable diffs and approval mode. Block unintended writes outside the project, including symlink and junction escapes.
4. Git and GitHub: branch/diff/commit flows, explicit confirmation for remote writes, credential handling through approved mechanisms.
5. Agent loop: actual tool events, progress, bounded retries and cancellation; permitted commands and tests. Never fabricate completed actions or hidden reasoning.
6. Optional per-project local memory, subject to user approval, with review and deletion controls.
7. Game modding tools: game-specific asset handling and validation; initial Mafia research before claiming support for formats.
8. Portable Windows packaging, offline model option, licensing review, compatibility testing, public beta decision.

The specific implementation and sequencing may change after testing. Private until beta; no public release is authorized by this roadmap.
