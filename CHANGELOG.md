# Changelog

## Unreleased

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
