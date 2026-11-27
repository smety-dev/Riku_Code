# Next authorized work package — portable settings and model selection

Task ID: SETTINGS-01. Status: implementation proposed for review on the task branch. This file is a scoped assignment, not permission to run indefinitely. If instructed to continue, use AGENTS.md; start from the latest merged main. PR #8 metrics are merged at the handoff snapshot; do not implement them again. If a dependent PR remains open, document the base and avoid overlapping changes.

## Outcome

Make restarting Riku and upgrading its preview less frustrating. The owner currently has to reselect a verified model and reenter context/GPU/reasoning settings. Implement a cohesive portable configuration and existing-model selection workflow, with safe defaults and focused tests. This is a substantial multi-file feature, not a series of tiny prompts.

## Required A — versioned persistent preferences

- Introduce a small settings module using existing serde_json where practical. Use a versioned JSON schema and a documented path beside the executable (portable preview). Do not depend on the current working directory. Choose a clear filename such as riku-settings.json.
- Persist explicit user preferences: context size, GPU layers, reasoning mode, reasoning visibility, and selected model path when appropriate. Persist backend/external model preference only if the state can be restored unambiguously and safely. Document the exact persisted fields.
- Use a bounded read and explicit type/range validation. Missing config -> safe defaults; malformed/unsupported version -> clear warning and safe defaults without silently destroying the original file. Invalid individual values should not become active. No crashes or panics on bad input.
- Use portable relative paths for package-owned model files where appropriate; preserve explicit user-selected external paths without rewriting them. Handle spaces, Unicode and moved package folders. If a saved model no longer exists, report it and leave the engine stopped.
- Do not automatically start a saved engine, run a saved executable, or download a model. Do not restore an arbitrary executable path for automatic execution. Keep the user-selected runtime flow explicit and trusted.
- Never persist authentication keys, conversation history, prompts or source code. Do not introduce telemetry or new remote requests.
- Save after successful relevant preference changes or provide a clear explicit save flow with documented behavior. Avoid writes on every UI frame or keystroke.
- Use safe, bounded, failure-aware replacement with a temporary file in the same directory and cleanup. Preserve the last valid settings if writing/replacing fails; do not implement Windows replacement as delete-then-rename. Avoid unexpected overwrite of corrupt or unsupported configuration; provide an explicit reset/recovery command if appropriate.
- Expose clear settings information and an intentional reset operation (e.g. /settings, /settings reset). Reset changes only Riku settings, never models or unrelated files. Do not require administrator rights.

## Required B — existing-model workflow

- Keep /setup download explicit and preserve the existing pinned SHA-256 verification, non-overwriting install, download limits, and cancellation.
- Make an already downloaded model easier to select without network. Provide a clear command or selection workflow (e.g. /models, /setup use, or /model select with unambiguous backend semantics).
- For the built-in catalog entry, reuse existing verification logic; a matching name or cached path alone is not proof of integrity. Do expensive verification in a worker, not the UI thread; do not automatically hash a multi-GB file at every launch. Document how previously verified files are reselected and what checks occur at launch/explicit selection. Never claim verification that did not happen.
- Keep manual /engine gguf PATH for trusted user-provided GGUF files. Distinguish header validation from a pinned SHA verification. Avoid unapproved downloads and deletion.
- Improve missing model/setup guidance, especially for upgrades where models are stored in the previous package directory.
- Preserve external llama.cpp and Ollama workflows and do not confuse their model names with local GGUF paths.

## Optional C — only if A/B are reliable and resources remain

Improve download progress using byte counts and elapsed time (clearly approximate percentage, rate and ETA; no fabricated values). Keep verification as a separate phase. Do not implement resume unless integrity, cancellation and safe publication are demonstrably preserved. If not enough budget, leave C for a later task.

## Likely touch points

src/app.rs, src/engine.rs, src/setup.rs, src/inference.rs (reasoning preference representation), src/main.rs (module registration), new src/settings.rs, README.md, CHANGELOG.md, ROADMAP.md and PROJECT_STATE.md. Consult actual source; do not rewrite unrelated files. No mandatory dependency addition. Keep original fox/UI.

## Acceptance tests

Use isolated temporary fixtures, not real user config or multi-GB models.

- Missing settings, valid round-trip, bad JSON, unsupported schema, invalid context/GPU values and unknown reasoning mode.
- Preferences survive App restart; resetting does not remove model files; write failure preserves last valid config.
- Unicode/space paths and package relocation for relative model paths; stale/missing paths are handled visibly.
- Existing known catalog fixture passes verification; invalid fixture rejected; no overwrite and no network on local selection.
- No key/history/prompt in settings; no engine auto-start; CPU defaults and manual override retained.
- No regression in existing reasoning, history, cancellation and backend tests.
- Manual owner checklist: select existing model, set mode/context, exit, reopen, inspect preferences, start engine explicitly, send offline prompt, try reset and missing-model behavior. Do not require deleting real files or downloading model again.

## Explicitly out of scope

Actual GPU runtime packaging, hardware acceleration, broad model catalog changes, replacing HTTP transport, new workspace/agent tools, cloud/API access, public release. These are separate milestones. Do not block useful settings work on hardware unavailable to Codex.

## Delivery

One development branch and one PR, local validation as available, focused review. Update user docs, current state and this task's status (proposed/blocked), and suggest next work package: hardware inventory (CPU/GPU/VRAM) and safe runtime selection foundation, pending owner approval.

Immediately after creating the PR, return concise Czech summary and link. Do not wait for or poll GitHub Actions, do not merge, do not add AI signatures. ChatGPT reviews independently. See AGENTS.md for permanent rules.

Proposed successor after review and owner approval: hardware inventory (CPU, GPU and VRAM) and a safe runtime-selection foundation. Physical validation of the current preview remains open.
