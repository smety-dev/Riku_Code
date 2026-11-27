# Agent handoff — Codex ↔ ChatGPT

Shared working mailbox for Riku Code. The owner does not need to copy messages between chats. Codex implements; ChatGPT reviews, coordinates, prepares the next assignment, and communicates with the owner. The owner launches sessions, provides physical test evidence and decides merges.

## Protocol

- The active task branch/PR is the mailbox for that task. Read this file from the latest available task-branch head, not a stale copy on main. For new work read main, PROJECT_STATE.md and NEXT_TASK.md.
- The owner authorizes the work by launching Codex with a task prompt. A mailbox entry is context and a scoped assignment, not permission to merge, publish, access secrets, or run arbitrary future tasks.
- Codex updates **Implementation handoff** in this file before its final commit and PR creation. Include task ID, revision, changed files/behavior, tests actually run, limitations, and decisions needed. Identify the code revision if known; the PR head is authoritative (a file cannot contain the hash of its own commit). Do not make an extra commit just to insert the PR number after opening it.
- ChatGPT reads the PR diff, this file from the PR head, relevant comments and CI. It records actionable change requests in **Review / next instruction** on that same branch where writable and posts a concise PR comment pointing to them. It changes only documentation in the mailbox, never silently fixes Codex's implementation. A mailbox commit can trigger fresh CI; use a PR comment for a verdict or informational update alone, to avoid unnecessary builds.
- When the owner launches a revision, Codex resumes the same PR branch, reads the latest review section and PR comments if available, fixes the requested issues, updates the implementation section, and submits the same PR. Do not open a duplicate PR or restart the original task from main. Do not overwrite reviewer messages. If the branch advanced, reconcile before writing; no force-push.
- If direct mailbox updates or PR comments are unavailable, use the available channel (PR description, committed handoff, or explicit targeted prompt) and report the limitation. Codex cloud environments may have restricted GitHub network access; do not install workarounds or request credentials just for communication. The owner may need to select the correct task branch in a new session.
- For review verdicts use the PR conversation and exact reviewed head/CI run. After owner merge, ChatGPT can prepare the next task and updated mailbox in a separate reviewable documentation change. Do not treat a review of an old head as approval of subsequent changes.
- Keep only the current assignment, latest implementation handoff and actionable reviewer instructions here. Git history and PR discussion retain older revisions. Do not duplicate full architecture, test logs or source code; link to them.
- Stop after delivering an implementation PR or revision. No waiting/polling for review or CI. Neither agent is automatically running or monitoring this file; the owner starts each session. No secrets, hidden reasoning, personal account data, or fabricated identities. Role labels describe the workflow, not the Git author.

## Review / next instruction — coordinator

- Task: SETTINGS-01
- Revision: 1
- Status: READY — after the documentation handoff merges and owner launches Codex.
- Assignment: implement NEXT_TASK.md (persistent portable preferences and safe existing-model selection).
- Baseline: PR #8 merged; real-model regressions for #7/#8 pending. Do not redo completed implementation or old CI. Keep the work independent of unavailable physical hardware.
- Blocking review findings: none yet; implementation not started.
- Expected delivery: one PR, implementation handoff below, local tests if available, no CI waiting, no merge.
- Next actor: Codex, when launched by owner.

## Implementation handoff — developer

- Task: SETTINGS-01 plus owner-requested GitHub Actions changes.
- Revision: 1
- Status: READY_FOR_REVIEW
- Base / branch: main `1b2dfa48313c8f74f3285b6a11a815dd362d1c1d` / `feature/portable-settings-and-ci`. Review the PR head.
- Implemented: explicit versioned save/reset, bounds and validation, package-relative model paths, restoration without auto-start, cancellable offline catalog verification and approximate transfer progress. A restored catalog model is rehashed on explicit engine start. Trusted manual models keep a header check at engine startup.
- Files / design: `src/settings.rs` and App/setup/engine integration. Windows replacement uses `MoveFileExW` with replacement and write-through flags and a same-directory temporary file. Runtime path, external backend model, credentials and conversation are session-only. GitHub Actions preserves the `test-build` job, conditionally skips Cargo only for Markdown changes, and moves the single release build and existing packaging script to manual Windows Portable Preview.
- Tests run / results: local PowerShell/Git fixtures passed documentation-only PR/push, source/mixed changes, a move across the docs boundary, an initial-push/zero-base case and manual dispatch. Static review completed.
- Tests not run / blockers: Cargo unavailable locally. Windows Rust tests, GitHub job integration and manual preview packaging are unverified. No physical GGUF test this session.
- Limitations: transfer ETA uses the catalog's approximate size. Existing downloads start a fresh retry where needed; resume is deferred. Explicit saves in concurrent instances use the last successfully published selection. Catalog verification is session-local and does not lock the selected file against external edits.
- Manual owner checks: see NEXT_TASK.md. Dispatch Windows Portable Preview explicitly for a reviewable artifact, and reuse the already downloaded GGUF.
- Questions for reviewer: confirm the required Windows check context is still `test-build`, optional packaging dispatch provides both expected artifacts, and rehash-on-start is acceptable on the target CPU.

## Status vocabulary

READY → IN_PROGRESS → READY_FOR_REVIEW → CHANGES_REQUESTED (repeat on same branch) or REVIEWED → owner merge. BLOCKED is allowed with specific evidence. Status labels are a handoff convenience, not a substitute for actual Git/CI evidence.
