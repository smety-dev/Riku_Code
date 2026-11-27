# Current project state

Snapshot: 2026-11-27. This is a maintained handoff, not a live GitHub status feed. Check the actual checkout and relevant open PR once before editing.

## Baseline

- Private developer preview v0.1.0, Rust 2024, Windows 11 x64/MSVC CI.
- At the time this handoff was finalized, main includes PR #8 (merge commit a6b3962f9662b438207751533d50070118fa650b).
- PR #7: https://github.com/smety-dev/Riku_Code/pull/7 — merged; Windows CI passed (run 46004571532).
- PR #8: https://github.com/smety-dev/Riku_Code/pull/8 — MERGED at snapshot; head 10cb06f4c8f9ecd439d88db8add7d44b528b7052; Windows CI passed (run 46005317740). It adds backend token counts and generation speed, four regression tests and documentation. Do not duplicate it; consume its actual implementation. No physical regression test yet.
- This handoff introduces documentation, not runtime functionality. Its own merge status is determined by Git.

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

Physical Windows laptop test verified launch, rendering, CPU/RAM detection, verified GGUF download, managed authenticated model loading and real offline inference before PR #7. It also revealed slow reasoning and empty final responses. See TEST_RESULTS.md for exact evidence. PR #7 and #8 changes still need physical regression tests; automated CI alone does not establish real-model performance.

## Current work and next sequence

The owner starts each work session. Codex implements; ChatGPT coordinates and reviews. Read AGENT_HANDOFF.md for the active two-way mailbox and PR revision protocol.

1. Owner/reviewer: PR #8 is merged; test the latest successful main preview with the existing GGUF offline. Report concrete timings and token metrics. Do not require a repeat 3 GB download.
2. NEXT_TASK.md: persistent portable preferences and safe existing-model selection (independent of real-model runtime changes, but based on latest merged main).
3. After that: hardware inventory including GPU/VRAM detection; verified runtime variants and actual GPU acceleration on supported hardware; model recommendations and broader catalog.
4. Then: safe read-only workspace, approved diffs/edits and command tools, Git/GitHub, bounded autonomous agent, game-modding modules. See ROADMAP.md.

## Known limitations / avoid duplicate work

- Current CPU runtime b10897 has already been pinned and tested on one machine after updating Visual C++ Redistributable. Do not swap it arbitrarily.
- No GPU runtime, GPU detection, model-fit estimate, general model catalog, filesystem agent, autonomous command execution, or public release.
- On the main baseline, /setup download verifies an existing catalog model rather than overwriting it. Portable preferences and offline catalog selection are proposed on the SETTINGS-01 branch.
- Startup checks validate an owned runtime; readiness is not continuous health monitoring.
- Local Cargo was unavailable in the previous Codex/ChatGPT sessions. Check availability once; use CI for independent validation and do not wait after opening PR.
- Owner prefers credits spent on substantial implementation rather than repeated audits or CI polling.

## Latest proposed change

- Base: main `1b2dfa4`. Branch: `feature/portable-settings-and-ci`.
- Changed: portable settings and explicit save/reset, offline catalog SHA-256 selection, download estimates, Windows CI classification and manual preview workflow, associated documentation.
- Local validation: PowerShell and Git classifier fixture passed documentation-only PR/push, source/mixed changes, a move from source into docs, and conservative checks for zero-base and manual events. Cargo unavailable.
- CI / manual: unverified for this branch. Physical results for the earlier preview remain historical.
- Next: independent review and a manual portable Windows check. Propose hardware inventory and runtime selection only after owner approval.
