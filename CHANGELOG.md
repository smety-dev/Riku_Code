# Changelog

## Unreleased

- Require a fresh per-launch API key for managed llama.cpp and verify authentication before enabling chat.
- Attach managed llama.cpp to a kill-on-close Windows Job Object for process cleanup.

- Enforce a shared deadline for the managed llama.cpp health probe and cap it by the remaining model startup time.
- Report whether llama.cpp exited before or after readiness, with targeted diagnostics for common Windows loader and CPU errors.

## 0.1.0

- Private Windows developer preview with local streaming chat, a managed llama.cpp runtime, optional Ollama support, and verified GGUF setup.
