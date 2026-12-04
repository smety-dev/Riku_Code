# Work package status

GPU-01 and MODEL-02 are proposed for review. HARDWARE-01 was merged in PR #11.

## Review and physical acceptance

1. On Windows x64, use the manual portable preview artifact. Run `/runtime packages`, then explicitly approve `/runtime install vulkan`. Confirm the installer reports success and refuses a repeat install over the existing folder. In a disposable copy of the installed folder, alter a bundled DLL and confirm Riku refuses the runtime and keeps the CPU fallback available.
2. With the existing Qwen3.5 4B, run `/models select qwen3.5-4b PATH`, `/settings save`, restart Riku and confirm the same ID is reverified on explicit engine start. If approved, repeat with the 2B model and compare short prompts under the same conditions.
3. Select `/runtime auto`, enable `/engine gpu auto`, save and restart Riku, then start the engine explicitly. Record the adapter, runtime validation and reported offloaded layers or the reason for CPU fallback. On the Vega notebook, try a separately approved `/runtime vulkan` with `/engine gpu 2` if Auto declines due to headroom. A successful device probe alone does not demonstrate inference offload.
4. On a fresh managed start run `/benchmark cold`, then `/benchmark warm` twice. Compare actual prompt/cache metrics, cancellation and continued chat usability. Keep the same model, context, runtime and layer count for each comparison.
5. With a known compatible CPU bundle, test an accelerated initialization failure if it can be reproduced safely. Verify the original process exits before the single CPU attempt, and cancel during startup to confirm no retry.

Before trying a manual build, select its executable and grant `/runtime trust` explicitly. Restart Riku: preferences should survive, while manual trust must be granted again.

## Proposed successor

After runtime and model management are validated and the owner authorizes it, begin WORKSPACE-01 with an explicit read-only workspace boundary and traversal/junction protections.
