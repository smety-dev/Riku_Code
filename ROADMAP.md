# Roadmap

## v0.1.0 — developer preview

- [x] Rust project and terminal dependencies
- [x] Compact fox, blink/rest states, basic input and commands
- [x] Windows CI check, tests and unsigned preview artifact
- [x] Initial streaming local chat via existing llama.cpp or Ollama server
- [x] Bounded session context, scrollable transcript and local request cancellation
- [x] Streaming preview: Windows CI passed 15 tests and release build
- [x] Initial managed native engine lifecycle, explicit local GGUF selection and RAM-based CPU profile
- [ ] Verify updated CI and manually test both backends, managed startup/stop, cancellation and rendering on authorized hardware
- [ ] Automatic runtime/model setup and GPU detection

## Next stages

1. Replace provisional HTTP transport if needed; harden native llama.cpp lifecycle (Windows Job Object, authenticated loopback, diagnostics), model/runtime downloads, measurable token and latency statistics. Preserve optional Ollama support.
2. Hardware and model manager: detect CPU, available RAM and GPU/VRAM where reliably available; recommend and benchmark models; manual overrides. Verify supported model licenses, checksums and engine binaries. No unapproved downloads.
3. Project workspace and safe file tools: explicit root, read-only plan mode, reviewable diffs and approval mode. Block unintended writes outside the project, including symlink and junction escapes.
4. Git and GitHub: branch/diff/commit flows, explicit confirmation for remote writes, credential handling through approved mechanisms.
5. Agent loop: actual tool events, progress, bounded retries and cancellation; permitted commands and tests. Never fabricate completed actions or hidden reasoning.
6. Optional per-project local memory, subject to user approval, with review and deletion controls.
7. Game modding tools: game-specific asset handling and validation; initial Mafia research before claiming support for formats.
8. Portable Windows packaging, offline model option, licensing review, compatibility testing, public beta decision.

Private until beta; no public release is authorized by this roadmap.
