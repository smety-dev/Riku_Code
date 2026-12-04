# Changelog

## Unreleased

- Verify the installed Vulkan executable and DLLs against the pinned archive before execution. Require explicit session trust for manual runtimes.
- Use verified model metadata and device memory for GPU layer estimates and model suggestions. Save runtime and GPU-layer mode in compatible portable settings.

- Install the pinned Windows Vulkan runtime explicitly with bounded download, SHA-256 verification, safe extraction and non-overwriting publication.
- Recommend conservative GPU layers on validated devices and allow one CPU retry after a failed accelerated startup before readiness.
- Select and persist catalog models by ID, with two additional verified download entries and legacy settings migration.
- Guide first-time setup and run isolated cold and warm local benchmarks.

- Add Windows CPU, RAM and DXGI adapter inventory with separate dedicated and shared memory, and conservative model-aware CPU profiles.
- Select trusted local CUDA, Vulkan or HIP/ROCm runtimes explicitly. Validate devices before launch, fall back to the bundled CPU runtime when validation fails and show runtime-reported offload.
- Describe the pinned model through a typed catalog. Show backend prompt-processing and cache metrics when available.
- Fix restored managed-engine status, refine concise bilingual responses and style fenced code in the terminal.

- Save and restore portable model, context, GPU-layer and reasoning preferences explicitly with `/settings save`.
- Verify an existing catalog model offline with `/setup use [PATH]` and show approximate download percentage, speed and ETA during transfers.
- Keep Windows source checks automatic, skip Cargo for documentation-only changes and build private previews on manual request.

- Display backend-reported input/output token totals and generation speed for managed llama.cpp and Ollama, with explicit unavailable values and no character-based estimates.

- Add per-request Auto, Fast and Deep reasoning controls for managed llama.cpp. Hide retained reasoning by default with a transcript visibility command.
- Report length limits, empty final answers and cancellation separately from successful responses. Show local startup and first-output, first-answer and total response timings.
- Run a bounded Windows runtime preflight before loading a model and report an access-violation hint. Explain model-download timeouts and verified retries.

- Require a fresh per-launch API key for managed llama.cpp and verify authentication before enabling chat.
- Attach managed llama.cpp to a kill-on-close Windows Job Object for process cleanup.

- Enforce a shared deadline for the managed llama.cpp health probe and cap it by the remaining model startup time.
- Report whether llama.cpp exited before or after readiness, with targeted diagnostics for common Windows loader and CPU errors.

## 0.1.0

- Private Windows developer preview with local streaming chat, a managed llama.cpp runtime, optional Ollama support, and verified GGUF setup.
