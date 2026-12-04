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
- [x] Engine manager Windows CI passed 24 tests and build
- [x] Initial private CPU runtime packaging and explicit SHA-256-verified single-model download
- [x] Windows CI built and uploaded the private CPU package
- [x] Owner verified managed model startup and offline CPU inference on Windows 11 with Qwen3.5-4B Q4_K_M
- [ ] Retest adaptive reasoning, completion, cancellation and forced engine cleanup on physical Windows hardware
- [x] Portable settings and offline selection of an existing verified catalog model
- [x] Windows hardware inventory and explicit local CPU/CUDA/Vulkan/HIP runtime selection foundation
- [x] Pinned Vulkan installer, model IDs and isolated local benchmark
- [ ] Validate GPU offload on representative NVIDIA, AMD and Intel hardware and compare new models under controlled conditions

## Next stages

1. Replace provisional HTTP transport if needed; validate the authenticated loopback flow and Windows Job Object on supported hardware, extend diagnostics, broaden model/runtime downloads and verify backend-reported token and latency statistics on physical hardware. Preserve optional Ollama support.
2. Hardware and model manager: detect CPU, available RAM and GPU/VRAM where reliably available; recommend and benchmark models; manual overrides. Verify supported model licenses, checksums and engine binaries. No unapproved downloads.
3. Project workspace and safe file tools: explicit root, read-only plan mode, reviewable diffs and approval mode. Block unintended writes outside the project, including symlink and junction escapes.
4. Git and GitHub: branch/diff/commit flows, explicit confirmation for remote writes, credential handling through approved mechanisms.
5. Agent loop: actual tool events, progress, bounded retries and cancellation; permitted commands and tests. Never fabricate completed actions or hidden reasoning.
6. Optional per-project local memory, subject to user approval, with review and deletion controls.
7. Game modding tools: game-specific asset handling and validation; initial Mafia research before claiming support for formats.
8. Portable Windows packaging, offline model option, licensing review, compatibility testing, public beta decision.

Private until beta; no public release is authorized by this roadmap.
