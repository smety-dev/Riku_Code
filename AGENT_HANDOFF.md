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

- Task: GPU-01 & MODEL-02, review corrections on PR #12.
- Revision: 2
- Status: READY_FOR_REVIEW
- Base / branch: PR #12 head `1f950df95db8d124d2330c2ebc8154e30dd61998` / `feature/vulkan-model-manager`.
- Integrity: Vulkan installation retains the exact pinned release ZIP and writes a file manifest. Authorization verifies the ZIP under a read-sharing guard and derives expected executable/DLL/notice digests from its authenticated entries. It rejects changed, added, missing or linked runtime files. The packaged Vulkan slot requires a valid record. Manual runtimes require an explicit, session-only grant. The distributed CPU remains the fallback.
- Recommendations: catalog block counts 24, 32 and 28 from Qwen model metadata; model sizes and SHA-256 unchanged. Automatic layers use measured device free memory, a matched DXGI adapter, context reserves and padded per-block estimates. Unknown/custom metadata yields CPU. Model guidance uses available RAM and a validated pre-load discrete/UMA snapshot where available.
- Settings: version-1 schema adds runtime selection and automatic/manual mode. Existing numeric preferences retain manual mode. Settings do not retain trust or start a runtime; an owner must explicitly start.
- Tests run: prior nine ZIP cases passed again; Windows manifest fixture passed for the valid tree, a forged DLL digest, edited manifest, extra DLL and missing DLL. Official Vulkan release metadata reconfirmed: 31,661,404 bytes, SHA-256 `3d84ca2e70ec806ae028126ed8322f0fbfcc9538eeb09e927a0d83f3e685427d`. Cargo unavailable.
- Limitations: Rust regressions and physical offload are pending. Installed files are checked before the probe and launch attempt. Same-user modification after verification is outside this boundary. Legacy Vulkan folders require an explicit reinstall; no upgrade over existing files. Memory estimates are conservative and do not establish GPU throughput.
- Manual acceptance: see NEXT_TASK.md. Validate corruption rejection with a disposable runtime copy and confirm settings restore with no execution or restored manual trust.

### PR #12 Windows Vulkan installer follow-up

- Reproduced exit code 1 with the pinned b10897 Vulkan ZIP after size and SHA-256 verification. Windows PowerShell 5.1 reported `CouldNotAutoloadMatchingModule` while resolving `Add-Type`. The module copy earlier on the module path was a script module blocked by the active execution policy.
- Load the same .NET Framework compression assemblies directly and surface PowerShell stderr in the install failure message. The bounded ZIP checks and atomic no-replace publication remain in place.
- The app command handler installed the real release and refused a second install while preserving an existing sentinel file. All 52 extracted files matched the archive byte for byte. On Windows, cargo test --locked passed 65 tests with one ignored fixture using a workspace-local TEMP directory. GPU inference remains a separate physical acceptance check.

## Status vocabulary

READY → IN_PROGRESS → READY_FOR_REVIEW → CHANGES_REQUESTED (repeat on same branch) or REVIEWED → owner merge. BLOCKED is allowed with specific evidence. Status labels are a handoff convenience, not a substitute for actual Git/CI evidence.
