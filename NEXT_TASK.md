# Work package status

HARDWARE-01 is proposed for review on the development branch. SETTINGS-01 is on main through PR #10. The owner’s physical test evidence is in TEST_RESULTS.md.

## Review and manual acceptance

- On the existing Windows notebook, run `/hardware` and `/runtime`. Compare CPU core counts and the Vega adapter’s UMA, dedicated memory and shared-memory limit with Windows.
- Use the existing GGUF. Restore a saved model, verify the managed engine shows stopped, then start on CPU and record prompt-processing and cache metrics for two similar offline turns.
- Select an absent CUDA candidate, set a nonzero GPU layer preference and explicitly start. Verify the visible CPU fallback and that the configured GPU override is retained.
- On a supported machine with an already installed trusted runtime, choose CUDA, Vulkan or HIP, set a small GPU layer count and verify the runtime reports actual model-layer offload. Test manual cancellation and normal and forced shutdown separately.
- Compare short informal Czech greetings and fenced Python output at context 1024. Existing model files need no new download.

## Proposed successor

After review and owner approval, validate accelerated backends on representative NVIDIA, AMD and Intel hardware. Then add a smaller verified model and catalog IDs to persisted selection before broadening downloads. Subsequent workspace tools remain a separate assignment.
