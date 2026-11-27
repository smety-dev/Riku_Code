# Current project state

Snapshot: 2026-11-27. This is a maintained handoff, not a live GitHub status feed. Check the actual checkout and relevant open PR once before editing.

## Baseline

- Private developer preview v0.1.0, Rust 2024, Windows 11 x64/MSVC CI.
- The HARDWARE-01 base is main `b9801fa`, including merged PR #10.
- PR #7: https://github.com/smety-dev/Riku_Code/pull/7 — merged; Windows CI passed (run 46004571532).
- PR #8: https://github.com/smety-dev/Riku_Code/pull/8 — MERGED at snapshot; head 10cb06f4c8f9ecd439d88db8add7d44b528b7052; Windows CI passed (run 46005317740). It adds backend token counts and generation speed, four regression tests and documentation. Do not duplicate it; consume its actual implementation. No physical regression test yet.
- PR #10 implemented portable settings, offline catalog selection and manual Windows preview packaging.

## Implemented on the #8 baseline

- Ratatui/Crossterm TUI, animated original fox, commands and local chat.
- Managed llama.cpp CPU engine plus external llama.cpp and optional Ollama.
- Download and SHA-256 verification of Qwen3.5-4B Q4_K_M; one pinned model only, no automatic download.
- CPU logical core count and Windows physical/available RAM, conservative context recommendations; manual context (1024–32768) and GPU-layer override.
- Managed random loopback port, per-launch API key, authenticated /v1/models readiness, process exit monitoring and Windows kill-on-close Job Object; small pre-attachment race remains.
- Windows model-free version preflight, bounded diagnostic classification, Visual C++ error hint.
- Auto/Fast/Deep reasoning; hidden transcript by default, explicit visibility toggle; distinguish reasoning-only/length/cancelled/error from complete final answer.
- Model startup and first-output/first-answer/total response wall-clock timings; backend token metrics from PR #8 are now also on main.
- Existing code limits: prompt input 2048 characters; four completed history turns and 12 KB combined history; generation max_tokens/num_predict 1024; bounded response and wire stream. These are not a general context-fit estimator.

## Reality check

Physical Windows laptop test verified launch, rendering, CPU/RAM detection, verified GGUF download, managed authenticated model loading and real offline inference before PR #7. It also revealed slow reasoning and empty final responses. See TEST_RESULTS.md for exact evidence. The owner subsequently verified saved preferences and offline CPU inference with backend metrics. See TEST_RESULTS.md.

## Current work and next sequence

The owner starts each work session. Codex implements; ChatGPT coordinates and reviews. Read AGENT_HANDOFF.md for the active two-way mailbox and PR revision protocol.

1. Owner/reviewer: PR #8 is merged; test the latest successful main preview with the existing GGUF offline. Report concrete timings and token metrics. Do not require a repeat 3 GB download.
2. NEXT_TASK.md: review HARDWARE-01 and run the Windows CPU/fallback and compatible accelerated-runtime checks.
3. After that: verify representative accelerated runtime variants and expand the catalog with a smaller verified download.
4. Then: safe read-only workspace, approved diffs/edits and command tools, Git/GitHub, bounded autonomous agent, game-modding modules. See ROADMAP.md.

## Known limitations / avoid duplicate work

- Current CPU runtime b10897 has already been pinned and tested on one machine after updating Visual C++ Redistributable. Do not swap it arbitrarily.
- No GPU runtime, GPU detection, model-fit estimate, general model catalog, filesystem agent, autonomous command execution, or public release.
- Portable preferences and offline catalog selection are on main. Download and selection still use the pinned Qwen catalog entry.
- Startup checks validate an owned runtime; readiness is not continuous health monitoring.
- Local Cargo was unavailable in the previous Codex/ChatGPT sessions. Check availability once; use CI for independent validation and do not wait after opening PR.
- Owner prefers credits spent on substantial implementation rather than repeated audits or CI polling.

## Latest proposed change

- HARDWARE-01: native Windows inventory, model-aware CPU guidance, explicitly selected local accelerated runtimes, validated device detection and CPU fallback, typed catalog, prompt/cache metrics, terminal code and restored engine status.
- Tests: native ABI smoke fixture on Windows verified topology and DXGI/D3D12 UMA calls. Rust checks and regression tests were unavailable locally because Cargo is missing. Application GPU inference remains unverified.
- Next: independent review and the CPU/fallback and driver-specific manual checks in NEXT_TASK.md.
