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

- Task: GPU-01 & MODEL-02, owner-authorized after HARDWARE-01 merged.
- Revision: 1
- Status: READY_FOR_REVIEW
- Base / branch: main `37a6bba507b64e90d252722257fe8312dc3a7c30` / `feature/vulkan-model-manager`. Review the PR head.
- Implemented: explicit Vulkan download from the b10897 release, pinned archive size and SHA-256, bounded Windows ZIP extraction and atomic no-replace publication. No driver installation. Automatic runtime selection uses verified devices and conservative discrete/UMA memory bounds, with a manual layer override. Retry CPU once after a failed accelerated startup before readiness and confirmed process cleanup.
- Models: stable catalog ID, offline verification by ID, persistence and legacy migration, RAM-based recommendations and reuse of the selected file. Two additional exact GGUF artifacts are supported. Evidence and upstream licenses are in THIRD_PARTY.md.
- Benchmark and setup: fixed settings and prompt, separate cache modes, no chat retention, local timing and backend metrics; guided setup preserves explicit approval.
- Tests run / results: nine Windows PowerShell 5.1 ZIP fixtures passed, including Windows verbatim paths and rejection cases. Verified public release and LFS metadata. Cargo is unavailable; Rust tests, release archive installation and physical GPU/model runs remain unverified. CI left for independent review.
- Limitations: CUDA and HIP installer packages are deferred; explicit local binaries are still supported. Auto may stay on CPU when GPU identity or available memory cannot be verified. No controlled model quality or throughput claims. Cold benchmark does not evict the operating-system file cache.
- Manual acceptance: see NEXT_TASK.md. Recommend WORKSPACE-01 once acceptance is complete and owner-approved.

### PR #12 Windows Vulkan installer follow-up

- Reproduced exit code 1 with the pinned b10897 Vulkan ZIP after size and SHA-256 verification. Windows PowerShell 5.1 reported `CouldNotAutoloadMatchingModule` while resolving `Add-Type`. The module copy earlier on the module path was a script module blocked by the active execution policy.
- Load the same .NET Framework compression assemblies directly and surface PowerShell stderr in the install failure message. The bounded ZIP checks and atomic no-replace publication remain in place.
- The app command handler installed the real release and refused a second install while preserving an existing sentinel file. All 52 extracted files matched the archive byte for byte. On Windows, cargo test --locked passed 65 tests with one ignored fixture using a workspace-local TEMP directory. GPU inference remains a separate physical acceptance check.

## Status vocabulary

READY → IN_PROGRESS → READY_FOR_REVIEW → CHANGES_REQUESTED (repeat on same branch) or REVIEWED → owner merge. BLOCKED is allowed with specific evidence. Status labels are a handoff convenience, not a substitute for actual Git/CI evidence.
